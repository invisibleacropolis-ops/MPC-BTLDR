# Akai Professional MPC One (Gen 2) — Verified Hardware Specification

Every register, GPIO, bus address, and peripheral below is verified directly against inMusic's official open-source device trees and board configurations extracted in [`../extracted-sources/`](../extracted-sources/):
- [`device-trees/rk3588s-az04b-acva3.dts`](../extracted-sources/device-trees/rk3588s-az04b-acva3.dts)
- [`device-trees/rk3588s-az04b-carrier.dtsi`](../extracted-sources/device-trees/rk3588s-az04b-carrier.dtsi)
- [`device-trees/rk3588s-az04b.dtsi`](../extracted-sources/device-trees/rk3588s-az04b.dtsi)
- [`u-boot-board/az04_acva3.cfg`](../extracted-sources/u-boot-board/az04_acva3.cfg)
- [`sdk-reference/mpc-models.md`](../extracted-sources/sdk-reference/mpc-models.md)

---

## 1. Platform & Identity Summary

| Property | Value |
| --- | --- |
| **Commercial Product Name** | Akai Professional **MPC One (Gen 2)** *(also referred to as MPC One G2)* |
| **Device Tree `model`** | `"Akai Professional MPC One (Gen 2)"` |
| **Device Tree `compatible`** | `"inmusic,acva3"`, `"inmusic,az04b"`, `"inmusic,az04"`, `"rockchip,rk3588s"` |
| **Internal Product Code** | `ACVA3` |
| **Platform / Carrier Family** | `AZ04B` (shared carrier with `ACVR2` = MPC Key 37 Gen 2) |
| **SoC** | **Rockchip RK3588S2** (OTP `specification = 'S'`, `package = 2` → mapped `AZ04B`) |
| **CPU Architecture** | 64-bit ARMv8.2-A (`aarch64`): **4× Cortex-A76** + **4× Cortex-A55** (8 cores, GCC tune `cortexa76-cortexa55`) |
| **GPU** | **ARM Mali-G610** (open-source mainline `drm/panthor`, requires `mali_csffw.bin`) |
| **NPU** | **Rockchip RKNN 3-Core NPU** (`rknn_core_0/1/2` + `rknn_mmu_0/1/2` enabled in DTS; mainline `drm/accel/rocket`) |
| **RAM** | **4 GB LPDDR4X** |
| **Internal Storage** | **64 GB eMMC** (`mmc0` / `&sdhci`), includes dedicated 20 GiB `synths` partition |
| **Removable Storage** | Full-size **SD card slot** (`mmc1` / `&sdmmc`, `vcc_3v3_sd_s0` on `gpio0 RK_PD3`) + USB-A / USB-C mass storage |
| **USB Vendor ID / Model ID** | VID `0x09E8` (Akai Professional), Model ID **`0x00`** (Updater/Fastboot PID `0x4000`, Controller-mode PID `0x1000`, USB Audio/MIDI PID `0x2000`) |
| **Stock Linux Kernel** | `linux-imb` **6.18.44** (`CONFIG_PREEMPT_RT=y`, Yocto/Poky `aarch64-poky-linux`, `glibc 2.39`, `gcc 13.4`) |
| **Stock Bootloader** | `u-boot-imb` **v2026.07-inmusic-20260721** + TF-A (BL31) + OP-TEE (`optee@8400000`, 16 MiB) |

---

## 2. How MPC One (Gen 2) Compares Across the AZ04 Gen 2 Family

| Model | Code | DTS File | SoC | RAM | Storage | Notes |
| --- | --- | --- | --- | --- | --- | --- |
| **MPC One (Gen 2)** | `ACVA3` | `rk3588s-az04b-acva3.dts` | **RK3588S2** | 4 GB | 64 GB eMMC | 7" touch, 16 pads, 4 Q-Links, USB-A + USB-C, SD, 8 CV/Gate, 19V DC |
| **MPC Key 37 (Gen 2)** | `ACVR2` | `rk3588s-az04b-acvr2.dts` | **RK3588S2** | 4 GB | 64 GB eMMC | Nearly identical DTS to `ACVA3` + 37-keybed & pedal jacks |
| **MPC Live III** | `ACVG` | `rk3588-az04-acvg.dts` | **RK3588** | 8 GB | 128 GB + SATA | Battery, speakers, MPCe X/Y pads, 16 step keys, touch strip |
| **MPC XL** | `ACVC` | `rk3588-az04-acvc.dts` | **RK3588** | 16 GB | 256 GB NVMe + SATA | 10.1" touch, 16 OLED Q-Links, MPCe pads, 16 CV/Gate |
| *Legacy MPC One / One+* | *Gen 1* | `rk3288-az01/az05-*.dts` | *RK3288 (32-bit)* | *2 GB* | *4 / 16 GB* | *Completely different 32-bit ARMv7 platform — binaries are NOT compatible!* |

---

## 3. Peripheral & Bus Map (Extracted Directly from DTS)

