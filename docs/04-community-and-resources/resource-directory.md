# Official & Community Resource Directory (Akai MPC One Gen 2 / AZ04 / RK3588S)

A curated, verified directory of the most current official repositories, SDKs, community custom-OS frameworks, and Rockchip RK3588 Linux references as of December 2026.

---

## 1. Official inMusic / Akai Professional Open-Source & Developer Repositories

| Repository / Resource | URL | License | Why It Matters |
| --- | --- | --- | --- |
| **inMusic AZ0x Open-Source GPL Releases** | https://github.com/inmusic-software/az0x-open-source | GPL-2.0 / LGPL / MIT | **Primary GPL source tree.** Branch [`mpc-g2/3.10`](https://github.com/inmusic-software/az0x-open-source/tree/mpc-g2/3.10) contains `linux-imb 6.18.44`, `u-boot-imb v2026.07-inmusic`, `rk3588s-az04b-acva3.dts`, `inmusic-az04.c`, `systemd 255.21`, `edisksd`, `alsa-lib/utils`, `bluez5`, and all 72 open-source packages for MPC One G2, Key 37 G2, Live III, and MPC XL. |
| **Akai Professional MPC SDK** | https://github.com/inmusic-software/mpc-sdk | MIT | Official specifications for MPC models (`docs/mpc-models.md`), **Mode Menu Launchers** (`features/code/launchers/`), **Control Surface MIDI / SysEx maps** (`features/protocols/controller-mode-midi/data/mpc-one-gen-2.json`), Screen Sharing protocol, and MIDI controller scripts. |
| **inMusic Embedded Disk Daemon (`edisksd`)** | https://github.com/inmusic-software/edisksd | GPL-2.0 | The exact disk automounter daemon running on MPC One G2 that mounts SD cards and USB drives under `/media/`. |
| **MPC Plugin Builder SDK** | https://github.com/inmusic-software/mpc-plugin-builder-sdk | MIT | Official SDK for building native standalone audio/effect plugins (`aarch64` / `armhf`). |
| **MPC Remote Screen & SDK** | https://github.com/inmusic-software/mpc-remote-screen / https://github.com/inmusic-software/mpc-remote-screen-sdk | MIT | Official remote screen viewing protocol & client tools. |
| **inMusic GitHub Organization** | https://github.com/inmusic-software | Various | Hub for all official Akai/inMusic open-source drops and SDK updates. |
| **Akai Pro MPC 3 / Downloads & Release Notes** | https://www.akaipro.com/mpc-3 | Official | Latest MPC 3.10 / 3.11 firmware updates, Beta Enhancements documentation, and official release notes. |

---

## 2. Active Gen 2 Custom OS, Launcher & BSP Community Projects

| Project | URL | License | Key Value for MPC One G2 |
| --- | --- | --- | --- |
| **OpenMPC — `mpc-custom-apps`** | https://github.com/open-mpc/mpc-custom-apps | MIT | **Essential reading!** Battle-tested Gen 2 (`MPC Live III`, MPC 3.10.1/3.11) reference for stopping `acvs`, owning DRM (`800x1280` rotated 270°), ILI210x touch calibration, ALSA, the **Akai panel heartbeat SysEx handshake**, `mpc-launch` systemd supervisor, `autorun.sh`, takeover-launcher spec, and recovery procedures. |
| **openAZ0x — `meta-az0x`** | https://github.com/openAZ0x/meta-az0x | MIT / GPL-2.0 | Yocto `scarthgap` BSP layer for inMusic AZ0x (RK3288 & RK3588) hardware by Dylan Corrales (`DeathCamel58`). Includes `az04.conf` (RK3588 scaffold), `aarch64` `cortexa76-cortexa55` ABI notes, Broadcom `bcm43456` Wi-Fi/BT firmware docs, and kernel patches. |
| **openAZ0x — `rooty-boot`** | https://github.com/openAZ0x/rooty-boot | MIT | Deep technical documentation of inMusic signed `kernel.fit` structure and CVE-2026-46728 (confirms G2 U-Boot is patched and documents safe recovery practices). |
| **DeAnalog OS** | https://deanalog.io | Closed / Reference | Real-world commercial/indie alternative standalone OS running on MPC via `Launchers/` on SD card — demonstrates stopping Akai's app cleanly and taking over DRM, GPU, touch, pads, Q-Links, and ALSA with zero internal flash modification. |
| **OpenMPC Organization & Catalog** | https://github.com/open-mpc · https://open-mpc.github.io | Various | Community ecosystem for MPC standalone hardware: `mpc-vst-plugins`, `plugin-manager`, `ModularMPC`, `skin-studio-2`, `mpc-controllers`. |
| **SampleBoot (MPC Sample / RK3566)** | https://github.com/pxcm/SampleBoot · https://samplemods.com | Open Source | Multi-OS SD card boot selector pattern for Akai's RK3566 MPC Sample hardware — great UX inspiration for a multi-OS graphical boot menu on MPC One G2! |

