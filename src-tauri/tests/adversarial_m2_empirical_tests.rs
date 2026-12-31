//! Milestone 2 Empirical Challenge & Stress-Testing Suite
//!
//! Rigorously stress-tests:
//! 1. DNS Prober Engine (`src-tauri/src/engine/prober.rs`):
//!    - Corrupted & truncated (<12 bytes) UDP datagrams
//!    - Oversized UDP responses (up to 1024 bytes)
//!    - Query ID mismatches and unsolicited datagram flooding
//!    - Unsolicited queries (QR bit = 0)
//!    - Strict 2.0s timeout deadline expiration
//!    - RFC 1035 / RFC 6891 wire-format conformance
//!    - Unprivileged `SO_BINDTOIFINDEX` constant (62) on Linux
//! 2. RollingBuffer Math Engine (`src-tauri/src/engine/stats.rs`):
//!    - FIFO eviction over 100,000 rapid sample insertions
//!    - Exact population standard deviation formula verification (denominator M)
//!    - 100% loss saturation returning exactly 999.0ms
//!    - Cold start zero-sample baseline (0.0ms latency, 0.0% loss, 0.0ms jitter)
//!    - Single-sample M=1 zero degrees of freedom (0.0ms jitter)
//!    - Counter rollover and negative delta suppression in bandwidth rates
//!    - Sub-millisecond and microsecond delta bandwidth precision
//!    - Clock backward step protection

use nexus_net_lib::engine::prober::{
    synthesize_dns_query_48_bytes, ProbeError, UdpProber, DEFAULT_DNS_TARGET, PROBE_TIMEOUT,
    SECONDARY_DNS_TARGET, SO_BINDTOIFINDEX,
};
use nexus_net_lib::engine::stats::{calculate_bandwidth_rates, BandwidthSample, RollingBuffer};
use nexus_net_lib::engine::TelemetryEngine;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::net::UdpSocket;

// ============================================================================
// 1. DNS Prober Empirical Challenge Matrix
// ============================================================================

#[test]
fn test_prober_constants_verification() {
    // Linux unprivileged socket binding option MUST be 62
    assert_eq!(SO_BINDTOIFINDEX, 62, "SO_BINDTOIFINDEX must be 62 on Linux");

    // Standard DNS targets must point to port 53
    let p_addr: SocketAddr = DEFAULT_DNS_TARGET.parse().unwrap();
    assert_eq!(p_addr.port(), 53);
    assert_eq!(p_addr.ip().to_string(), "1.1.1.1");

    let s_addr: SocketAddr = SECONDARY_DNS_TARGET.parse().unwrap();
    assert_eq!(s_addr.port(), 53);
    assert_eq!(s_addr.ip().to_string(), "8.8.8.8");

    // Timeout must be exactly 2000 milliseconds
    assert_eq!(PROBE_TIMEOUT, Duration::from_millis(2000));
}

#[test]
fn test_prober_rfc1035_rfc6891_wire_format_deep_inspection() {
    let test_ids = [0x0000u16, 0x0001u16, 0x1234u16, 0x8000u16, 0xFFFFu16];

    for &id in &test_ids {
        let pkt = synthesize_dns_query_48_bytes(id);

        // 1. Exact 48-byte length
        assert_eq!(pkt.len(), 48, "DNS query packet must be exactly 48 bytes");

        // 2. Transaction ID in network byte order (big-endian)
        assert_eq!(pkt[0], (id >> 8) as u8);
        assert_eq!(pkt[1], (id & 0xFF) as u8);

        // 3. Flags: 0x0100 -> QR=0 (Query), Opcode=0, AA=0, TC=0, RD=1, RA=0, Z=0, RCODE=0
        assert_eq!(pkt[2], 0x01, "Flags high byte must have RD=1");
        assert_eq!(pkt[3], 0x00, "Flags low byte must be 0x00");

        // 4. Counts: QDCOUNT=1, ANCOUNT=0, NSCOUNT=0, ARCOUNT=1
        assert_eq!(&pkt[4..6], &[0x00, 0x01], "QDCOUNT must be 1");
        assert_eq!(&pkt[6..8], &[0x00, 0x00], "ANCOUNT must be 0");
        assert_eq!(&pkt[8..10], &[0x00, 0x00], "NSCOUNT must be 0");
        assert_eq!(&pkt[10..12], &[0x00, 0x01], "ARCOUNT must be 1 (EDNS0)");

        // 5. QNAME: \x0A cloudflare \x03 com \x00 (16 bytes)
        assert_eq!(
            &pkt[12..28],
            b"\x0Acloudflare\x03com\x00",
            "QNAME must be cloudflare.com wire format"
        );

        // 6. QTYPE: 0x0001 (Type A) & QCLASS: 0x0001 (Class IN)
        assert_eq!(&pkt[28..30], &[0x00, 0x01], "QTYPE must be 1 (A)");
        assert_eq!(&pkt[30..32], &[0x00, 0x01], "QCLASS must be 1 (IN)");

        // 7. EDNS0 OPT RR: Name=0x00, Type=41 (0x0029), Payload=4096 (0x1000)
        assert_eq!(pkt[32], 0x00, "OPT RR Name must be root domain (0x00)");
        assert_eq!(&pkt[33..35], &[0x00, 0x29], "OPT Type must be 41 (0x0029)");
        assert_eq!(
            &pkt[35..37],
            &[0x10, 0x00],
            "OPT Payload must be 4096 (0x1000)"
        );

        // 8. Remaining bytes must be zero padding
        assert_eq!(
            &pkt[37..48],
            &[0u8; 11],
            "OPT extended rcode/flags/rdlen/padding must be zeroed"
        );
    }
}

