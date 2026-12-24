# Hardware Bring-Up Checklist for MPC One (Gen 2)

Follow this **exact order** when bringing up your custom Linux OS on the MPC One (Gen 2). Do not skip ahead — every stage is independently verifiable and prevents wasted debugging hours.

Adapted from real Gen 2 hardware lessons in [`extracted-sources/community-reference/mpc-custom-apps/lessons.md`](../extracted-sources/community-reference/mpc-custom-apps/lessons.md) and verified against `rk3588s-az04b-acva3.dts`.

---

## Stage 0 — Safety & Recovery (Before Writing a Single Line of UI/Audio Code)
- [ ] MPC One G2 updated to MPC 3.11+ with **Preferences → Enhancements → Enable Enhancements + Developer Panel + Launchers** enabled.
- [ ] Root SSH verified from dev workstation (`ssh root@<MPC_IP>`).
- [ ] Full hardware baseline captured (`model`, `uname -a`, `aplay -l`, `amidi -l`, `lsusb`, `/proc/bus/input/devices`, `/proc/cmdline`, `/proc/sys/kernel/loadpin/enforce`).
- [ ] `TIMEOUT_SECONDS=120` set in `custom-os.conf`.
- [ ] Tested clean stop & restore cycle **3 times in a row** (`systemctl stop acvs` → wait 5 s → `systemctl start acvs`) with zero Enhancement Recovery dialogs and zero black-screen hangs.
- [ ] Confirmed `az0x-splashctl drop-display` releases DRM master cleanly (check `/sys/kernel/debug/dri/0/clients`).

## Stage 1 — Display & Backlight (`/dev/dri/card0`)
- [ ] Confirmed `/dev/dri/card0` connector `DSI-1` reports mode `800x1280@60`.
- [ ] Rendered test pattern (`modetest` or `kmscube` or `weston`) with **270° rotation** → verified `1280x800` landscape orientation (top-left pixel appears at physical top-left of screen!).
- [ ] Verified backlight brightness control via `/sys/class/backlight/*/brightness` (`0..32` index steps mapping to PWM8 duty cycle `0..1000`).
- [ ] Verified clean exit releases DRM master (`close(drm_fd)`) so `acvs` restarts cleanly.

## Stage 2 — Mali-G610 GPU (`panthor`) & Hardware Acceleration
- [ ] Verified `panthor` kernel module loads (`lsmod | grep panthor`) and `/dev/dri/renderD128` exists.
- [ ] Verified `/lib/firmware/arm/mali/arch10.8/mali_csffw.bin` is reachable from stock `/lib/firmware`.
- [ ] Confirmed Mesa Panthor OpenGL ES 3.1 (`es2_info` / `kmscube`) renders at steady 60 fps (`GL_RENDERER` shows `Mali-G610`, NOT `llvmpipe`).
- [ ] Before using the GPU for calculations: the measurements in [gpu-mali-g610-role.md](gpu-mali-g610-role.md), section 5.

## Stage 3 — Capacitive Multi-Touchscreen (`ilitek,ili2117`)
- [ ] Located touchscreen dynamically by `/sys/class/input/event*/device/name` (never hardcoded `eventN`).
- [ ] Verified raw touch events with `evtest` across all four corners and a diagonal drag.
- [ ] Verified 270° landscape coordinate mapping (`(0,0)` top-left to `(1279,799)` bottom-right) and multi-touch (up to 10 fingers).

## Stage 4 — Real-Time Audio (`PREEMPT_RT` + ALSA / PipeWire)
- [ ] Identified primary output/input ALSA card (`aplay -l` / `arecord -l` — verify `hw:ACVA3` vs internal USB card).
- [ ] Verified `speaker-test -D hw:<CARD> -c 2 -r 44100 -F S32_LE -t sine` outputs clean audio on 1/4" TRS line outs & 1/8" headphones with zero clicks/xruns.
- [ ] Verified audio capture from 1/4" TRS line inputs (`arecord`).
- [ ] Verified low-latency stability: `44100 Hz`, `S32_LE`, `128`-frame period × `2` or `3` periods under RT priority (`chrt -f 80`) with 0 xruns over 5 minutes.
- [ ] Verified external USB-A class-compliant audio interface hotplugging (`snd-usb-audio`).

## Stage 5 — Control Surface (Pads, Buttons, Q-Links, Data Wheel, RGB LEDs)
- [ ] Located internal USB control surface raw MIDI ports (`amidi -l` → Public & Private ports, plus 5-pin MIDI DIN In/Out).
- [ ] Captured stock `acvs` startup SysEx traffic on MPC One G2 (using `LD_PRELOAD` logger on `snd_rawmidi_write/read`) to record exact 15-message initialization sequence for Model ID `0x00`.
- [ ] Implemented Akai Heartbeat SysEx (`F0 47 00 00 52 00 04 c1 c2 c3 c4 F7`) every 1 s until panel replies `S = 2` (takes ~9 s after `acvs` stops), then every 3 s.
- [ ] Verified **Pad Notes** (Ch 10, `0x24..0x52`) + **Polyphonic Aftertouch** for all 16 pads.
- [ ] Verified **Q-Link Knobs** (CC `0x10..0x13`) send **relative steps** (`1..3` CW, `0x7D..0x7F` CCW) — NOT absolute jumps — after handshake acceptance!
- [ ] Verified **Q-Link Capacitive Touch** (Ch 1 Notes `0x54..0x57`), **Data Wheel** (CC `0x64` + press `0x3A`/`0x6F`), and all panel buttons.
- [ ] Verified **RGB Pad LEDs** (Pad Colour SysEx) and **Button LEDs** (Ch 1 CCs) light accurately and re-sync automatically if the panel reconnects (`S = 2`).

## Stage 6 — Networking, USB-C & Storage
- [ ] Verified Wi-Fi (`brcm,bcm43456-fmac` on SDIO) and Bluetooth (`brcm,bcm4345c5` on `uart9`) operate cleanly inside custom OS (either sharing host network namespace or managed via NetworkManager/ConnMan).
- [ ] Verified USB-A host (MIDI controllers, hubs, storage) and USB-C dual-role (`fusb302`) — optional USB-C Gadget ConfigFS (`f_uac2` audio + `f_midi` + `f_ncm` Ethernet over USB).
- [ ] Verified clean `poweroff` and `reboot` without leaving dirty ext4 filesystems on the SD card.
- [ ] Only after ALL stages pass reliably: set `TIMEOUT_SECONDS=0` in `custom-os.conf`.
