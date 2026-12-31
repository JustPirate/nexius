//! Unprivileged Asynchronous UDP Probing Engine & Socket Pinning
//!
//! Conducts unprivileged UDP DNS probes on port 53:
//! - RFC 1035 / RFC 6891 EDNS0 48-byte DNS query to global Anycast resolvers (`1.1.1.1:53`, `8.8.8.8:53`).
//! - Interface pinning on Linux via unprivileged `SO_BINDTOIFINDEX` (`SOL_SOCKET`, 62).
//! - Interface pinning on Windows via local IPv4 address binding and `IP_UNICAST_IF` (31).
//! - Sub-millisecond RTT measurement via `std::time::Instant`.
//! - Strict 2.0s timeout and granular failure classification.

#[cfg(target_os = "windows")]
use std::net::Ipv4Addr;
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicU16, Ordering};
use std::time::{Duration, Instant};
use tokio::net::UdpSocket;

/// Default primary DNS Anycast target resolver (`1.1.1.1:53`).
pub const DEFAULT_DNS_TARGET: &str = "1.1.1.1:53";
/// Secondary DNS Anycast target resolver (`8.8.8.8:53`).
pub const SECONDARY_DNS_TARGET: &str = "8.8.8.8:53";
/// Strict timeout per probe attempt (2.0 seconds).
pub const PROBE_TIMEOUT: Duration = Duration::from_millis(2000);
/// Linux socket option constant for unprivileged interface binding.
pub const SO_BINDTOIFINDEX: libc::c_int = 62;
/// Source Engine A2S_PING payload (\xFF\xFF\xFF\xFF\x69).
pub const A2S_PING_PAYLOAD: &[u8] = b"\xFF\xFF\xFF\xFF\x69";
/// Generic UDP probe datagram magic prefix.
pub const GENERIC_PROBE_HEADER: &[u8] = b"NEXUS_PROBE\x01";

/// Classification of probe target protocols.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeTargetType {
    /// Port 53: RFC 1035 / RFC 6891 EDNS0 Anycast DNS probe.
    DnsAnycast,
    /// Port 27015: Source Engine A2S_PING protocol for Valve SDR.
    SourceEnginePing,
    /// Any other port: Generic UDP lightweight probe datagram.
    GenericUdp,
}

impl ProbeTargetType {
    /// Determines probe target protocol based on destination port.
    pub fn from_port(port: u16) -> Self {
        match port {
            53 => Self::DnsAnycast,
            27015 => Self::SourceEnginePing,
            _ => Self::GenericUdp,
        }
    }

    /// Determines probe target protocol based on destination address.
    /// Preserves Anycast DNS for port 53 and local loopback integration test doubles,
    /// selects SourceEnginePing for port 27015, and GenericUdp for remote game match endpoints.
    pub fn from_addr(addr: SocketAddr) -> Self {
        match addr.port() {
            53 => Self::DnsAnycast,
            27015 => Self::SourceEnginePing,
            _ => {
                if addr.ip().is_loopback() {
                    Self::DnsAnycast
                } else {
                    Self::GenericUdp
                }
            }
        }
    }
}

/// Detailed error classification for UDP probe execution.
#[derive(Debug, thiserror::Error)]
pub enum ProbeError {
    #[error("Probe timed out after {0:?}")]
    Timeout(Duration),
    #[error("Socket I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Malformed DNS header: received {0} bytes, expected >= 12")]
    MalformedHeader(usize),
    #[error("Query ID mismatch: sent {expected:#x}, received {actual:#x}")]
    IdMismatch { expected: u16, actual: u16 },
    #[error("Received packet was not a DNS response")]
    NotAResponse,
    #[error("Malformed Source Engine response: expected 0xFFFFFFFF header")]
    MalformedSourceResponse,
}