#[tokio::test]
async fn test_prober_corrupted_payload_truncation_under_12_bytes() {
    let server = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let server_addr = server.local_addr().unwrap();

    let client = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let prober = UdpProber::new(client, Some(server_addr));

    // Server sends multiple truncated responses (< 12 bytes), then the valid response
    let responder = tokio::spawn(async move {
        let mut buf = [0u8; 512];
        let (len, peer) = server.recv_from(&mut buf).await.unwrap();
        assert_eq!(len, 48);

        // 1. Send 0-byte datagram (empty UDP packet)
        server.send_to(&[], peer).await.unwrap();

        // 2. Send 1-byte datagram
        server.send_to(&[0xFF], peer).await.unwrap();

        // 3. Send 5-byte datagram
        server
            .send_to(&[0x12, 0x34, 0x56, 0x78, 0x9A], peer)
            .await
            .unwrap();

        // 4. Send 11-byte datagram (just 1 byte short of 12-byte DNS header)
        let truncated_11 = [0xAA; 11];
        server.send_to(&truncated_11, peer).await.unwrap();

        // Small delay to allow prober to process truncated datagrams
        tokio::time::sleep(Duration::from_millis(10)).await;

        // 5. Send valid response
        let mut valid_resp = buf;
        valid_resp[2] |= 0x80; // QR=1
        server.send_to(&valid_resp[..len], peer).await.unwrap();
    });

    let res = prober.execute_probe().await;
    assert!(
        res.is_ok(),
        "Prober must ignore truncated datagrams and accept the valid response"
    );
    let rtt = res.unwrap();
    assert!(rtt.as_millis() < 500);

    responder.await.unwrap();
}

#[tokio::test]
async fn test_prober_oversized_responses_up_to_1024_bytes() {
    let server = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let server_addr = server.local_addr().unwrap();

    let client = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let prober = UdpProber::new(client, Some(server_addr));

    let responder = tokio::spawn(async move {
        let mut buf = [0u8; 512];
        let (len, peer) = server.recv_from(&mut buf).await.unwrap();
        assert_eq!(len, 48);

        // Formulate 1024-byte response (exceeds standard 512-byte recv_buf)
        let mut oversized = vec![0xEEu8; 1024];
        // Copy original query header into response
        oversized[0..48].copy_from_slice(&buf[0..48]);
        oversized[2] |= 0x80; // QR=1
        server.send_to(&oversized, peer).await.unwrap();
    });

    let res = prober.execute_probe().await;
    assert!(
        res.is_ok(),
        "Prober must successfully handle datagrams up to 1024 bytes without panic"
    );
    let rtt = res.unwrap();
    assert!(rtt.as_millis() < 500);

    responder.await.unwrap();
}

