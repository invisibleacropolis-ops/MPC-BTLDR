# What the Mali-G610 GPU Is For (Design Decision)

**Decided 2026-12-24.** The screen does not use the GPU. The Mali is kept in reserve as an optional helper for big calculations that can
wait a moment. Nothing here has run on an MPC One (Gen 2) yet; what must be measured first is at the end.

| Job | Who does it |
| --- | --- |
| Clock, sequencer, MIDI, live voices and effects | Cortex-A76 cores |
| Drawing the GUI | One Cortex-A55 core, in software |
| Colour cycling and scrolling layers | The display controller (**VOP2**), if the tests on the unit pass; otherwise software |
| Big calculations that can be late | **Mali-G610**, optional |

The display controller and the GPU are two separate parts of the chip. The VOP2 puts finished pixels on the panel; the Mali calculates.

---

## 1. What we have

| Fact | Source |
| --- | --- |
| ARM Mali-G610, 4 cores (MP4) | Rockchip's public RK3588S specification |
| Akai's kernel builds the open driver as a module (`CONFIG_DRM_PANTHOR=m`) | [`az04_defconfig`](../extracted-sources/kernel-config-and-drivers/az04_defconfig) |
| The board supplies the GPU with power (`&gpu`, `vdd_gpu_s0`) | [`rk3588s-az04b.dtsi`](../extracted-sources/device-trees/rk3588s-az04b.dtsi) |
| It needs ARM's firmware `arm/mali/arch10.8/mali_csffw.bin`, and Mesa in user space | [architecture-overview.md](architecture-overview.md) |
| It shares the 4 GB of RAM with the CPU: no copying to a separate card | RK3588S design |

## 2. Why the GUI does not use it

- The GUI is built like on an Amiga: a fixed palette, colour cycling, sprites, and pictures drawn once. A normal frame takes about
  0.3 to 2 ms of the 33 ms available (measured on one small core of a phone, not on the MPC). The GPU has little left to save.
- It would keep another part of the chip awake, for warmth and power we do not need to spend.
- Mesa is a large non-Rust library, and the OS is Rust above a minimal Linux.

The GPU becomes interesting for graphics only for something heavy, such as real 3D or video effects.

## 3. What it can calculate for us

It is good at doing the same sum on thousands of values at once. Each job has a start-up delay that varies, and the driver makes no
real-time promises. An audio block of 128 samples at 44.1 kHz lasts 2.9 ms, so one late job would be a click.

**Good uses, in the order to try them:**

1. **Sample work in the background:** high-quality time-stretch and pitch-shift, spectrum pictures, "find sounds like this one" across
   a library. A late result does no harm.
2. **Large synth textures:** thousands of grains or partials, or physical models, rendered ahead. Our generators often know early what
   they will play.
3. **Long reverb tails:** the CPU calculates the first part of the reverb, the GPU works ahead on the rest.
4. **Stem separation:** possible, but the NPU may suit it better. Its open driver (`rocket`) is young, so check first which operations
   it supports.

**Never on the GPU:** the master clock, MIDI, sequencing, live pad hits, ordinary effects.

## 4. Rules for using it

1. **If the GPU is late or missing, the music carries on.** Every use has an answer for that: a CPU version, a simpler sound, or
   "not ready yet" on the screen.
2. **The audio thread never waits for it.** It only picks up results that are finished, without locks.
3. **It lives in a separate helper process.** MPC-SEQ is one static `musl` program, while Mesa's drivers are loaded dynamically. A
   separate process keeps that apart, and a crash in it cannot take the sequencer down.
4. **It is optional.** The OS starts and is complete without Mesa and without the firmware.

**Way in:** Vulkan compute, driven from Rust, through Mesa's PanVK driver. PanVK has been officially conformant with Vulkan 1.2 on the
Mali-G610 since [May 2025](https://www.collabora.com/news-and-blog/news-and-events/panvk-reaches-vulkan-12-conformance-on-mali-g610.html).
Other pages here say Vulkan 1.3; we found no confirmation of that, so check with `vulkaninfo` and build for 1.2. OpenCL through Mesa's
Rusticl is an alternative that is still settling
([on by default for Panfrost from Mesa 26.2](https://phoronix.com/news/Mesa-Rusticl-Panfrost-Default)).

## 5. Measure on the unit before building anything

After Stage 2 of [hardware-bringup-checklist.md](hardware-bringup-checklist.md):

- [ ] `vulkaninfo`: Vulkan version, compute queue, memory types.
- [ ] Delay of a tiny job, from sending it to having the result: typical, and the worst of 100,000.
- [ ] The same while audio plays at 128 frames: how much does it vary, and are there any xruns?
- [ ] One real job (a batch of large FFTs) against one A76 core. If the GPU does not win clearly, use the CPU.
- [ ] Temperature and clock speeds after 10 minutes of load: does the GPU's heat slow the A76 cores down?
- [ ] Memory speed: does a busy GPU slow the audio thread?
