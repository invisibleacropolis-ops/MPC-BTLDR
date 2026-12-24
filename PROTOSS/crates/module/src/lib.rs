//! What a module is written with.
//!
//! A module is a program. It implements [`Module`] and calls [`run`]; the rest (joining the core, answering, saving and taking
//! over state, its place on the audio graph) is done here. See docs/MODULES.md.
//!
//! ```no_run
//! use protoss_module::{run, Ask, Command, Ctx, Module, Reply};
//! struct Hello(i64);
//! impl Module for Hello {
//!     fn commands(&self) -> Vec<Command> {
//!         vec![Command::new("hello.say", "says hello")]
//!     }
//!     fn call(&mut self, a: &Ask, ctx: &mut Ctx) -> Reply {
//!         self.0 += 1;
//!         ctx.dirty(); // what is worth keeping has changed
//!         Reply::ok(base::obj! { "times" => self.0 })
//!     }
//!     fn save(&self) -> base::Value { self.0.into() }
//!     fn load(&mut self, _schema: i64, v: &base::Value) -> Result<(), String> {
//!         self.0 = v.int().ok_or("no number")?;
//!         Ok(())
//!     }
//! }
//! fn main() { run(Hello(0)) }
//! ```

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod link;

pub use base::{obj, Fault, Value};
pub use link::{Incoming, Link};
pub use rt;

use rt::{Arena, Host, Node, Seat};
use std::any::Any;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// A command a module answers to.
#[derive(Clone, Debug)]
pub struct Command {
    name: String,
    about: Value,
}

impl Command {
    /// `name` begins with a contract the module provides: `tone.play`.
    pub fn new(name: &str, help: &str) -> Command {
        Command { name: name.into(), about: obj! { "help" => help, "args" => Value::new() } }
    }
    fn arg(mut self, name: &str, kind: &str, needed: bool, help: &str) -> Command {
        let a = obj! { "type" => kind, "needed" => needed, "help" => help };
        let args = self.about.at("args").clone().with(name, a);
        self.about.set("args", args);
        self
    }
    /// An argument that has to be there. `kind` is `int`, `num`, `str`, `bool`, `list`, `obj` or `any`.
    pub fn needs(self, name: &str, kind: &str, help: &str) -> Command {
        self.arg(name, kind, true, help)
    }
    /// An argument that may be there.
    pub fn takes(self, name: &str, kind: &str, help: &str) -> Command {
        self.arg(name, kind, false, help)
    }

    fn check(&self, args: &Value) -> Result<(), Fault> {
        let known = self.about.at("args");
        for (k, _) in args.members() {
            if known.find(k).is_none() {
                let names: Vec<&str> = known.members().iter().map(|(k, _)| k.as_str()).collect();
                return Err(Fault::args(format!("{} knows no argument '{k}'; it takes: {}", self.name, names.join(", "))));
            }
        }
        for (k, a) in known.members() {
            let kind = a.at("type").text();
            let fits = match args.at(k) {
                Value::Null => a.at("needed").bool() != Some(true),
                v => match kind {
                    "int" => v.int().is_some(),
                    "num" => v.num().is_some(),
                    "str" => v.str().is_some(),
                    "bool" => v.bool().is_some(),
                    "list" => matches!(v, Value::Arr(_)),
                    "obj" => matches!(v, Value::Obj(_)),
                    _ => true,
                },
            };
            if !fits {
                return Err(Fault::args(format!("{}: '{k}' has to be there, as {kind}: {}", self.name, a.at("help").text())));
            }
        }
        Ok(())
    }
}

/// A value the player, a sequencer lane or an agent can set. It is saved with the module's state by itself.
#[derive(Clone, Debug, PartialEq)]
pub struct Param {
    /// Its name within the module.
    pub id: &'static str,
    /// From.
    pub min: f32,
    /// To.
    pub max: f32,
    /// At first.
    pub default: f32,
    /// "Hz", "dB", "" ...
    pub unit: &'static str,
}

/// The values of a module's parameters, in the order they were declared. The audio thread reads them without waiting.
#[derive(Clone, Debug)]
pub struct Knobs(Arc<Vec<AtomicU32>>);

impl Knobs {
    /// The value of the `n`-th parameter.
    pub fn get(&self, n: usize) -> f32 {
        f32::from_bits(self.0[n].load(Relaxed))
    }
    /// Set it.
    pub fn set(&self, n: usize, v: f32) {
        self.0[n].store(v.to_bits(), Relaxed);
    }
}

