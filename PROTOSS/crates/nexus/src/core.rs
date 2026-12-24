//! The core: one thread, one loop. It waits for nobody: whatever takes time is a request with a time limit, and the loop
//! goes on. So a module that hangs holds up only those who asked it something.

use crate::change::{Change, Trial};
use crate::sys::{self, Poll};
use base::proto::{self, Fault, Lines};
use base::{obj, Value};
use contract::{Gen, Kind, Pack, Plan, Store};
use rt::arena::Desk;
use rt::{Arena, SLOTS};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::os::fd::OwnedFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// So many crashes within a minute, and a module stays down.
const TRIES: usize = 4;
/// A module that has not answered a ping for so long hangs.
const HANGS_MS: i64 = 10_000;
/// More than this waiting to be sent, and topics are left out for that listener.
const FULL: usize = 1 << 20;

/// Milliseconds on the monotonic clock: they mean the same to the core that comes after this one.
pub fn now() -> i64 {
    rt::sys::now() / 1_000_000
}

/// Who is at the other end.
#[derive(Clone, Debug, PartialEq)]
pub enum Who {
    /// An agent, a person, a script.
    Client(String),
    /// The instance of this name.
    Module(String),
}

pub struct Conn {
    pub sock: UnixStream,
    pub lines: Lines,
    pub out: Vec<u8>,
    pub who: Who,
    pub subs: Vec<String>,
    /// Events left out because the other end is slow.
    pub lost: u64,
    pub gone: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// The program has been started.
    Starting,
    /// It has said who it is and what it can do.
    Joined,
    /// It is reading its state.
    Loading,
    /// It could take over at any moment.
    Ready,
    /// It is the one that counts.
    Live,
    /// It has been asked to go.
    Stopping,
}

/// A running copy of a module. While one is replaced there are two.
pub struct Inst {
    pub name: String,
    pub pack: Pack,
    pub pid: i32,
    pub key: String,
    pub conn: Option<u64>,
    pub phase: Phase,
    /// When it entered the phase (Live: when it last answered a ping).
    pub since: i64,
    pub slot: Option<usize>,
    pub log: Option<UnixStream>,
    pub hello: Value,
    /// Parameters that were set since it last handed over its state.
    pub turned: BTreeMap<String, Value>,
    /// It is here because the one before crashed.
    pub revive: bool,
}

/// What the core does when an answer comes.
pub enum Then {
    /// Pass it on: connection, and the id it has there.
    Relay(u64, Value),
    /// The same, and tell those who listen to parameters.
    Set(u64, Value, String, String),
    /// The state of a module that is being replaced.
    Saved(String),
    /// The instance has its state.
    Loaded,
    Ponged,
    Nothing,
}

pub struct Pending {
    pub inst: String,
    pub then: Then,
    pub cmd: String,
    pub until: i64,
}

/// A request for a module that is being replaced at this moment.
pub struct Held {
    pub conn: u64,
    pub msg: Value,
    pub until: i64,
}

pub enum Out {
    Now(Result<Value, Fault>),
    Later,
}

pub struct Nexus {
    pub root: PathBuf,
    pub run: PathBuf,
    pub store: Store,
    pub listener: UnixListener,
    pub conns: BTreeMap<u64, Conn>,
    pub insts: BTreeMap<String, Inst>,
    /// Module to the instance that counts.
    pub live: BTreeMap<String, String>,
    pub plan: Plan,
    pub gen: Option<Gen>,
    /// Stopped by hand.
    pub down: BTreeSet<String>,
    /// Given up on, and why.
    pub failed: BTreeMap<String, String>,
    pub crashes: Vec<(i64, String)>,
    /// The last state each module handed in: format, and state. True: not on the card yet.
    pub keeps: BTreeMap<String, (i64, Value, bool)>,
    pub kept: i64,
    pub held: Vec<Held>,
    pub pending: BTreeMap<i64, Pending>,
    pub change: Option<Change>,
    pub trial: Option<Trial>,
    pub wires: Vec<(String, String)>,
    /// Wires a module brought along, put in once. Taken out by hand they stay out.
    pub offered: Vec<(String, String)>,
    pub arena: Arena,
    pub desk: Desk,
    pub policy: Value,
    /// The package this core came from.
    pub core: Option<String>,
    pub log: VecDeque<Value>,
    pub count: i64,
    pub started: i64,
    pub quit: Option<i32>,
    pub leaving: Option<(i32, i64)>,
}

/// The contracts the core itself keeps.
pub const OWN: [&str; 7] = ["core", "module", "pkg", "gen", "graph", "param", "rt"];

/// Whether a name fits a pattern: `tone.level`, `tone.*`, `*`.
fn fits(pattern: &str, name: &str) -> bool {
    pattern.strip_suffix('*').map_or(pattern == name, |p| name.starts_with(p))
}

