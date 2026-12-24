# MPC One (Gen 2) Control Surface, Display, Touch & Audio I/O Guide

This guide documents how a custom Linux OS (running with Akai's `acvs` service stopped) directly interfaces with every user-facing hardware component on the **MPC One (Gen 2)** (`ACVA3`).

Sources verified from:
- [`extracted-sources/device-trees/rk3588s-az04b-acva3.dts`](../extracted-sources/device-trees/rk3588s-az04b-acva3.dts)
- [`extracted-sources/kernel-config-and-drivers/inmusic-az04.c`](../extracted-sources/kernel-config-and-drivers/inmusic-az04.c)
- [`extracted-sources/sdk-reference/controller-mode-midi/mpc-one-gen-2.md`](../extracted-sources/sdk-reference/controller-mode-midi/mpc-one-gen-2.md)
- [`extracted-sources/sdk-reference/controller-mode-midi/mpc-one-gen-2.json`](../extracted-sources/sdk-reference/controller-mode-midi/mpc-one-gen-2.json)
- [`extracted-sources/community-reference/mpc-custom-apps/lessons.md`](../extracted-sources/community-reference/mpc-custom-apps/lessons.md)

---

## 1. Display & GPU (`/dev/dri/card0` + Mali-G610 Panthor)

### Hardware Pipeline
- **Display Controller:** Rockchip VOP2 (`vp3` → `dsi0` → `mipidcphy0`)
- **Panel Driver:** `urt,umoh-9522md-t` (`CONFIG_DRM_PANEL_URT_UMOH_9522MD_T=y`)
- **Native Panel Geometry:** **800 × 1280** (portrait hardware scanout)
- **Logical Orientation:** `rotation = <270>` in DTS → **1280 × 800 landscape UI**
- **Backlight:** PWM backlight on `pwm8` (`enable-gpios = gpio3 RK_PC6`), 33 brightness steps (`0..1000`, default index `29`), controllable via `/sys/class/backlight/*/brightness`
- **3D GPU:** ARM **Mali-G610** supported by mainline open-source **`panthor`** kernel module (`CONFIG_DRM_PANTHOR=m`), compatible with standard Mesa (`mesa-vulkan-drivers` / `libgl1-mesa-dri` with Panfrost/Panthor in Debian Trixie/Bookworm-backports or Yocto). Our GUI does not use it; what it is for: [gpu-mali-g610-role.md](../03-custom-os-build-guide/gpu-mali-g610-role.md)
- **NPU:** Rockchip RK3588 NPU supported by mainline **`rocket`** accel driver (`CONFIG_DRM_ACCEL_ROCKET=m`)

### Crucial Programming Notes
1. **Do NOT use `/dev/fb0`:** Framebuffer console is disabled (`# CONFIG_FRAMEBUFFER_CONSOLE is not set`), and `/dev/fb0` displays nothing once `acvs` releases the display. Use **DRM/KMS** (`/dev/dri/card0`, connector `DSI-1`) via `libdrm`, SDL2 (`SDL_VIDEODRIVER=kmsdrm`), Wayland (`weston` / `cage` / `sway` / `wlroots` DRM backend), or Vulkan WSI Display (`VK_KHR_display`).
2. **Drop Splash DRM Master First:** Before your custom OS opens `/dev/dri/card0` as DRM master, stop `acvs` AND drop `az0x-splash` if it grabbed master:
   ```sh
   systemctl stop acvs
   command -v az0x-splashctl >/dev/null 2>&1 && az0x-splashctl drop-display
   ```
   Verify DRM master status via `/sys/kernel/debug/dri/0/clients`.
3. **Coordinate Rotation (if rendering raw DRM dumb buffers without compositor rotation):**
   - Native buffer is `800 × 1280` (`XRGB8888`).
   - Landscape UI pixel `(x, y)` (where `x ∈ [0..1279]`, `y ∈ [0..799]`) maps to native portrait buffer pixel **`(y, 1279 - x)`**.
   - Under a Wayland compositor (`wlroots`/`weston`) or `kmsdrm`, configure output transform `270` (`WL_OUTPUT_TRANSFORM_270`) so apps render naturally in `1280 × 800`.

---

## 2. Capacitive Multi-Touchscreen (`ilitek,ili2117`)

- **Device Tree Node:** `&i2c5` → `ili2117@26` (`compatible = "ilitek,ili2117"`, driver `CONFIG_TOUCHSCREEN_ILI210X=y`)
- **I2C Addresses:** `0x26` (normal), `0x62` (firmware upgrade)
- **GPIOs:** IRQ `gpio4 RK_PC1` (falling edge), Reset `gpio4 RK_PC0` (active low)
- **Multi-touch:** Up to 10 simultaneous touch points via Linux `evdev` (`MT_SLOT`, `ABS_MT_POSITION_X`, `ABS_MT_POSITION_Y`).

### Crucial Programming Notes
1. **Always locate by device name, NEVER hardcode `/dev/input/eventN`:** Event numbers shift across boots. Scan `/sys/class/input/event*/device/name` (or use `libinput` / `udev`) for the Ilitek touchscreen (`ILI210x Touchscreen` / `ili2117`).
2. **Coordinate Mapping (portrait raw → landscape 1280×800):**
   Raw coordinates span `0..2047` on both axes (verify `EVIOCGABS` min/max on first bring-up):
   ```c
   int landscape_x = (2047 - raw_y) * 1280 / 2048;
   int landscape_y = raw_x * 800 / 2048;
   ```
   If using `libinput` / Wayland, apply a udev `LIBINPUT_CALIBRATION_MATRIX` matching the 270° display rotation (`0 -1 1 1 0 0`).
3. **Late Reader Quirk:** On `ili210x`, `EVIOCGABS` may not report initial MT slot state for late readers; query slot 0 using `EVIOCGMTSLOTS` if needed.

---

## 3. Audio Subsystem (`inmusic-az04` I2S + Internal USB Audio)

### On-Board I2S Audio Codec (`ACVA3`)
Defined in `rk3588s-az04b-acva3.dts` and `sound/soc/codecs/inmusic-az04.c`:
- **ALSA Sound Card Name:** `ACVA3` (`simple-audio-card` binding `i2s1_8ch` ↔ `inmusic,az04-codec`)
- **Channels:** 2 capture (1/4" TRS balanced line inputs), 2 playback (1/4" TRS balanced line outs + 1/8" headphone out)
- **Format:** `S32_LE` (32-bit signed little-endian)
- **Sample Rate:** `44100 Hz` (`inmusic,pcm-rates = <44100>`)
- **Hardware Power & Mute Control (handled automatically by DAPM in `inmusic-az04.c`):**
  - `avdd-supply`: `&analog_pwr` (`gpio4 RK_PA3`, 3.3V fixed regulator)
  - `reset-gpios`: `gpio4 RK_PA4` (active low; deasserted with 500 ms stabilization delay on stream open)
  - `mute-gpios`: `gpio4 RK_PB5` (active high; unmuted with 100 ms pop-suppression delay on DAC power-up)

> **Check Both ALSA Cards on First Boot!** Run `aplay -l` and `arecord -l` in Developer Mode SSH on your MPC One G2. Gen 2 hardware exposes the on-board `ACVA3` I2S card AND/OR an internal USB audio/MIDI MCU (`0x09E8` family). On Live III, `hw:III` is the internal USB audio interface; on MPC One G2 (`ACVA3`), verify whether audio routes through `hw:ACVA3` (the `i2s1_8ch` `inmusic-az04` codec) or an internal USB codec — `aplay -l` will show the exact card name and channel counts immediately.

### USB Audio & MIDI Class Compliance
- **Host mode (USB-A & USB-C):** Full `CONFIG_SND_USB_AUDIO=m` + `CONFIG_SND_USB_AUDIO_MIDI_V2=y` support for external class-compliant USB audio interfaces and MIDI controllers.
- **Device mode (USB-C Gadget):** Full ConfigFS `f_uac2` (USB Audio Class 2.0) and `f_midi` compiled directly into the kernel (`CONFIG_USB_CONFIGFS_F_UAC2=y`, `CONFIG_USB_CONFIGFS_F_MIDI=y`), allowing your custom OS to act as a multi-channel USB-C audio/MIDI interface to a computer!

### Recommended Real-Time Audio Stack for Custom OS
Because the stock kernel is **`6.18.44` with `CONFIG_PREEMPT_RT=y`**, you get deterministic sub-5 ms audio latency out of the box:
- **Direct ALSA (`S32_LE`, 44.1 kHz, 64–128 frame periods, 2–3 periods)** for dedicated bare-metal C/C++/Rust synth/DAW engines.
- **PipeWire + `pipewire-jack` + `pipewire-alsa`** (or **JACK2**) for modular Linux audio routing (SuperCollider, Pure Data, Ardour, Carla, LV2/CLAP/VST3 plugins).

---

## 4. Control Surface: Pads, Q-Links, Data Wheel, Buttons & RGB LEDs

All MPC One (Gen 2) front-panel controls (16 velocity/aftertouch RGB pads, 4 touch-capacitive Q-Link encoders, data wheel, and all panel buttons/LEDs) communicate over an **internal USB MIDI interface** (`VID 0x09E8`, Model ID **`0x00`**).

Check exact raw MIDI device nodes on your unit with:
```sh
amidi -l
lsusb
```
You will typically see a **Public** port (`hw:X,0,0`) and a **Private** port (`hw:X,0,1`), plus hardware MIDI DIN (`1 in / 1 out`).

### CRITICAL: The Panel Host-Acceptance Handshake
Discovered and verified by `open-mpc/mpc-custom-apps` on Gen 2 hardware:
When `acvs` stops, the front-panel MCU remains bound to Akai's last session for ~9 seconds. If you start reading Q-Links or sending LED updates before completing the SysEx handshake, **Q-Links send absolute values (`0..127`) instead of relative deltas and LEDs stay out of sync**.

**Required Handshake Protocol (Model ID `0x00` for MPC One G2):**
1. **Send Heartbeat SysEx** on the panel port every 1 second until accepted, then every 3 seconds to keep the session alive:
   ```
   F0 47 00 <MODEL_ID> 52 00 04 <c1> <c2> <c3> <c4> F7
   ```
   - Manufacturer ID: `47` (Akai)
   - Device ID: `00`
   - `<MODEL_ID>`: **`0x00`** for MPC One (Gen 2) *(confirm by capturing stock `acvs` traffic or inspecting `amidi` reply!)*
   - Command: `52` (heartbeat), length `00 04`, 4 arbitrary challenge bytes `c1..c4` (7-bit values `0x00..0x7F`).
2. **Wait for Panel Reply:**
   ```
   F0 47 7F <MODEL_ID> 53 00 05 <c1> <c2> <c3> <c4> <S> F7
   ```
   - `S = 0x00`: Still bound to previous host (`acvs`). Keep polling (~9 s timeout).
   - `S = 0x02`: **Newly accepted!** Send initialization SysEx + full LED state refresh.
   - `S = 0x01`: Session still active/owned by your OS.
3. **Send LED Updates & Read Controls** only after `S = 2` (or `S = 1`).

> **Pro Tip (Zero-Guesswork Verification):** On your MPC One G2 in Developer Mode, capture the exact startup SysEx bytes that stock `acvs` sends to the panel (`LD_PRELOAD` wrapper on `snd_rawmidi_write`/`snd_rawmidi_read`, as documented in `open-mpc/mpc-custom-apps/docs/lessons.md`). Save that 15-message startup sequence and replay it upon receiving `S = 2`.

### MPC One (Gen 2) MIDI Map Quick Reference
Full machine-readable map is saved locally at [`extracted-sources/sdk-reference/controller-mode-midi/mpc-one-gen-2.json`](../extracted-sources/sdk-reference/controller-mode-midi/mpc-one-gen-2.json) and human-readable table at [`mpc-one-gen-2.md`](../extracted-sources/sdk-reference/controller-mode-midi/mpc-one-gen-2.md).

#### 16 RGB Pads (Channel 10 Note On/Off + Polyphonic Aftertouch)
| Row | Col 1 | Col 2 | Col 3 | Col 4 |
| --- | --- | --- | --- | --- |
| **Row 4 (Top)** | Pad 13: `0x31` | Pad 14: `0x37` | Pad 15: `0x33` | Pad 16: `0x35` |
| **Row 3** | Pad 9: `0x30` | Pad 10: `0x2F` | Pad 11: `0x2D` | Pad 12: `0x2B` |
| **Row 2** | Pad 5: `0x28` | Pad 6: `0x26` | Pad 7: `0x2E` | Pad 8: `0x2C` |
| **Row 1 (Bottom)** | Pad 1: `0x25` | Pad 2: `0x24` | Pad 3: `0x2A` | Pad 4: `0x52` |

- **Pad RGB LEDs:** Controlled via Akai Pad Colour SysEx (pad RGB ID = `pad_number - 1`, i.e., `0x00..0x0F`). See [`pads.md`](../extracted-sources/sdk-reference/controller-mode-midi/pads.md).

#### Q-Link Knobs & Data Wheel (Channel 1)
- **4 Q-Link Knobs (Turn):** CC `0x10` – `0x13` (relative 2's complement: `0x01..0x3F` CW, `0x7F..0x40` CCW; note that MPC numbers the column top-to-bottom in reverse: CC `0x13` = Q-Link 1, CC `0x10` = Q-Link 4).
- **4 Q-Link Knobs (Capacitive Touch):** Channel 1 Notes `0x54` – `0x57` (`0x57` = Q-Link 1, `0x54` = Q-Link 4).
- **Data Wheel (Turn):** CC `0x64` (relative).
- **Data Wheel (Press):** Channel 1 Note `0x3A` / `0x6F`.

#### Key Panel Buttons & LEDs (Channel 1)
Buttons send **Note On/Off** on Channel 1; LEDs are controlled by **Control Change (CC)** on Channel 1 (see [`buttons-and-leds.md`](../extracted-sources/sdk-reference/controller-mode-midi/buttons-and-leds.md) for LED brightness/color values):

| Control | Note (In) | LED CC (Out) |
| --- | --- | --- |
| `main` | `0x29` | `0x29` |
| `menu` | `0x34` | `0x34` |
| `browse` (Load) | `0x32` | `0x32` |
| `shift` | `0x31` | `0x31` |
| `undo` | `0x7B` | `0x7B` |
| `erase` | `0x09` | `0x09` |
| `sample_edit` | `0x02` | `0x02` |
| `program_edit` | `0x06` | `0x06` |
| `arrange` | `0x0C` | `0x0C` |
| `grid` | `0x7D` | `0x7D` |
| `timing_correct` | `0x43` | `0x43` |
| `tap_tempo` | `0x35` | `0x35` |
| `qlink_bank` | `0x00` | `0x00` |
| `pad_bank_a..d` | `0x23..0x26` | `0x23..0x26` |
| `full_level` / `16_level` | `0x27` / `0x28` | `0x27` / `0x28` |
| `note_repeat` | `0x0B` | `0x0B` |
| `rec` / `overdub` / `stop` / `play` / `play_start` | See `mpc-one-gen-2.json` | See `mpc-one-gen-2.json` |
