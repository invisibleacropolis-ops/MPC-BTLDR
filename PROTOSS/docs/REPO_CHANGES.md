# Turning an existing repo into modules

The instruments of this platform live in repos of their own. This says where their modules go and what every one of them has to do; the
detailed work list of each repo is in that repo, in `docs/PROTOSS.md`.

| Module | Contracts | Repo |
|---|---|---|
| `audio`: sound devices, the device's clock | `host@1`, `clock@1` | MPC-SEQ |
| `seq`: sequencer, generators, MIDI effects | `seq@1`, `song@1`, `transport@1` | MPC-SEQ |
| `panel`: pads, knobs, buttons, MIDI ports, screen, touch | `surface@1`, `midi@1`, `screen@1` | MPC-SEQ |
| `voices`: the internal voices | `voice@1` | HARMrust |
| `gui`: the shell around the pages; each page comes from its module | `gui@1`, `page@1` | MPC-GUI |

`simhost`, `beat` and `tone` stand in for them until then, and in tests afterwards.

## Rules for every module

1. **The repo stays a library** and keeps its tests. The module is a thin program beside it: `impl Module`, `module.json`, and the contract's definition.
   It takes `protoss-base`, `protoss-module` and `protoss-rt` by path from here (repos checked out side by side).
2. **Whatever a button does is a command.** The page sends it; so can the agent.
3. **State goes out and comes in as one versioned value**, including what is going on at that moment (position, sounding notes), so that an upgrade in the
   middle of a bar goes unnoticed.
4. **On the graph** (`Node::play`): no waiting, no allocation. Time comes from the block, not from counting. Events are used on their exact frame.
   Whatever is prepared or thrown away happens on another thread.
5. **Parameters are declared**, with their range. Then the agent and automation reach each of them without extra work.
6. **Outside crates** stay inside the module that needs them.
7. Real-time priority goes through `rt::sys::set_fifo`. The C library's own function does nothing in a static musl build.