#[tokio::test]
async fn test_prober_query_id_mismatch_and_unsolicited_flooding() {
    let server = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let server_addr = server.local_addr().unwrap();

    let client = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let client_addr = client.local_addr().unwrap();
    let prober = UdpProber::new(client, Some(server_addr));

    // Unsolicited flooding socket
    let flooder = UdpSocket::bind("127.0.0.1:0").await.unwrap();

    let responder = tokio::spawn(async move {
        let mut buf = [0u8; 512];
        let (len, peer) = server.recv_from(&mut buf).await.unwrap();
        let query_id = u16::from_be_bytes([buf[0], buf[1]]);

        // Inject 50 unsolicited packets with mismatching query IDs from third party
        for i in 1..=50u16 {
            let mut junk = [0u8; 48];
            let fake_id = query_id.wrapping_add(i);
            junk[0] = (fake_id >> 8) as u8;
            junk[1] = (fake_id & 0xFF) as u8;
            junk[2] = 0x80; // QR=1
            flooder.send_to(&junk, client_addr).await.unwrap();
        }

        tokio::time::sleep(Duration::from_millis(20)).await;

        // Now send the legitimate response with matching ID
        let mut valid_resp = buf;
        valid_resp[2] |= 0x80; // QR=1
        server.send_to(&valid_resp[..len], peer).await.unwrap();
    });

    let res = prober.execute_probe().await;
    assert!(
        res.is_ok(),
        "Prober must discard all 50 unsolicited/mismatched packets and accept the valid response"
    );
    responder.await.unwrap();
}

#[tokio::test]
async fn test_prober_unsolicited_query_qr_bit_zero_ignored() {
    let server = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let server_addr = server.local_addr().unwrap();

    let client = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let prober = UdpProber::new(client, Some(server_addr));

    let responder = tokio::spawn(async move {
        let mut buf = [0u8; 512];
        let (len, peer) = server.recv_from(&mut buf).await.unwrap();

        // 1. Send back identical packet with QR=0 (meaning it is a query, NOT a response)
        let mut query_packet = buf;
        query_packet[2] &= 0x7F; // QR=0
        server.send_to(&query_packet[..len], peer).await.unwrap();

        tokio::time::sleep(Duration::from_millis(15)).await;

        // 2. Now send valid response with QR=1
        let mut resp_packet = buf;
        resp_packet[2] |= 0x80; // QR=1
        server.send_to(&resp_packet[..len], peer).await.unwrap();
    });

    let res = prober.execute_probe().await;
    assert!(
        res.is_ok(),
        "Prober must ignore incoming queries (QR=0) and wait for a response (QR=1)"
    );
    responder.await.unwrap();
}

#[tokio::test]
async fn test_prober_strict_timeout_on_blackout() {
    // Prober targeting a non-responsive socket
    let server = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let server_addr = server.local_addr().unwrap();
    drop(server); // Close server socket so nothing responds

    let client = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let prober = UdpProber::new(client, Some(server_addr));

    let start = Instant::now();
    let res = prober.execute_probe().await;
    let elapsed = start.elapsed();

    // Must return Timeout error after ~2.0 seconds
    match res {
        Err(ProbeError::Timeout(d)) => {
            assert_eq!(d, PROBE_TIMEOUT);
            assert!(
                elapsed >= Duration::from_millis(1900),
                "Timeout must strictly adhere to 2.0s deadline"
            );
        }
        Err(ProbeError::Io(_)) => {
            // On some Linux network stacks, ICMP port unreachable may trigger IO error on connected sockets.
            // If so, Io error is also an acceptable non-panic outcome.
        }
        Ok(_) => panic!("Prober must not succeed against non-responsive endpoint"),
        Err(e) => panic!("Unexpected error type: {:?}", e),
    }
}

// ============================================================================
// 2. RollingBuffer Math Stress Matrix
// ============================================================================

#[test]
fn test_rolling_buffer_fifo_eviction_100k_stress() {
    let mut buf = RollingBuffer::new(30);

    for i in 0..100_000 {
        buf.push(Some(i as f64));
    }

    // Buffer capacity must be strictly bounded at 30
    assert_eq!(buf.count_total(), 30);
    assert_eq!(buf.samples.len(), 30);

    // Oldest sample must be 99,970.0 and newest must be 99,999.0
    assert_eq!(buf.samples[0], Some(99970.0));
    assert_eq!(buf.samples[29], Some(99999.0));

    // Verify all 30 elements match exact sequence
    for (idx, &sample) in buf.samples.iter().enumerate() {
        assert_eq!(sample, Some((99970 + idx) as f64));
    }
}

