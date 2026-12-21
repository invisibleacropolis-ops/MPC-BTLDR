# Step-by-Step Guide: Creating & Booting a Custom Linux OS Image on the Akai MPC One (Gen 2)

This is the complete, actionable blueprint to go from zero to a **bootable removable-media (SD card or USB drive) ARM64 Linux OS** running on your **Akai MPC One (Gen 2)** with Akai's MPC software completely stopped and zero modifications to internal eMMC.

---

## Prerequisites

### On Your Akai MPC One (Gen 2)
1. **Firmware:** MPC OS **3.11+** recommended (3.10.1 minimum for Developer Panel + SSH + `autorun.sh`; 3.11 adds Mode Menu Launchers & SMB File Sharing).
2. **Removable Media:** A fast **microSD/SD card (UHS-I U3 / A2, 16 GB+)** or **USB 3.0 flash drive / SSD** (16 GB+).
3. **Network:** Connect the MPC One G2 to your **trusted private LAN** (Wi-Fi or USB Ethernet) for initial SSH inspection & bring-up.

### On Your Build Host (Linux PC / VM / WSL2 with Ubuntu 24.04 or Debian 12/13)
Install the required cross-architecture image-building tools:
```bash
sudo apt-get update
sudo apt-get install -y \
    debootstrap mmdebstrap qemu-user-static binfmt-support \
    parted dosfstools exfatprogs e2fsprogs \
    curl git python3 xz-utils
```
Verify ARM64 QEMU binfmt emulation works on your x86_64 host:
```bash
update-binfmts --display qemu-aarch64
```

---

## Phase 1: Enable Developer Mode & Capture Hardware Baseline (Do Once!)

Before booting a custom OS, verify your exact MPC One G2 runtime environment via SSH.

### Step 1.1 — Enable Developer Mode & Launchers on the MPC One G2
1. Press **MENU → Preferences → Enhancements**.
2. Switch **Enable Enhancements** → **ON** and accept the warning.
3. Enable **Developer Panel** (and keep **Launchers** ticked).
4. Press **SHIFT + MENU → Developer** (or check **Preferences → Wi-Fi / Ethernet**) to note the MPC's IP address (e.g., `192.168.1.50`).

### Step 1.2 — Connect via Root SSH and Save a Hardware Snapshot
From your computer:
```bash
ssh root@<MPC_IP>
# Password is blank by default in Developer Mode — press Enter.
```

Run this read-only diagnostic snapshot and save the output to your dev machine (this verifies exact ALSA card names, MIDI ports, touch device name, and kernel config on *your* specific hardware revision):
```sh
cat /proc/device-tree/model; echo
cat /proc/cmdline
uname -a
cat /proc/sys/kernel/loadpin/enforce 2>/dev/null || true
lsblk -f
lsusb
aplay -l
arecord -l
amidi -l
cat /proc/bus/input/devices | grep -E 'Name=|Handlers='
ls -la /dev/dri/ /sys/class/backlight/
systemctl list-units --type=service --state=running
```

> **What to note from this snapshot:**
> 1. Confirm `model` prints `Akai Professional MPC One (Gen 2)`.
> 2. Note the exact **ALSA audio card name** (`ACVA3` and/or USB audio card name).
> 3. Note the exact **raw MIDI port** for the front panel (`hw:X,0,0` Public, `hw:X,0,1` Private).
> 4. Note the exact **touchscreen input device name** (e.g., `ILI210x Touchscreen` or `ilitek,ili2117`).
> 5. Confirm where `edisksd` mounts your SD card/USB drive (typically `/media/<label>` or `/media/az01-internal` / `/media/mmcblk1p1`).

---

## Phase 2: Build the Two-Partition Bootable Custom Linux OS Image

We provide a ready-to-use, customizable host build script at [`docs/scripts/build-custom-os-image.sh`](../scripts/build-custom-os-image.sh) and the on-device bootstrapper at [`docs/scripts/mpc-os-bootstrap.sh`](../scripts/mpc-os-bootstrap.sh).

