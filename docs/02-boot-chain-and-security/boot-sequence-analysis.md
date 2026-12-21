# MPC One (Gen 2) Boot Sequence & Security Chain Analysis

Every detail below is verified directly from inMusic's official open-source releases:
- [`extracted-sources/u-boot-board/az04.h`](../extracted-sources/u-boot-board/az04.h)
- [`extracted-sources/u-boot-board/az04.c`](../extracted-sources/u-boot-board/az04.c)
- [`extracted-sources/u-boot-board/az04_defconfig`](../extracted-sources/u-boot-board/az04_defconfig)
- [`extracted-sources/u-boot-board/az0x-akai-keys.dtsi`](../extracted-sources/u-boot-board/az0x-akai-keys.dtsi)
- [`extracted-sources/u-boot-board/imb_optee_client.c`](../extracted-sources/u-boot-board/imb_optee_client.c)
- [`extracted-sources/kernel-config-and-drivers/az04_defconfig`](../extracted-sources/kernel-config-and-drivers/az04_defconfig)

---

## 1. End-to-End Boot Chain Diagram

```mermaid
flowchart TD
    ROM["Stage 0: RK3588S2 BootROM (MaskROM)<br/>Verifies SPL via OTP Root-of-Trust"]
    SPL["Stage 1: U-Boot SPL (mmc0: spl1 / spl2)<br/>Reads OTP -> AZ04B (RK3588S2)<br/>Verifies U-Boot FIT via stage2-akai-1 RSA-2048"]
    ATF["Stage 2: ARM Trusted Firmware-A (BL31) + OP-TEE (BL32)<br/>Loads U-Boot Proper (mmc0: uboot1 / uboot2)"]
    UBOOT["Stage 3: U-Boot v2026.07-inmusic<br/>CONFIG_BOOTDELAY=-2 (non-interruptible)<br/>Locks OP-TEE storage/OTP (imb_optee_end_access)<br/>BOOT_TARGETS=mmc0 ONLY"]
    FIT["Stage 4: kernel.fit on mmc0:boot (or recovery)<br/>RSA-2048/SHA-256 verified against key-akai-1 (required=conf)<br/>Contains Linux 6.18.44-RT + rk3588s-az04b-acva3.dtb + initramfs"]
    KERN["Stage 5: Linux Kernel 6.18.44-RT (PREEMPT_RT)<br/>Mounts / via dm-verity (read-only)<br/>Enforces LoadPin (CONFIG_SECURITY_LOADPIN_ENFORCE=y)"]
    SYSD["Stage 6: systemd 255.21 + edisksd<br/>Mounts /data (RW) and removable media (/media/*)<br/>Starts acvs.service (Akai MPC OS 3.x)"]
    BYPASS["Stage 7 (OUR ENTRY POINT): Developer Mode / Launchers<br/>autorun.sh or Mode Menu Launcher (root, systemd-run)<br/>Stops acvs + drops az0x-splash DRM master<br/>Mounts Custom Linux OS from SD/USB -> Isolated Rootfs!"]

    ROM --> SPL --> ATF --> UBOOT --> FIT --> KERN --> SYSD --> BYPASS
```

---

## 2. Stage-by-Stage Technical Breakdown

### Stage 0–2: Silicon BootROM → SPL → TF-A / OP-TEE / U-Boot
- **SoC Identification (`az04.c`):** SPL reads RK3588 OTP registers (`RK3588_OTP_CPU_CODE_OFFSET = 0x02`, `RK3588_OTP_SPECIFICATION_OFFSET = 0x06`).
  - `specification == 1` (RK3588) → `AZ04A` (MPC Live III `acvg`, MPC XL `acvc`)
  - `specification == 'S' && package == 2` (RK3588S2) → **`AZ04B`** (**MPC One Gen 2 `acva3`**, MPC Key 37 Gen 2 `acvr2`)
- **FIT Verification:** SPL verifies the U-Boot + TF-A + OP-TEE FIT container using the embedded public key **`stage2-akai-1`** (`sha256,rsa2048`, `required = "conf"`, defined in `az0x-akai-keys.dtsi`).
- **Redundancy:** If `uboot1` (sector `0x1400`) fails verification, `board_spl_mmc_get_uboot_raw_sector()` falls back to `uboot2` (`0x1400 + 0x2000`).

