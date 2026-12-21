# Technical Analysis: `kexec`, `LoadPin`, `dm-verity` & Custom Kernel vs. Custom Userspace OS

This document answers the #1 engineering question for MPC One (Gen 2) OS development:
> *"Can Developer Mode boot a custom Linux kernel via U-Boot or `kexec`, or should our custom Linux OS boot its full userspace on top of the verified stock Linux `6.18.44-RT` kernel?"*

Every conclusion below is backed by direct inspection of `linux-imb 6.18.44` (`az04_defconfig` & `security/loadpin/loadpin.c`) and `u-boot-imb v2026.07-inmusic` (`az04.h`, `az04.c`, `az0x-akai-keys.dtsi`).

---

## 1. Summary Capability Matrix (Retail MPC One G2)

| Capability | Status on Retail MPC One G2 | Verified Technical Reason |
| --- | --- | --- |
| **Boot unsigned `kernel.fit` from eMMC or SD/USB via U-Boot** | ❌ Blocked | `az04_defconfig` sets `CONFIG_SPL_FIT_SIGNATURE=y`, `CONFIG_BOOTDELAY=-2`, `BOOT_TARGETS="mmc0"`. `az0x-akai-keys.dtsi` requires `sha256,rsa2048` signature (`key-akai-1`, `required = "conf"`). CVE-2026-46728 is patched in `v2026.07-inmusic`. |
| **Modify internal `/` rootfs on eMMC** | ❌ Blocked at runtime | `/` is mounted read-only under `dm-verity` (`CONFIG_DM_INIT=y`, `CONFIG_DM_VERITY=y`), root hash is inside signed `kernel.fit`. |
| **Boot a custom kernel via `kexec_file_load()` from SD/USB** | ❌ Blocked by `LoadPin` | Although `CONFIG_KEXEC_FILE=y` is enabled in `az04_defconfig`, **`CONFIG_SECURITY_LOADPIN=y`** and **`CONFIG_SECURITY_LOADPIN_ENFORCE=y`** are also enabled! See Section 2 below. |
| **Load out-of-tree `.ko` kernel modules from SD/USB** | ❌ Blocked by `LoadPin` | `LoadPin` enforces that all kernel modules & firmware originate from the pinned `dm-verity` rootfs (unless `loadpin.enforce=0`, which requires changing signed bootargs). |
| **Run a 100% custom ARM64 Linux OS (Debian, Alpine, Arch, Yocto) from SD/USB** | ✅ **FULLY SUPPORTED** | `LoadPin` does **not** restrict userspace! Developer Mode / Launchers grant `root`, `systemctl stop acvs` terminates Akai's entire software stack, and the stock `6.18.44-RT` kernel provides full namespaces, cgroups, `ext4`/`squashfs`/`overlayfs`, DRM/KMS, Mali-G610 `panthor` GPU, `rocket` NPU, `PREEMPT_RT`, ALSA, USB audio/MIDI, Wi-Fi, Bluetooth, and USB-C gadget! |
| **Compile & test custom kernels from `linux-imb 6.18.44`** | ✅ Supported on unlocked RK3588S SBCs / dev boards | Full GPL kernel source + `rk3588s-az04b-acva3.dts` + `az04_defconfig` are downloaded in `docs/downloads/` and `docs/extracted-sources/`. |

---

## 2. Deep Dive: Why `kexec_file_load()` Is Blocked by `LoadPin`

In `kernel-source/arch/arm64/configs/az04_defconfig`:
```kconfig
CONFIG_KEXEC_FILE=y
# Note: legacy CONFIG_KEXEC (non-file) is NOT enabled.
CONFIG_DM_INIT=y
CONFIG_DM_VERITY=y
CONFIG_SECURITY=y
CONFIG_SECURITYFS=y
CONFIG_SECURITY_LOADPIN=y
CONFIG_SECURITY_LOADPIN_ENFORCE=y
CONFIG_SECURITY_LOADPIN_VERITY=y
```

In `kernel-source/security/loadpin/loadpin.c`:
- `enforce` initializes to `IS_ENABLED(CONFIG_SECURITY_LOADPIN_ENFORCE)` (`= 1`).
- The first kernel module or firmware loaded at early boot pins `pinned_root` to the read-only `dm-verity` root filesystem (`mmc0:rootfs`).
- When `kexec_file_load()` is called, the kernel invokes LSM hook `security_kernel_read_file(file, READING_KEXEC_IMAGE, ...)` → `loadpin_read_file()` → `loadpin_check()`.
- Because the custom kernel image on SD card or USB resides on a different superblock (`load_root != pinned_root`) and is not in `dm_verity_loadpin_trusted_root_digests`, `loadpin_check()` returns **`-EPERM`**!
- Furthermore, `enforce` is read-only once pinned (cannot be flipped to `0` from userspace via `/proc/sys/kernel/loadpin/enforce` when already enforced, nor via `/dev/mem` since `# CONFIG_DEVMEM is not set`).

