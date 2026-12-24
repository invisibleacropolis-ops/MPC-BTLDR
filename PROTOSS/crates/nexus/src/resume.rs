//! One core taking the place of another. The process stays the same, so the modules stay its children and the connections
//! stay open. What the new core has to know goes over in a file in memory.

use crate::change::{Asker, Trial};
use crate::core::{now, Conn, Inst, Nexus, Phase, Who};
use crate::sys;
use base::{b64, obj, Value};
use contract::Pack;
use rt::Arena;
use std::fs;
use std::os::fd::AsRawFd;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::Command;

/// The format of the hand-over file.
const FORMAT: i64 = 1;

impl Nexus {
    /// Become another core. Returns only if that did not work.
    pub fn hand_over(&mut self, p: &Pack) -> String {
        self.write_keeps();
        for (_, p) in std::mem::take(&mut self.pending) {
            if let crate::core::Then::Relay(c, id) | crate::core::Then::Set(c, id, ..) = p.then {
                self.reply(c, &id, Err(base::Fault::new("CoreReplaced", format!("{}: the core was replaced meanwhile; ask again", p.cmd))));
            }
        }
        let conns = self.conns.iter().map(|(n, c)| {
            let (kind, who) = match &c.who {
                Who::Client(w) => ("client", w),
                Who::Module(w) => ("module", w),
            };
            obj! { "n" => *n, "fd" => c.sock.as_raw_fd(), "kind" => kind, "who" => who, "subs" => c.subs.clone(), "lost" => c.lost, "in" => b64::encode(c.lines.rest()), "out" => b64::encode(&c.out) }
        });
        let insts = self.insts.values().map(|i| {
            let phase = if i.phase == Phase::Live { "live" } else { "stopping" };
            obj! { "name" => &i.name, "id" => &i.pack.manifest.id, "pack" => i.pack.key(), "pid" => i.pid, "key" => &i.key, "conn" => i.conn, "slot" => i.slot, "phase" => phase,
                   "log" => i.log.as_ref().map(|l| l.as_raw_fd()), "hello" => &i.hello }
        });
        let trial = self.trial.as_ref().map(|t| {
            let saved = Value::Obj(t.saved.iter().map(|(k, (n, v))| (k.clone(), Value::from(vec![Value::Int(*n), v.clone()]))).collect());
            obj! { "gen" => t.gen, "back" => t.back, "ids" => t.ids.iter().cloned().collect::<Vec<_>>(), "until" => t.until, "confirm" => t.confirm, "saved" => saved,
                   "asker" => t.asker.as_ref().map(|a| obj! { "conn" => a.conn, "id" => &a.id }) }
        });
        let v = obj! {
            "format" => FORMAT, "listener" => self.listener.as_raw_fd(), "conns" => conns.collect::<Vec<_>>(), "insts" => insts.collect::<Vec<_>>(), "trial" => trial,
            "gen" => self.gen.as_ref().map(|g| g.n), "adapters" => self.plan.adapters.clone(), "count" => self.count, "started" => self.started,
            "down" => self.down.iter().cloned().collect::<Vec<_>>(), "failed" => Value::Obj(self.failed.iter().map(|(k, v)| (k.clone(), v.into())).collect()), "log" => self.log.iter().cloned().collect::<Vec<_>>(),
        };
        let file = self.run.join("resume.json");
        let fds = |yes: bool| -> std::io::Result<()> {
            sys::survive(&self.listener, yes)?;
            self.conns.values().try_for_each(|c| sys::survive(&c.sock, yes))?;
            self.insts.values().filter_map(|i| i.log.as_ref()).try_for_each(|l| sys::survive(l, yes))
        };
        let go = || -> std::io::Result<()> {
            fs::write(&file, v.to_string())?;
            fds(true)?;
            Err(Command::new(p.exec()).args(&p.manifest.args).arg("--root").arg(&self.root).arg("--run").arg(&self.run).arg("--resume").arg(&file).env("PROTOSS_CORE", p.key()).exec())
        };
        let e = go().err().map_or(String::new(), |e| e.to_string());
        let _ = fds(false);
        e
    }

