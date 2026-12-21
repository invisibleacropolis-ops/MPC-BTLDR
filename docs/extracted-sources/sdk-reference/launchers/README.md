# Launchers

⚠️ Standalone (beta enhancement, from 3.11) · ❌ Desktop · ❌ Validator · ✅ Agent skill

A **launcher** is a folder that you put on an MPC's internal storage or on a drive, which adds a
tile to the touch screen's mode menu. Pressing the tile runs a script or executable from that
folder, in a process of its own. Launchers let third parties offer installers, utilities and
maintenance scripts that users start from the MPC's own UI rather than from a shell.

A launcher is not a mode or a plugin: it gets no UI inside MPC and no API to MPC. MPC starts it and
leaves it to get on with its job.

> [!IMPORTANT]
> **Beta enhancement.** Launchers are available in MPC 3.11 or later as a *beta enhancement* that
> the user must switch on. The format and behaviour described here may change in later releases.

## Availability

| | Supported | Available in |
| --- | --- | --- |
| MPC standalone (touch-screen MPC and Force hardware) | ✅ Yes, as a beta enhancement that the user must enable | 3.11 or later |
| MPC desktop (macOS / Windows) | ❌ No | – |

Every standalone MPC and Force model that runs MPC 3.11 has the feature (see
[MPC models](../../../docs/mpc-models.md)). Standalone products that do not use the MPC
touch-screen mode menu do not.

## Quick start

1. Make a folder with two files:

   `launcher.json`
   ```json
   {
       "name": "Hello Launcher",
       "file": "launch.sh"
   }
   ```

   `launch.sh` (POSIX shell, LF line endings)
   ```sh
   #!/bin/sh
   echo "Hello at $(date)" >> "$AZ0X_SCRIPT_SRCDIR/hello.log"
   ```

2. Copy the folder to a drive as `Launchers/<any folder name>/`, with `Launchers` in the drive's
   root, and connect the drive to the MPC. See [install locations](docs/install-locations.md) for
   the other places MPC looks.
3. On the MPC: Preferences > Enhancements > **Enable Enhancements** (accept the warning).
   **Launchers** is ticked by default.
4. Open the mode menu and go to the page after the last page of modes. Press **HELLO LAUNCHER**.
   The menu closes; `hello.log` appears in the launcher's folder.

A ready-made version, with a tile image, is in
[examples/hello-launcher/](examples/hello-launcher/).

## Contents

| Path | What it is |
| --- | --- |
| [docs/launcher-format.md](docs/launcher-format.md) | The launcher folder, `launcher.json` field by field, 32-bit and 64-bit file selection, names and tiles, parser tolerance |
| [docs/install-locations.md](docs/install-locations.md) | Where `Launchers` folders go, when MPC scans them, ordering, limits |
| [docs/launching.md](docs/launching.md) | Exactly how a launcher is run (command, arguments, environment, working directory), what MPC does meanwhile, failure behaviour |
| [docs/enabling.md](docs/enabling.md) | The Enhancements preferences that switch the feature on, and the warnings users see |
| [examples/](examples/) | Four complete launchers: a minimal one, one with separate 32-bit and 64-bit files, and two system actions (shut down, restart into the updater) |
| [skills/create-mpc-launcher/](skills/create-mpc-launcher/SKILL.md) | Task instructions for AI coding agents writing or debugging a launcher |

## Security model, in brief

- A launcher runs with the same rights as the MPC application, without a confirmation prompt, and
  is not signed, sandboxed or checked by MPC.
- MPC only ever runs a file that is physically inside the launcher's own folder: paths that leave
  the folder and symbolic links are rejected.
- The feature is off until the user enables beta enhancements.

## Next steps

- Read [launching.md](docs/launching.md) for exactly how your script is run.
- Copy one of the [examples](examples/), which include a tile image.
- Make the tile: sizes and formats are in the [UI image index](../../formats/ui-assets/docs/images.md).
