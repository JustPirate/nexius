#!/usr/bin/env bash
# Nexus Net environment setup
export PATH="/home/maya/.local/bin:$HOME/.cargo/bin:$PATH"
export PKG_CONFIG_PATH="/home/maya/.local/usr/lib/x86_64-linux-gnu/pkgconfig:/home/maya/.local/usr/share/pkgconfig:/usr/lib/x86_64-linux-gnu/pkgconfig:/usr/share/pkgconfig:${PKG_CONFIG_PATH:-}"
export LD_LIBRARY_PATH="/home/maya/.local/usr/lib/x86_64-linux-gnu:/home/maya/.local/usr/lib:${LD_LIBRARY_PATH:-}"
export LIBRARY_PATH="/home/maya/.local/usr/lib/x86_64-linux-gnu:/home/maya/.local/usr/lib:${LIBRARY_PATH:-}"
export C_INCLUDE_PATH="/home/maya/.local/usr/include:/home/maya/.local/usr/include/x86_64-linux-gnu:${C_INCLUDE_PATH:-}"
export CPLUS_INCLUDE_PATH="/home/maya/.local/usr/include:/home/maya/.local/usr/include/x86_64-linux-gnu:${CPLUS_INCLUDE_PATH:-}"
