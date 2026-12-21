# Install locations and discovery

## Where MPC looks

A *launcher location* is a folder named exactly `Launchers`. Each direct sub-folder of it is a
candidate launcher (see [launcher-format.md](launcher-format.md)).

MPC looks in these locations:

| # | Location | Notes |
| --- | --- | --- |
| 1 | `Launchers` inside MPC's user documents folder | See the table below. |
| 2 | `Launchers` in the **root** of every connected drive | Scanned for as long as the drive is connected. |

### Standalone MPC

| Location | Path |
| --- | --- |
| Documents folder | `<internal storage>/<product> Documents/Launchers`, where `<product>` is the product family name: `MPC Documents/Launchers` on MPC models, `Force Documents/Launchers` on Force |
| Internal storage | `<internal storage>/Launchers`. The internal storage is itself one of the "connected drives" (it is the drive the browser calls *User*), so its root is scanned too. |
| SD card, USB drive, other attached drive | `<drive root>/Launchers` |

Where `<internal storage>` is mounted depends on the model and its storage type (often `/data`).
Attached drives are mounted below `/media/`. A launcher should not hard-code any of these: use the working directory or `AZ0X_SCRIPT_SRCDIR` (see [launching.md](launching.md)) to find
its own folder.

The simplest way to install a launcher on a standalone MPC is to copy its folder into a
`Launchers` folder in the root of a USB drive or SD card and plug that in.

To install on internal storage, use MPC's browser to copy the launcher folder into `Launchers` on
the **User** drive, or into `MPC Documents/Launchers`. On MPC Live III and MPC XL, and on models
whose internal storage appears to a computer as an "MPC User" or "Force User" drive, you can also
copy it from a computer while the unit is in Controller Mode. With the **Network SMB File Share**
enhancement (MPC 3.11), you can also copy it over the network. Otherwise, use a USB drive or SD
card.

### Things that are not locations

- A `Launchers` folder anywhere other than the two places above (for example nested in another
  folder of a drive).
- A folder with different spelling. Use exactly `Launchers`; drives formatted with a
  case-sensitive filesystem will not match `launchers`.

A location does not have to exist. MPC does not create the `Launchers` folder; create it yourself.

## When MPC scans

MPC does not watch the folders continuously. It re-reads every location:

- when a drive is connected or removed (removal, clean or not, drops that drive's launchers);
- each time the mode menu is opened;
- when the Launchers enhancement is switched on or off.

So a launcher copied onto a drive, or edited, is picked up the next time the mode menu opens; no
restart is needed. If the list changes while the mode menu is open (a drive is pulled, say) the
launcher pages are rebuilt in place.

While the enhancement is off, nothing is scanned and there are no launchers.

Each scan re-reads every `launcher.json`, and nothing about a launcher is stored in MPC's settings.
The tile image is the exception: MPC keeps the tiles it has drawn, so a replaced or newly added
`button.png` is not shown until the launcher list itself changes (for example, the launcher is
renamed, another launcher is added or removed, or the drive is reconnected) or MPC restarts.

## Order in the mode menu

Launchers appear on their own pages **after** all of the pages of modes.

1. By location, in the order MPC came to know of the locations. Do not rely on the relative
   order of launchers from different locations (documents folder, internal storage, each drive).
2. Within a location: by the launcher **folder's** name, case-insensitively (not by `name`).

To control the order of your launchers, prefix their folder names (`01 Backup`, `02 Restore`).

If the same launch file is reached through two locations, it is listed once.

## Limits

| Limit | Value |
| --- | --- |
| Number of launchers | No limit. |
| Launchers per mode-menu page | 20 (a full page of mode tiles); further launchers flow onto further pages. |
| Nesting | Launcher folders are found one level below `Launchers` only. |
| Re-ordering | Launcher tiles are not part of the user's mode-menu layout: they cannot be dragged, re-ordered or moved onto the mode pages. |