---

## 3. Historical Gen 1 (RK3288) Community Projects *(Reference Only — Different SoC/Bootloader)*

> **Warning:** Gen 1 tools target 32-bit Rockchip **RK3288** (`az01`/`az05`) with older unsigned bootloaders. **Do NOT flash Gen 1 firmware or run Gen 1 fastboot scripts on an MPC One (Gen 2)!** Listed strictly for historical context and protocol comparison.

| Project | URL | Relevance |
| --- | --- | --- |
| **TheKikGen — `MPC-LiveXplore` & Bootstrap** | https://github.com/TheKikGen/MPC-LiveXplore-bootstrap | Pioneered SD/USB bootstrap hooks and SSH tooling on legacy Gen 1 MPC firmware. |
| **DeathCamel58 — `denondj-firmware-modding`** | https://github.com/DeathCamel58/denondj-firmware-modding | Documentation on extracting inMusic `.img` update packages, FIT images, and rootfs filesystems. |

---

## 4. Rockchip RK3588 / RK3588S Mainline Linux, GPU & Audio Resources

| Resource | URL | Why It Matters |
| --- | --- | --- |
| **Collabora RK3588 Mainline Status Tracker** | https://gitlab.collabora.com/hardware-enablement/rockchip-3588/notes-for-rockchip-3588 | Tracks mainline Linux support for RK3588/RK3588S VOP2, DSI2, Panthor Mali-G610 GPU, Rocket NPU, and video codecs. |
| **Mesa Panthor / Panfrost Documentation** | https://docs.mesa3d.org/drivers/panfrost.html | OpenGL ES 3.1 & Vulkan 1.3 driver setup for Mali-G610 (`CONFIG_DRM_PANTHOR=m`). |
| **Armbian Build Framework (RK3588 reference)** | https://github.com/armbian/build | Reference Debian/Ubuntu ARM64 image-building patterns and RK3588 userspace tuning. |
| **Das U-Boot Documentation (FIT & Rockchip)** | https://docs.u-boot.org/en/latest/board/rockchip/rockchip.html | Official U-Boot Rockchip SPL, TF-A, FIT signature, and partition documentation. |
| **Linux Real-Time (`PREEMPT_RT`) Wiki** | https://wiki.linuxfoundation.org/realtime/start | Best practices for audio thread scheduling (`SCHED_FIFO`, `mlockall`, IRQ affinity) on `CONFIG_PREEMPT_RT=y` kernels. |
| **PipeWire Documentation** | https://docs.pipewire.org | Low-latency Linux audio/MIDI routing with JACK and ALSA drop-in compatibility. |
| **Reddit `r/mpcusers`** | https://www.reddit.com/r/mpcusers | Active community discussions on MPC 3.10/3.11 Developer Mode, Launchers, and Gen 2 hardware. |
