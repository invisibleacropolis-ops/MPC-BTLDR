# Custom Linux OS Architecture Overview (Removable Media via Developer Mode)

This document defines the clean, unbrickable system architecture for running a **100% custom ARM64 Linux operating system** on the **Akai Professional MPC One (Gen 2)** (`ACVA3` / `RK3588S2`) using **MPC 3.10.1 / 3.11 Developer Mode & Launchers** and **removable media (SD card or USB drive)** — with **zero modifications to internal eMMC**.

---

## 1. Architectural Strategy: Why Stage-7 Userspace Pivot?

As verified in [`02-boot-chain-and-security/kexec-loadpin-and-bypass-analysis.md`](../02-boot-chain-and-security/kexec-loadpin-and-bypass-analysis.md):
- Retail MPC One G2 enforces **RSA-2048 FIT verification** in U-Boot (`key-akai-1`, `CONFIG_BOOTDELAY=-2`, `BOOT_TARGETS="mmc0"`).
- The stock Linux `6.18.44-RT` kernel mounts `/` via read-only `dm-verity` and enforces **`LoadPin`** (preventing `kexec_file_load()` and out-of-tree `.ko` modules from unverified media).
- **However**, the stock `6.18.44-RT` kernel is already mainline-derived, open-source GPL, `PREEMPT_RT`-enabled, and ships with every MPC One G2 hardware driver (`DRM/VOP2/DSI`, `Mali-G610 panthor`, `RK3588 NPU rocket`, `ILI2117` touch, `inmusic-az04` audio, USB audio/MIDI, USB-C PD/gadget, Broadcom Wi-Fi/BT, `ext4`/`squashfs`/`overlayfs`, `namespaces`, `cgroups`).

Therefore, the optimal Phase 1 architecture is a **Two-Partition Removable Media Custom Linux OS** launched cleanly from **MPC 3.11 Mode Menu Launchers** or **MPC 3.10.1+ Developer Mode `autorun.sh`**:

```mermaid
flowchart LR
    subgraph EMMC["Internal eMMC (100% UNTOUCHED)"]
        BOOT["Signed U-Boot + Linux 6.18.44-RT<br/>(PREEMPT_RT + all G2 drivers)"]
        STOCK["Stock systemd + edisksd<br/>(acvs STOPPED on handoff)"]
    end

    subgraph MEDIA["Removable SD Card or USB Drive"]
        P1["Partition 1: MPCBOOT (exFAT/FAT32)<br/>• Launchers/01-CustomOS/launcher.json<br/>• Launchers/01-CustomOS/boot-custom-os.sh<br/>• autorun.sh"]
        P2["Partition 2: CUSTOM_ROOTFS (ext4)<br/>• Complete ARM64 Linux OS<br/>  (Debian 13 / Alpine / Yocto)<br/>• /sbin/custom-os-init<br/>• PipeWire/ALSA, Mesa Panthor, Wayland/DRM<br/>• Custom Audio Engine / DAW / Shell"]
    end

    BOOT --> STOCK
    P1 -- "1. Launcher / autorun triggers<br/>detached systemd-run supervisor" --> STOCK
    STOCK -- "2. systemctl stop acvs<br/>az0x-splashctl drop-display" --> P2
    P2 -- "3. Bind /dev /proc /sys /run/udev<br/>unshare --pid --fork chroot<br/>-> 100% Custom Linux OS!" --> HW["Full Exclusive Hardware Ownership<br/>RK3588S2 • 4GB RAM • Mali-G610<br/>1280x800 DSI • ILI2117 • ALSA • MIDI Pads"]
```

---

## 2. Removable Media Partition Layout (SD Card or USB Drive)

We use a standard **GPT** (or MBR) two-partition layout so the exact same SD card / USB drive is:
1. Automatically mounted and scanned by MPC OS (`edisksd` + `Launchers` + `autorun.sh`) via **Partition 1**, AND
2. Carries a full Linux-native POSIX filesystem (`ext4`, permissions, symlinks, device nodes, xattrs) on **Partition 2**:

| Partition | Label | Filesystem | Size | Purpose |
| --- | --- | --- | --- | --- |
| **Partition 1** | `MPCBOOT` | `FAT32` (`vfat`) or `exFAT` | `256 MiB` – `1 GiB` | Cross-platform visible on macOS/Windows/Linux & MPC OS. Holds `Launchers/01-CustomOS/` (`launcher.json`, `button.png`, `boot-custom-os.sh`), `autorun.sh`, boot config (`custom-os.conf`), and boot logs (`logs/`). |
| **Partition 2** | `CUSTOM_ROOTFS` | `ext4` | `4 GiB` – rest of card | Full ARM64 Linux OS root filesystem (Debian, Alpine, Arch ARM, or Yocto `scarthgap`). Supports full POSIX permissions, symlinks, `apt`/`apk`, and optional overlayfs persistence. |
| *(Optional) Partition 3* | `CUSTOM_DATA` | `ext4` or `exFAT` | Remaining space | Separate user audio/project/sample storage, allowing you to reflash/upgrade `CUSTOM_ROOTFS` without touching user data (or mount `CUSTOM_ROOTFS` read-only with `overlayfs`!). |