/// `voice@2.play` as contract, major version and command.
pub fn split(cmd: &str) -> Option<(String, Option<u32>, String)> {
    let (front, verb) = cmd.split_once('.')?;
    let (c, major) = match front.split_once('@') {
        Some((c, m)) => (c, Some(m.parse().ok()?)),
        None => (front, None),
    };
    Some((c.into(), major, format!("{c}.{verb}")))
}

impl Nexus {
    pub fn boot(root: &Path, run: &Path) -> Result<Nexus, String> {
        let io = |e: std::io::Error| e.to_string();
        fs::create_dir_all(run).map_err(io)?;
        let sock = run.join("bus.sock");
        let _ = fs::remove_file(&sock);
        let listener = UnixListener::bind(&sock).map_err(|e| format!("{}: {e}", sock.display()))?;
        #[cfg(unix)]
        fs::set_permissions(&sock, std::os::unix::fs::PermissionsExt::from_mode(0o600)).map_err(io)?;
        let mut n = Nexus::empty(root, run, listener, Arena::create(&run.join("arena")).map_err(io)?)?;
        n.load_keeps();
        let gen = n.store.current().and_then(|c| n.store.gen(c)).ok_or("there is no generation to start; make one with 'pylon init'")?;
        let packs = n.store.packs(&gen)?;
        let plan = contract::plan(&packs, &n.store.list(), &BTreeMap::new()).map_err(|p| p.iter().map(|p| p.to_string()).collect::<Vec<_>>().join("; "))?;
        n.say("core", format!("starting generation {}", gen.n));
        n.begin_boot(plan, gen);
        Ok(n)
    }

    pub fn empty(root: &Path, run: &Path, listener: UnixListener, arena: Arena) -> Result<Nexus, String> {
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let store = Store::open(root).map_err(|e| format!("{}: {e}", root.display()))?;
        let read = |f: &str| fs::read_to_string(root.join(f)).ok().and_then(|t| base::parse(&t).ok()).unwrap_or(Value::Null);
        let pairs = |v: &Value| v.list().iter().filter_map(|w| Some((w.list().first()?.str()?.to_string(), w.list().get(1)?.str()?.to_string()))).collect();
        let graph = read("graph.json");
        Ok(Nexus {
            root: root.into(), run: run.into(), store, listener, conns: BTreeMap::new(), insts: BTreeMap::new(), live: BTreeMap::new(), plan: Plan::default(), gen: None,
            down: BTreeSet::new(), failed: BTreeMap::new(), crashes: vec![], keeps: BTreeMap::new(), kept: now(), held: vec![], pending: BTreeMap::new(), change: None, trial: None,
            wires: pairs(graph.at("wires")), offered: pairs(graph.at("offered")), desk: Desk::new(&arena).map_err(|e| e.to_string())?, arena, policy: read("policy.json"),
            core: std::env::var("PROTOSS_CORE").ok(), log: VecDeque::new(), count: 0, started: now(), quit: None, leaving: None,
        })
    }

    fn number(&mut self) -> i64 {
        self.count += 1;
        self.count
    }

    /// A line in the log.
    pub fn say(&mut self, who: &str, line: impl Into<String>) {
        let line = line.into();
        eprintln!("[{who}] {line}");
        let v = obj! { "ms" => now() - self.started, "who" => who, "line" => line };
        if self.log.len() >= 1000 {
            self.log.pop_front();
        }
        self.log.push_back(v.clone());
        self.publish(None, "core.line", &v);
    }

    /// The loop. Returns the exit code.
    pub fn live(&mut self) -> i32 {
        loop {
            if let Some(c) = self.quit {
                return c;
            }
            let conns: Vec<u64> = self.conns.keys().copied().collect();
            let logs: Vec<String> = self.insts.iter().filter(|(_, i)| i.log.is_some()).map(|(n, _)| n.clone()).collect();
            let mut p = vec![Poll::new(&self.listener, false)];
            p.extend(conns.iter().map(|c| Poll::new(&self.conns[c].sock, !self.conns[c].out.is_empty())));
            p.extend(logs.iter().filter_map(|n| self.insts[n].log.as_ref()).map(|l| Poll::new(l, false)));
            let busy = self.change.is_some() || self.leaving.is_some() || !self.held.is_empty() || self.insts.values().any(|i| i.phase != Phase::Live || i.log.is_none());
            sys::wait(&mut p, if busy { 10 } else if self.trial.is_some() || !self.pending.is_empty() { 50 } else { 500 });
            if p[0].readable() {
                while let Ok((s, _)) = self.listener.accept() {
                    let _ = s.set_nonblocking(true);
                    let id = self.number() as u64;
                    self.conns.insert(id, Conn { sock: s, lines: Lines::default(), out: vec![], who: Who::Client("local".into()), subs: vec![], lost: 0, gone: false });
                }
            }
            for (c, p) in conns.iter().zip(&p[1..]) {
                if p.writable() {
                    self.flush(*c);
                }
                if p.readable() {
                    self.hear(*c);
                }
            }
            for (n, p) in logs.iter().zip(&p[1 + conns.len()..]) {
                if p.readable() {
                    self.read_log(n);
                }
            }
            self.conns.retain(|_, c| !c.gone);
            self.reap();
            self.clock();
            self.advance();
            if sys::term() && self.leaving.is_none() {
                self.leave(0);
            }
        }
    }

