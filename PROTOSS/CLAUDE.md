# For agents

`wb` is your way into the device. One command, one JSON answer; exit code 0 done, 1 refused, 2 no connection, 3 a test failed.
Errors are JSON on stderr, with a code and what to do.

1. `wb core.info`: what runs. `wb help`: every command, always complete, because the modules themselves are asked.
2. Look before you change: `wb gen.plan 'add=["tone@1.2.0"]'`, or `wb upgrade x.pmod --plan`.
3. Change: `wb upgrade x.pmod`. It waits until the new version has proved itself. If it says `RolledBack`, the old version
   runs again and the error holds the log. Do not work around that; read the log.
4. Test: `wb test.list`, `wb run smoke`, `wb run graph-load seconds=60`. Before and after a change: `wb test.compare a=<job> b=<job>`.
5. If something is wrong: `wb core.log who=tone`, `wb module.info id=tone`, `wb rt.stats`, `wb watch 'module.*' core.line`.
6. Hear it: `wb record tone:out 2 take.wav` gives peak, level and pitch without listening.

Rules
- Never write the internal storage or the boot chain. The kernel refuses it on the unit; do not look for a way around.
- Never `kill -9` MPC OS (`acvs`), and do not stop it by hand: the start script does it in the right order.
- A person may be playing. Ask before `core.exit`, `module.stop`, or a plan that starts the song.

Working on the code
- `cargo build --workspace` before `cargo test`: the system tests start the real programs.
- Contracts are in `contracts/`. Adding a command raises the minor number, anything else the major one. The core refuses a package
  that breaks this.
- No outside crates. `unsafe` only in the `sys.rs` files and `rt/arena.rs`.
- In musl, `sched_setscheduler` and its relatives only pretend to exist. Ask the kernel through `syscall` (`rt/src/sys.rs`).
- The audio thread (`Node::play`) must not wait, allocate or print.
- What only the unit can tell goes into docs/ON_DEVICE.md, not into claims.
