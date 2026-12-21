# Pads

## Hits and pressure

Pads play on channel 10. The note numbers are in each model's [map](maps/README.md).

| Message | Status | Meaning |
| --- | --- | --- |
| Note On, velocity 1–127 | `99` | Pad struck, with its strike velocity |
| Note Off, or Note On velocity 0 | `89` / `99` | Pad released |
| Polyphonic key pressure | `A9` | Pressure on a held pad, 1–127 |

The MPC software ignores a pressure value of 0. Channel pressure is not used.

MPC models have 16 pads (notes in the map's pad table). Force has 64 pads in an 8 × 8 grid: the
bottom row sends notes `0x36`–`0x3D` from left to right, the next row up `0x3E`–`0x45`, and so
on to `0x6E`–`0x75` for the top row.

## Pad numbering

The MPC software numbers the 16 pads of MPC models 1–16, and the map pages show pad 1 at the
bottom left, numbered left to right and then upwards.

> **TODO:** confirm on hardware that pad 1 is bottom left on every model.

## Four-zone pads

The pads of MPC XL, and of MPC Live III from firmware 1.3, have four zones and four lights each.

- **Playing**: a four-zone pad sends its ordinary pad note on channel 10, like any other pad.
- **Zones**: in zone mode the pads send on channel 11 instead. The note is the zone number,
  0–63: `pad × 4 + zone`, with `pad` 0–15 (pad 1 = 0) and zone 0 = bottom left, 1 = bottom
  right, 2 = top left, 3 = top right. Velocity, release and pressure work as above.

Zone mode is switched on with SysEx message `6C`, which writes a device parameter. The pad mode
parameter is `0F` on MPC XL and `14` on MPC Live III. Its values are 0 = classic (one pad note)
and 2 = zones; value 1 is a further pad mode not covered here.

```
F0 47 7F <model ID> 6C 00 0C 00 <parameter> 00 00 00 00 00 00 00 00 00 <mode> F7
```

The 12 data bytes are the parameter number (two 7-bit bytes), a channel field (`00 00`), and the
value as eight 4-bit nibbles, most significant first. For example, zones on MPC XL:
`F0 47 7F 5A 6C 00 0C 00 0F 00 00 00 00 00 00 00 00 00 02 F7`. As with four-zone pads in general,
MPC Live III needs firmware 1.3 or later.

> **TODO:** confirm the zone order on hardware.

## Pad colour

Pads, and the few [RGB buttons](buttons-and-leds.md#rgb-buttons), are coloured with SysEx message
`65`:

```
F0 47 7F <model ID> 65 <length MSB> <length LSB> <ID> <R> <G> <B> F7
```

- `ID` is the light's RGB ID, below.
- `R`, `G`, `B` are 0–127 each (`7F` = full).
- `length` is `00 04` for one light.

The header allows more than one `ID R G B` group in one message; the MPC software always sends
one.

> **TODO:** the maximum number of groups in one message.

The MPC software converts 8-bit colours by halving them, and scales them by its pad brightness
preference. It applies no gamma correction.

### RGB IDs

| Model | Pads | RGB ID |
| --- | --- | --- |
| MPC models with ordinary pads | Pads 1–16 | 0–15 (pad number − 1) |
| MPC XL; MPC Live III from firmware 1.3 | Pads 1–16, four lights each | `pad × 4 + light`, 0–63, with light 0 = bottom left, 1 = bottom right, 2 = top left, 3 = top right |
| Force | 8 × 8 pads | 0–63, bottom row first: bottom-left pad = 0, bottom-right = 7, top-right = 63. That is, ID = pad note − `0x36`. |

On a four-zone pad, colour all four lights to colour the whole pad.

The MPC software sets pad colours itself; it does not rely on the device lighting a pad when it
is hit.

> **TODO:** whether any model lights a pad by itself when it is hit.
