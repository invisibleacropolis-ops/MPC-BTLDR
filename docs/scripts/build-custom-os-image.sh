#!/usr/bin/env bash
# build-custom-os-image.sh — Build a 2-partition bootable ARM64 Linux OS image (SD/USB)
# for the Akai Professional MPC One (Gen 2) (ACVA3 / RK3588S2) via MPC 3.10.1 / 3.11
# Developer Mode & Mode Menu Launchers.
#
# Run on a Linux host (Ubuntu 24.04 / Debian 12/13 or WSL2) with sudo:
#   sudo ./docs/scripts/build-custom-os-image.sh --release trixie --size-mb 4096 --output ./out/mpc-one-g2-custom-os.img
#
# Dependencies:
#   sudo apt-get install -y mmdebstrap qemu-user-static binfmt-support parted dosfstools e2fsprogs

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BOOTSTRAP_SRC="$SCRIPT_DIR/mpc-os-bootstrap.sh"

RELEASE="trixie"
SIZE_MB=4096
BOOT_MB=256
OUTPUT="./out/mpc-one-g2-custom-os.img"
MIRROR="http://deb.debian.org/debian"
TIMEOUT_SECONDS=180

while [ $# -gt 0 ]; do
    case "$1" in
        --release) RELEASE="$2"; shift 2 ;;
        --size-mb) SIZE_MB="$2"; shift 2 ;;
        --boot-mb) BOOT_MB="$2"; shift 2 ;;
        --output)  OUTPUT="$2"; shift 2 ;;
        --mirror)  MIRROR="$2"; shift 2 ;;
        --timeout) TIMEOUT_SECONDS="$2"; shift 2 ;;
        -h|--help)
            echo "Usage: sudo $0 [--release trixie] [--size-mb 4096] [--boot-mb 256] [--timeout 180] [--output ./out/mpc-one-g2-custom-os.img]"
            exit 0
            ;;
        *) echo "Unknown option: $1"; exit 1 ;;
    esac
done

if [ "$(id -u)" -ne 0 ]; then
    echo "ERROR: Please run as root (sudo)." >&2
    exit 1
fi

for tool in mmdebstrap parted mkfs.vfat mkfs.ext4 losetup chroot; do
    command -v "$tool" >/dev/null 2>&1 || { echo "ERROR: Missing required tool: $tool" >&2; exit 1; }
done

[ -f "$BOOTSTRAP_SRC" ] || { echo "ERROR: Missing $BOOTSTRAP_SRC" >&2; exit 1; }

WORK_DIR="$(mktemp -d /tmp/mpc-g2-os-build.XXXXXX)"
LOOP=""

cleanup() {
    set +e
    sync
    mountpoint -q "$WORK_DIR/boot" && umount -l "$WORK_DIR/boot"
    mountpoint -q "$WORK_DIR/rootfs" && umount -l "$WORK_DIR/rootfs"
    [ -n "$LOOP" ] && losetup -d "$LOOP"
    rm -rf "$WORK_DIR"
}
trap cleanup EXIT

mkdir -p "$(dirname "$OUTPUT")" "$WORK_DIR/boot" "$WORK_DIR/rootfs"

echo "==> [1/5] Creating ${SIZE_MB} MiB GPT disk image: $OUTPUT"
truncate -s "${SIZE_MB}M" "$OUTPUT"
parted -s "$OUTPUT" mklabel gpt
parted -s "$OUTPUT" mkpart MPCBOOT fat32 1MiB "$((BOOT_MB + 1))MiB"
parted -s "$OUTPUT" mkpart CUSTOM_ROOTFS ext4 "$((BOOT_MB + 1))MiB" 100%

LOOP="$(losetup --find --show --partscan "$OUTPUT")"
mkfs.vfat -F 32 -n MPCBOOT "${LOOP}p1"
mkfs.ext4 -F -L CUSTOM_ROOTFS "${LOOP}p2"

mount "${LOOP}p1" "$WORK_DIR/boot"
mount "${LOOP}p2" "$WORK_DIR/rootfs"

echo "==> [2/5] Bootstrapping Debian $RELEASE (arm64) rootfs with mmdebstrap..."
PACKAGES="systemd,dbus,udev,locales,sudo,iproute2,iputils-ping,openssh-server,alsa-utils,pipewire,pipewire-alsa,pipewire-jack,wireplumber,libdrm-tests,mesa-vulkan-drivers,libgl1-mesa-dri,libegl-mesa0,libgles2-mesa,kmscube,weston,cage,evtest,usbutils,nano,htop,tmux,ca-certificates,curl,kmod"
mmdebstrap --arch=arm64 --include="$PACKAGES" "$RELEASE" "$WORK_DIR/rootfs" "$MIRROR"