/// A request.
#[derive(Clone, Debug)]
pub struct Ask {
    /// The command: `tone.play`.
    pub cmd: String,
    /// The major version of the contract the asker was written for.
    pub major: u32,
    /// The arguments. They have the types the command declares.
    pub args: Value,
    /// Who asks.
    pub from: String,
    /// The time the asker is willing to wait.
    pub patience: Duration,
    /// To answer later, from any thread: [`Link::answer`].
    pub id: Value,
}

/// The answer to a request.
#[derive(Clone, Debug)]
pub enum Reply {
    /// Here it is.
    Now(Result<Value, Fault>),
    /// It will come, through [`Link::answer`].
    Later,
}

impl Reply {
    /// Done; `null` if there is nothing to say.
    pub fn ok(v: impl Into<Value>) -> Reply {
        Reply::Now(Ok(v.into()))
    }
    /// It did not work.
    pub fn no(code: &str, message: impl std::fmt::Display) -> Reply {
        Reply::Now(Err(Fault::new(code, message)))
    }
}
impl From<Result<Value, Fault>> for Reply {
    fn from(r: Result<Value, Fault>) -> Reply {
        Reply::Now(r)
    }
}

/// What a module can reach.
pub struct Ctx {
    /// The way to the core and to other modules. Clone it for threads. Do not wait in [`Module::call`] for a module that
    /// may be waiting for this one.
    pub link: Arc<Link>,
    /// The module's parameters.
    pub knobs: Knobs,
    /// The folder of the package (read only).
    pub dir: PathBuf,
    /// A folder of its own on the card, for files.
    pub data: PathBuf,
    /// The shared memory.
    pub arena: PathBuf,
    /// Its slot, if it is on the audio graph.
    pub slot: Option<usize>,
    /// Thread settings for the audio thread, from the core.
    pub sched: Sched,
    inbox: Sender<Msg>,
    dirty: bool,
}

impl Ctx {
    /// What is worth keeping has changed. It will be saved soon.
    pub fn dirty(&mut self) {
        self.dirty = true;
    }
    /// Tell whoever listens.
    pub fn publish(&self, topic: &str, data: impl Into<Value>) {
        self.link.publish(topic, &data.into());
    }
    /// For another thread: what is sent here arrives in [`Module::message`].
    pub fn sender(&self) -> impl Fn(Box<dyn Any + Send>) -> bool + Clone + Send + 'static {
        let s = self.inbox.clone();
        move |m| s.send(Msg::Own(m)).is_ok()
    }
    /// The host's place on the graph, for the module that has `"host": true`.
    pub fn host(&self, outs: usize) -> Result<Host, String> {
        let slot = self.slot.ok_or("this module is not on the graph")?;
        Arena::open(&self.arena).and_then(|a| Host::take(a, slot, outs)).map_err(|e| e.to_string())
    }
    /// The sound card's end of the shared memory, for the module that has `"driver": true`.
    pub fn driver(&self) -> Result<rt::Driver, String> {
        let slot = self.slot.ok_or("this module is not on the graph")?;
        Arena::open(&self.arena).and_then(|a| rt::Driver::take(a, slot)).map_err(|e| e.to_string())
    }
}

/// How an audio thread is to run.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sched {
    /// SCHED_FIFO priority; 0: an ordinary thread.
    pub fifo: i32,
    /// Processors; empty: any.
    pub cpus: Vec<usize>,
}

impl Sched {
    fn read(v: &Value) -> Sched {
        Sched { fifo: v.at("fifo").int().unwrap_or(0) as i32, cpus: v.at("cpus").list().iter().filter_map(|c| c.int().map(|c| c as usize)).collect() }
    }
    /// For the calling thread. What the system refuses is reported on the module's log, and the thread runs anyway.
    pub fn apply(&self) {
        rt::sys::flush_to_zero();
        if !self.cpus.is_empty() {
            rt::sys::pin(&self.cpus).unwrap_or_else(|e| eprintln!("processors {:?}: {e}", self.cpus));
        }
        if self.fifo > 0 {
            rt::sys::lock_memory().unwrap_or_else(|e| eprintln!("keeping memory in RAM: {e}"));
            rt::sys::set_fifo(self.fifo).unwrap_or_else(|e| eprintln!("priority {}: {e}", self.fifo));
        }
    }
}