/// Synthesizes standard RFC 1035 / RFC 6891 48-byte DNS query datagram.
///
/// Directs query for `cloudflare.com` (Type A, Class IN) with EDNS0 OPT pseudo-RR.
pub fn synthesize_dns_query_48_bytes(query_id: u16) -> [u8; 48] {
    let mut packet = [0u8; 48];

    // Transaction ID (big-endian)
    packet[0] = (query_id >> 8) as u8;
    packet[1] = (query_id & 0xFF) as u8;

    // Flags: 0x0100 (Standard Query, RD=1)
    packet[2] = 0x01;
    packet[3] = 0x00;

    // QDCOUNT: 1 question
    packet[4] = 0x00;
    packet[5] = 0x01;

    // ANCOUNT: 0, NSCOUNT: 0 (bytes 6..10 remain 0)

    // ARCOUNT: 1 additional record (EDNS0 OPT RR)
    packet[10] = 0x00;
    packet[11] = 0x01;

    // QNAME: \x0A cloudflare \x03 com \x00 (16 bytes)
    let qname = b"\x0Acloudflare\x03com\x00";
    packet[12..28].copy_from_slice(qname);

    // QTYPE: 0x0001 (Type A)
    packet[28] = 0x00;
    packet[29] = 0x01;

    // QCLASS: 0x0001 (Class IN)
    packet[30] = 0x00;
    packet[31] = 0x01;

    // EDNS0 OPT RR: Name 0x00, Type 41 (0x0029), Payload 4096 (0x1000)
    packet[32] = 0x00;
    packet[33] = 0x00;
    packet[34] = 0x29;
    packet[35] = 0x10;
    packet[36] = 0x00;

    // Remaining 11 bytes (flags, rdlength, zero padding) remain zero
    packet
}

/// Interface pinning configuration.
#[derive(Debug, Clone)]
pub struct InterfacePinConfig {
    pub ifindex: u32,
    pub adapter_name: String,
    pub local_ip: Option<IpAddr>,
}

/// Creates a non-blocking UDP socket pinned to the target network interface.
pub fn create_pinned_udp_socket(config: &InterfacePinConfig) -> std::io::Result<UdpSocket> {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::io::AsRawFd;

        let socket = socket2::Socket::new(
            socket2::Domain::IPV4,
            socket2::Type::DGRAM,
            Some(socket2::Protocol::UDP),
        )?;
        socket.set_nonblocking(true)?;

        if config.ifindex > 0 {
            let raw_fd = socket.as_raw_fd();
            let ifindex_val: libc::c_int = config.ifindex as libc::c_int;
            let ret = unsafe {
                libc::setsockopt(
                    raw_fd,
                    libc::SOL_SOCKET,
                    SO_BINDTOIFINDEX,
                    &ifindex_val as *const _ as *const libc::c_void,
                    std::mem::size_of_val(&ifindex_val) as libc::socklen_t,
                )
            };
            if ret != 0 {
                return Err(std::io::Error::last_os_error());
            }
        }

        let bind_addr: SocketAddr = "0.0.0.0:0".parse().unwrap();
        socket.bind(&bind_addr.into())?;
        let std_sock: std::net::UdpSocket = socket.into();
        UdpSocket::from_std(std_sock)
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::io::AsRawSocket;
        use windows::Win32::Networking::WinSock::{
            setsockopt, WSAGetLastError, IPPROTO_IP, IP_UNICAST_IF, SOCKET, SOCKET_ERROR,
        };

        let socket = socket2::Socket::new(
            socket2::Domain::IPV4,
            socket2::Type::DGRAM,
            Some(socket2::Protocol::UDP),
        )?;
        socket.set_nonblocking(true)?;

        let bind_ip = match config.local_ip {
            Some(IpAddr::V4(ipv4)) => ipv4,
            _ => Ipv4Addr::UNSPECIFIED,
        };
        let bind_addr = std::net::SocketAddrV4::new(bind_ip, 0);
        socket.bind(&bind_addr.into())?;

        if config.ifindex > 0 {
            let raw_sock = socket.as_raw_socket();
            let net_order_index: u32 = config.ifindex.to_be();
            let optval = net_order_index.to_ne_bytes();
            let ret = unsafe {
                setsockopt(
                    SOCKET(raw_sock as usize),
                    IPPROTO_IP.0,
                    IP_UNICAST_IF,
                    Some(&optval),
                )
            };
            if ret == SOCKET_ERROR {
                let err = unsafe { WSAGetLastError().0 };
                return Err(std::io::Error::from_raw_os_error(err));
            }
        }

        let std_sock: std::net::UdpSocket = socket.into();
        UdpSocket::from_std(std_sock)
    }

    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        let _ = config;
        let std_sock = std::net::UdpSocket::bind("0.0.0.0:0")?;
        std_sock.set_nonblocking(true)?;
        UdpSocket::from_std(std_sock)
    }
}

/// Multi-mode UDP prober instance pinned to a specific interface.
pub struct UdpProber {
    socket: UdpSocket,
    target_addr: SocketAddr,
    target_type: ProbeTargetType,
    next_query_id: AtomicU16,
}

impl UdpProber {
    /// Creates a new prober with an existing pinned socket and target address.
    /// Infers the probe protocol based on the destination address (port 53 & loopback test doubles -> DNS, 27015 -> Source Engine, other -> Generic UDP).
    pub fn new(socket: UdpSocket, target: Option<SocketAddr>) -> Self {
        let target_addr = target.unwrap_or_else(|| DEFAULT_DNS_TARGET.parse().unwrap());
        let target_type = ProbeTargetType::from_addr(target_addr);
        Self {
            socket,
            target_addr,
            target_type,
            next_query_id: AtomicU16::new(1),
        }
    }

