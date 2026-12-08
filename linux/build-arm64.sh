#!/usr/bin/env bash
# Builds the Linux ARM64 AppImage (dist/trill-aarch64-linux.AppImage).
# Run on an aarch64 Linux host; see linux/build.sh.
set -euo pipefail
cd "$(dirname "$0")/.."
if [ "$(uname -m)" != "aarch64" ]; then
    echo "build-arm64.sh must run on an aarch64 host (found $(uname -m))" >&2
    exit 1
fi
exec ./linux/build.sh aarch64
