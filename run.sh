#!/usr/bin/env bash
# Nexus Net Quick Launcher
set -e

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$SCRIPT_DIR/env.sh"

if [ ! -f "$SCRIPT_DIR/target/debug/nexus-net" ]; then
    echo "Building Nexus Net..."
    cargo build --manifest-path "$SCRIPT_DIR/src-tauri/Cargo.toml"
fi

echo "Launching Nexus Net Desktop Application..."
exec "$SCRIPT_DIR/target/debug/nexus-net" "$@"