> **Check on Your Hardware Anyway (Verify, Don't Assume):**
> When you first SSH into your MPC One G2 in Developer Mode, run:
> ```sh
> cat /proc/cmdline
> cat /proc/sys/kernel/loadpin/enforce
> zcat /proc/config.gz | grep -E 'KEXEC|LOADPIN|VERITY|OVERLAY|NAMESPACES'
> ```
> If `loadpin.enforce=0` ever appears in `/proc/cmdline` (e.g., on a future Developer-unlocked firmware release from inMusic!), `kexec_file_load()` would immediately unlock full custom-kernel kexec from SD/USB! Our architecture is designed so the **same removable SD/USB rootfs** works identically whether booted via **Stage-7 Userspace Pivot** today OR via **kexec / unlocked U-Boot** in the future.

---

## 3. Why Running on the Stock `linux-imb 6.18.44-RT` Kernel Is Actually a Huge Advantage

Rather than fighting a locked bootloader, look at what the stock `linux-imb 6.18.44-RT` kernel **already gives your custom OS for free**:

| Subsystem | Kernel Config Already Built In (`az04_defconfig`) | Benefit to Your Custom OS |
| --- | --- | --- |
| **Real-Time Audio** | `CONFIG_PREEMPT_RT=y`, `CONFIG_HIGH_RES_TIMERS=y`, `CONFIG_NO_HZ_IDLE=y`, `CONFIG_CPU_FREQ_DEFAULT_GOV_PERFORMANCE=y` | Production-grade RT Linux tuned for low-latency audio right out of the box. |
| **Display & 3D GPU** | `CONFIG_DRM_ROCKCHIP=y`, `CONFIG_ROCKCHIP_VOP2=y`, `CONFIG_ROCKCHIP_DW_MIPI_DSI2=y`, `CONFIG_DRM_PANEL_URT_UMOH_9522MD_T=y`, `CONFIG_DRM_PANTHOR=m`, `CONFIG_VIDEO_ROCKCHIP_RGA=m`, `CONFIG_VIDEO_HANTRO=m` | Mainline DRM/KMS + open-source Mali-G610 GPU (`panthor`) + hardware 2D/video accel! |
| **AI / DSP NPU** | `CONFIG_DRM_ACCEL=y`, `CONFIG_DRM_ACCEL_ROCKET=m` | Mainline open-source Rockchip RK3588 NPU accelerator! |
| **Touchscreen** | `CONFIG_TOUCHSCREEN_ILI210X=y`, `CONFIG_TOUCHSCREEN_ILI2116=y`, `CONFIG_INPUT_EVDEV=y` | 10-point multi-touch ready via `evdev` / `libinput`. |
| **Audio & MIDI** | `CONFIG_SND_SOC_INMUSIC_AZ04=m`, `CONFIG_SND_SOC_ROCKCHIP_I2S_TDM=m`, `CONFIG_SND_USB_AUDIO=m`, `CONFIG_SND_USB_AUDIO_MIDI_V2=y`, `CONFIG_SND_SEQUENCER=m`, `CONFIG_SND_ALOOP=m` | Internal codec, internal USB control surface, external class-compliant USB audio & MIDI 2.0. |
| **USB-C Gadget** | `CONFIG_USB_CONFIGFS=y`, `F_UAC2`, `F_MIDI`, `F_HID`, `F_MASS_STORAGE`, `F_NCM`, `F_ECM`, `F_RNDIS`, `F_ACM` | Turn your custom OS into a USB-C audio/MIDI interface, network gadget, or mass storage device. |
| **Networking** | `CONFIG_BRCMFMAC=m`, `CONFIG_BT=m`, `CONFIG_BT_HCIUART_BCM=y`, `CONFIG_STMMAC_ETH=m`, `CONFIG_USB_RTL8152=m` | Wi-Fi, Bluetooth, and USB Ethernet adapters all work with stock verified firmware blobs. |
| **Filesystems & Containers** | `CONFIG_EXT4_FS=y`, `CONFIG_SQUASHFS=y` (`XZ`/`ZSTD`), `CONFIG_OVERLAY_FS=m`, `CONFIG_VFAT_FS=y`, `CONFIG_EXFAT_FS=m`, `CONFIG_NTFS3_FS=m`, `CONFIG_BLK_DEV_LOOP=y`, `CONFIG_NAMESPACES=y`, `CONFIG_USER_NS=y`, `CONFIG_CGROUPS=y` | Full support for booting isolated Debian / Alpine / Arch / Yocto OS images from SD card or USB! |
| **Power & Thermal** | `CONFIG_SENSORS_PWM_FAN=y`, `CONFIG_ROCKCHIP_THERMAL=y`, `CONFIG_RK806_BOOTCOUNT=y` | Safe fan curves, thermal throttling, and PMIC watchdog/bootcount already configured. |

### Zero Proprietary Akai Code in Runtime
Once `systemctl stop acvs` executes, **zero Akai proprietary binaries remain running**. Your custom Linux OS runs exclusively on:
1. Open-source GPL Linux `6.18.44-RT` kernel + verified hardware firmware blobs (Mali CSF, Broadcom Wi-Fi/BT).
2. Your 100% open-source custom ARM64 Linux root filesystem on removable SD/USB media.