echo "==> [3/5] Configuring MPC One (Gen 2) hardware settings inside rootfs..."
chroot "$WORK_DIR/rootfs" /bin/bash -e <<'CHROOT_EOF'
echo "mpc-one-g2-os" > /etc/hostname
echo "root:mpcos" | chpasswd
id -u mpcdev >/dev/null 2>&1 || useradd -m -G audio,video,render,input,sudo -s /bin/bash mpcdev
echo "mpcdev:mpcos" | chpasswd

# Real-time audio scheduling limits (PREEMPT_RT kernel 6.18.44-RT)
cat > /etc/security/limits.d/99-realtime-audio.conf <<'EOF'
@audio   -  rtprio     95
@audio   -  memlock    unlimited
@audio   -  nice      -19
root     -  rtprio     95
root     -  memlock    unlimited
EOF

# Ilitek ILI2117 touchscreen 270-degree rotation calibration for libinput
mkdir -p /etc/udev/rules.d
cat > /etc/udev/rules.d/99-mpc-one-g2-touch.rules <<'EOF'
ACTION=="add|change", SUBSYSTEM=="input", ATTRS{name}=="*ILI21*", ENV{LIBINPUT_CALIBRATION_MATRIX}="0 -1 1 1 0 0"
EOF

# Weston Wayland DRM configuration for 800x1280 portrait DSI-1 rotated 270° -> 1280x800 landscape
mkdir -p /etc/xdg/weston
cat > /etc/xdg/weston/weston.ini <<'EOF'
[core]
backend=drm-backend.so
idle-time=0

[output]
name=DSI-1
transform=rotate-270
EOF

# Run custom OS SSH on port 2222 so it does not collide with stock Developer Mode SSH (port 22)
sed -i 's/^#\?Port .*/Port 2222/' /etc/ssh/sshd_config
sed -i 's/^#\?PermitRootLogin .*/PermitRootLogin yes/' /etc/ssh/sshd_config
CHROOT_EOF

echo "==> [4/5] Writing /sbin/custom-os-init entrypoint..."
cat > "$WORK_DIR/rootfs/sbin/custom-os-init" <<'INIT_EOF'
#!/bin/bash
set -euo pipefail

export PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
export HOME=/root
export XDG_RUNTIME_DIR=/run/user/0
mkdir -p "$XDG_RUNTIME_DIR" /run/sshd
chmod 700 "$XDG_RUNTIME_DIR"

echo "[custom-os-init] Akai MPC One (Gen 2) Custom Linux OS booting at $(date)"

# Load Mali-G610 panthor GPU module from stock verified /lib/modules if not already loaded
modprobe panthor 2>/dev/null || true

# Start custom OS SSH server on port 2222
/usr/sbin/sshd -p 2222 2>/dev/null || true

# Launch Weston Wayland compositor on /dev/dri/card0 (DSI-1 rotated 270° -> 1280x800)
# Replace this exec line with your own custom audio OS / DAW / compositor!
exec weston --config=/etc/xdg/weston/weston.ini --log=/tmp/weston.log
INIT_EOF
chmod +x "$WORK_DIR/rootfs/sbin/custom-os-init"

echo "==> [5/5] Installing MPC 3.11 Mode Menu Launcher & autorun.sh on Partition 1 (MPCBOOT)..."
mkdir -p "$WORK_DIR/boot/Launchers/01-CustomOS" "$WORK_DIR/boot/logs"

cp "$BOOTSTRAP_SRC" "$WORK_DIR/boot/Launchers/01-CustomOS/boot-custom-os.sh"
chmod +x "$WORK_DIR/boot/Launchers/01-CustomOS/boot-custom-os.sh"

cat > "$WORK_DIR/boot/Launchers/01-CustomOS/launcher.json" <<'EOF'
{
    "name": "Custom OS",
    "file64": "boot-custom-os.sh"
}
EOF

cat > "$WORK_DIR/boot/Launchers/01-CustomOS/custom-os.conf" <<EOF
ROOTFS_LABEL="CUSTOM_ROOTFS"
CUSTOM_INIT="/sbin/custom-os-init"
TIMEOUT_SECONDS=${TIMEOUT_SECONDS}
ON_EXIT="restore-mpc"
EOF

cat > "$WORK_DIR/boot/autorun.sh" <<'EOF'
#!/bin/sh
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
exec /bin/sh "$SCRIPT_DIR/Launchers/01-CustomOS/boot-custom-os.sh"
EOF
chmod +x "$WORK_DIR/boot/autorun.sh"

echo "==> Build complete! Image ready at: $OUTPUT"
echo "    Flash to SD card / USB drive with:"
echo "      sudo dd if=\"$OUTPUT\" of=/dev/sdX bs=4M status=progress conv=fsync"
