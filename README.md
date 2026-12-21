# MPC-BTLDR — Custom Linux OS Engineering Kit for Akai MPC One (Gen 2)

> **Target Platform:** Akai Professional **MPC One (Gen 2)** (`ACVA3` / `AZ04B` / Rockchip **RK3588S2**, ARM64)
> **Approach:** Bypass the proprietary Akai MPC application (`acvs`) using **MPC 3.10.1 / 3.11 Developer Mode & Mode Menu Launchers** and boot a **100% custom ARM64 Linux OS** from removable media (SD card or USB drive) on top of the open-source real-time Linux kernel (`6.18.44-RT`) and official inMusic GPL drivers — with **zero modifications to internal eMMC**.

---

## Key Hardware & Platform Data (Verified from Official GPL Sources)

All specifications below were extracted and verified directly from [`inmusic-software/az0x-open-source`](https://github.com/inmusic-software/az0x-open-source/tree/mpc-g2/3.10) (`linux-imb 6.18.44` & `u-boot-imb v2026.07-inmusic`) and [`inmusic-software/mpc-sdk`](https://github.com/inmusic-software/mpc-sdk):

| Subsystem | Verified MPC One (Gen 2) Specification |
| --- | --- |
| **Board / Model Code** | `ACVA3` / `AZ04B` (`compatible = "inmusic,acva3", "inmusic,az04b", "rockchip,rk3588s"`) |
| **SoC & CPU** | **Rockchip RK3588S2** — 8-core ARM64 (4× Cortex-A76 + 4× Cortex-A55, tune `cortexa76-cortexa55`) |
| **GPU & NPU** | **ARM Mali-G610** (mainline `drm/panthor` + Mesa ≥ 24.2) · **3-core RKNN NPU** (`drm/accel/rocket`) |
| **RAM & Storage** | **4 GB RAM** · **64 GB internal eMMC** (`mmc0`, untouched) · **SD slot** (`mmc1`) + **USB-A / USB-C 3.0** |
| **Display** | 7" MIPI-DSI (`urt,umoh-9522md-t`), native `800×1280` portrait rotated **`270°`** → **`1280×800`** landscape (`/dev/dri/card0`, connector `DSI-1`; do not use `/dev/fb0`) |
| **Touchscreen** | Ilitek `ilitek,ili2117` (`i2c5@0x26`, 10-point multi-touch via `evdev`/`libinput`, 270° calibration matrix `0 -1 1 1 0 0`) |
| **Audio** | `inmusic,az04-codec` (`i2s1_8ch`, card `ACVA3`, 2-in/2-out TRS + headphone, `S32_LE`, `44.1 kHz`) + USB-C Audio/MIDI gadget (`f_uac2`, `f_midi`) + external class-compliant USB audio |
| **Control Surface** | Internal USB MIDI (`VID 0x09E8`, Model ID **`0x00`**): 16 RGB pads (Ch 10 + poly aftertouch), 4 touch Q-Links (CC `0x10–0x13`, touch notes `0x54–0x57`), wheel (CC `0x64`), buttons/LEDs (Ch 1). Requires Akai SysEx heartbeat handshake (`F0 47 00 00 52 ...`) after stopping `acvs`. |
| **Wireless & Serial** | Broadcom `bcm43456` Wi-Fi (SDIO) · `bcm4345c5` Bluetooth (`uart9`, 3 Mbps) · Debug `uart2` @ **1,500,000 baud 8N1** |
| **Stock Kernel** | Open-source GPL `linux-imb 6.18.44` with **`CONFIG_PREEMPT_RT=y`**, `namespaces`, `cgroups`, `ext4`, `squashfs`, `overlayfs` |

### Boot Chain & Security Summary
- **Locked on retail eMMC:** BootROM → SPL → U-Boot `v2026.07-inmusic` (`CONFIG_BOOTDELAY=-2`, `BOOT_TARGETS="mmc0"`, CVE-2026-46728 patched) → RSA-2048 signed `kernel.fit` (`key-akai-1`) → read-only `dm-verity` `/` + `CONFIG_SECURITY_LOADPIN_ENFORCE=y` (which blocks `kexec_file_load()` and out-of-tree `.ko` modules from removable media).
- **Wide open for Custom Linux OS:** `LoadPin` does **not** restrict userspace. Using **MPC 3.10.1 / 3.11 Developer Mode & Mode Menu Launchers**, our bootstrapper cleanly stops Akai's `acvs` service, releases `az0x-splash` DRM master, and pivots into a **100% custom ARM64 Linux OS** on a 2-partition SD card or USB drive (`MPCBOOT` FAT32 + `CUSTOM_ROOTFS` ext4) running directly on the verified `6.18.44-RT` kernel. Pulling the SD/USB and power-cycling always restores stock MPC OS.

---

## Basic Instructions (Quick Start)

### 1. Enable Developer Mode & Launchers on the MPC One (Gen 2)
1. Update the unit to **MPC OS 3.11+** (3.10.1 minimum for Developer Panel + SSH + `autorun.sh`).
2. Go to **Menu → Preferences → Enhancements** → toggle **Enable Enhancements** ON.
3. Enable **Developer Panel** (root SSH on port 22, blank password — use only on a trusted private LAN) and keep **Launchers** ticked.
4. Connect via SSH (`ssh root@<MPC_IP>`) and record your hardware baseline:
   ```sh
   cat /proc/device-tree/model; echo; uname -a; aplay -l; amidi -l; lsusb
   cat /proc/bus/input/devices | grep -E 'Name=|Handlers='
   ```

### 2. Build the 2-Partition Bootable SD/USB Image (Linux Host / WSL2)
Install dependencies and run the automated builder (produces a 4 GiB GPT image with `MPCBOOT` FAT32 containing the MPC 3.11 Launcher + `autorun.sh`, and `CUSTOM_ROOTFS` ext4 containing Debian 13 Trixie ARM64 with Mesa Panthor, PipeWire/ALSA, Weston 270°, ILI2117 touch calibration, RT audio limits, and SSH on port 2222):
```bash
sudo apt-get update && sudo apt-get install -y \
    mmdebstrap qemu-user-static binfmt-support parted dosfstools e2fsprogs

chmod +x docs/scripts/build-custom-os-image.sh docs/scripts/mpc-os-bootstrap.sh
sudo ./docs/scripts/build-custom-os-image.sh \
    --release trixie \
    --size-mb 4096 \
    --timeout 180 \
    --output ./out/mpc-one-g2-custom-os.img
```

Flash to a spare SD card or USB drive (**replace `/dev/sdX` carefully**):
```bash
lsblk -o NAME,SIZE,TRAN,MODEL,MOUNTPOINTS
sudo dd if=./out/mpc-one-g2-custom-os.img of=/dev/sdX bs=4M status=progress conv=fsync
sync
```

### 3. Boot Your Custom Linux OS & Safe Recovery
- **Mode Menu Launcher (MPC 3.11+):** Insert the SD card/USB drive → press **MENU** → navigate to the last page → tap **CUSTOM OS**.
- **Developer Mode Autorun (MPC 3.10.1+):** Insert the drive → accept the `autorun.sh` prompt.
- **SSH into Custom OS:** `ssh -p 2222 root@<MPC_IP>` (default password `mpcos` — change immediately!).
- **Recovery:** With `--timeout 180`, systemd automatically restores stock MPC after 3 minutes if anything hangs. You can also stop manually via `ssh root@<MPC_IP> "systemctl stop custom-os.service"`, or hold the power button, eject the media, and power on to return to untouched stock MPC OS.

### 4. Fetch Full Official GPL Source Tarballs (Optional)
Large `.tar.xz` archives (`linux-imb 6.18.44` ~152 MiB, `u-boot-imb v2026.07` ~29 MiB) are excluded via `.gitignore` to stay under GitHub's 100 MiB file limit. Key MPC One G2 DTS, kernel configs, U-Boot board files, and drivers are already extracted in `docs/extracted-sources/`. To download the complete raw GPL archives with SHA-256 verification:
```bash
chmod +x docs/scripts/fetch-gpl-sources.sh
./docs/scripts/fetch-gpl-sources.sh
```

---

## Recommended Next Steps

1. **Capture Hardware Baseline over SSH:** Enable **Preferences → Enhancements → Enable Enhancements + Developer Panel + Launchers** on your MPC One (Gen 2) running MPC 3.11+, then run the Phase 1 SSH hardware snapshot in [docs/03-custom-os-build-guide/step-by-step-bootable-image.md](docs/03-custom-os-build-guide/step-by-step-bootable-image.md) to confirm your unit's exact ALSA card name, raw MIDI port paths, touchscreen evdev name, and `/proc/sys/kernel/loadpin/enforce` state.
2. **Build & Flash First Test Image:** On a Linux host (or WSL2), run `sudo ./docs/scripts/build-custom-os-image.sh` and flash `out/mpc-one-g2-custom-os.img` onto a spare UHS-I SD card or USB 3.0 drive.
3. **Run Timed Hardware Bring-Up:** Insert the media into the MPC One G2, launch **CUSTOM OS** from the Mode Menu (keeping the `180`-second safety timeout active), and step sequentially through [docs/03-custom-os-build-guide/hardware-bringup-checklist.md](docs/03-custom-os-build-guide/hardware-bringup-checklist.md):
   - Stage 0: Verify 3 clean stop/restore cycles (`acvs` + `az0x-splashctl drop-display`).
   - Stage 1–2: Verify DRM `DSI-1` 270° landscape display (`1280×800`) and Mali-G610 `panthor` GPU rendering.
   - Stage 3: Verify `ILI2117` 10-point multi-touch coordinate mapping across all four corners.
   - Stage 4: Verify `PREEMPT_RT` ALSA/PipeWire audio playback & capture (`44.1 kHz`, `S32_LE`, 128-frame periods, 0 xruns).
   - Stage 5: Capture stock `acvs` startup SysEx traffic for Model ID `0x00`, implement the panel heartbeat handshake, and verify relative Q-Links, velocity/aftertouch pads, buttons, and RGB LEDs.
   - Stage 6: Verify Wi-Fi, Bluetooth, USB-A host, and USB-C dual-role/gadget; once rock-solid, set `TIMEOUT_SECONDS=0` in `custom-os.conf`.

---

## Documentation Hub

Everything is organized inside [`docs/`](docs/README.md):

- **[Master Documentation Index (`docs/README.md`)](docs/README.md)** — Full map of guides, hardware specs, security analysis, scripts, and extracted official sources.
- **[Step-by-Step Bootable Custom Linux Image Guide](docs/03-custom-os-build-guide/step-by-step-bootable-image.md)** — Complete walkthrough to build, flash, boot, and debug the 2-partition SD/USB Linux image.
- **[Hardware Specification (`ACVA3` / RK3588S2)](docs/01-hardware-architecture/mpc-one-g2-hardware-spec.md)** · **[eMMC Partition Layout](docs/01-hardware-architecture/emmc-partition-layout.md)** · **[Control Surface & I/O](docs/01-hardware-architecture/control-surface-and-io.md)**
- **[Boot Chain & Security](docs/02-boot-chain-and-security/boot-sequence-analysis.md)** · **[Developer Mode & Launchers](docs/02-boot-chain-and-security/developer-mode-and-launchers.md)** · **[`kexec` / `LoadPin` Analysis](docs/02-boot-chain-and-security/kexec-loadpin-and-bypass-analysis.md)**
- **[Architecture Overview](docs/03-custom-os-build-guide/architecture-overview.md)** · **[Hardware Bring-Up Checklist](docs/03-custom-os-build-guide/hardware-bringup-checklist.md)** · **[Yocto `meta-az0x` Guide](docs/03-custom-os-build-guide/yocto-meta-az0x-guide.md)**
- **[Community & Official Resource Directory](docs/04-community-and-resources/resource-directory.md)** · **[72-Package GPL Manifest](docs/04-community-and-resources/gpl-package-manifest.md)**

```text
MPC-BTLDR/
├── .gitignore
├── README.md
└── docs/
    ├── README.md                       # Master index
    ├── 01-hardware-architecture/       # SoC, DTS, eMMC GPT layout, DRM/Touch/ALSA/MIDI I/O
    ├── 02-boot-chain-and-security/     # U-Boot, RSA FIT signing, dm-verity, LoadPin, Developer Mode
    ├── 03-custom-os-build-guide/       # Architecture, step-by-step SD/USB image guide, bring-up, Yocto
    ├── 04-community-and-resources/     # Web links, repos, full 72-package GPL manifest
    ├── scripts/                        # Reproducible build, bootstrap, and GPL fetch scripts
    ├── extracted-sources/              # Key official DTS, kernel/U-Boot configs, drivers, SDK & community docs
    └── downloads/                      # Inventory & local GPL archives (gitignored >100MB tarballs)
```

## Licensing Note

Original documentation and scripts in this repository are provided for open-source OS development. Extracted files under `docs/extracted-sources/` and archives fetched into `docs/downloads/` retain their original upstream licenses (GPL-2.0 for Linux kernel & U-Boot sources from `inmusic-software/az0x-open-source`, MIT for `inmusic-software/mpc-sdk`, `open-mpc/mpc-custom-apps`, and `openAZ0x/meta-az0x`).