### Option A — Automated Build Using Our Provided Script (Recommended)
On your Linux build host (inside the `MPC-BTLDR` repo):
```bash
cd /path/to/MPC-BTLDR
chmod +x docs/scripts/build-custom-os-image.sh docs/scripts/mpc-os-bootstrap.sh

# Builds a 4 GiB Debian 13 (Trixie) ARM64 image with DRM, Mesa Panthor,
# ALSA/PipeWire, MIDI tools, OpenSSH, Wayland (cage/weston), and MPC 3.11 Launcher!
sudo ./docs/scripts/build-custom-os-image.sh \
    --release trixie \
    --size-mb 4096 \
    --output ./out/mpc-one-g2-custom-os.img
```

### Option B — Manual Step-by-Step Image Construction (Full Control)

If you want to understand or customize every single byte of the build:

#### Step 2.1 — Create a Blank Disk Image & Partition Table
```bash
mkdir -p out work/boot work/rootfs
IMG=out/mpc-one-g2-custom-os.img

# 4 GiB total: 256 MiB FAT32 (MPCBOOT) + remaining ext4 (CUSTOM_ROOTFS)
truncate -s 4096M "$IMG"
parted -s "$IMG" mklabel gpt
parted -s "$IMG" mkpart MPCBOOT fat32 1MiB 257MiB
parted -s "$IMG" mkpart CUSTOM_ROOTFS ext4 257MiB 100%

LOOP=$(sudo losetup --find --show --partscan "$IMG")
sudo mkfs.vfat -F 32 -n MPCBOOT "${LOOP}p1"
sudo mkfs.ext4 -F -L CUSTOM_ROOTFS "${LOOP}p2"

sudo mount "${LOOP}p1" work/boot
sudo mount "${LOOP}p2" work/rootfs
```

#### Step 2.2 — Bootstrap an ARM64 Debian 13 (Trixie) Root Filesystem
Debian 13 (`trixie`) is ideal because it ships **Mesa ≥ 24.2** (required for RK3588S2 **Mali-G610 `panthor`** GPU acceleration!), modern **PipeWire**, **Wayland/wlroots**, and **libdrm**:
```bash
sudo mmdebstrap --arch=arm64 \
    --include=systemd,dbus,udev,locales,sudo,iproute2,iputils-ping,openssh-server,alsa-utils,pipewire,pipewire-alsa,pipewire-jack,wireplumber,libdrm-tests,mesa-vulkan-drivers,libgl1-mesa-dri,libegl-mesa0,libgles2-mesa,kmscube,cage,weston,evtest,usbutils,nano,htop,tmux,network-manager,wpasupplicant,bluez,ca-certificates,curl \
    trixie work/rootfs http://deb.debian.org/debian
```
*(Alternatively, use `debootstrap --arch=arm64 --foreign trixie work/rootfs` + `qemu-aarch64-static` + `chroot ... /debootstrap/debootstrap --second-stage`.)*