/// A module. Only `commands` and `call` have to be written.
///
/// The life of one: `load` (state from the version before, or from the last run), `node`, `start`, then `call`s, and at the
/// end `save` and `stop`. When a new version takes over, both run for a moment. The old one still sounds while the new one
/// loads, so everything that takes time belongs into `load`.
pub trait Module: 'static {
    /// The commands it answers to.
    fn commands(&self) -> Vec<Command>;
    /// A command.
    fn call(&mut self, ask: &Ask, ctx: &mut Ctx) -> Reply;
    /// Its parameters.
    fn params(&self) -> Vec<Param> {
        vec![]
    }
    /// Before `load`: what there is.
    fn open(&mut self, _ctx: &mut Ctx) -> Result<(), String> {
        Ok(())
    }
    /// Everything a successor needs to go on where this one is. (Parameters are saved by themselves.)
    fn save(&self) -> Value {
        Value::Null
    }
    /// Go on from there. `schema` is the format it was saved in, one of `state.reads` in `module.json`.
    fn load(&mut self, _schema: i64, _state: &Value) -> Result<(), String> {
        Ok(())
    }
    /// Its part on the audio graph, if it has ports.
    fn node(&mut self, _ctx: &mut Ctx) -> Option<Box<dyn Node>> {
        None
    }
    /// From now on it is the one that counts.
    fn start(&mut self, _ctx: &mut Ctx) {}
    /// Another one has taken over, or the device is being turned off.
    fn stop(&mut self, _ctx: &mut Ctx) {}
    /// A topic it has subscribed to with `core.sub`.
    fn event(&mut self, _topic: &str, _data: &Value, _ctx: &mut Ctx) {}
    /// Something from a thread of its own ([`Ctx::sender`]).
    fn message(&mut self, _m: Box<dyn Any + Send>, _ctx: &mut Ctx) {}
    /// Now and then, about ten times a second.
    fn tick(&mut self, _ctx: &mut Ctx) {}
    /// How often `tick` is wanted. The default is never. Asked again whenever something has happened, so a module that has nothing to do
    /// can let the processor sleep.
    fn every(&self) -> Option<Duration> {
        None
    }
}

enum Msg {
    Bus(Incoming),
    Own(Box<dyn Any + Send>),
}

/// How often state that changed is handed to the core.
const KEEP: Duration = Duration::from_secs(1);

