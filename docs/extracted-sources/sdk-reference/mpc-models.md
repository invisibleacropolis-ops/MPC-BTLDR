# MPC models

A reference to every hardware and software product that runs, or controls, the modern MPC software
(MPC 2 and MPC 3). Use it to decide which products an extension can target and which capabilities
you can rely on.

**How to read this document**

- Unmarked cells have been verified.
- Cells that end in `*` come from general product knowledge and have not yet been verified;
  check them against published specifications.
- "MPC 2" and "MPC 3" are the software generations described in
  [mpc-software-history.md](mpc-software-history.md).

## Contents

- [Product families](#product-families)
- [Software support by model](#software-support-by-model)
- [Hardware specifications](#hardware-specifications)
  - [Standalone MPCs](#standalone-mpcs)
  - [Controller-only MPCs](#controller-only-mpcs)
  - [Force](#force)
  - [Desktop software](#desktop-software)
- [Engine limits by platform](#engine-limits-by-platform)
- [Capability matrix for developers](#capability-matrix-for-developers)
  - [Opt-in "enhancement" preferences](#opt-in-enhancement-preferences)
- [USB identification](#usb-identification)

## Product families

| Family | Products | Runs the MPC software itself? |
| --- | --- | --- |
| Desktop software | MPC desktop application (macOS, Windows), and the same engine built as an instrument plugin | Yes, on the computer |
| Standalone MPC, generation 1 platform | MPC X, MPC X SE, MPC Live, MPC Live II, MPC One, MPC One+, MPC Key 61, MPC Key 37 | Yes, embedded Linux. Also work as controllers for the desktop software |
| Standalone MPC, generation 2 platform | MPC Live III, MPC XL, MPC One (Gen 2), MPC Key 37 (Gen 2) | Yes, embedded Linux. Also work as controllers for the desktop software |
| Controller-only MPC (current) | MPC Studio mk II | No. Control surface for the desktop software |
| Controller-only MPC (legacy) | MPC Renaissance, MPC Studio, MPC Studio Black, MPC Element, MPC Touch | No. Control surfaces for the MPC 1 and MPC 2 desktop software only |
| Force | Akai Force | Yes. Same software and platform as generation 1, built with a clip-launch workflow and its own firmware image |

The firmware update images are published per platform: one image for all generation 1 standalone
MPCs ("Gen1"), one for generation 2 ("Gen2"), and one for Force. This SDK describes version 3.11
of all three.

MPC One and MPC Key 37 each have a second-generation version, sold under the same product name
and built on the generation 2 platform. This document calls them MPC One (Gen 2) and MPC Key 37
(Gen 2); plain "MPC One" and "MPC Key 37" mean the original generation 1 products. They are the
only released products with a second hardware generation under the same name.

[↑ Back to contents](#contents)

## Software support by model

| Model | Standalone | Launched with | Standalone firmware today | Controller for MPC 2 desktop | Controller for MPC 3 desktop |
| --- | --- | --- | --- | --- | --- |
| MPC Renaissance | ❌ No | MPC 1* | n/a | ✅ Yes (through 2.15) | ❌ No |
| MPC Studio (original) | ❌ No | MPC 1* | n/a | ✅ Yes (through 2.15) | ❌ No |
| MPC Element | ❌ No | MPC 1* | n/a | ✅ Yes (through 2.15) | ❌ No |
| MPC Studio Black | ❌ No | MPC 1* | n/a | ✅ Yes (through 2.15) | ❌ No |
| MPC Touch | ❌ No | MPC 1* | n/a | ✅ Yes (through 2.15) | ❌ No |
| MPC X | ✅ Yes | MPC 2 | MPC 3 (Gen 1 firmware) | ✅ Yes | ✅ Yes |
| MPC Live | ✅ Yes | MPC 2 | MPC 3 (Gen 1 firmware) | ✅ Yes | ✅ Yes |
| MPC One | ✅ Yes | MPC 2 | MPC 3 (Gen 1 firmware) | ✅ Yes | ✅ Yes |
| MPC Live II | ✅ Yes | MPC 2 | MPC 3 (Gen 1 firmware) | ✅ Yes | ✅ Yes |
| MPC X SE | ✅ Yes | MPC 2 | MPC 3 (Gen 1 firmware) | ✅ Yes | ✅ Yes |
| MPC One+ | ✅ Yes | MPC 2 | MPC 3 (Gen 1 firmware) | ✅ Yes | ✅ Yes |
| MPC Key 61 | ✅ Yes | MPC 2 | MPC 3 (Gen 1 firmware) | ✅ Yes | ✅ Yes |
| MPC Key 37 | ✅ Yes | MPC 2 | MPC 3 (Gen 1 firmware) | ✅ Yes | ✅ Yes |
| MPC Studio mk II | ❌ No | MPC 2 | n/a | ✅ Yes | ✅ Yes |
| MPC Live III | ✅ Yes | MPC 3 | MPC 3 (Gen 2 firmware) | ❌ No* | ✅ Yes |
| MPC XL | ✅ Yes | MPC 3 | MPC 3 (Gen 2 firmware) | ❌ No* | ✅ Yes |
| MPC One (Gen 2) | ✅ Yes | MPC 3* | MPC 3 (Gen 2 firmware) | ❌ No* | ✅ Yes |
| MPC Key 37 (Gen 2) | ✅ Yes | MPC 3* | MPC 3 (Gen 2 firmware) | ❌ No* | ✅ Yes |
| Force | ✅ Yes | Force 3.0 firmware | Force 3.11 firmware | ❌ No* | ❌ No |

Notes:

- The MPC 2 desktop software accepted every MPC control surface, including the legacy
  controllers. MPC 3 (checked from 3.4 onward) accepts only the current products. Legacy
  controllers are the LCD-based units and MPC Touch, which relies on a DisplayLink screen.
- "Launched with MPC 2" matters to the software: such units get different default preferences
  from units that launched with MPC 3.

[↑ Back to contents](#contents)

## Hardware specifications

### Standalone MPCs

| | MPC X | MPC X SE | MPC Live | MPC Live II | MPC One | MPC One+ |
| --- | --- | --- | --- | --- | --- | --- |
| Platform | Gen 1 | Gen 1 | Gen 1 | Gen 1 | Gen 1 | Gen 1 |
| Touchscreen | 10.1"*, multi-touch | 10.1"*, multi-touch | 7"*, multi-touch | 7"*, multi-touch | 7"*, multi-touch | 7"*, multi-touch |
| Touch UI resolution | 1280 x 800 | 1280 x 800 | 1280 x 800 | 1280 x 800 | 1280 x 800 | 1280 x 800 |
| Pads | 16 (4 x 4), RGB | 16 (4 x 4), RGB | 16 (4 x 4), RGB | 16 (4 x 4), RGB | 16 (4 x 4), RGB | 16 (4 x 4), RGB |
| Pad position sensing | ❌ No | ❌ No | ❌ No | ❌ No | ❌ No | ❌ No |
| Q-Links | 16 (4 x 4 grid), each with an OLED display | 16 (4 x 4 grid), each with an OLED display | 4 (column), with bank button | 4 (column), with bank button | 4 (column), with bank button | 4 (column), with bank button |
| Touch strip | ❌ No | ❌ No | ❌ No | ❌ No | ❌ No | ❌ No |
| Step buttons | ❌ No | ❌ No | ❌ No | ❌ No | ❌ No | ❌ No |
| Cursor keys | ✅ Yes | ✅ Yes | ❌ No | ❌ No | ❌ No | ❌ No |
| Keybed | None | None | None | None | None | None |
| Audio inputs | 2 mic/line combo + 2 line + phono* | 2 mic/line combo + 2 line + phono* | 2 line + phono* | 2 line + phono* | 2 line* | 2 line* |
| Audio outputs | 8 line + 2 headphone* | 8 line + 2 headphone* | 6 line + headphone* | 6 line + headphone* | 2 line + headphone* | 2 line + headphone* |
| MIDI DIN | 2 in, 4 out* | 2 in, 4 out* | 2 in, 2 out* | 2 in, 2 out* | 1 in, 1 out* | 1 in, 1 out* |
| CV/gate output channels | 8 | 8 | 0 | 8 | 8 | 8 |
| USB host ports | 2 USB-A* | 2 USB-A* | 2 USB-A* | 2 USB-A* | USB-A* | USB-A* |
| USB device port | USB-B* | USB-B* | USB-B* | USB-B* | USB-B* | USB-B* |
| SD card slot | ✅ Yes* | ✅ Yes* | ✅ Yes* | ✅ Yes* | ✅ Yes | ✅ Yes |
| SATA drive bay | ✅ Yes* | ✅ Yes* | ✅ Yes* | ✅ Yes* | ❌ No* | ❌ No* |
| Internal storage | 16 GB* | 48 GB* | 16 GB* | 16 GB* | 4 GB* | 16 GB* |
| Wi-Fi | ✅ Yes | ✅ Yes | ✅ Yes | ✅ Yes | ❌ No | ✅ Yes |
| Bluetooth | ✅ Yes | ✅ Yes | ✅ Yes | ✅ Yes | ❌ No | ✅ Yes |
| Ethernet (see note) | ✅ Yes | ✅ Yes | ✅ Yes | ✅ Yes | ✅ Yes | ✅ Yes |
| Battery | ❌ No | ❌ No | ✅ Yes | ✅ Yes | ❌ No | ❌ No |
| Built-in speakers | ❌ No* | ❌ No* | ❌ No* | ✅ Yes* | ❌ No* | ❌ No* |
| Hardware level meters | Track meters | Track meters | ❌ No | ❌ No | ❌ No | ❌ No |
| Footswitch inputs | ✅ Yes | ✅ Yes | ❌ No* | ❌ No* | ❌ No* | ❌ No* |
| CPU / RAM | Quad-core ARM, 2 GB* | Quad-core ARM, 4 GB* | Quad-core ARM, 2 GB* | Quad-core ARM, 2 GB* | Quad-core ARM, 2 GB* | Quad-core ARM, 2 GB* |

| | MPC Key 61 | MPC Key 37 | MPC Live III | MPC XL |
| --- | --- | --- | --- | --- |
| Platform | Gen 1 | Gen 1 | Gen 2 | Gen 2 |
| Touchscreen | 7"*, multi-touch | 7"*, multi-touch | 6.9", multi-touch | 10.1", multi-touch |
| Touch UI resolution | 1280 x 800 | 1280 x 800 | 1280 x 800 | 1280 x 800 |
| Pads | 16 (4 x 4), RGB | 16 (4 x 4), RGB | 16 (4 x 4), RGB, 4 light zones per pad | 16 (4 x 4), RGB, 4 light zones per pad |
| Pad position sensing | ❌ No | ❌ No | ✅ Yes: X/Y position per pad ("MPCe" pads) | ✅ Yes: X/Y position per pad ("MPCe" pads) |
| Q-Links | 4 (column), with bank button | 4 (column), with bank button | 4 (column), with bank button | 16 in one row with OLED displays, plus a 17th Q-Link |
| Touch strip | ✅ Yes (9 LEDs) | ❌ No | ✅ Yes (25 LEDs) | ✅ Yes (25 LEDs) |
| Step buttons | ❌ No | ❌ No | 16, RGB | 16, RGB |
| Cursor keys | ❌ No | ❌ No | ❌ No | ✅ Yes |
| Keybed | 61 keys | 37 keys | None | None |
| Audio inputs | 2 mic/line combo* | 2 line* | 2 mic/line combo + phono (RCA); input gain and type are software controlled; built-in microphone* | 2 mic/line combo + 2 line + 2 instrument + phono (RCA); 4 input channels |
| Audio outputs | 4 line + headphone* | 2 line + headphone* | 6 line + headphone; 6 output channels | 8 line + 2 headphone (1/4" and 1/8"); 8 output channels |
| USB audio to a computer in standalone mode | ❌ No | ❌ No | ✅ Yes: 8 or 24 channels each way (preference, default 24) | ✅ Yes: 8 or 24 channels each way (preference, default 24) |
| USB MIDI to a computer in standalone mode | ❌ No | 2 in, 2 out ports | 2 in, 2 out ports, plus a Live Control port | 2 in, 2 out ports, plus a Live Control port |
| MIDI DIN | In, out, thru* | In, out* | 2 in, 2 out | 2 in, 4 out |
| CV/gate output channels | 8 | 8 | 8 | 16 |
| USB host ports | 2 USB-A* | USB-A* | 2 USB-A | 3 USB-A |
| USB Type-C | ❌ No | ❌ No | ✅ Yes | ✅ Yes |
| SD card slot | ✅ Yes* | ✅ Yes | ✅ Yes | ✅ Yes |
| Internal drive | SATA bay* | None* | SATA bay; SATA and NVMe drives are both passed to the computer in controller mode | SATA bay; SATA and NVMe drives are both passed to the computer in controller mode |
| Internal storage | 32 GB* | 32 GB* | 128 GB | 256 GB (NVMe) |
| Wi-Fi | ✅ Yes | ✅ Yes | ✅ Yes | ✅ Yes |
| Bluetooth | ✅ Yes | ✅ Yes | ✅ Yes | ✅ Yes |
| Ethernet (see note) | ✅ Yes | ✅ Yes | ✅ Yes | ✅ Yes |
| Battery | ❌ No | ❌ No | ✅ Yes (up to 3 hours in typical use) | ❌ No |
| Built-in speakers | ❌ No* | ❌ No* | ✅ Yes* | ❌ No |
| Hardware level meters | ❌ No | ❌ No | ❌ No | Track, input and output meters |
| Footswitch inputs | ✅ Yes* | ✅ Yes* | ❌ No | ✅ Yes (2) |
| CPU / RAM | Quad-core ARM, 4 GB* | Quad-core ARM, 2 GB* | 8-core ARM, 8 GB | 8-core ARM, 16 GB |

| | MPC One (Gen 2) | MPC Key 37 (Gen 2) |
| --- | --- | --- |
| Platform | Gen 2 | Gen 2 |
| Touchscreen | 7", touch | 7", touch |
| Touch UI resolution | 1280 x 800 | 1280 x 800 |
| Pads | 16 (4 x 4), RGB, velocity and pressure | 16 (4 x 4), RGB, velocity and pressure |
| Q-Links | 4 (column), with bank button | 4 (column), with bank button |
| Keybed | None | 37 synth-action keys with aftertouch; pitch and modulation wheels |
| Touch strip | ❌ No | ❌ No |
| Audio inputs | 2 line (1/4" TRS) | 2 line (1/4" TRS) |
| Audio outputs | 2 line + headphone (1/8") | 2 line + headphone |
| USB audio to a computer in standalone mode | ✅ Yes | ✅ Yes |
| USB MIDI to a computer in standalone mode | 2 in, 2 out ports, plus a Live Control port | 2 in, 2 out ports, plus a Live Control port |
| MIDI DIN | 1 in, 1 out | 1 in, 1 out |
| USB ports | USB-A and USB-C | USB-A (host) and USB-C (host or device), both USB 3.0 |
| CV/gate output channels | 8 (4 TRS jacks) | 8 (4 TRS jacks) |
| SD card slot | ✅ Yes | ✅ Yes |
| SD card passed to the computer in controller mode | ✅ Yes | ✅ Yes |
| Internal drive passed to the computer in controller mode | ❌ No | ❌ No |
| Internal storage | 64 GB | 64 GB |
| Wi-Fi | ✅ Yes | ✅ Yes |
| Bluetooth | ✅ Yes | ✅ Yes |
| Ethernet (see note) | ✅ Yes | ✅ Yes |
| Battery | ❌ No | ❌ No |
| Hardware level meters | ❌ No | ❌ No |
| Footswitch inputs | ❌ No | Sustain, footswitch and expression pedal inputs |
| Controller-mode USB product string | `MPC One` | `MPC Key 37` |
| CPU / RAM | 8-core ARM, 4 GB | 8-core ARM, 4 GB |

USB audio on both models is 8 or 24 channels each way (a preference, default 24). Neither model has
pad position sensing, a touch strip, step-sequencer buttons, cursor keys, a battery, hardware meters or
OLED displays.

Notes:

- **Touch UI resolution** is the size the touch interface is drawn at on every standalone MPC,
  and the size of the touch interface shown inside the desktop software. Up to 10 simultaneous
  touch points are supported.
- **Ethernet** means the software supports a wired network connection. On some models this needs
  a USB Ethernet adapter rather than a built-in socket*.
- **CV/gate output channels** counts individual outputs. Models that use TRS jacks carry two
  channels per jack*. The software always lists CV 1-16 and marks the channels the connected
  hardware lacks as unavailable.
- **MPCe pads** on MPC Live III need control-surface firmware 1.3 or later for position sensing
  and per-zone lighting. Each pad can be split into four quadrants, which gives an 8 x 8 mode
  with 64 playable pads (MPC 3.10).
- **MPC Live III and MPC XL** present their control surface and their USB MIDI ports to a
  connected computer at the same time while in standalone mode.

### Controller-only MPCs

| | MPC Studio mk II | MPC Touch | MPC Renaissance | MPC Studio / Studio Black | MPC Element |
| --- | --- | --- | --- | --- | --- |
| Status | Current | Legacy | Legacy | Legacy | Legacy |
| Display | Small colour LCD, not touch | 7"* multi-touch (DisplayLink), 1280 x 800 | Monochrome LCD, 360 x 96* | Monochrome LCD, 360 x 96* | None* |
| Pads | 16 (4 x 4), RGB* | 16 (4 x 4), RGB | 16 (4 x 4), red/green only (8 levels each) | 16 (4 x 4), red/green only* | 16 (4 x 4), colour not verified |
| Q-Links | 1 | 4 (column), with bank button | 16 (4 x 4 grid) | 4 (column) | None |
| Touch strip | ✅ Yes (9 LEDs) | ❌ No | ❌ No | ❌ No | ❌ No |
| Cursor keys | ❌ No | ❌ No | ✅ Yes | ✅ Yes | ❌ No |
| Audio I/O | None* | 2 in, 2 out* | 2 mic/line combo + phono in, 4 line out, S/PDIF, headphone* | None* | None* |
| MIDI | In, out (3.5 mm adapters)* | In, out (3.5 mm adapters)* | 2 in, 4 out* | In, out (adapters)* | In, out (adapters)* |
| CV/gate | None | None | None | None | None |
| Connection | USB, bus powered* | USB plus power supply* | USB plus power supply, 2-port USB hub* | USB, bus powered* | USB, bus powered* |
| Footswitch inputs | ❌ No* | ❌ No* | ✅ Yes | ❌ No* | ❌ No* |
| Vintage emulation LEDs | ❌ No | ❌ No | ✅ Yes | ❌ No | ❌ No |
| Supported by MPC 2 desktop | ✅ Yes | ✅ Yes | ✅ Yes | ✅ Yes | ✅ Yes |
| Supported by MPC 3 desktop | ✅ Yes | ❌ No | ❌ No | ❌ No | ❌ No |

### Force

| | Force |
| --- | --- |
| Platform | Generation 1 hardware platform, own firmware image |
| Touchscreen | 7"*, multi-touch, 1280 x 800 |
| Pads | 64 (8 x 8), RGB |
| Q-Links | 8 knobs in one row, with OLED displays |
| Cursor keys | ✅ Yes |
| Dedicated clip buttons | ✅ Yes (launch, stop, track select and assign rows) |
| Audio I/O | 2 mic/line combo in, 4 line out, headphone* |
| MIDI DIN | In, out, thru* |
| CV/gate output channels | 4 |
| USB | 2 USB-A host, USB-B device* |
| Storage | SD card slot*, SATA drive bay*, 16 GB internal* |
| Wi-Fi / Bluetooth / Ethernet | ✅ Yes / Yes / Yes |
| Battery | ❌ No |
| CPU / RAM | Quad-core ARM, 2 GB* |

### Desktop software

| | MPC desktop (MPC 3) |
| --- | --- |
| Platforms | macOS and Windows (64-bit) |
| Forms | Standalone application, and an instrument plugin named "MPC 3" |
| Plugin formats provided | VST2, VST3, AAX; Audio Unit on macOS |
| Third-party plugin hosting | VST2 and VST3; Audio Unit on macOS |
| User interface | Desktop window, plus the same 1280 x 800 touch interface that the hardware shows |
| Audio inputs | 16 stereo pairs as an application; 1 stereo pair as a plugin |
| Audio outputs | 16 stereo pairs |
| MIDI | Any ports the operating system provides. Per-port input routing is not available when running as a plugin |
| Controllers | Every current MPC (see the support table above) |

[↑ Back to contents](#contents)

## Engine limits by platform

These are fixed limits of the MPC 3 application on each platform.

| Limit | Desktop | Gen 1 standalone and Force | Gen 2 standalone |
| --- | --- | --- | --- |
| Tracks per project (all types) | 128 | 128 | 128 |
| Audio tracks | 128 | 8 | 16 |
| Plugin tracks | 128 | 8 | 32 |
| Return (send) buses | 4 | 4 | 4 |
| Submixes | 8 | 8 | 8 |
| Stereo outputs in the mixer | 16 | 16 | 16 |
| Voices per track | 64 | 32 | 128 |
| Voices in total | 128 | 64 | 256 |
| Disk-streaming voices | 128 | 8 | 256 |
| Stem separation engine | Higher-quality engine | Efficient engine | Higher-quality engine |
| Default time-stretch quality | Standard | Performance-oriented | Standard |
| Third-party plugins | VST2, VST3, AU (macOS) | None, except opt-in VST2 (see below) | None, except opt-in VST2 (see below) |

Some plugin instruments and effects have their own instance caps on standalone hardware, and these
are far lower on generation 1 than on generation 2. MPC 3.10.1 added opt-in preferences that lift
the per-type track caps ("Unlimited tracks") and the instance caps ("Unlimited plugin instances").
The 128-track total still applies.

[↑ Back to contents](#contents)

## Capability matrix for developers

"All standalone" means every model in the standalone tables above, plus Force unless stated.

| Capability | Desktop | Gen 1 standalone | Gen 2 standalone | Force | Notes |
| --- | --- | --- | --- | --- | --- |
| Touch interface (1280 x 800) | ✅ Yes | ✅ Yes | ✅ Yes | ✅ Yes | |
| Desktop window interface | ✅ Yes | ❌ No | ❌ No | ❌ No | |
| Controller mode (unit drives the desktop software) | n/a | ✅ Yes | ✅ Yes | ❌ No | |
| Wi-Fi and Bluetooth | n/a | ✅ Yes, except MPC One | ✅ Yes | ✅ Yes | |
| Wired network | n/a | ✅ Yes | ✅ Yes | ✅ Yes | See Ethernet note |
| Network MIDI | ❌ No | ✅ Yes | ✅ Yes | ✅ Yes | |
| CV/gate outputs | Through a connected MPC | All except MPC Live | ✅ Yes | ✅ Yes | See per-model channel counts |
| Ableton Live control mode | ❌ No | MPC X, X SE, Live, Live II, One, One+ | ✅ Yes | ✅ Yes | Not on MPC Key 61 or MPC Key 37 (generation 1) |
| Ableton Live control over the unit's own USB MIDI ports | ❌ No | ❌ No | ✅ Yes | ❌ No | |
| Ableton Live Set export | ✅ Yes (application only) | ✅ Yes | ✅ Yes | ✅ Yes | |
| Ableton Live Set import | ✅ Yes | ✅ Yes | ✅ Yes | ✅ Yes | |
| Clip Matrix | ✅ Yes | ✅ Yes | ✅ Yes | ✅ Yes | Optional on MPC, shown by a preference |
| Arrange view | ✅ Yes | ✅ Yes | ✅ Yes | ✅ Yes | |
| Stem separation | ✅ Yes | ✅ Yes | ✅ Yes | ✅ Yes | |
| Built-in Splice integration | ❌ No | ✅ Yes | ✅ Yes | ✅ Yes | |
| Expansions found on attached drives | ✅ Yes | ✅ Yes | ✅ Yes | ✅ Yes | Desktop from 3.10 |
| Expansion export | ✅ Yes | ❌ No | ❌ No | ❌ No | |
| Scripted MIDI controller support | ✅ Yes | ✅ Yes | ✅ Yes | ✅ Yes | Released in 3.10 |
| Format drive, screenshots, online firmware update | ❌ No | ✅ Yes | ✅ Yes | ✅ Yes | |
| USB audio and MIDI to a computer while standalone | n/a | MIDI only, MPC Key 37 only | ✅ Yes | ❌ No | |
| Pad X/Y position (MPCe) | With MPC Live III or XL connected | ❌ No | MPC Live III, MPC XL | ❌ No | Not on MPC One (Gen 2) or MPC Key 37 (Gen 2) |
| Hardware step-sequencer buttons | With MPC Live III or XL connected | ❌ No | MPC Live III, MPC XL | ❌ No | Not on MPC One (Gen 2) or MPC Key 37 (Gen 2) |
| Third-party plugin hosting | VST2, VST3, AU | Opt-in VST2 only | Opt-in VST2 only | Opt-in VST2 only | See below |

### Opt-in "enhancement" preferences

MPC 3.10.1 introduced a set of unsupported, opt-in preferences on standalone hardware. They are the
main extension points on a standalone unit.

| Enhancement | Desktop | Standalone MPC and Force | In release |
| --- | --- | --- | --- |
| VST2 plugin support (external VST2 plugins loaded from a "VST2 Plugins" folder) | Built-in hosting; see history | ✅ Yes | Standalone 3.10.1, desktop 3.10.2 |
| Developer panel (shell and kernel log on the touchscreen) | ❌ No | ✅ Yes | 3.10.1 |
| Remote screen (share the touchscreen over the network) | ❌ No | ✅ Yes | 3.10.1 |
| Mouse pointer | ❌ No | ✅ Yes | 3.10.1 |
| Screenshots | ❌ No | ✅ Yes | 3.10.1 |
| Advanced audio settings (buffer size, latency adjust) | ❌ No | ✅ Yes | 3.10.1 |
| Unlimited plugin instances | ❌ No | ✅ Yes | 3.10.1 |
| Unlimited tracks | ❌ No | ✅ Yes | 3.10.1 |
| Launchers (run a script or program from the mode menu) | ❌ No | ✅ Yes | 3.11 |
| Allow unverified controller scripts | Not needed: desktop does not verify scripts | ✅ Yes | 3.11 |
| Network SMB File Share (share internal storage and attached drives with computers on the network) | ❌ No | ✅ Yes | 3.11 |

[↑ Back to contents](#contents)

## USB identification

All MPC and Force hardware uses the USB vendor ID `0x09E8` (Akai Professional). Each model has a
one-byte model ID, and a unit exposes several USB functions whose product IDs are the model ID plus
a fixed offset:

| USB function | Product ID offset |
| --- | --- |
| Control surface | `0x0000` |
| Controller-mode screen and forwarded control surface | `0x1000` |
| Sound card, and USB MIDI in standalone mode | `0x2000` |
| Sound card firmware update (DFU) | `0x3000` |
| Updater | `0x4000` |
| USB 2 hub | `0x5000` |
| USB 3 hub | `0x6000` |
| SD card reader | `0x7000` |

On MPC One, MPC One+, MPC Key 61, MPC Key 37, MPC Live III, MPC XL, MPC One (Gen 2) and MPC Key 37
(Gen 2), a computer in controller mode sees the control surface at the `0x1000` offset rather than `0x0000`.

| Model | Model ID |
| --- | --- |
| MPC Renaissance | `0x7F` |
| MPC Studio (original) | `0x13` |
| MPC Element | `0x21` |
| MPC Touch | `0x37` |
| MPC Studio Black | `0x3D` |
| MPC X, MPC X SE | `0x3A` |
| MPC Live | `0x3B` |
| MPC One | `0x46` |
| MPC One+ | `0x56` |
| MPC Live II | `0x47` |
| MPC Key 61 | `0x4B` |
| MPC Key 37 | `0x57` |
| MPC Studio mk II | `0x4A` |
| MPC Live III | `0x58` |
| MPC XL | `0x5A` |
| MPC One (Gen 2) | `0x00` |
| MPC Key 37 (Gen 2) | `0x01` |
| Force | `0x40` |

MPC X and MPC X SE share a model ID. The same IDs identify each model in the control-surface MIDI
SysEx; see [Controller Mode MIDI](../features/protocols/controller-mode-midi/docs/maps/README.md).