#### Step 2.3 — Configure the Custom OS Inside Chroot
```bash
sudo chroot work/rootfs /bin/bash -e <<'EOF'
echo "mpc-one-g2-os" > /etc/hostname

# Create default developer user & root password (CHANGE THESE!)
echo "root:mpcos" | chpasswd
useradd -m -G audio,video,render,input,sudo -s /bin/bash mpcdev || true
echo "mpcdev:mpcos" | chpasswd

# Enable real-time audio scheduling priorities for audio group
cat > /etc/security/limits.d/99-realtime-audio.conf <<'LIMITS'
@audio   -  rtprio     95
@audio   -  memlock    unlimited
@audio   -  nice      -19
root     -  rtprio     95
root     -  memlock    unlimited
LIMITS

# Set 270-degree rotation calibration for ILI2117 touchscreen under libinput
mkdir -p /etc/udev/rules.d
cat > /etc/udev/rules.d/99-mpc-one-g2-touch.rules <<'UDEV'
ACTION=="add|change", SUBSYSTEM=="input", ATTRS{name}=="*ILI21*", ENV{LIBINPUT_CALIBRATION_MATRIX}="0 -1 1 1 0 0"
UDEV

# Configure Weston / Wayland output rotation for 800x1280 portrait DSI-1 -> 1280x800 landscape
mkdir -p /etc/xdg/weston
cat > /etc/xdg/weston/weston.ini <<'WESTON'
[core]
backend=drm-backend.so
idle-time=0

[output]
name=DSI-1
transform=rotate-270
WESTON

# Configure SSH on alternate port 2222 so it never conflicts with stock Developer Mode SSH (port 22)
sed -i 's/^#\?Port .*/Port 2222/' /etc/ssh/sshd_config
sed -i 's/^#\?PermitRootLogin .*/PermitRootLogin yes/' /etc/ssh/sshd_config
EOF
```

#### Step 2.4 — Create the Custom OS Entrypoint (`/sbin/custom-os-init`)
This script runs as PID 1 inside your isolated namespace when the bootstrap hands off the hardware:
```bash
sudo tee work/rootfs/sbin/custom-os-init > /dev/null <<'EOF'
#!/bin/bash
set -euo pipefail

export PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin
export HOME=/root
export XDG_RUNTIME_DIR=/run/user/0
mkdir -p "$XDG_RUNTIME_DIR"
chmod 700 "$XDG_RUNTIME_DIR"

echo "[custom-os-init] MPC One G2 Custom Linux OS starting ($(date))"

# Ensure Mali-G610 panthor GPU module is loaded (from stock verified /lib/modules)
modprobe panthor 2>/dev/null || true

# Start optional SSH server on port 2222 inside the custom OS
mkdir -p /run/sshd
/usr/sbin/sshd -p 2222 2>/dev/null || true

# --- LAUNCH YOUR CUSTOM OS UI / AUDIO STACK HERE ---
# Phase 1 Bring-up Test: Launch Weston (DRM + 270° rotated 1280x800 + touch)
# Replace this line with your own Wayland compositor, SDL2/DRM engine, or DAW!
exec weston --config=/etc/xdg/weston/weston.ini --log=/tmp/weston.log
EOF
sudo chmod +x work/rootfs/sbin/custom-os-init
```

#### Step 2.5 — Install the MPC 3.11 Mode Menu Launcher & `autorun.sh` on Partition 1 (`MPCBOOT`)
```bash
mkdir -p work/boot/Launchers/01-CustomOS work/boot/logs

# 1. Copy the verified on-device bootstrapper
cp docs/scripts/mpc-os-bootstrap.sh work/boot/Launchers/01-CustomOS/boot-custom-os.sh
chmod +x work/boot/Launchers/01-CustomOS/boot-custom-os.sh

# 2. Write strict UTF-8 launcher.json (explicit file64 for MPC One G2 aarch64!)
cat > work/boot/Launchers/01-CustomOS/launcher.json <<'EOF'
{
    "name": "Custom OS",
    "file64": "boot-custom-os.sh"
}
EOF

# 3. Write bootstrap configuration (start with a 180-second safety timeout!)
cat > work/boot/Launchers/01-CustomOS/custom-os.conf <<'EOF'
# Partition label of the ext4 custom Linux OS rootfs
ROOTFS_LABEL="CUSTOM_ROOTFS"

# Entrypoint inside the custom rootfs
CUSTOM_INIT="/sbin/custom-os-init"

# Safety dead-man timeout in seconds during initial bring-up (0 = run forever)
# While testing, set to 180 so MPC automatically returns if your UI hangs!
TIMEOUT_SECONDS=180

# Action when custom OS exits: "restore-mpc" or "poweroff"
ON_EXIT="restore-mpc"
EOF

# 4. Write MPC 3.10.1+ Developer Mode autorun.sh (prompts on SD/USB insert/boot)
cat > work/boot/autorun.sh <<'EOF'
#!/bin/sh
SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
exec /bin/sh "$SCRIPT_DIR/Launchers/01-CustomOS/boot-custom-os.sh"
EOF
chmod +x work/boot/autorun.sh
```