    /// Go on where the core before this one stopped.
    pub fn resume(root: &Path, run: &Path, file: &Path) -> Result<Nexus, String> {
        let io = |e: std::io::Error| e.to_string();
        let v = base::parse(&fs::read_to_string(file).map_err(io)?).map_err(|e| e.to_string())?;
        if v.at("format").int() != Some(FORMAT) {
            return Err("the core before this one hands over in a way this one does not know".into());
        }
        let fd = |v: &Value| sys::inherit(v.int().unwrap_or(-1) as i32).map_err(io);
        let mut n = Nexus::empty(root, run, fd(v.at("listener"))?.into(), Arena::open(&run.join("arena")).map_err(io)?)?;
        let _ = fs::remove_file(file);
        n.count = v.at("count").int().unwrap_or(1 << 20);
        n.started = v.at("started").int().unwrap_or_else(now);
        for c in v.at("conns").list() {
            let who = if c.at("kind").text() == "module" { Who::Module(c.at("who").text().into()) } else { Who::Client(c.at("who").text().into()) };
            let mut conn = Conn { sock: fd(c.at("fd"))?.into(), lines: Default::default(), out: b64::decode(c.at("out").text()).unwrap_or_default(), who, gone: false,
                                  subs: c.at("subs").list().iter().map(|s| s.text().into()).collect(), lost: c.at("lost").int().unwrap_or(0) as u64 };
            conn.lines.add(&b64::decode(c.at("in").text()).unwrap_or_default());
            n.conns.insert(c.at("n").int().unwrap_or(0) as u64, conn);
        }
        for i in v.at("insts").list() {
            let (name, id) = (i.at("name").text().to_string(), i.at("id").text().to_string());
            let phase = if i.at("phase").text() == "live" { Phase::Live } else { Phase::Stopping };
            if phase == Phase::Live {
                n.live.insert(id.clone(), name.clone());
            }
            let log = if i.at("log").is_null() { None } else { Some(fd(i.at("log"))?.into()) };
            let inst = Inst { name: name.clone(), pack: n.store.get(&id, i.at("pack").text())?, pid: i.at("pid").int().unwrap_or(0) as i32, key: i.at("key").text().into(), conn: i.at("conn").int().map(|c| c as u64),
                              phase, since: now(), slot: i.at("slot").int().map(|s| s as usize), log, hello: i.at("hello").clone(), turned: Default::default(), revive: false };
            n.insts.insert(name, inst);
        }
        let g = v.at("gen").int().and_then(|g| n.store.gen(g as u64)).ok_or("the generation is gone")?;
        n.plan = contract::plan(&n.store.packs(&g)?, &n.store.list(), &Default::default()).map_err(|p| p.iter().map(|p| p.to_string()).collect::<Vec<_>>().join("; "))?;
        n.gen = Some(g);
        n.down = v.at("down").list().iter().map(|s| s.text().into()).collect();
        n.failed = v.at("failed").members().iter().map(|(k, v)| (k.clone(), v.text().into())).collect();
        n.log = v.at("log").list().iter().cloned().collect();
        let t = v.at("trial");
        if !t.is_null() {
            let saved = t.at("saved").members().iter().filter_map(|(k, v)| Some((k.clone(), (v.path("0")?.int()?, v.path("1")?.clone())))).collect();
            let asker = t.at("asker");
            n.trial = Some(Trial {
                gen: t.at("gen").int().unwrap_or(0) as u64, back: t.at("back").int().map(|b| b as u64), ids: t.at("ids").list().iter().map(|s| s.text().into()).collect(),
                until: t.at("until").int().unwrap_or(0), slow: None, confirm: t.at("confirm").int(), saved, asker: asker.at("conn").int().map(|c| Asker { conn: c as u64, id: asker.at("id").clone(), wait: true }),
            });
        }
        n.reload_keeps();
        n.say("core", format!("{} goes on with {} modules", n.core.clone().unwrap_or_default(), n.live.len()));
        Ok(n)
    }
}
