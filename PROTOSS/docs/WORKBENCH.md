# The workbench

Replaces the plan in MPC-SEQ's docs/WORKBENCH.md (W1 to W7), and keeps its decisions: USB-C only, no Wi-Fi, in every build but off until
started, the same protocol in the simulator, results and exit codes for agents.

## Connecting

1. Press the tile *PROTOSS Workbench* in the Mode Menu.
2. Connect the unit's USB-C port to the computer. It shows up as a network card (NCM; Windows 11, Linux and macOS have the driver)
   and as a MIDI port. The unit is `10.77.0.1`; the computer gets its address from it.
3. Once: `wb pair <token>`. `image/build.sh` prints the token; it is also in `Launchers/01-PROTOSS/token.txt` on the card.
4. `wb core.info`

From WSL2 it works through Windows' network; mirrored networking is faster (`networkingMode=mirrored` in `.wslconfig`).

Without the token nobody gets in, and everything that is asked is written to `log/audit.log`. The connection is not encrypted: it is a
cable. If the other tile was used, the workbench is closed; `link.open` from another module, such as a settings page, opens it.

## `wb`

`wb` alone shows all of it. The most useful:

| | |
|---|---|
| `wb help [about]` | Every command of the device, from the modules themselves |
| `wb <command> name=value ...` | Any of them. Values are JSON or text; `name=@file` |
| `wb upgrade <packages> [--plan]` | Change the running system |
| `wb gen.back` | One generation back; `to=3` for a certain one |
| `wb watch 'gen.*' core.line` | What happens, as it happens. `core.line` is the log |
| `wb run <plan or file.json> [name=value]` | A test plan. `--detach` leaves it running on the unit |
| `wb bench all` | Processors, memory, wake-up times, bus, card |
| `wb record tone:out 5 take.wav` | Any output, with level and pitch |
| `wb sh`, `wb push`, `wb pull` | Programs and files |
| `wb batch < commands.txt` | Many commands over one connection |

## What it can do

| Contract | |
|---|---|
| `core`, `module`, `pkg`, `gen` | See, start, stop, restart, install, plan, change, go back |
| `graph`, `param`, `rt` | Wires; every parameter of every module; how long each module takes and who was late |
| `sys`, `file` | The machine, its programs and files |
| `job`, `test`, `bench`, `tap` | Long work, plans, measurements, recordings |
| all others | Whatever the modules offer: the sequencer's transport, the voices' sounds, the pages' screenshots |

"Everything the person at the device can do" is therefore a rule for modules: **a page or a button only ever sends commands that others can send
too.** See REPO_CHANGES for what that means for MPC-GUI and MPC-SEQ.

## Test plans

JSON, in `modules/workbench/plans` (part of the package), in `data/workbench/plans` on the card, or straight from the computer. They run on the
unit and go on if the cable is pulled.

```json
{
  "about": "What it is for",
  "needs": ["clock"],
  "vars": { "times": 10 },
  "topics": ["module.*"],
  "steps": [
    { "do": "clock.start" },
    { "repeat": "$times", "steps": [
      { "do": "module.restart", "args": { "id": "tone" }, "time": "restart_ms" },
      { "do": "rt.stats", "note": "nobody left out", "expect": [["left_out", "len", 0]], "save": { "late": "late" } }
    ] },
    { "stats": "restart_ms", "expect": [["p99", "<", 500]] }
  ],
  "always": [ { "do": "clock.stop" } ]
}
```

| Step | |
|---|---|
| `do`, `args`, `timeout_ms` | A command |
| `expect` | `[path, comparison, value]`: `== != < <= > >= has in exists len`. The path `""` is the whole answer |
| `save` | Name and path. `"$name"` and `"${name}"` use it later. If saved several times, the result has min, median, p99, max |
| `time` | Under this name, how long the answer took |
| `fails` | It has to fail, with this code |
| `until: true`, `within_ms`, `every_ms` | Ask again until it is as expected |
| `wait`, `within_ms` | For something that is published (name the topic under `topics`): a pressed pad, the end of a trial |
| `sleep_ms`, `set`, `stats`, `repeat`, `for`/`in`, `note`, `go_on` | |

A failed `expect` is noted and the plan goes on; a command that fails ends it. `always` runs in any case. If what is under `needs` is not there, the
plan is skipped, not failed.

`wb test.result of=smoke text=true` shows the last result again; `wb test.compare a=12 b=15` puts two runs side by side.

Plans there are now: `smoke`, `same-sound` (bit for bit), `graph-load`, `swap`, `wake-latency`, `soak`.

## Protocol

One JSON object a line, over TCP port 7477 or the Unix socket `/run/protoss/mem/bus.sock`.

```
→ {"id":1,"cmd":"auth","args":{"token":"…"}}            only over TCP, and first
→ {"id":2,"cmd":"tone.play","args":{"key":60},"timeout_ms":2000}
← {"id":2,"ok":true,"result":null}
← {"id":3,"ok":false,"error":{"code":"InvalidArgs","message":"…","details":{}}}
→ {"id":4,"cmd":"core.sub","args":{"topic":"gen.*"}}
← {"sub":"gen.settled","data":{"gen":12}}
```

`tone@1.play` speaks a certain version of a contract. Lines may be 4 MB long; files travel in portions.
Topics of the core: `core.line`, `gen.changed`, `gen.settled`, `gen.back`, `gen.off`, `module.stopped`, `module.crashed`, `module.failed`, `param.changed`.