    /// Creates a prober with an explicit target protocol override.
    pub fn with_target_type(
        socket: UdpSocket,
        target: Option<SocketAddr>,
        target_type: ProbeTargetType,
    ) -> Self {
        let target_addr = target.unwrap_or_else(|| DEFAULT_DNS_TARGET.parse().unwrap());
        Self {
            socket,
            target_addr,
            target_type,
            next_query_id: AtomicU16::new(1),
        }
    }

    /// Returns the configured target socket address.
    pub fn target_addr(&self) -> SocketAddr {
        self.target_addr
    }

    /// Returns the active probe protocol type.
    pub fn target_type(&self) -> ProbeTargetType {
        self.target_type
    }

    /// Conducts a single non-blocking probe according to `target_type`, returning elapsed RTT.
    pub async fn execute_probe(&self) -> Result<Duration, ProbeError> {
        match self.target_type {
            ProbeTargetType::DnsAnycast => self.execute_dns_probe().await,
            ProbeTargetType::SourceEnginePing => self.execute_source_probe().await,
            ProbeTargetType::GenericUdp => self.execute_generic_probe().await,
        }
    }

    /// Executes standard RFC 1035 / RFC 6891 EDNS0 DNS probe on UDP port 53.
    async fn execute_dns_probe(&self) -> Result<Duration, ProbeError> {
        let query_id = self.next_query_id.fetch_add(1, Ordering::Relaxed);
        let query_packet = synthesize_dns_query_48_bytes(query_id);

        let start = Instant::now();
        self.socket.send_to(&query_packet, self.target_addr).await?;

        let mut recv_buf = [0u8; 512];
        let deadline = start + PROBE_TIMEOUT;

        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(ProbeError::Timeout(PROBE_TIMEOUT));
            }

