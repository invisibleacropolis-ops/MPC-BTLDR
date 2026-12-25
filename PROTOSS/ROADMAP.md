# Roadmap

The only list of what is done and what comes next. Measurements on the unit: docs/ON_DEVICE.md. Work in other repos: docs/REPO_CHANGES.md.

## Done (24 December 2026, tested on Linux; nothing on the unit yet)

- Packages, generations, contracts, adapters, planner
- Audio graph over shared memory, with late modules left out
- Core: upgrade while playing, trial, going back, crashes and hangs, replacing the core itself
- Workbench over its own line: network, token, audit log, files, programs, jobs, test plans, measurements, recordings; USB gadget and DHCP written, not tried
- `wb`
- The real modules, in their own repos: `clock`, `audio`, `seq`, `panel`, `voices`, `gui`, and a first page (`system`). A test starts all of them and replaces each while a song plays
- Two modules may hear each other: a `late` port takes what was sent a period before (`rt` 1.1)
- A module can say that it is not ready for the song to start (`Io::hold`, `rt` 1.3): whoever keeps the transport waits for it, for a limited time
- Card builder, start script, write guard: rehearsed with stand-ins for systemd and mount

## Next

1. First start on the unit (ON_DEVICE 1 to 5). Step 5 decides about one process per module.
2. `clock` and `audio` on the unit: the codec, then the MOTU M4; how late the clock's thread is while the card runs, stops and comes back
3. `panel` on the unit: control surface and MIDI ports
4. Drivers for the glass and the touchscreen, for `gui`: the screen comes on
5. Whole sessions as test plans, with injected pads and touches, and screenshots
6. A settings page for the workbench, with the token on screen

## Later, or if needed

- Several nodes in one process, if step 5 says so
- Signed packages, if packages ever come from elsewhere
- A module in another language: the protocol is enough for commands; for sound the layout of `rt/arena.rs` has to be written down
- The NPU, as a module of its own

## Decided

| | |
|---|---|
| A module is a process | The unit's build is static, so nothing can be loaded into a running program; and a crash stays where it is |
| Own small JSON, tar, SHA-256 | No outside crates in the core; each is tested against known answers |
| A folder on a FAT32 card with a disk image in it, no partitions | The kernel has loop devices; installing is copying |
| `simhost`, `beat`, `tone` stay | As stand-ins for tests, when the real ones are there |
