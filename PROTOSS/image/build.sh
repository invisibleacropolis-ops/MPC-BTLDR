#!/bin/sh
# Makes the folder that is copied onto an SD card. It writes files only, never a disk, and needs no root.
#
#   image/build.sh [output folder]           default: out/card
#
#   DEVICE_BINS  programs for the unit       default: target/aarch64-unknown-linux-musl/release (built if they are missing)
#   HOST_BINS    wb and pylon for here       default: target/release                            (built if they are missing)
#   MODULES      which modules               default: simhost beat tone workbench
#   SIZE_MB      space on the card           default: 1024
#
# Needs: cargo with the target aarch64-unknown-linux-musl, and mke2fs (Debian, Ubuntu: e2fsprogs).
set -eu
cd "$(dirname "$0")/.."
OUT="${1:-out/card}"
TARGET=aarch64-unknown-linux-musl
T="${CARGO_TARGET_DIR:-target}"
DEVICE_BINS="${DEVICE_BINS:-$T/$TARGET/release}"
HOST_BINS="${HOST_BINS:-$T/release}"
MODULES="${MODULES:-simhost beat tone workbench}"

[ -x "$HOST_BINS/protoss-wb" ] && [ -x "$HOST_BINS/protoss-pylon" ] || cargo build --release -p protoss-wb -p protoss-pylon
[ -x "$DEVICE_BINS/protoss-nexus" ] || cargo build --release --target "$TARGET"

W="$(mktemp -d)"
trap 'rm -rf "$W"' EXIT
mkdir -p "$W/pk" "$W/fs"
for m in crates/nexus $(for m in $MODULES; do echo "modules/$m"; done); do
    "$HOST_BINS/protoss-wb" pack "$m" --bins "$DEVICE_BINS" --contracts contracts --out "$W/pk" --line
done
"$HOST_BINS/protoss-pylon" init "$W/fs/root" "$W"/pk/*.pmod
cp "$DEVICE_BINS/protoss-pylon" "$W/fs/pylon"
chmod 755 "$W/fs/pylon"
cp image/policy.json "$W/fs/root/policy.json"
# the key to the workbench is made here, so that nobody has to read it off the unit
TOKEN="$(od -An -N12 -tx1 /dev/urandom | tr -d ' \n')"
mkdir -p "$W/fs/root/data/workbench"
printf '%s' "$TOKEN" > "$W/fs/root/data/workbench/token"

mkdir -p "$OUT"
cp -R image/Launchers "$OUT/"
L="$OUT/Launchers/01-PROTOSS"
rm -f "$L/protoss.ext4"
"${MKE2FS:-mke2fs}" -q -t ext4 -L PROTOSS -m 0 -E root_owner=0:0 -d "$W/fs" "$L/protoss.ext4" "${SIZE_MB:-1024}M"
printf '%s\n' "$TOKEN" > "$L/token.txt"
echo
echo "Copy $OUT/Launchers to the top of a FAT32 or exFAT card. Then, once, on this computer: wb pair $TOKEN"