### Stage 3: U-Boot Proper (`u-boot-imb v2026.07-inmusic-20260721`)
Key compiled-in settings in `az04_defconfig` and `az04.h`:
- `CONFIG_BOOTDELAY=-2` — **Serial console autoboot cannot be interrupted** on retail builds.
- `BOOT_TARGETS="mmc0"` — U-Boot **never** scans SD (`mmc1`) or USB for boot scripts or `extlinux.conf`.
- `CONFIG_CMD_PXE`, `CONFIG_CMD_SYSBOOT`, `CONFIG_EFI_LOADER`, `CONFIG_CMD_NET` are all **disabled**.
- `misc_init_r()` performs:
  1. Imports `serial#` and `ethaddr` from `env1`/`env2`.
  2. Verifies eMMC GPT (`gpt verify mmc 0 ${partitions} || gpt write mmc 0 ${partitions}`).
  3. Sets `bootconf=conf-rk3588s-az04b-acva3`.
  4. Evaluates `bootcount` on RK806 PMIC (update-mode at `>=2`, recovery at `>=4`, fastboot at `>=6`).
  5. Calls `imb_optee_end_access()` to lock OP-TEE secure storage and OTP access prior to kernel handoff.
- `imb_bootcmd`:
  ```sh
  dev=0;
  part number mmc 0 ${bootpart} part;
  load mmc ${dev}:${part} $loadaddr kernel.fit;
  fdtarg=$loadaddr#${bootconf};
  bootm $fdtarg;
  reset
  ```
- **FIT Signature Enforcement:** `rk3588s-az04b-acva3-u-boot.dtsi` includes `az0x-akai-keys.dtsi`, which embeds RSA-2048 public key **`key-akai-1`** with `required = "conf"`. Any unsigned or modified `kernel.fit` is rejected immediately and resets the board.
- **Anti-Rollback:** `fb_bootloader.c` checks `inmusic,generation-number >= CONFIG_AZ0X_GENERATION_NUMBER` on bootloader updates.
- **CVE-2026-46728 Status:** Patched in `v2026.07-inmusic` (confirmed by [`openAZ0x/rooty-boot`](https://github.com/openAZ0x/rooty-boot) on G2 U-Boot).

### Stage 4–5: Verified Linux `6.18.44-RT` Kernel + `dm-verity` + `LoadPin`
- The signed `kernel.fit` boots **Linux `6.18.44` with `CONFIG_PREEMPT_RT=y`**, using `rk3588s-az04b-acva3.dtb`.
- U-Boot injects runtime DT properties via `ft_board_setup()`:
  - `inmusic,az04-pcb-rev` (read from SARADC channels 5/6/7)
  - `inmusic,az04-pcb-suffix = "B"`
  - Reserved memory gaps (`gap1` `0x3fc000000..0x3fc4fffff`, `gap2` `0x3fff00000..0x3ffffffff`)
  - Optional `/chosen/inmusic,startup-mode` (`"update-mode"`)
- **Root Filesystem Integrity:** `CONFIG_DM_INIT=y` and `CONFIG_DM_VERITY=y` mount `/` read-only with block-level SHA-256 verification.
- **Kernel Blob Integrity (`LoadPin`):** `CONFIG_SECURITY_LOADPIN=y`, `CONFIG_SECURITY_LOADPIN_ENFORCE=y`, and `CONFIG_SECURITY_LOADPIN_VERITY=y` pin all kernel-initiated file reads (modules, firmware, `kexec_file_load`) to the verified `dm-verity` root filesystem. See [`kexec-loadpin-and-bypass-analysis.md`](kexec-loadpin-and-bypass-analysis.md) for the exact implications.

### Stage 6: Stock Userspace (`systemd 255.21` + `edisksd` + `acvs`)
- `/` is read-only; `/run` and `/var/volatile` are `tmpfs`; `/data` (eMMC partition 12) is writable and persistent.
- `edisksd` (inMusic's open-source disk daemon, [`inmusic-software/edisksd`](https://github.com/inmusic-software/edisksd)) automounts attached SD cards (`mmc1`) and USB drives under `/media/`.
- `acvs.service` starts the proprietary Akai MPC 3.x application (which owns `/dev/dri/card0`, touch, audio, and MIDI control surface).

---

## 3. Why Developer Mode + Removable Media Is the Right Initial Design

Because Stages 0–5 are hardware/cryptographically verified on retail MPC One G2 units, trying to replace U-Boot or unsigned kernels on internal eMMC is blocked by design. However:

1. **You already get a mainline-derived, `PREEMPT_RT` Linux 6.18.44 aarch64 kernel** with every MPC One G2 driver compiled and verified.
2. **MPC 3.10.1 / 3.11 Developer Mode & Launchers** officially grant **root execution** from removable media (`autorun.sh` and `Launchers/`).
3. Stopping `acvs.service` and releasing `az0x-splash` completely terminates the Akai OS application layer, freeing 100% of CPU, RAM, GPU, display, touch, audio, and MIDI hardware for your **custom ARM64 Linux OS** mounted from SD card or USB.
4. Internal eMMC is **never touched** — ejecting the SD card/USB drive and power-cycling restores stock MPC OS instantaneously.
