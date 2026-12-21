# Launcher format

A launcher is a **folder**. MPC reads one file in it, `launcher.json`, to learn the launcher's
name and which file to run.

```
Launchers/                  a launcher location (see install-locations.md)
└── My Tool/                the launcher's folder; its name is not shown anywhere
    ├── launcher.json       required: the manifest
    ├── button.png          optional: the tile shown in the mode menu
    ├── launch.sh           the file to run, named by launcher.json
    └── ...                 anything else the launcher needs
```

| File | Required | Notes |
| --- | --- | --- |
| `launcher.json` | yes | Exactly this name, directly in the launcher's folder. |
| the file to run | yes | Any name, anywhere inside the launcher's folder. Named by `launcher.json`. |
| `button.png` | no | Exactly this name, directly in the launcher's folder. |

The launcher folder's own name is used only for [ordering](install-locations.md#order-in-the-mode-menu).
Launcher folders must be direct children of a `Launchers` folder; MPC does not look in nested
folders for more launchers, and a `launcher.json` placed directly in `Launchers` is ignored.

## launcher.json

A JSON document whose top level is an object.

| Key | Type | Required | Meaning |
| --- | --- | --- | --- |
| `name` | string | yes | The name shown under the tile. Leading and trailing whitespace is removed; what remains must not be empty. |
| `file` | string | see below | File to run on a standalone MPC, whether MPC is a 32-bit or 64-bit build. |
| `file32` | string | see below | File to run on a standalone MPC whose MPC application is a 32-bit build. |
| `file64` | string | see below | File to run on a standalone MPC whose MPC application is a 64-bit build. |

There are no other keys. Unrecognised keys are ignored. Key names are case-sensitive. There is no
version field, description, argument list or environment section.

Each file value is a path **relative to the launcher's folder**. Use `/` as the separator
(`"bin/run.sh"`).

A launcher must supply a file for the build of MPC that is running, or it is not shown. One
launcher folder can serve both builds.

### Which key is used

MPC picks one key for the build that is running, in this order:

| MPC build | 1st choice | 2nd choice |
| --- | --- | --- |
| 32-bit | `file32` | `file` (only if the manifest has neither `file32` nor `file64`) |
| 64-bit | `file64` | `file` (only if the manifest has neither `file32` nor `file64`) |

Rules that follow from this, each of which is deliberate:

- **The first key that is present wins, even if it is unusable.** If the chosen key's value is not
  a string, is empty, names a missing file or points outside the folder, the launcher is ignored.
  MPC does not fall back to a less specific key.
- **`file` is not a fallback for the other bitness.** A manifest with `file` and `file64` but no
  `file32` is ignored on a 32-bit build: once a launcher says which files are for which build,
  `file` is not assumed to work on the build it left out.

Worked examples (from the behaviour above):

| Manifest keys | 32-bit build | 64-bit build |
| --- | --- | --- |
| `file` | `file` | `file` |
| `file32`, `file64` | `file32` | `file64` |
| `file`, `file64` | – | `file64` |

"–" means the launcher is not shown on that build.

The build depends on the hardware, not on the product name. Which standalone models run which
build (the same `file32` / `file64` rule applies to plugins):

| Build | Models |
| --- | --- |
| 32-bit (`file32`, 32-bit ARM) | MPC X, MPC X SE, MPC Live, MPC Live II, MPC One, MPC One+, MPC Key 61, the original MPC Key 37, and Force |
| 64-bit (`file64`, 64-bit ARM) | MPC Live III, MPC XL, and the second-generation MPC One and MPC Key 37 |

The second-generation MPC One and MPC Key 37 show the same product name as the originals
but run the 64-bit build. If in doubt, use `file` with a shell script, which does not depend on the
processor, or supply both `file32` and `file64`.

### The file to run

The file chosen must satisfy all of these or the launcher is ignored:

- It exists and is a regular file.
- It is inside the launcher's folder (at any depth). A path that leaves the folder
  (`"../other.sh"`) or an absolute path is rejected.
- It is not reached through a symbolic link: neither the file itself, nor any folder between it
  and the launcher's folder, nor the launcher's folder itself, may be a symbolic link. Links are
  never followed, so a launcher can only run what is physically inside it.

How the file is run depends on its name:

| File name | Run as |
| --- | --- |
| ends `.sh` (any letter case) | A shell script, by `sh`. It does not need execute permission. Its `#!` line does not choose the interpreter. |
| anything else | An executable, run directly. It must have execute permission for MPC's user, or launching fails. |

See [launching.md](launching.md) for the exact command, working directory and environment.

### Parser tolerance

| Condition | Result |
| --- | --- |
| `launcher.json` missing | Folder ignored. |
| Not valid JSON | Folder ignored. |
| Valid JSON, but top level is not an object (e.g. an array) | Folder ignored. |
| `name` missing, not a string, or empty/whitespace only | Folder ignored. |
| No file key for this build | Folder ignored (on this build). |
| Chosen file key is not a string, or is `""` | Folder ignored. |
| Chosen file is missing, outside the folder, or reached through a symbolic link | Folder ignored. |
| Unknown extra keys | Ignored; the launcher still loads. |
| `button.png` missing or not a readable image | Launcher still loads, with a [generated tile](#tile-buttonpng). |

"Ignored" is silent: no error is shown and nothing is logged for the user. A launcher that does
not appear in the mode menu has failed one of the checks above (or the feature is not
[enabled](enabling.md)).

Write the file as UTF-8.

MPC's JSON reader is lenient in some ways and strict in others:

| In `launcher.json` | Result |
| --- | --- |
| UTF-8 byte-order mark | Accepted. |
| Comments (`//` or `/* */`) | Parse error: the launcher is ignored. |
| Trailing comma in an object or array | Accepted. |
| Duplicate key | Accepted; the last value wins. |
| Text after the closing `}` | Ignored. |

Write strict JSON anyway, so the file also works with other tools.

## Name

`name` is shown under the tile **in upper case**, centred, on at most two lines. No maximum length
is enforced. A long name may be drawn in a smaller font, but it is never squeezed horizontally; a
name that still does not fit is cut off with "…". A single word of up to 12 characters stays on one
line. Keep names short (one or two words). Nothing requires names to be unique; two launchers with
the same name both appear.

## Tile (`button.png`)

| Property | Value |
| --- | --- |
| File name | `button.png`, directly in the launcher's folder |
| Intended size | 70 × 70 pixels, the size of MPC's own mode icons |
| Larger images | Scaled down, keeping their proportions, to fit within 70 × 70 |
| Smaller images | Drawn at their own size, centred; not enlarged |
| Transparency | Supported (alpha channel) |

The tile is drawn on the mode menu's background, and on a highlight colour while pressed, so a
transparent background with a light-coloured glyph matches the built-in mode icons.

If `button.png` is missing or cannot be decoded, MPC draws a tile itself: the first character of
the name, upper-cased, in a rounded box.

MPC always treats the tile as 70 × 70.