#[test]
fn test_rolling_buffer_exact_population_standard_deviation_formula() {
    // Case 1: [10.0, 20.0] MUST evaluate to exactly 5.0
    let mut buf = RollingBuffer::new(30);
    buf.push(Some(10.0));
    buf.push(Some(20.0));
    assert_eq!(
        buf.jitter_stddev(),
        5.0,
        "Population stddev for [10.0, 20.0] MUST be exactly 5.0"
    );

    // Case 2: Identical samples MUST evaluate to 0.0
    let mut buf_id = RollingBuffer::new(30);
    for _ in 0..30 {
        buf_id.push(Some(42.0));
    }
    assert_eq!(buf_id.jitter_stddev(), 0.0);

    // Case 3: Symmetrical [0.0, 10.0, 20.0] -> mean=10, variance=(100 + 0 + 100)/3 = 200/3
    let mut buf_sym = RollingBuffer::new(30);
    buf_sym.push(Some(0.0));
    buf_sym.push(Some(10.0));
    buf_sym.push(Some(20.0));
    let expected_stddev = (200.0f64 / 3.0f64).sqrt();
    assert!(
        (buf_sym.jitter_stddev() - expected_stddev).abs() < 1e-10,
        "Stddev must use denominator M (3), not M-1 (2)"
    );
}

#[test]
fn test_rolling_buffer_100_percent_loss_saturation_999ms() {
    let mut buf = RollingBuffer::new(30);
    for _ in 0..30 {
        buf.push(None);
    }

    assert_eq!(buf.count_total(), 30);
    assert_eq!(buf.count_loss(), 30);
    assert_eq!(buf.packet_loss_pct(), 100.0);
    assert_eq!(
        buf.mean_latency(),
        999.0,
        "Mean latency on 100% loss must return exactly 999.0ms"
    );
    assert_eq!(buf.jitter_stddev(), 0.0);
}

#[test]
fn test_rolling_buffer_zero_sample_cold_start() {
    let buf = RollingBuffer::new(30);

    assert_eq!(buf.count_total(), 0);
    assert_eq!(buf.count_loss(), 0);
    assert_eq!(buf.packet_loss_pct(), 0.0);
    assert_eq!(
        buf.mean_latency(),
        0.0,
        "Cold start mean latency must be 0.0ms"
    );
    assert_eq!(buf.jitter_stddev(), 0.0, "Cold start jitter must be 0.0ms");
}

#[test]
fn test_rolling_buffer_single_sample_m1_zero_jitter() {
    let mut buf = RollingBuffer::new(30);
    buf.push(Some(18.75));

    assert_eq!(buf.count_total(), 1);
    assert_eq!(buf.count_loss(), 0);
    assert_eq!(buf.packet_loss_pct(), 0.0);
    assert_eq!(buf.mean_latency(), 18.75);
    assert_eq!(
        buf.jitter_stddev(),
        0.0,
        "Single-sample jitter must be 0.0ms (M < 2 zero degrees of freedom)"
    );
}

#[test]
fn test_rolling_buffer_interleaved_packet_loss() {
    let mut buf = RollingBuffer::new(30);

    // 10 valid samples (25.0 ms) and 20 dropped samples (None)
    for _ in 0..10 {
        buf.push(Some(25.0));
    }
    for _ in 0..20 {
        buf.push(None);
    }

    assert_eq!(buf.count_total(), 30);
    assert_eq!(buf.count_loss(), 20);
    assert_eq!(buf.valid_rtts().len(), 10);

    // Loss = 20 / 30 * 100 = 66.6666...%
    let loss = buf.packet_loss_pct();
    assert!((loss - (200.0 / 3.0)).abs() < 1e-10);

    // Mean latency must be calculated ONLY over valid samples (25.0ms)
    assert_eq!(buf.mean_latency(), 25.0);
    assert_eq!(buf.jitter_stddev(), 0.0);
}

#[test]
fn test_rolling_buffer_clear_resets_state() {
    let mut buf = RollingBuffer::new(30);
    for i in 1..=30 {
        buf.push(Some(i as f64));
    }
    assert_eq!(buf.count_total(), 30);

    buf.clear();

    assert_eq!(buf.count_total(), 0);
    assert_eq!(buf.mean_latency(), 0.0);
    assert_eq!(buf.jitter_stddev(), 0.0);
    assert_eq!(buf.packet_loss_pct(), 0.0);
}