#### Step 2.6 — Unmount Cleanly & Flash to SD Card or USB Drive
```bash
sudo sync
sudo umount work/boot work/rootfs
sudo losetup -d "$LOOP"

# Identify your SD card / USB drive carefully (e.g., /dev/sdX or /dev/mmcblk0)
lsblk -o NAME,SIZE,TRAN,MODEL,MOUNTPOINTS

# Write the image (REPLACE /dev/sdX WITH YOUR ACTUAL REMOVABLE DRIVE!)
sudo dd if=out/mpc-one-g2-custom-os.img of=/dev/sdX bs=4M status=progress conv=fsync
sync
```

---

## Phase 3: Boot Your Custom Linux OS on the MPC One (Gen 2)

### Method 1 — Via MPC 3.11+ Mode Menu Launcher (Cleanest One-Tap Boot)
1. Insert the prepared SD card (or USB drive) into your MPC One (Gen 2).
2. Confirm **Preferences → Enhancements → Enable Enhancements** and **Launchers** are ON.
3. Press the **MENU** button on the MPC One G2 and swipe/navigate to the **last page** of the Mode Menu.
4. Tap the **CUSTOM OS** tile!
5. Watch what happens:
   - `boot-custom-os.sh` runs pre-flight checks (validates `CUSTOM_ROOTFS` and `/sbin/custom-os-init`).
   - Spawns detached systemd supervisor unit `custom-os.service`.
   - Cleanly stops `acvs` (`systemctl stop acvs`) and drops `az0x-splash` DRM master.
   - Mounts `CUSTOM_ROOTFS`, bind-mounts `/dev`, `/proc`, `/sys`, `/run/udev`, `/lib/modules`, `/lib/firmware`, and launches `/sbin/custom-os-init` inside an isolated PID + mount namespace!
   - The 7" screen transitions to your **1280 × 800 custom Linux OS** (Weston desktop / your custom DRM/Wayland app)!

### Method 2 — Via MPC 3.10.1+ Developer Mode `autorun.sh` (Boot-Key Workflow)
1. With **Developer Panel / Developer Mode** enabled, insert the SD card / USB drive (or power on with it inserted).
2. When MPC detects `autorun.sh`, tap **Yes** to launch your Custom OS immediately!

### Method 3 — Via SSH (Best for Active Development & Debugging)
While connected over SSH (`ssh root@<MPC_IP>`):
```sh
# Trigger launch manually and watch live logs:
/bin/sh /media/MPCBOOT/Launchers/01-CustomOS/boot-custom-os.sh
journalctl -u custom-os.service -f
```
Once your custom OS is running, you can SSH directly **inside** your custom Debian/Alpine environment on port 2222:
```bash
ssh -p 2222 root@<MPC_IP>
```

---

## Phase 4: Returning to Stock MPC OS / Emergency Recovery

1. **Automatic Timeout (during bring-up):** With `TIMEOUT_SECONDS=180`, systemd cleanly terminates `custom-os.service` after 3 minutes and runs `systemctl start acvs`.
2. **Manual Stop via SSH:**
   ```sh
   ssh root@<MPC_IP> "systemctl stop custom-os.service"
   ```
   (`ExecStopPost` automatically unmounts and restores `acvs`.)
3. **If Screen Stays Black When Returning to MPC:**
   ```sh
   ssh root@<MPC_IP> "az0x-splashctl drop-display; systemctl reset-failed acvs; systemctl start acvs"
   ```
4. **Hard Recovery (Works 100% of the Time):**
   Hold the power button until the MPC One G2 powers off, remove the SD card/USB drive, and press Power. Because internal eMMC was never written, stock MPC OS boots normally.
