# On the unit

What only the MPC itself can tell, in the order to do it. Nothing here has been done yet. Results go into the last column, with date and generation.

**You need** an MPC One G2 with MPC OS 3.11 or later and Launchers enabled, an SD card (FAT32), a USB-C cable, a computer with `wb`.

**The card.** `image/build.sh` makes `out/card/Launchers` (WSL2 or Linux, with `rustup target add aarch64-unknown-linux-musl` and `e2fsprogs`). Copy the folder
`Launchers` to the top of the card. Nothing on the card is erased, and nothing is written to the unit's internal storage.

**Going back.** MPC OS comes back when PROTOSS ends, crashes or cannot start, and after 10 minutes in any case (`TRIAL_SECONDS` in `protoss.conf`). If the screen
stays dark: hold the power button to switch off, take the card out, switch on.
The screen *is* dark while PROTOSS runs: there is no page module yet.

| # | What | How | Passed if | Result |
|---|---|---|---|---|
| 1 | Start and return, without the workbench | Tile *PROTOSS*, wait 10 minutes | MPC OS comes back by itself; `start.log` and `device.log` are on the card, without "priority" or "keeping memory" errors | |
| 2 | The write guard | Checked at every start, without writing anything: PROTOSS does not start without it | `start.log` says "writing is refused, as it should be" | |
| 3 | The cable | Tile *PROTOSS Workbench*; `wb pair …`; `wb link.info` | Windows 11 shows a network adapter without installing anything; `wb` answers | |
| 3a | If not | `device.log` on the card, line "nobody can get in" | Likely: the port is in host mode (look at `/sys/class/usb_role`), or MPC OS's own gadget holds it | |
| 4 | Everything there | `wb run smoke` | passed | |
| 5 | **Real-time behaviour** | `wb run wake-latency 'cpus=[5]'`, then `wb run graph-load seconds=60` | Longest wake-up under 200 µs; `late` 0 with 128 frames. This decides whether one process per module is affordable at 64 frames | |
| 6 | Replacing while it plays | `wb run swap times=50` | `late` 0 | |
| 7 | The core and the workbench replaced | `wb upgrade` with new versions of both | no `late`, `wb` finds its way back | |
| 8 | Hardware numbers | `wb bench all` | written down here | |
| 9 | The night | `TRIAL_SECONDS=0`; `wb run soak seconds=28800 --detach` | `late` 0, `mb_free` steady | |

After step 1 and 3, set `TRIAL_SECONDS=0` if you like. Everything about the codec, the MOTU M4, the control surface, the screen and touch stays in MPC-SEQ's docs/ON_DEVICE.md until
those parts are modules here.
