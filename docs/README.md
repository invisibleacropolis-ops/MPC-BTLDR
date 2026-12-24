# MPC One (Gen 2) Custom Linux OS — Documentation Hub

Welcome to the engineering documentation, extracted open-source reference trees, and build scripts for developing a **custom Linux operating system** for the **Akai Professional MPC One (Gen 2)** (`ACVA3` / `AZ04B` / Rockchip **RK3588S2**).

All hardware facts, partition tables, kernel options, and bootloader behaviors in these documents were verified directly against inMusic's official open-source GPL releases ([`inmusic-software/az0x-open-source`](https://github.com/inmusic-software/az0x-open-source), branch `mpc-g2/3.10`), the official MPC SDK ([`inmusic-software/mpc-sdk`](https://github.com/inmusic-software/mpc-sdk)), and active community projects ([`open-mpc/mpc-custom-apps`](https://github.com/open-mpc/mpc-custom-apps), [`openAZ0x/meta-az0x`](https://github.com/openAZ0x/meta-az0x), [`openAZ0x/rooty-boot`](https://github.com/openAZ0x/rooty-boot)).

---

## Documentation Map

### 1. Hardware Architecture (`01-hardware-architecture/`)
| Document | Contents |
| --- | --- |
| [mpc-one-g2-hardware-spec.md](01-hardware-architecture/mpc-one-g2-hardware-spec.md) | Complete RK3588S2 / `AZ04B` / `ACVA3` SoC, display, touch, audio, Wi-Fi/BT, USB-C, power, and debug UART reference extracted from official DTS & kernel config. |
| [emmc-partition-layout.md](01-hardware-architecture/emmc-partition-layout.md) | Exact 64 GB eMMC GPT partition table, GUIDs, sizes, bootcount fallback ladder, and safety rules from `az04.h` & `az04_acva3.cfg`. |
| [control-surface-and-io.md](01-hardware-architecture/control-surface-and-io.md) | How to drive every hardware subsystem from Linux without Akai's app: DRM/KMS display (`800x1280` rotated `270°`), ILI2117 touchscreen, `inmusic-az04` ALSA audio, USB MIDI pads/knobs/buttons/LEDs, and the critical panel SysEx handshake. |

### 2. Boot Chain, Security & Developer Mode (`02-boot-chain-and-security/`)
| Document | Contents |
| --- | --- |
| [boot-sequence-analysis.md](02-boot-chain-and-security/boot-sequence-analysis.md) | End-to-end boot trace from RK3588S2 BootROM → SPL → U-Boot `v2026.07-inmusic` → signed `kernel.fit` → `dm-verity` rootfs → `systemd` → `acvs`. |
| [developer-mode-and-launchers.md](02-boot-chain-and-security/developer-mode-and-launchers.md) | Official MPC 3.10.1 / 3.11 **Developer Mode**, root SSH, `autorun.sh` removable-media hooks, **Mode Menu Launchers**, and takeover-launcher lifecycle rules. |
| [kexec-loadpin-and-bypass-analysis.md](02-boot-chain-and-security/kexec-loadpin-and-bypass-analysis.md) | Source-verified engineering analysis of what is locked (RSA-2048 FIT, CVE-2026-46728 patched, `LoadPin` blocking `kexec_file_load`/out-of-tree modules) vs. what is wide open (running a complete custom ARM64 Linux OS from SD/USB on the stock `6.18.44-RT` kernel). |

### 3. Custom OS Design & Build Guides (`03-custom-os-build-guide/`)
| Document | Contents |
| --- | --- |
| [architecture-overview.md](03-custom-os-build-guide/architecture-overview.md) | Two-partition removable-media OS design (Boot/Launcher FAT/exFAT + Custom ARM64 Linux `ext4`/`squashfs` rootfs), namespace/chroot isolation, audio/GPU stack choices, and recovery safety net. |
| [step-by-step-bootable-image.md](03-custom-os-build-guide/step-by-step-bootable-image.md) | **Actionable end-to-end guide**: build a bootable Debian/Alpine ARM64 SD card or USB OS image, install the MPC 3.11 Launcher + `autorun.sh`, boot into your custom Linux OS, and verify hardware. |
| [hardware-bringup-checklist.md](03-custom-os-build-guide/hardware-bringup-checklist.md) | Sequenced bring-up protocol (recovery → display → touch → audio → MIDI surface handshake → Mali-G610 Panthor GPU → Wi-Fi/BT/USB-C) based on lessons learned on Gen 2 hardware. |
| [gpu-mali-g610-role.md](03-custom-os-build-guide/gpu-mali-g610-role.md) | **Design decision:** the GUI does not use the Mali-G610 (display controller first); the GPU is an optional helper for big calculations that can be late. Good uses, rules, and what to measure on the unit. |
| [yocto-meta-az0x-guide.md](03-custom-os-build-guide/yocto-meta-az0x-guide.md) | How to build an ABI-matched Yocto `scarthgap` image (`cortexa76-cortexa55`, `glibc 2.39`, `gcc 13.4`) and compile `linux-imb 6.18.44` / `u-boot-imb` from source for custom kernel development or SBC prototyping. |

