# Protocol overview

Every model uses the same message conventions. Only the note and CC numbers differ between models;
they are in [maps/](maps/README.md).

Channels in this folder are numbered 1–16. In status bytes the channel nibble is one less, so
channel 1 is `x0` (for example `90`, `B0`) and channel 10 is `x9`.

## Channels

| Channel | Status nibble | Carries |
| --- | --- | --- |
| 1 | `0` | Buttons (notes), button LEDs (CC), knobs, wheel, touch strip and crossfader (CC). Also all SysEx. |
| 2 | `1` | Extra LEDs on MPC XL (step sequencer mode lights, touch strip rate lights) |
| 10 | `9` | Pads: notes and polyphonic pressure |
| 11 | `A` | Four-zone pads in zone mode ([pads.md](pads.md#four-zone-pads)) |
| 16 | `F` | Keybed of MPC Key models: an ordinary MIDI keyboard |

## Message directions

| Direction | Messages |
| --- | --- |
| Device → computer | Note On / Note Off for buttons and pads, polyphonic pressure (`An`) for pads, CC for knobs, wheel, touch strip and crossfader |
| Computer → device | CC for button LEDs, SysEx for pad and RGB button colours and for OLED drawing |

The MPC software sets every LED itself; a host should do the same.

> **TODO:** whether any model lights a button by itself when it is pressed.

## Note On and Note Off

- **Press**: Note On with velocity 1–127. For pads the velocity is the strike velocity; for
  buttons the MPC software ignores it.
- **Release**: Note Off, or Note On with velocity 0. Accept both.

## SysEx

All SysEx messages to the device share one header:

```
F0 47 7F <model ID> <message ID> <length MSB> <length LSB> <data…> F7
```

| Byte | Value |
| --- | --- |
| `47` | Akai manufacturer ID |
| `7F` | Device ID (broadcast) |
| model ID | The model's ID, below |
| message ID | Which message, for example `65` for pad colour |
| length | Number of data bytes after the header, not counting `F7`, as two 7-bit bytes: MSB = bits 13–7, LSB = bits 6–0 |

Message IDs used in this folder:

| ID | Message | Page |
| --- | --- | --- |
| `0A` | Fill display | [oled-displays.md](oled-displays.md) |
| `0B` | Send packed display data | [oled-displays.md](oled-displays.md) |
| `0C` | Send unpacked display data | [oled-displays.md](oled-displays.md) |
| `65` | RGB light colour (pads and RGB buttons) | [pads.md](pads.md#pad-colour) |
| `6C` | Write device parameter (pad mode) | [pads.md](pads.md#four-zone-pads) |

## Model IDs

| Model | Model ID |
| --- | --- |
| MPC X, MPC X SE | `3A` |
| MPC Live | `3B` |
| MPC Touch | `37` |
| MPC Live II | `47` |
| MPC Live III | `58` |
| MPC XL | `5A` |
| MPC One | `46` |
| MPC One+ | `56` |
| MPC One (Gen 2) | `00` |
| MPC Studio mk II | `4A` |
| MPC Key 61 | `4B` |
| MPC Key 37 | `57` |
| MPC Key 37 (Gen 2) | `01` |
| Force | `40` |
| MPC Renaissance (legacy) | `7F` |
| MPC Studio (legacy) | `13` |
| MPC Element (legacy) | `21` |
| MPC Studio Black (legacy) | `3D` |

These are the same IDs as in the Controller Mode
[models table](../../controller-mode/docs/models.md).

## Ports

How each model's MIDI device and ports are named, and which port to open, is in
[Port names](../../controller-mode/docs/control-surface.md#port-names). The ports work without
a screen connection ([details](../../controller-mode/docs/control-surface.md#midi-without-the-screen-connection)).

## Before sending

The control surface needs no setup messages for the buttons, pads, knobs and LEDs described here.

