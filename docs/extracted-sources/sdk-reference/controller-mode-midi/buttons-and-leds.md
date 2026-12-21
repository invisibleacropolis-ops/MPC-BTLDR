# Buttons and LEDs

## Buttons

Each button sends a Note On when pressed and a Note Off (or Note On velocity 0) when released, on
channel 1. The note numbers are in each model's [map](maps/README.md). No button sends a CC.

Some notes are touch sensors rather than buttons:

- Q-Link touch: a note when a knob is touched and released (see
  [knobs-and-strips.md](knobs-and-strips.md)).
- Touch strip press, on models with a touch strip.
- On Force, the note listed as `keypad_enter` is the data wheel's touch sensor.

Footswitches plugged into the control surface arrive as buttons (`footswitch_1`, `footswitch_2`).

The maps name each button by the function the MPC software gives it, not by its printed label.
Their shared tables include buttons a model may not have; a missing button never sends its note.

> **TODO:** the printed panel labels, and which shared map entries each model actually has.

## Setting an LED

Send a CC on the LED's channel, with the LED's CC number from the map as the controller number:

```
B0 <LED CC> <value>      channel 1
B1 <LED CC> <value>      channel 2 (MPC XL extra LEDs only)
```

What the value means depends on the kind of LED fitted. Most LEDs on current models are one or
two colours with a dim ("half-bright") state; the dim state is how the MPC software shows a button
that is available but not active.

### Values that work on every model

| To show | Send |
| --- | --- |
| Off | `00` |
| On (first colour) | `03` |

For more, use the table for the LED's kind below.

### Single and two-colour LEDs with a dim state

Used for almost every LED on MPC Touch, MPC Live, MPC Live II, MPC Live III, MPC XL, MPC One,
MPC One+, MPC One (Gen 2), MPC Studio mk II and the MPC Key models, and for every LED on Force.

| Value | Shows |
| --- | --- |
| `00` | Off |
| `01` | First colour, dim |
| `02` | Second colour, dim |
| `03` | First colour, full |
| `04` | Second colour, full |

A single-colour LED uses `00`, `01` and `03`. The MPC software shows a button that is "off" as
dim (`01`) on these models, except the transport LEDs on MPC One models and MPC XL, which it turns
fully off.

Exceptions on these models, which have no dim state:

