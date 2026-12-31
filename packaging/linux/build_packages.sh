#!/usr/bin/env bash
# ==============================================================================
# Nexus Net — Linux Multi-Format Packaging Pipeline (.deb, .rpm, .AppImage)
# ==============================================================================
set -euo pipefail

VERSION="${1:-0.1.0}"
ARCH="amd64"
RPM_ARCH="x86_64"
DIST_DIR="dist/linux"
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"

echo "=== Building Nexus Net Linux Distributables v${VERSION} ==="
cd "${ROOT_DIR}"

mkdir -p "${DIST_DIR}"

# 1. Build release binaries
cargo build --release --manifest-path src-tauri/Cargo.toml

TARGET_BIN="target/release/nexus-net"
if [ ! -f "${TARGET_BIN}" ]; then
  echo "Error: ${TARGET_BIN} not found!"
  exit 1
fi

# 2. Build Debian Package (.deb)
echo "--> Creating .deb package..."
DEB_ROOT="${DIST_DIR}/nexus-net_${VERSION}_${ARCH}"
rm -rf "${DEB_ROOT}"
mkdir -p "${DEB_ROOT}/DEBIAN"
mkdir -p "${DEB_ROOT}/usr/bin"
mkdir -p "${DEB_ROOT}/usr/share/applications"
mkdir -p "${DEB_ROOT}/usr/share/polkit-1/actions"
mkdir -p "${DEB_ROOT}/usr/share/icons/hicolor/512x512/apps"

# Copy binary & assets
cp "${TARGET_BIN}" "${DEB_ROOT}/usr/bin/nexus-net"
chmod 755 "${DEB_ROOT}/usr/bin/nexus-net"

cp packaging/linux/nexus-net.desktop "${DEB_ROOT}/usr/share/applications/"
cp packaging/linux/org.nexusnet.policy "${DEB_ROOT}/usr/share/polkit-1/actions/"
if [ -f "src-tauri/icons/icon.png" ]; then
  cp "src-tauri/icons/icon.png" "${DEB_ROOT}/usr/share/icons/hicolor/512x512/apps/nexus-net.png"
fi

# Control file
cat <<EOF > "${DEB_ROOT}/DEBIAN/control"
Package: nexus-net
Version: ${VERSION}
Section: net
Priority: optional
Architecture: ${ARCH}
Maintainer: Nexus Net Team <support@nexusnet.app>
Description: Zero-latency kernel route optimizer and background traffic isolation
 Nexus Net monitors physical interfaces, probes real-time game clusters, and
 steers match packets through policy routing tables for minimal jitter and latency.
EOF

# Postinst script with setcap for non-root low-overhead probing
cat <<'EOF' > "${DEB_ROOT}/DEBIAN/postinst"
#!/bin/sh
set -e
if command -v setcap >/dev/null 2>&1; then
    setcap cap_net_admin,cap_net_raw+ep /usr/bin/nexus-net || true
fi
exit 0
EOF
chmod 755 "${DEB_ROOT}/DEBIAN/postinst"

if command -v dpkg-deb >/dev/null 2>&1; then
  dpkg-deb --build --root-owner-group "${DEB_ROOT}" "${DIST_DIR}/nexus-net_${VERSION}_${ARCH}.deb"
  echo "Generated: ${DIST_DIR}/nexus-net_${VERSION}_${ARCH}.deb"
else
  tar -czf "${DIST_DIR}/nexus-net_${VERSION}_${ARCH}.tar.gz" -C "${DEB_ROOT}" usr
  echo "Generated tarball fallback: ${DIST_DIR}/nexus-net_${VERSION}_${ARCH}.tar.gz"
fi

# 3. Create RPM Spec File
echo "--> Creating RPM packaging spec..."
cat <<EOF > "${DIST_DIR}/nexus-net.spec"
Name:           nexus-net
Version:        ${VERSION}
Release:        1%{?dist}
Summary:        Gaming Route Optimizer & Network Lockdown
License:        Proprietary
URL:            https://nexusnet.app
BuildArch:      ${RPM_ARCH}

%description
Zero-latency kernel policy routing and background traffic isolation for competitive gaming.

%files
/usr/bin/nexus-net
/usr/share/applications/nexus-net.desktop
/usr/share/polkit-1/actions/org.nexusnet.policy

%post
if [ -x /usr/sbin/setcap ]; then
    /usr/sbin/setcap cap_net_admin,cap_net_raw+ep /usr/bin/nexus-net || true
fi
EOF

echo "=== Linux Packaging Completed Successfully ==="
