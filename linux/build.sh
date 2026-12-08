#!/usr/bin/env bash
set -euo pipefail

cleanup() {
    rm -rf trill_linux_workdir
}
trap cleanup EXIT
cleanup

# Target architecture: first argument, else x86_64.
#   x86_64  build on an x86_64 host
#   aarch64 build on an aarch64 host (see linux/build-arm64.sh)
#   armhf   32-bit ARM (armv7, hard float), cross-compiled from an aarch64
#           host (see linux/build-armhf.sh)
target_arch="${1:-x86_64}"
host_arch="$(uname -m)"
case "${target_arch}" in
    x86_64)
        rust_target="x86_64-unknown-linux-gnu"
        objcopy="objcopy"
        ffmpeg_arch="x86_64"
        ;;
    aarch64)
        rust_target="aarch64-unknown-linux-gnu"
        objcopy="objcopy"
        ffmpeg_arch="arm64"
        ;;
    armhf)
        rust_target="armv7-unknown-linux-gnueabihf"
        objcopy="arm-linux-gnueabihf-objcopy"
        # No armhf ffmpeg build is published. The AppImage ships without
        # one and Trill falls back to an ffmpeg on the user's PATH.
        ffmpeg_arch=""
        ;;
    *)
        echo "unsupported target architecture: ${target_arch}" >&2
        exit 1
        ;;
esac

# appimagetool is itself a host binary, so it is fetched for the host
# architecture. When that differs from the target, the target's AppImage
# runtime is passed in explicitly.
case "${host_arch}" in
    x86_64 | aarch64) tool_arch="${host_arch}" ;;
    arm*) tool_arch="armhf" ;;
    *)
        echo "unsupported build host architecture: ${host_arch}" >&2
        exit 1
        ;;
esac
appimage_base="https://github.com/AppImage/AppImageKit/releases/download/continuous"
runtime_args=()
if [ "${tool_arch}" != "${target_arch}" ]; then
    wget "${appimage_base}/runtime-${target_arch}" -O "runtime-${target_arch}"
    runtime_args=(--runtime-file "runtime-${target_arch}")
fi
# Tells appimagetool which architecture the AppImage is for.
export ARCH="${target_arch}"

# Grab a copy of appimagetool.
wget "${appimage_base}/appimagetool-${tool_arch}.AppImage"
chmod a+x "appimagetool-${tool_arch}.AppImage"

# Cross-compiling armhf from an aarch64 host. The packages come from
# Debian/Ubuntu multiarch (see release.yaml), so pkg-config has to look in
# the armhf directories, and the C/C++ build scripts (cc, cmake, bindgen)
# are pointed at the cross toolchain.
if [ "${target_arch}" = "armhf" ] && [ "${host_arch}" != "${target_arch}" ]; then
    export PKG_CONFIG_ALLOW_CROSS=1
    export PKG_CONFIG_LIBDIR="/usr/lib/arm-linux-gnueabihf/pkgconfig:/usr/share/pkgconfig"
    export CC_armv7_unknown_linux_gnueabihf="arm-linux-gnueabihf-gcc"
    export CXX_armv7_unknown_linux_gnueabihf="arm-linux-gnueabihf-g++"
    export AR_armv7_unknown_linux_gnueabihf="arm-linux-gnueabihf-ar"
    export BINDGEN_EXTRA_CLANG_ARGS_armv7_unknown_linux_gnueabihf="-I/usr/include/arm-linux-gnueabihf"
fi

# Build Linux binaries.
cargo build --bin trill --features gamesupport-all --target="${rust_target}" --profile release-dist

# Assemble AppImage stuff.
mkdir -p "trill_linux_workdir/${target_arch}/bin"
cp trill/src/icon.png trill_linux_workdir/trill.png
cp linux/AppRun trill_linux_workdir/AppRun
cp linux/trill.desktop trill_linux_workdir/trill.desktop
cp "target/${rust_target}/release-dist/trill" "trill_linux_workdir/${target_arch}/bin/trill"

# Split the DWARF (release-dist builds with debug = 1) out of the
# shipped binary into a sidecar release asset, the ELF analogue of
# the Windows .pdb, so users don't download line tables with every
# update but crash-log module+offset frames still resolve offline.
mkdir -p dist
"${objcopy}" --only-keep-debug "trill_linux_workdir/${target_arch}/bin/trill" "dist/trill-${target_arch}-linux.debug"
"${objcopy}" --strip-debug --add-gnu-debuglink="dist/trill-${target_arch}-linux.debug" "trill_linux_workdir/${target_arch}/bin/trill"

# Bundle ffmpeg.
if [ -n "${ffmpeg_arch}" ]; then
    ffmpeg_version="9.0.1"
    wget "https://github.com/HCTOrganization/ffmpeg-build/releases/download/ffmpeg-${ffmpeg_version}/ffmpeg-linux-${ffmpeg_arch}" -O "trill_linux_workdir/${target_arch}/bin/ffmpeg"
    chmod a+x "trill_linux_workdir/${target_arch}/bin/ffmpeg"
else
    echo "warning: no ffmpeg build for ${target_arch}; not bundling one" >&2
fi

# Build AppImage. appimagetool defaults to gzip squashfs; xz roughly
# halves the download for a modest first-access decompression cost
# (blocks land in the page cache after that), and the AppImageKit
# runtime decompresses it natively.
"./appimagetool-${tool_arch}.AppImage" "${runtime_args[@]}" --comp xz trill_linux_workdir "dist/trill-${target_arch}-linux.AppImage"
rm -rf trill_linux_workdir