- Q-Link bank lights, octave lights (MPC Key) and touch strip lights. These are
  [variable lights](#variable-lights).

### LEDs without a dim state

Used for most LEDs on MPC X and MPC X SE. The LEDs that do have a dim state on MPC X are: F-key,
Menu, Browser, Step Sequencer, Sampler, XYFX, Pad Perform, Record Arm, Read/Write, Mute and Solo
(control IDs `f_key`, `menu`, `browse`, `step_seq`, `sampler`, `xyfx`, `pad_perform`,
`record_arm`, `automation_read_write`, `mute`, `solo`), which use the table above.

| Value | Single-colour LED | Two-colour LED |
| --- | --- | --- |
| `00` | Off | Off |
| `03` | On | First colour |
| `04` | — | Second colour |

The colours themselves depend on the model; see [below](#which-leds-have-two-colours).

### Which LEDs have two colours

The MPC software drives these buttons as two-colour (or, on MPC XL and MPC Live III, two-LED):

`menu`, `sampler`, `main`, `program_edit`, `program_mix`, `sequence_edit`, `sample_edit`,
`song`, `step_seq`, `next_seq`, `track_mute`, `pad_assign`, `full_level`, `sixteen_levels`,
`browse`, `undo`, `copy`, `pad_mixer`, `channel_mixer`, `xyfx`, `pad_perform`, `tap_tempo`,
`timing_correct`, `mix`, `mute_mode`, `pad_mute`, `track_select`, `program_select`,
`sample_select`, `sample_start`, `sample_end`, `tune`, `quantize`, `zoom`, `touch_strip_mode`,
`arp`, `arp_latch`, `chord`, `automation`, `metronome`, `touch_fx`, `grid`,
`keyboard_control`, `save`, and `sounds` where it is not an [RGB button](#rgb-buttons).

All other button LEDs are single colour. A model may fit a single-colour LED where the software
expects two colours; it then ignores the second colour.

> **TODO:** the actual colours of each two-colour LED, per model.

### Two-LED buttons (MPC XL, MPC Live III)

On MPC XL and MPC Live III, the buttons in the list above hold two separate single-colour LEDs
instead of one two-colour LED. One value sets both:

```
value = first + 3 × second        each LED: 0 = off, 1 = dim, 2 = full
```

So `00` is both off, `04` both dim, `02` first full, `06` second full, `08` both full. The MPC
software shows "off" as both dim (`04`).

Exceptions, which use the [dim-state table](#single-and-two-colour-leds-with-a-dim-state):

| Model | Buttons | LED |
| --- | --- | --- |
| MPC Live III | `tap_tempo`, `record_to_arrange` | dim-state table |
| MPC Live III | `menu` | single colour (`03` on, `01` dim) |
| MPC XL | `record_arm`, `mute`, `solo` | single colour (`03` on, `01` dim) |
| MPC XL | `automation` | [three LEDs](#three-led-button-mpc-xl-automation) |

Also two-LED: `arrange` (MPC XL and MPC Live III); `loop` and the step sequencer `set`,
`previous` and `next` buttons (MPC XL).

The MPC software uses the first LED for the button's main function and the second for its Shift
function. For example, Program Edit lights its first LED in Program Edit mode and its second in the
mode Shift + Program Edit opens. It treats the first as the upper LED.

> **TODO:** confirm on hardware that the first LED is the upper one on each button.

### Three-LED button (MPC XL Automation)

The MPC XL `automation` button has three LEDs. One value sets all three:

```
value = a + 3 × b + 9 × c         each LED: 0 = off, 1 = dim, 2 = full
```

The MPC software uses `a` for automation Read, `b` for automation Write, and `c` for the erase
automation indicator (full while the erase automation window is open, otherwise dim).

> **TODO:** where each of the three LEDs sits on the button.

### Variable lights

Q-Link bank lights, the octave lights of MPC Key models and the touch strip lights take a
brightness from `00` (off) to `7F` (full).

### Meters

Level meters are LED bars. Each meter has two lights in the map, `…_low` and `…_high`, and the
value is a bitmap of lit segments, not a level. Bit *n* lights segment *n*, counting from the bottom.
The MPC software lights a segment when the signal is above its threshold, and the clip segment above
−0.1 dBFS.

| Model | Meters | Segment thresholds (dBFS), bottom first | Clip | `…_low` value | `…_high` value |
| --- | --- | --- | --- | --- | --- |
| MPC X | `vu_*` | −60, −48, −42, −36, −30, −24, −18, −12, −9, −6, −3, −1 (bits 0–11) | bit 13 | bits 0–6 | bits 7–13, shifted down 7 |
| MPC XL | `vu_*`, `main_output_meter_*`, `audio_in_1_meter_*`, `audio_in_2_meter_*`, `audio_in_3_4_meter_*`, `usb_in_meter_*` | −50, −30, −20, −12, −6, −3, −1 (bits 0–6) | bit 7 | bits 0–3 | bits 4–7, shifted down 4 |

Bit 12 is unused on MPC X. For example, on MPC XL a signal at −10 dBFS lights four segments: bitmap
`0x0F`, so `…_low` = `0F` and `…_high` = `00`.

## RGB buttons

A few buttons have RGB lights and are coloured with the same SysEx as the pads
([pads.md](pads.md#pad-colour)) rather than a CC:

| Model | Buttons | RGB IDs |
| --- | --- | --- |
| MPC XL | Step buttons 1–16 | 64–79 |
| MPC XL | `sounds` | 80 (`0x50`) |
| MPC Live III | Step buttons 1–16 | 64–79 with four-zone pads (firmware 1.3 and later), otherwise 16–31 |
| MPC Key 61, MPC Key 37, MPC Key 37 (Gen 2) | `sounds` | 16 |
| Force | Track assign 1–8 | 64–71 |
| Force | Track select 1–8 | 72–79 |