| Subsystem | Controller / Bus | Chip / Compatible | Pins / Clocks / Supplies |
| --- | --- | --- | --- |
| **Display** | `vop` (`vp3`) → `dsi0` (`mipidcphy0`) | `urt,umoh-9522md-t` (7" 800×1280, `rotation = <270>` → 1280×800) | Reset `gpio3 RK_PB3`, 1.8V `gpio1 RK_PC4`, 3.3V `gpio1 RK_PA4` (active low), lane rate 450 Mbps |
| **Backlight** | `pwm8` (`backlight_dsi0`) | `pwm-backlight` (33 brightness levels `0..1000`, default `29`) | Enable `gpio3 RK_PC6`, 25 kHz PWM (`40000 ns` period) |
| **Touchscreen** | `i2c5` (`0x26`, upgrade `0x62`) | `ilitek,ili2117` (`CONFIG_TOUCHSCREEN_ILI210X=y`) | IRQ `gpio4 RK_PC1` (falling), Reset `gpio4 RK_PC0` (active low) |
| **On-board Audio Codec** | `i2s1_8ch` (`simple-audio-card` `"ACVA3"`) | `inmusic,az04-codec` (`inmusic-az04.c`), 2-in / 2-out, S32_LE, 44.1 kHz | Analog 3.3V `gpio4 RK_PA3`, Reset `gpio4 RK_PA4` (active low), Mute `gpio4 RK_PB5` (active high) |
| **Control Surface & MIDI** | Internal USB bus (`09e8:0000` / `1000` / `2000`) | 16 RGB pads, 4 Q-Links, data wheel, buttons, LEDs, 1× MIDI DIN In/Out | See [`control-surface-and-io.md`](control-surface-and-io.md) |
| **USB-C (Dual-Role)** | `usb_host0_xhci` + `usbdp_phy0` + `i2c7@22` | `fcs,fusb302` USB-C PD controller (dual data & power role) | IRQ `gpio1 RK_PB0`, VBUS `gpio3 RK_PA6`, SBU1/2 `gpio3 RK_PB5/PB6` |
| **USB-A Host** | `usb_host0_ehci/ohci`, `usb_host1_ehci/ohci`, `usb_host2_xhci` | USB 3.0 / 2.0 host ports | VBUS A `gpio3 RK_PB2`, VBUS B `gpio3 RK_PB1` |
| **Wi-Fi** | `sdio` (`mmc2`, 4-bit UHS SDR104) | `brcm,bcm43456-fmac` (Broadcom AP6256) | `WIFI_REG_ON` `gpio3 RK_PC4`, `WIFI_WAKE_HOST` `gpio0 RK_PA0`, 32 kHz clock from `hym8563` |
| **Bluetooth** | `uart9` (3 Mbps, RTS/CTS) | `brcm,bcm4345c5` (`CONFIG_BT_HCIUART_BCM=y`) | Shutdown `gpio3 RK_PC1`, Wake-host `gpio3 RK_PC2`, Wake-BT `gpio3 RK_PC3` |
| **Real-Time Clock** | `i2c3@51` | `haoyu,hym8563` (supplies critical 32.768 kHz clock to Wi-Fi/BT) | IRQ `gpio0 RK_PB0` |
| **PMIC & Regulators** | SPI (`rk806`) + `i2c0@42/43` (`rk8602/rk8603` CPU) + `i2c2@42` (`rk8602` NPU) | Rockchip RK806 PMIC (also stores `bootcount` register!) | 19V DC input (`vcc_19v_dcin`), mains ADC `saradc 2` (`adc-scale = <16>`) |
| **Cooling Fan** | `pwm2` | `pwm-fan`, levels `<0 90 160 255>`, 2 PPR tach | Tach IRQ `gpio0 RK_PC5` |
| **Power Button & LED** | GPIO | `KEY_POWER` on `gpio1 RK_PD5` (active low); red heartbeat LED on `gpio0 RK_PC2` | — |
| **Debug Serial UART** | `uart2` (`0xFEB50000`, `serial2`) | `stdout-path = "serial2:1500000n8"` (**1,500,000 baud, 8N1, 3.3V TTL**) | `gpio0` TX=`UART2_TX_M0_DEBUG`, RX=`UART2_RX_M0_DEBUG` |
| **HW Revision / Recovery** | `saradc` (`adc@fec10000`) | Ch 1 = Recovery key (`< 1350`); Ch 2 = Mains voltage; Ch 5/6/7 = PCB revision | Read by U-Boot `az04.c` |

---

## 4. Memory Map & Reserved Regions

- **OP-TEE Secure World:** `0x08400000` – `0x09400000` (`16 MiB`, `no-map`, defined in `rk3588s-az04b.dtsi`)
- **U-Boot Injected Reserved Memory Gaps (`az04.c`):**
  - `gap1`: `0x3fc000000` – `0x3fc4fffff` (`no-map`)
  - `gap2`: `0x3fff00000` – `0x3ffffffff` (`no-map`)
- **CMA (Contiguous Memory Allocator):** `32 MiB` default (`CONFIG_CMA_SIZE_MBYTES=32`), 19 CMA areas.