> **Alternative Single-Partition Option (`SquashFS` / `ext4` Loop Image):**
> Because `CONFIG_BLK_DEV_LOOP=y`, `CONFIG_SQUASHFS=y`, and `CONFIG_OVERLAY_FS=m` are enabled in the stock kernel, you can alternatively store a read-only `rootfs.squashfs` (or `rootfs.ext4.img`) directly inside `Launchers/01-CustomOS/` on a single exFAT SD card and loop-mount it with a writable upperdir! The 2-partition `ext4` layout is recommended during development because it lets you edit files, install packages (`apt`), and iterate instantly without rebuilding squashfs images.

---

## 3. Choosing Your Base ARM64 Linux Userspace

| Base Distribution | Image Size | Strengths | Best For |
| --- | --- | --- | --- |
| **Debian 13 (Trixie) / Debian 12 (Bookworm) `arm64`** *(Recommended to start)* | ~350 MB minimal / ~1.2 GB with Mesa + PipeWire + Wayland | Huge package ecosystem (`mesa` with Panthor support in Trixie, `pipewire`, `jackd2`, `supercollider`, `puredata`, `lv2`, `alsa-utils`, `libdrm`, `wayland`/`weston`/`cage`, `openssh-server`, `gcc`/`rust`). Easy to build with `mmdebstrap` or `debootstrap`. | Fast prototyping, full Linux audio workstation, GPU/Wayland UI, rich C++/Rust/Python toolchain. |
| **Alpine Linux `aarch64`** | ~30–100 MB | Ultra-fast boot (<1 s), tiny RAM footprint, musl libc, read-only RAM-disk friendly. | Appliance-style custom C++/Rust groovebox or minimal single-purpose OS. |
| **Yocto Project `scarthgap` (`meta-az0x` + custom layer)** | ~80–400 MB | Exact ABI match to stock inMusic environment (`glibc 2.39`, `gcc 13.4`, `cortexa76-cortexa55`, `systemd 255`). Production-grade reproducible image builds & OTA updates. | Commercial-grade embedded firmware / custom product distribution. |

> **Critical Note on Mesa Panthor (Mali-G610 GPU):**
> The stock Linux `6.18.44-RT` kernel uses the mainline **`panthor`** DRM driver (`CONFIG_DRM_PANTHOR=m`) for the RK3588S2's Mali-G610 GPU. To get hardware OpenGL ES 3.1 / Vulkan 1.3 acceleration inside your custom OS, use **Mesa 24.2 or newer** (standard in **Debian 13 Trixie** or Yocto `scarthgap`+Mesa backport / Alpine edge). Also bind-mount `/lib/firmware` (from stock rootfs, containing the Mali CSF firmware `arm/mali/arch10.8/mali_csffw.bin`) if `panthor` hasn't already loaded before pivot.

---

## 4. Handoff & Recovery Safety Design

Every single launch through [`scripts/mpc-os-bootstrap.sh`](../scripts/mpc-os-bootstrap.sh) follows the battle-tested rules established by `open-mpc/mpc-custom-apps`:

1. **Pre-Flight Validation While MPC Is Still Running:**
   - Verifies `CUSTOM_ROOTFS` partition (or `rootfs.img`) exists, mounts cleanly, and contains `/sbin/custom-os-init` (executable ELF/script).
   - If anything is missing or corrupt, logs the error to `MPCBOOT/logs/boot.log` and **exits without ever touching `acvs`**.
2. **Detached Systemd Supervisor Unit (`custom-os.service`):**
   - Spawned via `systemd-run --unit=custom-os` so it is completely decoupled from both `acvs` and the Mode Menu Launcher's transient unit.
   - Guarantees clean teardown via an `ExecStopPost` / `trap` handler:
     - Unmounts bind mounts cleanly (`umount -l` fallback if busy) and `sync`s disks.
     - Releases DRM master.
     - Either powers off cleanly (if custom OS wrote `/run/custom-os/poweroff`) OR automatically runs `systemctl start acvs` so **a crash in your custom OS always returns cleanly to MPC**!
3. **Optional Dead-Man Timeout During Early Development:**
   - Set `TIMEOUT_SECONDS=120` in `custom-os.conf` while testing early DRM/audio bring-up. If your UI freezes or SSH drops, systemd automatically terminates the session after 120 s and restores `acvs`. Set `TIMEOUT_SECONDS=0` once stable.
4. **Hard Recovery:**
   - Internal eMMC is untouched. Holding the power button to force power-off and ejecting the SD card/USB drive **always** boots stock MPC OS.

---

## 5. Future-Proofing: Path to Bare-Metal Kernel Boot

If inMusic later releases an official unlocked/unsigned boot mode in U-Boot (or if you prototype on an unlocked **RK3588S SBC** like Radxa Rock 5A / Orange Pi 5 / NanoPi R6S):
- The **exact same `CUSTOM_ROOTFS` (`ext4`) partition** can boot directly as PID 1 via `root=PARTLABEL=CUSTOM_ROOTFS rootwait rw`.
- You already have the complete `linux-imb 6.18.44` source, `rk3588s-az04b-acva3.dts`, `az04_defconfig`, and `u-boot-imb v2026.07` saved in [`../downloads/`](../downloads/) and [`../extracted-sources/`](../extracted-sources/).
