# PROTOSS

A modular operating system layer for the Akai MPC One G2, for the sequencer side of the platform: MIDI and the internal
voices. All Rust, no outside crates, one static program per part.

- **Every part is a module that can be replaced by itself, while the rest plays on.** A module is a program in a package. If
  the new version does not work, the old one comes back without anyone doing anything.
- **The workbench is the first module.** One USB-C cable, and an agent at the computer has a command line into the running
  system: everything a person can do on the device, and measuring, testing, recording and changing it as well.

It runs from an SD card, from the Mode Menu, on Akai's own kernel. MPC OS stays as it is and comes back when PROTOSS ends.

**Status, 24 December 2026.** The core, the module kit, the workbench, the command line and the card builder are written and
tested on Linux (an Android phone), also with the static programs that go onto the unit. **Nothing has run on an MPC yet.** Sound comes
from two practice modules through a simulated audio device; MPC-SEQ, HARM and MPC-GUI take their places once they are
modules ([docs/REPO_CHANGES.md](docs/REPO_CHANGES.md)).

## The parts

| Name | What it is |
|---|---|
| `pylon` | Starts the core, and goes back to the set before if the core cannot live. The one part that is never replaced on a running unit |
| `nexus` | The core: starts modules, passes on commands, lays the audio graph, upgrades, goes back |
| `workbench` | The way in for the agent: USB network, files, programs, jobs, test plans, measurements, recordings |
| `wb` | The command line on the computer |
| `rt` | The audio plane in shared memory, used by the core and by modules |
| `module` | The kit a module is written with |
| `simhost`, `beat`, `tone` | Practice modules: audio device, sequencer, voices |

## Try it here

No MPC needed; Linux, WSL2 or Termux.

```sh
cargo build --release
B=target/release     # on shared storage in Termux: export CARGO_TARGET_DIR=~/.cache/protoss first, B=$CARGO_TARGET_DIR/release
for m in crates/nexus modules/simhost modules/beat modules/tone modules/workbench; do
  $B/protoss-wb pack $m --bins $B --contracts contracts --target any --out /tmp/pk      # Termux: ~/pk
done
$B/protoss-pylon init /tmp/card /tmp/pk/*.pmod
PROTOSS_WORKBENCH=127.0.0.1:0 PROTOSS_SHELL=1 $B/protoss-pylon run /tmp/card /tmp/run &

alias wb="$B/protoss-wb --run /tmp/run"
wb help
wb clock.start
wb record tone:out 2 take.wav
wb run smoke
wb core.exit
```

## Tests

```sh
cargo build --workspace && cargo test --workspace
```

`crates/trials` runs the whole system as real processes: upgrades while it plays, versions that crash, hang, lie or are too
slow, a core that is replaced under playing modules, power loss, and everything `wb` does.

## More

- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md): how it fits together, and how a change reaches every part
- [docs/MODULES.md](docs/MODULES.md): writing a module
- [docs/WORKBENCH.md](docs/WORKBENCH.md): `wb`, test plans, the protocol
- [docs/REPO_CHANGES.md](docs/REPO_CHANGES.md): how an existing repo becomes a module, and which one brings which
- [docs/ON_DEVICE.md](docs/ON_DEVICE.md): the first start on the unit, and what has to be measured there
- [ROADMAP.md](ROADMAP.md): where it stands and what comes next