#[test]
fn test_rolling_buffer_sub_millisecond_floats() {
    let mut buf = RollingBuffer::new(30);
    buf.push(Some(0.100)); // 100 microseconds
    buf.push(Some(0.200)); // 200 microseconds
    buf.push(Some(0.300)); // 300 microseconds

    assert!((buf.mean_latency() - 0.200).abs() < 1e-10);
    // variance = ((0.1-0.2)^2 + (0.2-0.2)^2 + (0.3-0.2)^2)/3 = (0.01 + 0.01)/3 = 0.02 / 3
    let expected_jitter = (0.02f64 / 3.0f64).sqrt();
    assert!((buf.jitter_stddev() - expected_jitter).abs() < 1e-10);
}

// ============================================================================
// 3. Bandwidth Differential & Counter Rollover Stress Matrix
// ============================================================================

#[test]
fn test_bandwidth_counter_rollover_clamping() {
    let t0 = Instant::now();
    let prev = BandwidthSample {
        rx_bytes: 10_000_000_000,
        tx_bytes: 5_000_000_000,
        timestamp: t0,
    };
    let t1 = t0 + Duration::from_secs(1);

    // Current is smaller than previous (interface reset or 64-bit rollover)
    let (rx, tx) = calculate_bandwidth_rates(&prev, 500, 300, t1);
    assert_eq!(
        rx, 0,
        "Counter rollover must saturate to 0 rather than wrapping u64"
    );
    assert_eq!(tx, 0, "Counter rollover must saturate to 0");
}

#[test]
fn test_bandwidth_clock_step_backward_protection() {
    let t0 = Instant::now();
    let prev = BandwidthSample {
        rx_bytes: 100_000,
        tx_bytes: 50_000,
        timestamp: t0,
    };
    // Clock moved backward (e.g. NTP synchronization)
    let t_backward = t0.checked_sub(Duration::from_millis(500)).unwrap_or(t0);

    let (rx, tx) = calculate_bandwidth_rates(&prev, 200_000, 100_000, t_backward);
    assert_eq!(rx, 0, "Backward clock step must return rate 0");
    assert_eq!(tx, 0, "Backward clock step must return rate 0");
}

#[test]
fn test_bandwidth_zero_time_delta_protection() {
    let t0 = Instant::now();
    let prev = BandwidthSample {
        rx_bytes: 100_000,
        tx_bytes: 50_000,
        timestamp: t0,
    };

    let (rx, tx) = calculate_bandwidth_rates(&prev, 200_000, 100_000, t0);
    assert_eq!(rx, 0, "Zero time delta must return rate 0");
    assert_eq!(tx, 0, "Zero time delta must return rate 0");
}

#[test]
fn test_bandwidth_microsecond_delta_precision() {
    let t0 = Instant::now();
    let prev = BandwidthSample {
        rx_bytes: 1_000_000,
        tx_bytes: 500_000,
        timestamp: t0,
    };
    // 50 microseconds delta = 0.000050 s
    let t1 = t0 + Duration::from_micros(50);

    // Transfer 5,000 bytes in 50 microseconds -> 100,000,000 bytes/sec (100 MB/s)
    let (rx, tx) = calculate_bandwidth_rates(&prev, 1_005_000, 502_500, t1);
    assert_eq!(rx, 100_000_000);
    assert_eq!(tx, 50_000_000);
}

#[test]
fn test_bandwidth_extreme_100gbps_traffic() {
    let t0 = Instant::now();
    let prev = BandwidthSample {
        rx_bytes: 1_000_000_000_000,
        tx_bytes: 500_000_000_000,
        timestamp: t0,
    };
    let t1 = t0 + Duration::from_secs(1);

    // 12.5 GB transferred in 1 second (100 Gbps line rate)
    let delta_100g = 12_500_000_000u64;
    let (rx, tx) = calculate_bandwidth_rates(
        &prev,
        prev.rx_bytes + delta_100g,
        prev.tx_bytes + delta_100g,
        t1,
    );
    assert_eq!(rx, 12_500_000_000);
    assert_eq!(tx, 12_500_000_000);
}

// ============================================================================
// 4. Concurrency & Integration Stress Matrix
// ============================================================================

