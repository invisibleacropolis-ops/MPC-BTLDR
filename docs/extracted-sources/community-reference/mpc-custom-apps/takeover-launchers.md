# Takeover launchers: what we add to Akai's Launchers

**The format is Akai's.** A *launcher* is a folder in a `Launchers` folder that adds a *tile* to the MPC *mode menu*.
Its layout, `launcher.json`, `button.png`, install locations, what a press runs and how users enable it are defined by
Akai's [mpc-sdk, `features/code/launchers`](https://github.com/inmusic-software/mpc-sdk/tree/980ef41d3d19547b367a73c7c39dd8f3e40522c0/features/code/launchers)
(pinned to commit `980ef41`, "Initial SDK version released with MPC 3.11"; MIT). Read it first, in particular
[launcher-format](https://github.com/inmusic-software/mpc-sdk/blob/980ef41d3d19547b367a73c7c39dd8f3e40522c0/features/code/launchers/docs/launcher-format.md), [launching](https://github.com/inmusic-software/mpc-sdk/blob/980ef41d3d19547b367a73c7c39dd8f3e40522c0/features/code/launchers/docs/launching.md),
[install-locations](https://github.com/inmusic-software/mpc-sdk/blob/980ef41d3d19547b367a73c7c39dd8f3e40522c0/features/code/launchers/docs/install-locations.md) and [enabling](https://github.com/inmusic-software/mpc-sdk/blob/980ef41d3d19547b367a73c7c39dd8f3e40522c0/features/code/launchers/docs/enabling.md). We do not copy it here; if it
changes, bump the pin and recheck the notes below.

This document covers only what Akai's does not: a launcher that **takes over the whole device** (a *takeover launcher*),
and what we measured on a Live III running the 3.11.0.12 preview build (not yet re-measured on the public 3.11 release).

Tags: **[measured]** seen on the device; **[ours]** a rule we add; **[assumed]** not measured yet (section 7).
Check a folder with `tools/launcher_check.py`; its tests are `tests/test_launcher_check.py`.

## 1. Terms

We use Akai's words: *launcher*, *tile*, *mode menu*, *Launchers folder*, *Enhancements* (Preferences > Enhancements).
Two kinds of launcher, by what the program does when pressed:

| Kind | What it does | Example |
| --- | --- | --- |
| **Takeover launcher** | stops MPC, owns the screen, touch, sound and panel, gives MPC back when it ends | Melodee, the Plugin Manager viewer |
| **Background launcher** | starts a service and returns; MPC keeps running | (none yet) |

Akai's docs only describe the second kind in practice (a launcher gets "no UI inside MPC and no API to MPC"). "Takeover" is our word.

## 2. Where our measurements differ from, or add to, Akai's docs

| Topic | Akai's docs | Our measurement (3.11.0.12 preview) |
| --- | --- | --- |
| `file` key | Valid fallback when neither `file32` nor `file64` is present | **Gave no tile.** Re-measure on the public build [assumed] |
| `file32` | Documented (32-bit models, Force included) | Not measured: no 32-bit device. Give `file32` and `file64` for takeover launchers [ours] |
| Tile picture | `button.png`, 70x70 intended | 70x70 and 96x96 both showed correctly |
| Scan | Each time the mode menu opens, on drive change, on enabling | Opening the page rescans; a new folder shows without restarting MPC |
| Where the page is | After the last mode page | Page 3 on a Live III with the default layout |
| Process | `systemd-run --collect ...`, independent of MPC | Own transient unit `run-<id>.service` in `system.slice`; its processes die when the script exits (default `KillMode`), so a tile that starts the app as a child and returns kills it |
| Screen | n/a | **Not shared**: MPC holds `/dev/dri/card0` and all four input devices |
| exFAT | n/a | Every file shows as executable; on ext4 our installer sets the exec bit |
| Program kinds | `.sh` via `/bin/sh`; other files run directly | Same: a `#!` script and a static aarch64 ELF both worked |
| Stopping MPC | `sync`, then `systemctl stop acvs`; never `kill` | Agrees; see section 5 for what a crash does to the enhancements |

Naming: prefer lower-case folder names without spaces for new launchers [ours] (Akai orders by folder name, so a prefix such as `01 ` also works).
Program paths stay inside the folder: no absolute path, no `..` (Akai's MPC rejects them too).

## 5. The runtime contract (takeover launchers) [ours, draft]

1. **Hand off.** `start.sh` starts the app in a separate unit (`mpc-launch start APP SECONDS`, or `systemd-run --unit=...`) and
   returns or waits. It never starts the app as a child and ends.
2. **Check before stopping MPC:** a self-test that needs no hardware; `Enhancements.Launchers` is on; free space and the app's own folders are there.
3. **Stop MPC cleanly** with `systemctl stop acvs`, never `kill -9`. A crash makes MPC's recovery switch the enhancements off,
   and the tiles vanish. [seen in the emulator on 3.11, not yet forced on hardware]
4. **Own the hardware** by the device profile: the Live III's screen is DRM `/dev/dri/card0`, connector DSI-1, portrait 800x1280
   (landscape `(x, y)` drawn at `(y, 1279 - x)`); touch is the ILI210x evdev, found by name; sound is ALSA card `III`; the panel is the
   Public and Private raw MIDI ports, with the **handshake before the start-up** (docs/lessons.md section 4).
5. **Give the display back before MPC starts.** Starting MPC while the app still holds DRM makes MPC abort at display start (three
   aborts in a row, observed 2026-12-02). The unit's order guarantees it; the app must not hold the display past its own exit.
6. **Leave on request:** MAIN on the Live III (it stands in for a wheel push), a touch corner, SIGTERM, and a time limit if one was given.
7. **Restore always:** the unit's post-stop starts `acvs`, whatever the app did. The app never has to.
8. **Keep user data out of the app folder**, so an update replaces the folder and loses nothing.
9. **Carry the remote add-in** (screen, touch and buttons over a local port) so the app can be driven from a computer.

## 6. Trust and safety [ours]

A launcher runs as root with the device's own rights; Akai's Enhancements page says launchers are not tested or supported by inMusic and to save first. Launchers listed by the Plugin
Manager are reviewed, pinned by hash, never updated silently, and labelled "stops MPC, runs as root, save first". A launcher can only
be installed after an opt-in in SETTINGS.

## 7. Open questions (for Akai; not yet asked)

1. Why did `file` give no tile in the preview build when the SDK documents it? (re-measure first)
2. Does a clean stop of MPC at any time count as clean? How long after MPC's start is a stop treated as a crash?
3. Will recovery leave External Plugin Support and Launchers alone when the crash was in a plug-in?
4. Will launchers ever get a drawing surface inside MPC?
5. May third-party takeover apps be listed, and what may be said publicly about Launchers and the recovery?

## 8. Changes

- v1 (2026-12-15): restructured around Akai's published Launchers docs (mpc-sdk `980ef41`); our duplicate format text removed, terminology aligned.
- v0 (2026-12-03): measured on the Live III, MPC 3.11.0.12 (preview build). Re-measure on the public build.
