# MPC One (Gen 2) Internal eMMC Partition Layout & Recovery Mechanics

Source-verified directly from:
- [`extracted-sources/u-boot-board/az04.h`](../extracted-sources/u-boot-board/az04.h)
- [`extracted-sources/u-boot-board/az04_acva3.cfg`](../extracted-sources/u-boot-board/az04_acva3.cfg)
- [`extracted-sources/u-boot-board/az04.c`](../extracted-sources/u-boot-board/az04.c)

> **Golden Safety Rule:** Our custom OS design **NEVER writes to internal eMMC**. Keeping eMMC untouched preserves stock recovery, prevents bricking, and ensures pulling your SD card/USB stick instantly returns the MPC One G2 to factory condition. This document is provided as an engineering reference so you know exactly what lives on `mmc0` and what **not** to touch.

---

## 1. Internal 64 GB eMMC (`mmc0` / `/dev/mmcblk0`) GPT Table

Disk GUID: `8298f2af-84f6-59ad-aee0-08df4262ed89`

| # | Partition Name | Start / Size | Type / Purpose | Partition UUID | Notes |
| --- | --- | --- | --- | --- | --- |
| 1 | `spl1` | Start `544K`, Size `480K` | Rockchip SPL / IDBLoader (Primary) | `23c69e0b-a8cf-5706-b569-cf6a7f8b75ca` | Type GUID `baafa14b-964b-53b5-8ffe-0223e56924a6`. Signed. **DO NOT MODIFY.** |
| 2 | `spl2` | Start `1056K`, Size `480K` | Rockchip SPL / IDBLoader (Backup) | `6206f186-032f-505d-8b8e-28d414e1d88b` | Redundant SPL copy. **DO NOT MODIFY.** |
| 3 | `env1` | `512K` | U-Boot Environment (Primary) | `60849ce3-fa20-5e5a-a67c-402552cfaf44` | Stores `serial#` and `ethaddr` (imported via `imb_env_import`). |
| 4 | `env2` | `512K` | U-Boot Environment (Backup) | `56d8d0dc-3948-5370-8960-8dcdc38e43a5` | Redundant environment. |
| 5 | `uboot1` | `4 MiB` | U-Boot Proper + ATF + OP-TEE FIT (Primary) | `3ade6d1f-0527-555c-988c-4489a97d4135` | Type GUID `aaa01589-8cd3-5f10-8785-832ffbc41d64`. Raw sector `0x1400`. Signed by `stage2-akai-1`. |
| 6 | `uboot2` | `4 MiB` | U-Boot Proper + ATF + OP-TEE FIT (Backup) | `71c60ca6-d542-5d84-ad24-3c20dfc41123` | Fallback at raw sector `0x1400 + 0x2000`. |
| 7 | `factory` | `64 MiB` | Factory calibration & device data | `f2a055c0-1536-5020-a0c9-3944f89ba52b` | Calibration / manufacturing data. **NEVER WIPE.** |
| 8 | `boot` | `128 MiB` (`bootable`) | Primary Kernel FIT partition (`kernel.fit`) | `72a55024-7d84-5f30-9e7e-92366ace0627` | Contains signed `kernel.fit` (Linux `6.18.44-RT` + `rk3588s-az04b-acva3.dtb` + initramfs). |
| 9 | `recovery` | `128 MiB` (`bootable`) | Recovery Kernel FIT partition (`kernel.fit`) | `b209cb1d-e99a-552c-8eda-d59515bcbeab` | Booted if recovery key is held or `bootcount >= 4`. |
| 10 | `rootfs` | `4096 MiB` (4 GiB) | Stock MPC OS Root Filesystem | `fb5ae791-1e9d-53f5-a923-9f6ce79dcaf6` | Mounted read-only via `dm-verity`. Root hash embedded in signed `kernel.fit`. |
| 11 | `synths` | `20 GiB` | Factory Synth / Plugin Content | `25c774f7-1b5e-ba46-9a61-ab2c2b6a7fb5` | Added specifically for `ACVA3` (`MPC One G2`) & `ACVR2` (`MPC Key 37 G2`) via `CONFIG_AZ0X_EXTRA_PARTITIONS` + DTS `inmusic,emmc-synths`. |
| 12 | `data` | Remaining (~38 GiB) | Writable User Data (`/data`) | `d6a62570-4c37-4a42-ae77-8f45bcbfda65` | Persists across reboots. Mounted at `/data` (holds user files, MPC settings, optional `/data/Launchers`). |

> **Important Self-Healing Behavior in U-Boot:** In `az04.c` (`misc_init_r()`), U-Boot runs:
> ```
> gpt verify mmc 0 ${partitions} || gpt write mmc 0 ${partitions}
> ```
> Never attempt to alter the eMMC GPT table — U-Boot verifies it on every boot.

---

## 2. Automatic Bootcount Fallback Ladder (RK806 PMIC)

`az04.c` tracks failed boots using the **RK806 PMIC bootcount register** (`CONFIG_DM_BOOTCOUNT_PMIC_RK806=y` in U-Boot, `CONFIG_RK806_BOOTCOUNT=y` in Linux). If Linux fails to boot cleanly and reset the counter, U-Boot automatically escalates:

| Bootcount | U-Boot Action (`set_boot_mode()` in `az04.c`) |
| --- | --- |
| `0` – `1` | Normal boot: loads `kernel.fit` from `mmc 0:boot` (`conf-rk3588s-az04b-acva3`). |
| `2` – `3` | Sets DT `/chosen/inmusic,startup-mode = "update-mode"` (boots into Akai Update Mode). |
| `4` – `5` | Switches `bootpart=recovery` (loads `kernel.fit` from `mmc 0:recovery`). |
| `>= 6` | Resets bootcount to `0` and drops directly into **USB Fastboot** (`fastboot usb 0`, USB VID:PID `0x09E8:0x4000`). |

---

## 3. Software Reboot Modes & Hardware Recovery Trigger

From a root shell (Developer Mode), Linux can set the Rockchip `syscon-reboot-mode` register (`CONFIG_ROCKCHIP_BOOT_MODE_REG`) via standard reboot arguments:

| Command | Register Value | U-Boot Behavior |
| --- | --- | --- |
| `reboot` | Normal | Normal boot from `boot` partition. |
| `reboot update` | `BOOT_UPDATE` (`REBOOT_FLAG + 0x55`) | Injects `inmusic,startup-mode = "update-mode"` into `/chosen`. |
| `reboot recovery` | `BOOT_RECOVERY` | Boots `kernel.fit` from `recovery` partition. |
| `reboot loader` | `BOOT_LOADER` → rewritten to `BOOT_FASTBOOT` | Enters USB Fastboot mode (`0x09E8:0x4000`). |

Additionally, holding the hardware **recovery / download ADC key** (`adc@fec10000` channel 1, value `< 1350`) during power-on triggers `az04_handle_recovery_button()`, which sets `bootcount=1` and boots `recovery`.

---

## 4. Dangerous Fastboot Commands to AVOID

Never run the following OEM commands in Fastboot on a retail MPC One G2:
- `fastboot oem format` — Wipes and recreates the eMMC partition table.
- `fastboot oem flash-bootloader` — Writes `spl1/2` and `uboot1/2` (requires signed FIT with non-rollback `inmusic,generation-number`; misuse risks hard brick).
- Modifying `factory`, `spl*`, `uboot*`, `boot`, or `recovery` — Breaks secure boot or loses calibration data.
