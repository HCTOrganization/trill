#!/usr/bin/env bash
# Builds the Linux ARMHF AppImage (dist/trill-armhf-linux.AppImage).
# Cross-compiles from an aarch64 Linux host that has the armhf toolchain
# and libraries installed; see the release-linux-armhf job in release.yaml.
set -euo pipefail
cd "$(dirname "$0")/.."
if [ "$(uname -m)" != "aarch64" ]; then
    echo "build-armhf.sh must run on an aarch64 host (found $(uname -m))" >&2
    exit 1
fi
exec ./linux/build.sh armhf