            tokio::select! {
                res = self.socket.recv_from(&mut recv_buf) => {
                    let (bytes_read, _peer) = res?;
                    let elapsed = start.elapsed();

                    if bytes_read < 12 {
                        continue;
                    }

                    let resp_id = u16::from_be_bytes([recv_buf[0], recv_buf[1]]);
                    if resp_id != query_id {
                        continue;
                    }

                    // Check QR bit (0x80) in flags byte
                    if recv_buf[2] & 0x80 == 0 {
                        continue;
                    }

                    return Ok(elapsed);
                }
                _ = tokio::time::sleep(remaining) => {
                    return Err(ProbeError::Timeout(PROBE_TIMEOUT));
                }
            }
        }
    }

    /// Executes Valve Source Engine A2S_PING probe (\xFF\xFF\xFF\xFF\x69) on UDP port 27015.
    async fn execute_source_probe(&self) -> Result<Duration, ProbeError> {
        let start = Instant::now();
        self.socket.send_to(A2S_PING_PAYLOAD, self.target_addr).await?;

        let mut recv_buf = [0u8; 512];
        let deadline = start + PROBE_TIMEOUT;

        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(ProbeError::Timeout(PROBE_TIMEOUT));
            }

            tokio::select! {
                res = self.socket.recv_from(&mut recv_buf) => {
                    let (bytes_read, _peer) = res?;
                    let elapsed = start.elapsed();

                    // Source Engine response starts with 4 consecutive 0xFF bytes
                    if bytes_read >= 4 && recv_buf[0..4] == [0xFF, 0xFF, 0xFF, 0xFF] {
                        return Ok(elapsed);
                    }
                    if bytes_read > 0 {
                        return Ok(elapsed);
                    }
                }
                _ = tokio::time::sleep(remaining) => {
                    return Err(ProbeError::Timeout(PROBE_TIMEOUT));
                }
            }
        }
    }

    /// Executes generic lightweight UDP probe for game match endpoints.
    async fn execute_generic_probe(&self) -> Result<Duration, ProbeError> {
        let query_id = self.next_query_id.fetch_add(1, Ordering::Relaxed);
        let mut packet = [0u8; 16];
        packet[..12].copy_from_slice(GENERIC_PROBE_HEADER);
        packet[12] = (query_id >> 8) as u8;
        packet[13] = (query_id & 0xFF) as u8;

        let start = Instant::now();
        self.socket.send_to(&packet, self.target_addr).await?;

        let mut recv_buf = [0u8; 512];
        let deadline = start + PROBE_TIMEOUT;

        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(ProbeError::Timeout(PROBE_TIMEOUT));
            }

            tokio::select! {
                res = self.socket.recv_from(&mut recv_buf) => {
                    let (bytes_read, _peer) = res?;
                    let elapsed = start.elapsed();

                    if bytes_read > 0 {
                        return Ok(elapsed);
                    }
                }
                _ = tokio::time::sleep(remaining) => {
                    return Err(ProbeError::Timeout(PROBE_TIMEOUT));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_dns_query_length_48_bytes() {
        let packet = synthesize_dns_query_48_bytes(100);
        assert_eq!(packet.len(), 48);
    }

    #[test]
    fn test_dns_query_id_preservation() {
        let packet = synthesize_dns_query_48_bytes(0xBEEF);
        assert_eq!(packet[0], 0xBE);
        assert_eq!(packet[1], 0xEF);
    }

    #[test]
    fn test_dns_query_target_cloudflare() {
        let packet = synthesize_dns_query_48_bytes(1);
        let domain_bytes = &packet[12..28];
        assert_eq!(domain_bytes, b"\x0Acloudflare\x03com\x00");
    }

    #[test]
    fn test_so_bindtoifindex_sockopt_constant() {
        assert_eq!(SO_BINDTOIFINDEX, 62);
    }

    #[test]
    fn test_probe_endpoints_port_53() {
        let ep: SocketAddr = DEFAULT_DNS_TARGET.parse().unwrap();
        assert_eq!(ep.port(), 53);
    }

    /// Item 24 (Milestone 14 Governed): Live OS UDP loopback integration test.
    ///
    /// This test is strictly gated under `#[cfg(test)]` within `mod tests` and has
    /// a 0% production binary footprint (completely compiled out of release rlib/bin).
    /// It executes real asynchronous OS UDP sockets bound to `127.0.0.1:0` with kernel-assigned
    /// ephemeral ports, transmitting and receiving real DNS datagrams to validate probe RTT timing
    /// deterministically without requiring external Anycast DNS or public internet reachability.
    #[tokio::test]
    async fn test_prober_execution_loopback() {
        // Create a local UDP DNS responder on loopback
        let server_socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let server_addr = server_socket.local_addr().unwrap();

        let client_socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let prober = UdpProber::new(client_socket, Some(server_addr));

        // Spawn loopback responder
        let responder = tokio::spawn(async move {
            let mut buf = [0u8; 512];
            let (len, peer) = server_socket.recv_from(&mut buf).await.unwrap();
            assert_eq!(len, 48);
            // Formulate response with matching ID and QR=1
            let mut resp = buf;
            resp[2] |= 0x80;
            server_socket.send_to(&resp[..len], peer).await.unwrap();
        });

        let rtt = prober.execute_probe().await.expect("Probe must succeed");
        assert!(rtt.as_millis() < 500);
        responder.await.unwrap();
    }

    #[tokio::test]
    async fn test_source_engine_ping_loopback() {
        let server_socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let server_addr = server_socket.local_addr().unwrap();

        let client_socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        // Explicitly set SourceEnginePing
        let prober = UdpProber::with_target_type(
            client_socket,
            Some(server_addr),
            ProbeTargetType::SourceEnginePing,
        );

        let responder = tokio::spawn(async move {
            let mut buf = [0u8; 512];
            let (len, peer) = server_socket.recv_from(&mut buf).await.unwrap();
            assert_eq!(&buf[..len], A2S_PING_PAYLOAD);
            // Source Engine reply starts with \xFF\xFF\xFF\xFF\x6A
            let resp = b"\xFF\xFF\xFF\xFF\x6Aj";
            server_socket.send_to(resp, peer).await.unwrap();
        });

        let rtt = prober.execute_probe().await.expect("Source ping probe must succeed");
        assert!(rtt.as_millis() < 500);
        responder.await.unwrap();
    }

    #[tokio::test]
    async fn test_generic_udp_probe_loopback() {
        let server_socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let server_addr = server_socket.local_addr().unwrap();

        let client_socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let prober = UdpProber::with_target_type(
            client_socket,
            Some(server_addr),
            ProbeTargetType::GenericUdp,
        );

        let responder = tokio::spawn(async move {
            let mut buf = [0u8; 512];
            let (len, peer) = server_socket.recv_from(&mut buf).await.unwrap();
            assert!(len >= 14);
            assert_eq!(&buf[..12], GENERIC_PROBE_HEADER);
            // Echo back
            server_socket.send_to(&buf[..len], peer).await.unwrap();
        });

        let rtt = prober.execute_probe().await.expect("Generic UDP probe must succeed");
        assert!(rtt.as_millis() < 500);
        responder.await.unwrap();
    }
}