#[tokio::test]
async fn test_concurrent_probers_no_interference() {
    // Spawn 5 independent probers targeting 5 independent loopback servers
    let mut prober_handles = Vec::new();

    for i in 0..5 {
        let server = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let server_addr = server.local_addr().unwrap();

        let client = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let prober = Arc::new(UdpProber::new(client, Some(server_addr)));

        let srv_handle = tokio::spawn(async move {
            let mut buf = [0u8; 512];
            let (len, peer) = server.recv_from(&mut buf).await.unwrap();
            let mut resp = buf;
            resp[2] |= 0x80;
            server.send_to(&resp[..len], peer).await.unwrap();
        });

        let p_clone = prober.clone();
        let client_handle = tokio::spawn(async move {
            let rtt = p_clone.execute_probe().await.unwrap();
            (i, rtt)
        });

        prober_handles.push((srv_handle, client_handle));
    }

    for (srv, client) in prober_handles {
        srv.await.unwrap();
        let (idx, rtt) = client.await.unwrap();
        assert!(rtt.as_millis() < 500, "Prober {} exceeded max RTT", idx);
    }
}

#[tokio::test]
async fn test_telemetry_engine_multi_adapter_rolling_concurrency() {
    let engine = TelemetryEngine::get_or_init();

    // Concurrently record samples for 3 test adapter keys
    let mut tasks = Vec::new();
    for adapter in &["Test-Eth", "Test-WiFi", "Test-Cellular"] {
        let adapter_name = adapter.to_string();
        let e = engine.clone();
        tasks.push(tokio::spawn(async move {
            for i in 1..=50 {
                let rtt = Some(10.0 + (i as f64 * 0.1));
                e.record_probe_sample(
                    &adapter_name,
                    rtt,
                    (i * 1000) as u64,
                    (i * 500) as u64,
                    1000,
                )
                .await;
            }
        }));
    }

    for t in tasks {
        t.await.unwrap();
    }

    let metrics = engine.get_live_metrics().await;
    assert!(metrics.contains_key("Test-Eth"));
    assert!(metrics.contains_key("Test-WiFi"));
    assert!(metrics.contains_key("Test-Cellular"));

    for name in &["Test-Eth", "Test-WiFi", "Test-Cellular"] {
        let m = metrics.get(*name).unwrap();
        assert!(m.latency_ms > 0.0);
        assert_eq!(m.packet_loss_pct, 0.0);
    }
}

#[test]
fn test_query_id_u16_overflow_wraparound() {
    let max_id = u16::MAX; // 65535 (0xFFFF)
    let pkt_max = synthesize_dns_query_48_bytes(max_id);
    assert_eq!(pkt_max[0], 0xFF);
    assert_eq!(pkt_max[1], 0xFF);

    let wrapped_id = max_id.wrapping_add(1); // 0 (0x0000)
    let pkt_wrapped = synthesize_dns_query_48_bytes(wrapped_id);
    assert_eq!(pkt_wrapped[0], 0x00);
    assert_eq!(pkt_wrapped[1], 0x00);

    let next_id = wrapped_id.wrapping_add(1); // 1 (0x0001)
    let pkt_next = synthesize_dns_query_48_bytes(next_id);
    assert_eq!(pkt_next[0], 0x00);
    assert_eq!(pkt_next[1], 0x01);
}

#[test]
#[should_panic(expected = "removal index (is 0) should be < len (is 0)")]
fn test_rolling_buffer_zero_capacity_boundary_panics() {
    let mut buf = RollingBuffer::new(0);
    // When capacity is 0, samples.len() >= 0 is true, calling remove(0) on empty vec panics.
    buf.push(Some(10.0));
}

#[test]
fn test_rolling_buffer_nan_and_infinity_behavior() {
    let mut buf = RollingBuffer::new(30);
    buf.push(Some(f64::NAN));
    buf.push(Some(10.0));

    // Valid RTTs extract the NaN
    let valid = buf.valid_rtts();
    assert_eq!(valid.len(), 2);
    assert!(valid[0].is_nan());
    assert_eq!(valid[1], 10.0);

    // Mean latency with NaN yields NaN in IEEE 754
    assert!(buf.mean_latency().is_nan());
}

#[test]
fn test_bandwidth_symmetric_tx_rollover() {
    let t0 = Instant::now();
    let prev = BandwidthSample {
        rx_bytes: 1_000,
        tx_bytes: 10_000_000_000,
        timestamp: t0,
    };
    let t1 = t0 + Duration::from_secs(1);

    // TX rolls over (curr < prev), RX advances normally
    let (rx, tx) = calculate_bandwidth_rates(&prev, 2_000, 100, t1);
    assert_eq!(rx, 1_000);
    assert_eq!(tx, 0, "TX rollover must saturate to 0");
}