### 4. Community Research & GPL Manifests (`04-community-and-resources/`)
| Document | Contents |
| --- | --- |
| [resource-directory.md](04-community-and-resources/resource-directory.md) | Curated web directory of official inMusic repos, Akai docs, community projects (`open-mpc`, `openAZ0x`, `DeAnalog OS`, `SampleBoot`, legacy Gen 1 tools), and RK3588 mainline Linux resources. |
| [gpl-package-manifest.md](04-community-and-resources/gpl-package-manifest.md) | Complete index of all **72 open-source packages** shipped in `inmusic-software/az0x-open-source` (`mpc-g2/3.10`). |

### 5. Scripts (`scripts/`)
| Script | Purpose |
| --- | --- |
| [fetch-gpl-sources.sh](scripts/fetch-gpl-sources.sh) | Fetches official Git LFS GPL tarballs from `inmusic-software/az0x-open-source` (`mpc-g2/3.10`) via GitHub's LFS Batch API. |
| [build-custom-os-image.sh](scripts/build-custom-os-image.sh) | Linux host build script that produces a ready-to-flash 2-partition SD/USB image containing an ARM64 Debian/minimal Linux rootfs + MPC 3.11 `Launchers/` + `autorun.sh` bootstrap. |
| [mpc-os-bootstrap.sh](scripts/mpc-os-bootstrap.sh) | POSIX `sh` on-device bootstrapper (BusyBox `ash` compatible): pre-flight checks, cleanly stops `acvs`, releases `az0x-splash` DRM master, mounts the removable custom rootfs, enters the isolated custom Linux OS, and guarantees safe recovery on exit. |

### 6. Extracted Sources & Downloaded Archives (`extracted-sources/` & `downloads/`)
- **[`extracted-sources/device-trees/`](extracted-sources/device-trees/)** — Official `rk3588s-az04b-acva3.dts` (MPC One G2), `rk3588s-az04b-carrier.dtsi`, `rk3588s-az04b.dtsi`, `rk3588-az04-thermal.dtsi`, `rk3588s-az04b-acva3-u-boot.dtsi`, and `rk3588-az04-acvg-live3-ref.dts`.
- **[`extracted-sources/kernel-config-and-drivers/`](extracted-sources/kernel-config-and-drivers/)** — Official `az04_defconfig` (Linux `6.18.44-RT`), `inmusic-az04.c` (ASoC codec), and `inmusic-cs.c` (SPI control surface).
- **[`extracted-sources/u-boot-board/`](extracted-sources/u-boot-board/)** — Official `az04.h`, `az04.c`, `az04_defconfig`, `az04_acva3.cfg`, `az0x-akai-keys.dtsi`, `fb_bootloader.c`, `fb_getvar.c`, and `imb_optee_client.c`.
- **[`extracted-sources/sdk-reference/`](extracted-sources/sdk-reference/)** — Official `mpc-sdk` docs (MIT): `mpc-models.md`, Launchers spec & examples, and the complete **MPC One (Gen 2) MIDI / Control Surface map** (`mpc-one-gen-2.md` & `mpc-one-gen-2.json`).
- **[`extracted-sources/community-reference/`](extracted-sources/community-reference/)** — Reference guides & tools (MIT) from `open-mpc/mpc-custom-apps` (`mpc-launch`, `launcher_check.py`, `takeover-launchers.md`, `lessons.md`, `recovery.md`) and `openAZ0x/meta-az0x` (`az04.conf`, `linux-az04-prebuilt.bb`, `bcm43456-firmware.md`).
- **[`downloads/README.md`](downloads/README.md)** — Inventory and SHA-256 verification of the downloaded raw GPL `.tar.xz` archives in `downloads/gpl-archives/` (`u-boot-imb`, `linux-imb`, `edisksd`, `libubootenv`, `alsa-state`, `base-files`).
