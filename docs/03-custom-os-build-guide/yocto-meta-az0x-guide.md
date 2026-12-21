# Yocto Project (`scarthgap`) & Building from Official `linux-imb` / `u-boot-imb` Sources

For teams wanting a **reproducible, commercial-grade embedded Linux distribution** (rather than a Debian/Alpine rootfs) — or wishing to compile the official inMusic GPL kernel (`linux-imb 6.18.44`) and bootloader (`u-boot-imb v2026.07`) from source for custom development or unlocked RK3588S prototype boards — this guide documents the exact Yocto setup and toolchain parameters matching MPC One (Gen 2).

---

## 1. Exact Stock Toolchain & ABI Profile (Verified from `az0x-open-source`)

| Parameter | Stock MPC One (Gen 2) Value |
| --- | --- |
| **Yocto Release** | **Scarthgap (Yocto 5.0 LTS)** |
| **Target Tuple** | `aarch64-poky-linux` |
| **GCC** | `13.4.0` (`gcc-source-13.4.0`) |
| **glibc** | `2.39` (`glibc-2.39+git`) |
| **CPU Tune** | `cortexa76-cortexa55` (`-mcpu=cortex-a76.cortex-a55`) |
| **Init System** | `systemd 255.21` |
| **Kernel** | `linux-imb 6.18.44` (`CONFIG_PREEMPT_RT=y`) |
| **U-Boot** | `u-boot-imb v2026.07-inmusic-20260721` |
| **ALSA** | `alsa-lib 1.2.11`, `alsa-utils 1.2.11` |
| **Bluetooth / Network** | `bluez5 5.72`, `connman 1.42`, `avahi 0.8` |
| **Disk Automounter** | `edisksd 0.21` (`https://github.com/inmusic-software/edisksd`) |

Matching **Yocto `scarthgap`** ensures 100% C/C++ ABI compatibility (`glibc 2.39`, `libstdc++.so.6.0.32`) with any userland binaries or drivers built for the AZ04 platform.

---

## 2. Setting Up Yocto `scarthgap` with `openAZ0x/meta-az0x`

The community project [`openAZ0x/meta-az0x`](https://github.com/openAZ0x/meta-az0x) already maintains a `scarthgap` BSP layer with an `az04` (RK3588) machine scaffold (referenced in [`../extracted-sources/community-reference/meta-az0x/az04.conf`](../extracted-sources/community-reference/meta-az0x/az04.conf)).

### Step 1 — Clone Layers
```bash
mkdir -p yocto-mpc-g2 && cd yocto-mpc-g2
git clone -b scarthgap https://git.yoctoproject.org/poky
git clone -b scarthgap https://git.openembedded.org/meta-openembedded
git clone -b scarthgap https://git.yoctoproject.org/meta-arm
git clone -b scarthgap https://git.yoctoproject.org/meta-rockchip
git clone -b scarthgap https://github.com/openAZ0x/meta-az0x
```

### Step 2 — Create Your Custom Layer (`meta-mpc-custom-os`)
```bash
source poky/oe-init-build-env build
bitbake-layers create-layer ../meta-mpc-custom-os
bitbake-layers add-layer ../meta-openembedded/meta-oe
bitbake-layers add-layer ../meta-openembedded/meta-multimedia
bitbake-layers add-layer ../meta-arm/meta-arm-toolchain
bitbake-layers add-layer ../meta-arm/meta-arm
bitbake-layers add-layer ../meta-rockchip
bitbake-layers add-layer ../meta-az0x
bitbake-layers add-layer ../meta-mpc-custom-os
```

### Step 3 — Define Machine `az04b-acva3.conf` (MPC One Gen 2)
Place in `meta-mpc-custom-os/conf/machine/az04b-acva3.conf`:
```bitbake
#@TYPE: Machine
#@NAME: az04b-acva3
#@DESCRIPTION: Akai Professional MPC One (Gen 2) - Rockchip RK3588S2 (AZ04B / ACVA3)

require conf/machine/include/rk3588s.inc

DEFAULTTUNE = "cortexa76-cortexa55"
SERIAL_CONSOLES = "1500000;ttyS2"

# Produce a standalone ext4 rootfs image for Partition 2 (CUSTOM_ROOTFS) of our SD/USB boot image
IMAGE_FSTYPES = "ext4 tar.zst"
EXTRA_IMAGECMD:ext4 = "-L CUSTOM_ROOTFS"

# Leave bootloader/kernel out of rootfs when running via Stage-7 removable media pivot
PREFERRED_PROVIDER_virtual/bootloader = ""
UBOOT_EXTLINUX = "0"
MACHINE_FEATURES = "usbhost usbgadget alsa screen ext2 rtc wifi bluetooth"
```

### Step 4 — Build Your Rootfs Image & Deploy to Partition 2 (`CUSTOM_ROOTFS`)
```bash
MACHINE=az04b-acva3 bitbake core-image-minimal   # or your custom audio image recipe
```
Flash the resulting `tmp/deploy/images/az04b-acva3/<image>-az04b-acva3.rootfs.ext4` directly onto **Partition 2 (`CUSTOM_ROOTFS`)** of your SD card or USB drive and add `/sbin/custom-os-init`!

---

## 3. Cross-Compiling `linux-imb 6.18.44` & `u-boot-imb v2026.07` Directly (Reference / Dev Boards)

Both official source archives are already downloaded in [`../downloads/gpl-archives/`](../downloads/gpl-archives/).

### Compiling the Official MPC One (Gen 2) Linux Kernel & DTB
```bash
sudo apt-get install -y gcc-aarch64-linux-gnu bc bison flex libssl-dev make device-tree-compiler

mkdir -p ~/mpc-g2-kernel-build
tar -xf docs/downloads/gpl-archives/linux-imb-6.18.44+git-r0-patched.tar.xz -C ~/mpc-g2-kernel-build
cd ~/mpc-g2-kernel-build/kernel-source

export ARCH=arm64
export CROSS_COMPILE=aarch64-linux-gnu-

make az04_defconfig
make -j"$(nproc)" Image rockchip/rk3588s-az04b-acva3.dtb modules
```
Outputs:
- `arch/arm64/boot/Image` — ARM64 `PREEMPT_RT` kernel image
- `arch/arm64/boot/dts/rockchip/rk3588s-az04b-acva3.dtb` — Compiled MPC One (Gen 2) Device Tree Blob

### Compiling `u-boot-imb v2026.07` (Reference Build)
```bash
mkdir -p ~/mpc-g2-uboot-build
tar -xf docs/downloads/gpl-archives/u-boot-imb-1_v2026.07-inmusic-20260721-r0-patched.tar.xz -C ~/mpc-g2-uboot-build
cd ~/mpc-g2-uboot-build/git

export ARCH=arm64
export CROSS_COMPILE=aarch64-linux-gnu-

# Merge base az04_defconfig + MPC One Gen 2 fragment (az04_acva3.cfg)
./scripts/kconfig/merge_config.sh -m configs/az04_defconfig fragments/az04_acva3.cfg
make olddefconfig
# Requires Rockchip RK3588 BL31 + DDR TPL binaries (rkbin) to assemble final flashable image
```
> **Reminder:** Retail MPC One (Gen 2) hardware verifies SPL/U-Boot and `kernel.fit` against Akai's private RSA-2048 keys (`stage2-akai-1` / `key-akai-1`). Self-compiled U-Boot and kernels are for **code analysis, driver development, and unlocked RK3588S prototype hardware** — do NOT flash unsigned bootloaders or kernels to retail eMMC.