/// Be a module, until the core says stop. This is all `main` has to do.
pub fn run(m: impl Module) {
    // a module with a dead thread is worth less than none: the core brings it back
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |i| {
        hook(i);
        std::process::exit(101);
    }));
    if let Err(e) = live(m) {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

fn env(k: &str) -> Result<String, String> {
    std::env::var(k).map_err(|_| format!("{k} is not set: a module is started by the core, not by hand"))
}

fn live(mut m: impl Module) -> Result<(), String> {
    let bus = std::os::unix::net::UnixStream::connect(env("PROTOSS_BUS")?).map_err(|e| format!("the core does not answer: {e}"))?;
    let (inbox, msgs): (Sender<Msg>, Receiver<Msg>) = channel();
    let i = inbox.clone();
    let read = bus.try_clone().map_err(|e| e.to_string())?;
    let link = Link::new(read, bus, move |m| i.send(Msg::Bus(m)).is_ok());
    let (commands, params) = (m.commands(), m.params());
    let list = Value::Obj(commands.iter().map(|c| (c.name.clone(), c.about.clone())).collect());
    let plist: Vec<Value> = params.iter().map(|p| obj! { "id" => p.id, "min" => p.min, "max" => p.max, "default" => p.default, "unit" => p.unit }).collect();
    let hello = obj! { "instance" => env("PROTOSS_INSTANCE")?, "key" => env("PROTOSS_KEY")?, "commands" => list, "params" => plist };
    let me = link.call("core.hello", hello).map_err(|e| e.to_string())?;
    let knobs = Knobs(Arc::new(params.iter().map(|p| AtomicU32::new(p.default.to_bits())).collect()));
    let mut ctx = Ctx { link: link.clone(), knobs, dir: env("PROTOSS_DIR")?.into(), data: env("PROTOSS_DATA")?.into(), arena: env("PROTOSS_ARENA")?.into(),
                        slot: me.at("slot").int().map(|s| s as usize), sched: Sched::read(me.at("sched")), inbox, dirty: false };
    m.open(&mut ctx)?;
    let quit = Arc::new(AtomicBool::new(false));
    let mut audio = None;
    let (mut kept, mut ticked) = (Instant::now(), Instant::now());
    loop {
        let every = m.every();
        let nap = every.map_or(Duration::from_secs(1), |e| e.saturating_sub(ticked.elapsed())).min(if ctx.dirty { Duration::from_millis(100) } else { Duration::MAX });
        let msg = match msgs.recv_timeout(nap) {
            Ok(m) => Some(m),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        };
        match msg {
            None => {}
            Some(Msg::Own(x)) => m.message(x, &mut ctx),
            Some(Msg::Bus(Incoming::Gone)) => return Ok(()), // the core is gone; it will start us again
            Some(Msg::Bus(Incoming::Event { topic, data })) => m.event(&topic, &data, &mut ctx),
            Some(Msg::Bus(Incoming::Ask(v))) => {
                let (id, args) = (v.at("id").clone(), v.at("args"));
                let whole = |m: &dyn Module, k: &Knobs| {
                    let p = Value::Obj(params.iter().enumerate().map(|(i, p)| (p.id.to_string(), k.get(i).into())).collect());
                    obj! { "params" => p, "own" => m.save() }
                };
                let r: Result<Value, Fault> = match v.at("cmd").text() {
                    "_.ping" => Ok(Value::Null),
                    "_.load" => {
                        let (schema, s) = (args.at("schema").int(), args.at("state"));
                        for (i, p) in params.iter().enumerate() {
                            if let Some(v) = s.at("params").at(p.id).num() {
                                ctx.knobs.set(i, (v as f32).clamp(p.min, p.max));
                            }
                        }
                        let own = s.at("own");
                        let loaded = schema.filter(|_| !own.is_null()).map_or(Ok(()), |n| m.load(n, own));
                        loaded.map_err(|e| Fault::new("BadState", e)).and_then(|_| {
                            if let (Some(slot), Some(mut node)) = (ctx.slot, m.node(&mut ctx)) {
                                let outs = me.at("outs").int().unwrap_or(0) as usize;
                                let mut seat = Arena::open(&ctx.arena).and_then(|a| Seat::take(a, slot, outs))?;
                                let (q, sched) = (quit.clone(), ctx.sched.clone());
                                audio = Some(std::thread::Builder::new().name("audio".into()).spawn(move || {
                                    sched.apply();
                                    seat.run(&mut *node, &q)
                                })?);
                            }
                            Ok(Value::Null)
                        })
                    }
                    "_.start" => {
                        m.start(&mut ctx);
                        Ok(Value::Null)
                    }
                    "_.save" => Ok(whole(&m, &ctx.knobs)),
                    "_.stop" => {
                        m.stop(&mut ctx);
                        quit.store(true, Relaxed);
                        audio.take().map(|t: std::thread::JoinHandle<()>| t.join());
                        link.answer(&id, &Ok(Value::Null));
                        return Ok(());
                    }
                    "_.get" => Ok(Value::Obj(params.iter().enumerate().map(|(i, p)| (p.id.to_string(), ctx.knobs.get(i).into())).collect())),
                    "_.set" => (|| {
                        let (id, v) = (args.at("id").text(), args.at("value").num().ok_or(Fault::args("value: a number"))? as f32);
                        let i = params.iter().position(|p| p.id == id).ok_or(Fault::args(format!("there is no parameter '{id}'")))?;
                        if !(params[i].min..=params[i].max).contains(&v) {
                            return Err(Fault::args(format!("{id} goes from {} to {}", params[i].min, params[i].max)));
                        }
                        ctx.knobs.set(i, v);
                        ctx.dirty = true;
                        Ok(v.into())
                    })(),
                    cmd => match commands.iter().find(|c| c.name == cmd) {
                        None => Err(Fault::new("UnknownCommand", format!("there is no {cmd}"))),
                        Some(c) => match c.check(args) {
                            Err(e) => Err(e),
                            Ok(()) => {
                                let ask = Ask { cmd: cmd.into(), major: v.at("v").int().unwrap_or(1) as u32, args: args.clone(), from: v.at("from").text().into(),
                                                patience: Duration::from_millis(v.at("timeout_ms").int().unwrap_or(10_000).max(0) as u64), id: id.clone() };
                                match m.call(&ask, &mut ctx) {
                                    Reply::Now(r) => r,
                                    Reply::Later => continue,
                                }
                            }
                        },
                    },
                };
                link.answer(&id, &r);
            }
        }
        if m.every().is_some_and(|e| ticked.elapsed() >= e) {
            ticked = Instant::now();
            m.tick(&mut ctx);
        }
        if ctx.dirty && kept.elapsed() >= KEEP {
            (kept, ctx.dirty) = (Instant::now(), false);
            let p = Value::Obj(params.iter().enumerate().map(|(i, p)| (p.id.to_string(), ctx.knobs.get(i).into())).collect());
            link.tell("core.keep", obj! { "params" => p, "own" => m.save() });
        }
    }
}
