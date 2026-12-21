# Knobs, wheel, touch strip and crossfader

All of these send CC messages on channel 1 (status `B0`).

| Control | CC | Values | Models |
| --- | --- | --- | --- |
| Q-Link knobs 1–16 | `0x10`–`0x1F` | relative | MPC models: as many as fitted. Force: `0x10`–`0x17` |
| Q-Link 17 | `0x65` | relative | MPC XL |
| Data wheel | `0x64` | relative | all |
| Touch strip | `0x21` (MSB), `0x22` (LSB) | 14-bit absolute | MPC XL, MPC Live III, MPC Studio mk II, MPC Key 61 |
| Crossfader | `0x20` | 0–127 absolute | Force |
| Scroll wheel | `0x65` | relative | MPC Studio (legacy) |

## Relative values

Knobs and wheels send how far they moved since the last message:

| Value | Meaning |
| --- | --- |
| `01`–`40` | +1 to +64 steps |
| `41`–`7F` | −63 to −1 steps (value − 128) |

That is, a 7-bit two's-complement number. In code:

```c
int delta = (value <= 0x40) ? value : value - 0x80;
```

## Q-Link touch

Touching a Q-Link knob sends a Note On on channel 1, and letting go sends a Note Off. The touch
notes are `0x54`–`0x63` for Q-Links 1–16 on MPC models; each model's [map](maps/README.md) lists
them under `qlink_N_touch`, including Force and the MPC XL's Q-Link 17.

On models with a single column of four Q-Links (MPC Touch, MPC Live, MPC Live II, MPC Live III, MPC One
models and MPC Key models), the MPC software numbers the column in reverse: CC `0x10` and touch
note `0x54` are its Q-Link 4, and CC `0x13` and note `0x57` are its Q-Link 1.

> **TODO:** which physical knob sends CC `0x10` on these models.

## Touch strip

The touch strip sends its position as a 14-bit value in two CCs: first CC `0x21` with bits 13–7,
then CC `0x22` with bits 6–0. Act on the pair when the LSB arrives:

```c
position = (msb << 7) | lsb;     // 0 to 0x3FFF
```

The MPC software uses only the top 10 bits (it masks with `0x3FF0`). Touching the strip also
sends a button note (`touch_strip_press` in the map).

The strip's lights are [variable lights](buttons-and-leds.md#variable-lights) (`touch_strip_light_N`
in the map): 25 on MPC XL and MPC Live III, 9 on MPC Studio mk II and MPC Key 61. MPC XL also has
eight rate lights (`touch_strip_rate_*`) on channel 2.

> **TODO:** the direction of the strip (which end is 0) and whether lifting the finger sends
> anything other than the press note's release.

## Crossfader

Force's crossfader sends its position as CC `0x20`, 0 to 127. The MPC software treats 0 as fully on
the A side and 127 as fully on the B side.

> **TODO:** confirm on hardware that 0 is the left end.