    fn hear(&mut self, c: u64) {
        let mut buf = [0u8; 64 << 10];
        loop {
            let Some(conn) = self.conns.get_mut(&c) else { return };
            match conn.sock.read(&mut buf) {
                Ok(n @ 1..) if conn.lines.add(&buf[..n]) => {}
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                _ => {
                    conn.gone = true;
                    break;
                }
            }
        }
        while let Some(l) = self.conns.get_mut(&c).and_then(|c| c.lines.next_line()) {
            if l.trim().is_empty() {
                continue;
            }
            match base::parse(&l) {
                Ok(v) => self.message(c, v),
                Err(e) => self.reply(c, &Value::Null, Err(Fault::new("BadMessage", e))),
            }
        }
        if self.conns.get(&c).is_some_and(|c| c.gone) {
            if let Some(i) = self.insts.values_mut().find(|i| i.conn == Some(c)) {
                i.conn = None;
            }
        }
    }

    fn flush(&mut self, c: u64) {
        let Some(c) = self.conns.get_mut(&c) else { return };
        while !c.out.is_empty() {
            match c.sock.write(&c.out) {
                Ok(n @ 1..) => drop(c.out.drain(..n)),
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) if e.kind() == ErrorKind::WouldBlock => return,
                _ => return c.gone = true,
            }
        }
    }

    pub fn send(&mut self, c: u64, v: &Value) {
        if let Some(conn) = self.conns.get_mut(&c) {
            conn.out.extend_from_slice((v.to_string() + "\n").as_bytes());
            self.flush(c);
        }
    }

    pub fn reply(&mut self, c: u64, id: &Value, r: Result<Value, Fault>) {
        self.send(c, &proto::answer(id, &r));
    }

    /// Ask an instance something.
    pub fn ask(&mut self, inst: &str, cmd: &str, args: Value, then: Then, patience: i64) {
        self.ask_as(inst, cmd, args, then, patience, 1, "core");
    }

    #[allow(clippy::too_many_arguments)]
    pub fn ask_as(&mut self, inst: &str, cmd: &str, args: Value, then: Then, patience: i64, major: u32, from: &str) {
        let id = self.number();
        self.pending.insert(id, Pending { inst: inst.into(), then, cmd: cmd.into(), until: now() + patience });
        if let Some(c) = self.insts.get(inst).and_then(|i| i.conn) {
            self.send(c, &proto::request(id, cmd, &args).with("v", major).with("from", from).with("timeout_ms", patience));
        }
    }

    /// Tell those who listen to a topic. `from` is the instance it comes from, `None` the core.
    pub fn publish(&mut self, from: Option<&str>, topic: &str, data: &Value) {
        let contract = topic.split('.').next().unwrap_or("").to_string();
        let source = from.and_then(|n| self.insts.get(n)).map(|i| i.pack.manifest.id.clone());
        let hears = |n: &Nexus, c: &Conn| {
            let Some(source) = &source else { return true };
            // a module hears the version of the topic it was written for, everyone else the newest
            let who = match &c.who {
                Who::Module(m) => n.insts.get(m).and_then(|i| n.plan.binds.get(&(i.pack.manifest.id.clone(), contract.clone()))).map(|(p, _)| p.as_str()),
                Who::Client(_) => n.plan.provider(&contract, None).map(|(p, _)| p),
            };
            who == Some(source)
        };
        let to: Vec<u64> = self.conns.iter().filter(|(_, c)| c.subs.iter().any(|s| fits(s, topic)) && hears(self, c)).map(|(i, _)| *i).collect();
        if to.is_empty() {
            return;
        }
        let v = obj! { "sub" => topic, "data" => data };
        for c in to {
            match self.conns.get_mut(&c) {
                Some(c) if c.out.len() > FULL => c.lost += 1,
                _ => self.send(c, &v),
            }
        }
    }

    fn message(&mut self, c: u64, v: Value) {
        if let Some(topic) = v.at("pub").str() {
            // only from the instance that counts, only under a contract it keeps
            if let Some(Who::Module(n)) = self.conns.get(&c).map(|c| c.who.clone()) {
                let ok = self.insts.get(&n).is_some_and(|i| i.phase == Phase::Live && i.pack.manifest.provides.contains_key(topic.split('.').next().unwrap_or("")));
                if ok {
                    self.publish(Some(&n), topic, v.at("data"));
                }
            }
            return;
        }
        if v.find("ok").is_some() {
            let Some(p) = v.at("id").int().and_then(|id| self.pending.remove(&id)) else { return };
            return self.answered(p, proto::result(&v));
        }
        if v.at("cmd").str().is_none() {
            return self.reply(c, v.at("id"), Err(Fault::new("BadMessage", "expected {\"id\":1,\"cmd\":\"core.info\",\"args\":{}}")));
        }
        self.request(c, v);
    }

    /// A request from anyone. It is answered here, or passed on to the module that keeps the contract.
    pub fn request(&mut self, c: u64, v: Value) {
        let (id, cmd) = (v.at("id").clone(), v.at("cmd").text().to_string());
        let Some(who) = self.conns.get(&c).map(|c| c.who.clone()) else { return };
        let args = if v.at("args").is_null() { Value::new() } else { v.at("args").clone() };
        if let Who::Client(name) = &who {
            self.audit(name, &cmd, &args);
        }
        let Some((contract, major, bare)) = split(&cmd) else {
            return self.reply(c, &id, Err(Fault::new("UnknownCommand", format!("'{cmd}' is no command; try core.help"))));
        };
        if OWN.contains(&contract.as_str()) {
            if let Out::Now(r) = self.command(c, &who, &id, &bare, &args) {
                self.reply(c, &id, r);
            }
            return;
        }
        let me = if let Who::Module(n) = &who { self.insts.get(n).map(|i| i.pack.manifest.id.clone()) } else { None };
        let found = match &me {
            Some(m) => self.plan.binds.get(&(m.clone(), contract.clone())).map(|(p, v)| (p.clone(), v.0)),
            None => self.plan.provider(&contract, major).map(|(p, v)| (p.to_string(), v.0)),
        };
        let Some((module, major)) = found else {
            let f = match &me {
                Some(m) => Fault::new("NotDeclared", format!("{m} uses {contract}, but does not say so under \"requires\" or \"wants\", or nobody provides it")),
                None => Fault::new("UnknownCommand", format!("nothing here provides '{contract}'; try core.help")),
            };
            return self.reply(c, &id, Err(f));
        };
        let from = me.unwrap_or_else(|| if let Who::Client(n) = who { n } else { String::new() });
        let patience = v.at("timeout_ms").int().unwrap_or(proto::TIMEOUT_MS as i64).clamp(1, 86_400_000);
        if self.holding(&module) {
            return self.held.push(Held { conn: c, msg: v, until: now() + patience });
        }
        match self.live.get(&module).cloned() {
            Some(i) => self.ask_as(&i, &bare, args, Then::Relay(c, id), patience, major, &from),
            None => {
                let f = self.absent(&module);
                self.reply(c, &id, Err(f))
            }
        }
    }

    /// Why a module does not answer.
    pub fn absent(&self, id: &str) -> Fault {
        let why = match (self.failed.get(id), self.down.contains(id)) {
            (Some(w), _) => format!("it was given up on: {w}"),
            (_, true) => "it was stopped by hand".into(),
            _ => "it is not running".into(),
        };
        Fault::new("Unavailable", format!("{id}: {why}"))
    }

    /// Whether requests for a module have to wait a moment, because another instance is about to take over.
    pub fn holding(&self, id: &str) -> bool {
        self.change.as_ref().is_some_and(|c| c.holds(id)) || !self.live.contains_key(id) && self.insts.values().any(|i| i.revive && i.pack.manifest.id == id)
    }

    /// Requests that had to wait can go on.
    pub fn release(&mut self) {
        for h in std::mem::take(&mut self.held) {
            self.request(h.conn, h.msg);
        }
    }

    fn answered(&mut self, p: Pending, r: Result<Value, Fault>) {
        match p.then {
            Then::Relay(c, id) => self.reply(c, &id, r),
            Then::Set(c, id, module, param) => {
                if let Ok(v) = &r {
                    if let Some(i) = self.live.get(&module).and_then(|n| self.insts.get_mut(n)) {
                        i.turned.insert(param.clone(), v.clone());
                    }
                    self.publish(None, "param.changed", &obj! { "module" => module, "id" => param, "value" => v });
                }
                self.reply(c, &id, r);
            }
            Then::Saved(id) => {
                match r {
                    Ok(v) => {
                        let schema = self.insts.get(&p.inst).map_or(1, |i| i.pack.manifest.schema);
                        self.keeps.insert(id, (schema, v, true));
                    }
                    Err(e) => self.say(&id, format!("did not hand over its state ({e}); the last one kept is used")),
                }
            }
            Then::Loaded => match r {
                Ok(_) => self.phase(&p.inst, Phase::Ready),
                Err(e) => {
                    self.say(&p.inst, format!("cannot go on from the state it was given: {e}"));
                    self.insts.get(&p.inst).inspect(|i| sys::end(i.pid));
                }
            },
            Then::Ponged => {
                if let Some(i) = self.insts.get_mut(&p.inst).filter(|_| r.is_ok()) {
                    i.since = now();
                }
            }
            Then::Nothing => {}
        }
    }

    pub fn phase(&mut self, inst: &str, p: Phase) {
        if let Some(i) = self.insts.get_mut(inst) {
            (i.phase, i.since) = (p, now());
        }
    }

    /// Start the program of a package. It joins by itself.
    pub fn spawn(&mut self, pack: &Pack, revive: bool) -> Result<String, String> {
        let m = &pack.manifest;
        let here = format!("{}-{}", std::env::consts::ARCH, std::env::consts::OS);
        if m.target != "any" && m.target != here {
            return Err(format!("it was built for {}, this is {here}", m.target));
        }
        let slot = if m.ports.is_empty() && !m.host && !m.driver {
            None
        } else {
            let s = (0..SLOTS).find(|s| !self.insts.values().any(|i| i.slot == Some(*s))).ok_or("all places on the graph are taken")?;
            self.desk.clear(s).map_err(|e| e.to_string())?;
            Some(s)
        };
        let name = format!("{}#{}", m.id, self.number());
        let key = base::random_hex(16).map_err(|e| e.to_string())?;
        let data = self.root.join("data").join(&m.id);
        fs::create_dir_all(&data).map_err(|e| e.to_string())?;
        let (mine, theirs) = UnixStream::pair().map_err(|e| e.to_string())?;
        let _ = mine.set_nonblocking(true);
        let both = theirs.try_clone().map_err(|e| e.to_string())?;
        let mut c = Command::new(pack.exec());
        c.args(&m.args).current_dir(&data).stdin(Stdio::null()).stdout(OwnedFd::from(theirs)).stderr(OwnedFd::from(both));
        c.env("PROTOSS_BUS", self.run.join("bus.sock")).env("PROTOSS_ARENA", &self.arena.path).env("PROTOSS_INSTANCE", &name).env("PROTOSS_KEY", &key);
        c.env("PROTOSS_DIR", &pack.dir).env("PROTOSS_DATA", &data).env("PROTOSS_ROOT", &self.root).env("PROTOSS_RUN", &self.run).env_remove("PROTOSS_CORE");
        let child = sys::tie(&mut c).spawn().map_err(|e| format!("{}: {e}", pack.exec().display()))?;
        let i = Inst { name: name.clone(), pack: pack.clone(), pid: child.id() as i32, key, conn: None, phase: Phase::Starting, since: now(), slot, log: Some(mine), hello: Value::Null, turned: BTreeMap::new(), revive };
        self.insts.insert(name.clone(), i);
        Ok(name)
    }

    /// An instance says who it is.
    pub fn joined(&mut self, c: u64, args: &Value) -> Result<Value, Fault> {
        let (name, key) = (args.at("instance").text().to_string(), args.at("key").text());
        let i = self.insts.get_mut(&name).filter(|i| i.phase == Phase::Starting && i.conn.is_none() && i.key == key).ok_or(Fault::new("Denied", "the core did not start this"))?;
        // it has to know every command its contracts promise
        let commands = args.at("commands");
        let missing: Vec<&str> = i.pack.contracts.iter().flat_map(|d| d.commands()).filter(|c| commands.find(c).is_none()).collect();
        if !missing.is_empty() {
            let f = Fault::new("BrokenPromise", format!("its contracts promise {}, but it does not answer to that", missing.join(", ")));
            sys::end(i.pid);
            self.say(&name, f.message.clone());
            return Err(f);
        }
        (i.conn, i.hello, i.phase, i.since) = (Some(c), args.clone(), Phase::Joined, now());
        let m = &i.pack.manifest;
        let outs = m.ports.iter().filter(|p| p.dir == contract::Dir::Out).map(|p| if let contract::Sort::Audio(n) = p.sort { p.first + n } else { 0 }).max().unwrap_or(0);
        let sched = match () {
            _ if m.driver && !self.policy.at("driver").is_null() => self.policy.at("driver"),
            _ if m.host || m.driver => self.policy.at("host"),
            _ => self.policy.at("node"),
        }.clone();
        let r = obj! { "id" => &m.id, "slot" => i.slot, "outs" => outs, "sched" => sched };
        if let Some(c) = self.conns.get_mut(&c) {
            c.who = Who::Module(name);
        }
        Ok(r)
    }

    /// Give an instance the state it goes on from.
    pub fn load(&mut self, inst: &str, state: Option<(i64, Value)>) {
        self.phase(inst, Phase::Loading);
        let patience = self.insts.get(inst).map_or(5_000, |i| i.pack.manifest.start_ms) as i64;
        let args = state.map_or(Value::new(), |(n, v)| obj! { "schema" => n, "state" => v });
        self.ask(inst, "_.load", args, Then::Loaded, patience);
    }

    /// From now on this instance is the module. The one before, if any, is told to go.
    pub fn take_over(&mut self, inst: &str) -> Option<String> {
        let id = self.insts.get(inst)?.pack.manifest.id.clone();
        self.phase(inst, Phase::Live);
        if let Some(i) = self.insts.get_mut(inst) {
            i.revive = false;
        }
        self.failed.remove(&id);
        self.down.remove(&id);
        let before = self.live.insert(id, inst.into());
        self.ask(inst, "_.start", Value::new(), Then::Nothing, 5_000);
        before.filter(|b| b != inst)
    }

    /// Ask an instance to go. It is made to after a while.
    pub fn retire(&mut self, inst: &str) {
        if self.insts.get(inst).is_some_and(|i| i.phase != Phase::Stopping) {
            self.phase(inst, Phase::Stopping);
            self.ask(inst, "_.stop", Value::new(), Then::Nothing, 2_000);
        }
    }

    fn read_log(&mut self, n: &str) {
        let mut buf = [0u8; 16 << 10];
        let Some(i) = self.insts.get_mut(n) else { return };
        let Some(l) = &mut i.log else { return };
        let got = l.read(&mut buf);
        match got {
            Ok(k @ 1..) => String::from_utf8_lossy(&buf[..k]).lines().filter(|l| !l.trim().is_empty()).for_each(|l| self.say(n, l)),
            Err(e) if e.kind() == ErrorKind::WouldBlock => {}
            _ => i.log = None,
        }
    }

    /// Look for programs that have ended.
    fn reap(&mut self) {
        let over: Vec<(String, String)> = self.insts.iter().filter_map(|(n, i)| Some((n.clone(), sys::ended(i.pid)?))).collect();
        for (n, how) in over {
            self.read_log(&n);
            // what it said before it ended still counts
            if let Some(c) = self.insts.get(&n).and_then(|i| i.conn) {
                self.hear(c);
            }
            let Some(i) = self.insts.remove(&n) else { continue };
            if let Some(c) = i.conn {
                self.conns.remove(&c);
            }
            let id = i.pack.manifest.id.clone();
            let lost: Vec<i64> = self.pending.iter().filter(|(_, p)| p.inst == n).map(|(k, _)| *k).collect();
            for p in lost {
                if let Some(p) = self.pending.remove(&p).filter(|p| !matches!(p.then, Then::Loaded | Then::Nothing | Then::Ponged)) {
                    let f = Fault::new("ModuleGone", format!("{id} {how} while it was working on {}", p.cmd));
                    self.answered(p, Err(f));
                }
            }
            if i.phase == Phase::Stopping {
                continue;
            }
            self.crashed(&i, &how);
        }
    }

    /// The last lines of an instance.
    pub fn tail(&self, who: &str, n: usize) -> Vec<Value> {
        let mut l: Vec<Value> = self.log.iter().rev().filter(|v| v.at("who").text() == who).take(n).map(|v| v.at("line").clone()).collect();
        l.reverse();
        l
    }

    fn crashed(&mut self, i: &Inst, how: &str) {
        let id = i.pack.manifest.id.clone();
        self.say(&i.name, how);
        let report = obj! { "module" => &id, "version" => i.pack.key(), "how" => how, "time" => base::wall_time(), "log" => self.tail(&i.name, 40) };
        let _ = base::write_whole(&self.root.join("log").join(format!("crash-{id}.json")), report.pretty().as_bytes());
        let counted = self.live.get(&id) == Some(&i.name);
        if counted {
            self.live.remove(&id);
            self.wire();
        }
        self.publish(None, "module.crashed", &report);
        if self.change_lost(&i.name, how) || self.leaving.is_some() {
            return;
        }
        if !counted && !i.revive {
            return;
        }
        if self.trial_lost(&id, &format!("{id} {how}")) {
            return;
        }
        let t = now();
        self.crashes.retain(|(at, _)| t - at < 60_000);
        self.crashes.push((t, id.clone()));
        if self.crashes.iter().filter(|(_, m)| *m == id).count() >= TRIES {
            self.give_up(&id, &format!("{how}, {TRIES} times within a minute"));
            return self.release();
        }
        if let Err(e) = self.spawn(&i.pack, true) {
            self.give_up(&id, &e);
        }
    }

    pub fn give_up(&mut self, id: &str, why: &str) {
        self.say(id, format!("given up on: {why}"));
        self.failed.insert(id.into(), why.into());
        self.publish(None, "module.failed", &obj! { "module" => id, "why" => why });
    }

    /// Everything that depends on time.
    fn clock(&mut self) {
        let t = now();
        let late: Vec<i64> = self.pending.iter().filter(|(_, p)| t >= p.until).map(|(k, _)| *k).collect();
        for k in late {
            if let Some(p) = self.pending.remove(&k) {
                let f = Fault::new("Timeout", format!("{}: no answer in time", p.cmd));
                self.answered(p, Err(f));
            }
        }
        let (over, wait): (Vec<Held>, Vec<Held>) = std::mem::take(&mut self.held).into_iter().partition(|h| t >= h.until);
        self.held = wait;
        for h in over {
            self.reply(h.conn, h.msg.at("id"), Err(Fault::new("Timeout", "the module was being replaced")));
        }
        let mut revive = vec![];
        let mut ping = vec![];
        let mut kill = vec![];
        for (n, i) in &self.insts {
            let (age, start) = (t - i.since, i.pack.manifest.start_ms as i64);
            match i.phase {
                Phase::Starting | Phase::Loading if age > start => kill.push((n.clone(), format!("was not ready after {start} ms"))),
                Phase::Stopping if age > 1_500 => kill.push((n.clone(), "did not go by itself".into())),
                Phase::Live if age > HANGS_MS => kill.push((n.clone(), "hangs: it does not answer any more".into())),
                Phase::Live if age > 2_000 && !self.pending.values().any(|p| p.inst == *n && matches!(p.then, Then::Ponged)) => ping.push(n.clone()),
                Phase::Joined | Phase::Ready if i.revive => revive.push((n.clone(), i.phase)),
                _ => {}
            }
        }
        for (n, why) in kill {
            if let Some(i) = self.insts.get_mut(&n) {
                i.since = t;
                sys::end(i.pid);
            }
            self.say(&n, why);
        }
        for n in ping {
            self.ask(&n, "_.ping", Value::new(), Then::Ponged, HANGS_MS + 5_000);
        }
        for (n, p) in revive {
            if p == Phase::Joined {
                let Some(m) = self.insts.get(&n).map(|i| i.pack.manifest.clone()) else { continue };
                let s = self.state_for(&m);
                self.load(&n, s);
            } else {
                self.take_over(&n);
                self.wire();
                self.say(&n, "is back");
                self.release();
            }
        }
        if t - self.kept > 5_000 {
            self.write_keeps();
        }
        if let Some((code, until)) = self.leaving {
            if self.insts.is_empty() || t > until {
                self.write_keeps();
                self.quit = Some(code);
            }
        }
    }

    /// Stop everything and end with this code.
    pub fn leave(&mut self, code: i32) {
        self.say("core", format!("leaving ({code})"));
        self.leaving = Some((code, now() + 4_000));
        self.change = None;
        let all: Vec<(String, String, Phase)> = self.insts.values().map(|i| (i.name.clone(), i.pack.manifest.id.clone(), i.phase)).collect();
        for (n, id, p) in all {
            if p == Phase::Live {
                self.ask(&n, "_.save", Value::new(), Then::Saved(id), 1_500);
            }
            self.retire(&n);
        }
    }

    // --- state ---------------------------------------------------------------------------------------------------------

    pub fn reload_keeps(&mut self) {
        self.load_keeps();
    }

    fn load_keeps(&mut self) {
        // every format a module ever saved has a file of its own; the one written last counts
        let mut l: Vec<_> = fs::read_dir(self.root.join("state")).into_iter().flatten().flatten().filter_map(|f| Some((f.metadata().ok()?.modified().ok()?, f.path()))).collect();
        l.sort();
        for (_, p) in l {
            let Some((id, n)) = p.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_suffix(".json")?.rsplit_once('.')) else { continue };
            if let (Ok(n), Some(v)) = (n.parse(), fs::read_to_string(&p).ok().and_then(|t| base::parse(&t).ok())) {
                self.keeps.insert(id.into(), (n, v, false));
            }
        }
    }

    pub fn write_keeps(&mut self) {
        self.kept = now();
        for (id, (n, v, new)) in &mut self.keeps {
            if std::mem::take(new) {
                if let Err(e) = base::write_whole(&self.root.join("state").join(format!("{id}.{n}.json")), v.to_string().as_bytes()) {
                    eprintln!("[core] the state of {id} could not be saved: {e}");
                    *new = true;
                }
            }
        }
    }

    /// The newest state a module of this kind can read.
    pub fn state_for(&self, m: &contract::Manifest) -> Option<(i64, Value)> {
        if let Some((n, v, _)) = self.keeps.get(&m.id).filter(|(n, ..)| m.reads.contains(n)) {
            return Some((*n, v.clone()));
        }
        let mut reads = m.reads.clone();
        reads.sort();
        reads.iter().rev().find_map(|n| Some((*n, base::parse(&fs::read_to_string(self.root.join("state").join(format!("{}.{n}.json", m.id))).ok()?).ok()?)))
    }

    // --- the audio graph -----------------------------------------------------------------------------------------------

    /// The place a name like `tone:out` means now. What goes to the sound card and comes from it goes through the host's hands.
    fn place(&self, name: &str) -> Option<(u8, contract::Port)> {
        let (id, port) = name.split_once(':')?;
        let i = self.insts.get(self.live.get(id)?)?;
        let p = i.pack.manifest.port(port)?.clone();
        Some((if i.pack.manifest.driver { self.at(|m| m.host)? } else { i.slot? as u8 }, p))
    }

    /// The place of the first living module of a sort.
    fn at(&self, is: impl Fn(&contract::Manifest) -> bool) -> Option<u8> {
        self.live.values().filter_map(|n| self.insts.get(n)).filter(|i| is(&i.pack.manifest)).find_map(|i| Some(i.slot? as u8))
    }

    /// The graph as the wires and the living modules make it.
    pub fn draw(&self, wires: &[(String, String)]) -> Result<rt::Graph, Fault> {
        let mut l = vec![];
        for (a, b) in wires {
            let (Some((from, p)), Some((to, q))) = (self.place(a), self.place(b)) else { continue };
            let channels = match (p.sort, q.sort) {
                (contract::Sort::Audio(n), contract::Sort::Audio(m)) => n.min(m) as u8,
                _ => 0,
            };
            l.push((to, rt::Edge { from, first: p.first as u8, to: q.first as u8, channels, late: q.late }));
        }
        let nodes: Vec<u8> = self.live.values().filter_map(|n| self.insts.get(n)).filter(|i| !i.pack.manifest.host && !i.pack.manifest.driver).filter_map(|i| Some(i.slot? as u8)).collect();
        rt::Graph::new(self.at(|m| m.host), &nodes, &l).map(|g| rt::Graph { driver: self.at(|m| m.driver), ..g }).map_err(|e| {
            let name = |s: &usize| self.insts.values().find(|i| i.slot == Some(*s)).map_or(String::new(), |i| i.pack.manifest.id.clone());
            match e {
                rt::GraphError::Circle(s) => Fault::new("Circle", format!("{} would wait for each other", s.iter().map(name).collect::<Vec<_>>().join(", "))),
                rt::GraphError::Full(s) => Fault::new("TooMany", format!("{} has all the wires it can take", name(&s))),
            }
        })
    }

    /// Play the graph as it is now, from the next period on.
    pub fn wire(&mut self) {
        match self.draw(&self.wires) {
            Ok(g) => self.desk.play(&self.arena, &g),
            Err(e) => self.say("graph", format!("left as it was: {e}")),
        }
    }

    pub fn write_wires(&mut self) {
        let l = |w: &[(String, String)]| w.iter().map(|(a, b)| Value::from(vec![a, b])).collect::<Vec<_>>();
        let v = obj! { "wires" => l(&self.wires), "offered" => l(&self.offered) };
        if let Err(e) = base::write_whole(&self.root.join("graph.json"), v.pretty().as_bytes()) {
            self.say("graph", format!("could not be saved: {e}"));
        }
    }

    // --- small things --------------------------------------------------------------------------------------------------

    fn audit(&mut self, who: &str, cmd: &str, args: &Value) {
        let p = self.root.join("log").join("audit.log");
        if fs::metadata(&p).is_ok_and(|m| m.len() > 4 << 20) {
            let _ = fs::rename(&p, p.with_extension("old"));
        }
        let mut a = args.to_string();
        if a.len() > 400 {
            a = a.chars().take(400).chain("...".chars()).collect();
        }
        let line = obj! { "time" => base::wall_time(), "who" => who, "cmd" => cmd, "args" => a };
        let _ = fs::File::options().create(true).append(true).open(p).and_then(|mut f| f.write_all((line.to_string() + "\n").as_bytes()));
    }

    /// Modules as everyone sees them, the core left out.
    /// A module's parameters with the values they have now.
    pub fn params(&self, id: &str) -> Option<Value> {
        let i = self.live.get(id).and_then(|n| self.insts.get(n))?;
        let kept = self.keeps.get(id).map(|k| k.1.at("params"));
        let one = |p: &Value| {
            let n = p.at("id").text();
            let v = i.turned.get(n).or_else(|| kept.and_then(|k| k.find(n))).unwrap_or(p.at("default"));
            p.clone().with("value", v.clone())
        };
        Some(i.hello.at("params").list().iter().map(one).collect::<Vec<Value>>().into())
    }

    pub fn modules(&self) -> Vec<Value> {
        let one = |(id, p): (&String, &Pack)| {
            let i = self.live.get(id).and_then(|n| self.insts.get(n));
            let state = match i {
                Some(i) => if i.phase == Phase::Live { "live" } else { "stopping" },
                None if self.failed.contains_key(id) => "failed",
                None if self.down.contains(id) => "stopped",
                None => "starting",
            };
            let v = p.manifest.brief().with("key", p.key()).with("state", state).with("adapter", p.manifest.kind == Kind::Adapter);
            let v = i.map_or(v.clone(), |i| v.with("pid", i.pid).with("instance", &i.name).with("slot", i.slot));
            self.failed.get(id).map_or(v.clone(), |w| v.with("why", w))
        };
        self.plan.set.iter().filter(|(_, p)| p.manifest.kind != Kind::Core).map(one).collect()
    }
}
