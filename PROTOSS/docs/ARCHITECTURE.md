# Architecture

## The idea

Three rules, from which everything else follows.

1. **A module is a program of its own.** It can crash, hang or be replaced without taking anything with it. It could be written in
   another language one day; the rest would not notice.
2. **Modules know contracts, never each other.** A sequencer asks for `voice@1`, not for HARM. Whoever keeps that contract gets the
   request.
3. **What runs is always a complete, checked set: a generation.** A change makes a new one. The old one stays on the card, and going
   back is one step.

```
 computer ── USB-C ──► workbench ─┐
                                  │ commands (JSON over a socket)
            panel, gui.. ─────── nexus ─────── seq, voices, audio ...
                                  │
 pylon ── starts, watches ────────┘        audio + events: shared memory, never through nexus
```

## Two planes

**Commands** go through the core: `{"id":1,"cmd":"tone.play","args":{"key":60}}`. The part before the dot is the contract. They take
well under a millisecond, but nothing that must sound on time may depend on them.

**Sound and notes** go through shared memory (`crates/rt`), without the core:

- The *host* gives out the periods. On the device that is the module `clock`: it keeps the time and does nothing else. It wakes the others
  each period, stage by stage: sequencer, then voices, then it mixes what goes to the sound card. Modules of the
  same stage run at the same time on different processors. The order follows from the wires.
- The *driver* of the sound card is a module of its own (`audio`). It tells the host when the card wants a period, and gets what is to be
  heard. If it stops, hangs, crashes or is replaced, the host goes on by the timer: only the loudspeaker is silent, and when the driver
  is back, the sound joins in where the song is.
- An event carries the exact sample it belongs to. A module gets the notes of this period in this period.
- A module that is late is silent for that period. After 3 in a row the host stops waiting for it; after 32 in time it is
  back. So a broken voice costs its own sound, not everyone's.
- Events are not lost with a late period. Each module also publishes what it sent in the periods before, and each listener takes from that exactly what it
  missed, first thing in the next period. A note that would begin more than 8 periods late is left out; its end is kept for 64.
- The core changes the graph by laying a new one beside the old and pointing to it. The host picks it up between two periods.

Limits: 64 modules on the graph, 8 channels each way, 512 events and at most 1024 frames a period.

## Packages, generations, the card

A **package** (`tone-1.2.0.pmod`) is a tar file: `module.json`, the program, the definitions of its contracts, other files. The
sums of all files are in `module.json`. They protect against damage, not against forgery: whoever has the token may install
anything.

```
root/
  store/tone/1.2.0+3f…/    packages, unpacked, never changed again
  gens/000012.json         which packages belong to generation 12, why, whether it has proved itself
  current                  12
  state/  graph.json  policy.json      what the modules saved; the wires; priorities and processors
  data/tone/               the module's own files
  log/                     who asked for what; crashes
```

## How a change happens

`wb upgrade tone-1.2.0.pmod`

1. **Plan.** Does the new set fit together? Everyone's contracts are looked up. Where a module needs an old version of a contract, an
   *adapter* from the card is put in between. If it does not fit, nothing happens, and the answer says who needs what.
2. **Warm.** The new version starts beside the old one, which plays on.
3. **Save and load.** The old one hands over its state, the new one reads it. Requests wait from here on; none is lost.
4. **Cut.** Name, wires and waiting requests move over at once; the graph changes between two periods.
5. **Trial.** For some seconds the new version is watched: crash, hang, too slow for the graph. Then the generation counts as *settled*.

If anything goes wrong before the cut, nothing has changed. After it, the core goes back by itself, with the state the old version had
handed over. A loss of power during the trial counts too: the next start tries the new set once more, then takes the old one.

| Kind of module | How it is replaced |
|---|---|
| Ordinary | Both run for a moment; no gap |
| `"handover": "exclusive"` (holds a device only one can hold: sound card, USB port) | The old one stops first; a short gap |
| `"confirm": true` (the workbench) | The change stays only if someone connects through the new one and says so; `wb upgrade` does. So nobody locks themselves out |
| The core | The new core takes the place of the old one in the same process. Modules and connections stay |
| A core with `--fresh` in its `args` (it lays out the shared memory anew) | Everything saves, stops and starts again: half a second to a second here |

## How a change to the architecture reaches every part

This is what contracts are for. They are JSON files in `contracts/`: name, version, commands and arguments.

- **Something is added** (a command, an optional argument): minor number up. Everyone goes on working. Those who want the new
  thing ask for the new minor number.
- **Something changes its meaning or goes away**: major number up. The new version ships with an adapter, a small module that
  offers the old contract and translates. Every module goes on; each moves to the new contract when it is ready. When the last has
  moved, the planner leaves the adapter out by itself. A module may also keep both versions at once.
- **The foundation changes** (the shared memory, the start-up rules: contracts `rt` and `core`): modules that stand on it
  say so, and the planner accepts the new core only together with versions that fit, all in one step, `wb upgrade` with several
  packages.

A package that says "minor" but takes something away is refused: the core compares the definitions.

## What is watched

- A module that crashes comes back with the state it saved last (at most about a second old). Four times within a minute, and it stays down;
  the rest plays on.
- One that has not answered for 10 s counts as hung, and is ended and started again.
- If the core itself dies, `pylon` starts it again; if that fails, with the generation before; if none works, MPC OS comes back.

## On the unit

- Started from the Mode Menu, in a systemd unit of its own. MPC OS is stopped only after the card has been checked.
- That unit may read disks but not write them (`DeviceAllow`), so neither a bug nor a command line can damage the internal storage
  through its device. The start script tries the guard each time, and does not start without it. Files on MPC OS's own mounted partitions are guarded in `file.push` and `file.rm`, but not in `sys.sh`.
- Priorities and processors are in `policy.json`: the sound card's driver SCHED_FIFO 91 and the host 90 on processor 7, the others 88 on 4 to 6. First guesses, from
  MPC-SEQ's plan.
- The kernel stays Akai's; it is signed and cannot be replaced. PROTOSS begins above it.

## Limits known today

- Modules in stages cost a wake-up each per period. On a phone without real-time priority that is far too much; on the unit it has to
  be measured first (ON_DEVICE, step 5). If it is too much, several nodes can share a process without changing the contracts.
- When a voice module is replaced, notes that sound at that moment end, unless the module puts them into its state.
- Packages are not signed.
- A plan that upgrades the workbench cannot run *in* the workbench. Do that from the computer.
