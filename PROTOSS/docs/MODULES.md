# Writing a module

A folder with a `module.json` and a Rust program. `modules/tone` has everything: commands, parameters, state, sound, an adapter.

```rust
use module::{run, Ask, Command, Ctx, Module, Reply};

struct Hello(i64);

impl Module for Hello {
    fn commands(&self) -> Vec<Command> {
        vec![Command::new("hello.say", "says hello").takes("name", "str", "to whom")]
    }
    fn call(&mut self, a: &Ask, ctx: &mut Ctx) -> Reply {
        self.0 += 1;
        ctx.dirty(); // worth saving
        Reply::ok(base::obj! { "hello" => a.args.at("name"), "times" => self.0 })
    }
    fn save(&self) -> base::Value { self.0.into() }
    fn load(&mut self, _schema: i64, v: &base::Value) -> Result<(), String> {
        self.0 = v.int().ok_or("no number")?;
        Ok(())
    }
}

fn main() { run(Hello(0)) }
```

```json
{
  "protoss": 1,
  "id": "hello", "version": "0.1.0", "about": "Says hello",
  "exec": "bin/hello",
  "provides": { "hello": "1.0" },
  "requires": { "core": "1.0" }
}
```

And the promise, `contracts/hello-1.json`:

```json
{ "contract": "hello", "version": "1.0", "about": "Greetings",
  "commands": { "hello.say": { "args": { "name": { "type": "str" } } } } }
```

```sh
wb pack modules/hello --bins target/aarch64-unknown-linux-musl/release && wb upgrade hello-0.1.0.pmod
wb hello.say name=you
```

`wb help`, checking of arguments, the log, restarts and upgrades come by themselves. What a module prints goes to `wb core.log`.

## `module.json`

| Key | |
|---|---|
| `id`, `version`, `about`, `exec`, `args` | Who it is; its program and what it is started with |
| `kind` | `module` (default), `adapter`, `core` |
| `provides` | Contracts it keeps: `"voice": "1.2"`, or several: `["1.2", "2.0"]` |
| `requires` | Contracts it cannot do without. Also `core`, `rt` (if it has ports), `graph`, `gen`..., which the core keeps |
| `wants` | Contracts it uses if they are there. Calls to anything not named here or in `requires` are refused |
| `ports` | `{"name":"out","dir":"out","sort":"audio","channels":2}`, or `"sort":"events"`. An `in` port with `"late":true` takes what was sent in the period before (rt 1.1): needed when two modules hear each other |
| `wires` | Wires put in when it first appears: `[["tone:out","audio:main"]]`. If the player takes one out, it stays out |
| `host` | `true` for the one module that gives out the periods and works through the graph: whoever keeps the time |
| `driver` | `true` for the one module that drives the sound card (rt 1.2). It is no part of the graph's work: it tells the host when its card wants a period and gets what is to be heard (`ctx.driver()`). What is wired to its ports is mixed by the host. Without it, or if it hangs, the host goes on by the timer |
| `handover` | `overlap` (default), or `exclusive` if it holds something only one can hold |
| `state` | `{"schema":2,"reads":[1,2]}`: the format it saves in, and those it can read. If a new version cannot read the old state, the upgrade is refused unless it is asked for with `--fresh` |
| `start_ms`, `settle_ms` | How long it may take to get ready (5000); how long its trial is (3000) |
| `confirm` | `true`: a change of it has to be confirmed from outside |
| `target` | Set by `wb pack` |

## State

`save` returns everything a successor needs to go on where this one is, as JSON: not only settings, but also position and sounding notes,
if they should survive an upgrade. Parameters are saved by themselves. Large things (samples, songs) belong into files in `ctx.data`; the
state says which are open.

`load` runs while the old version still plays. All slow work belongs here.

When the format changes, raise `schema` and keep reading the old one for as long as people may come from it.

## Sound

```rust
impl Node for Play {
    fn play(&mut self, b: &Block, io: &mut Io) {
        // b.sample: device time of the first frame; b.beat: tempo and position; b.frames, b.rate
        // io.events(): notes and changes, each with its frame; io.input(n); io.stereo(first); io.send(event)
    }
}
```

- Return it from `Module::node`. It runs on a thread of its own with real-time priority.
- It must not wait, allocate, lock, print or call the bus. `Knobs` (parameters) and `rt::Post` (events from `call`) are safe to use.
- Position comes from `b.sample` and `b.beat`, never from counting periods: a period can be missed.
- Not ready for the song to start, because something has to be read from the card first? Call `io.hold()` in every period while the song stands. Whoever keeps the transport waits, for a limited time (`rt` 1.3).
- `b.free`: the graph runs as fast as it goes (tests, export). The result has to be the same.

## Adapters

An adapter provides the old major version and requires the new one, and translates in `call`. It has `"kind":"adapter"` and lies on the
card until someone needs it. `modules/tone` started with `--adapt` is one, in 10 lines. Adapters are for commands. If ports change, let the new
version keep the old ones too.
