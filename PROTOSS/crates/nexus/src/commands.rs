//! What the core itself answers to.

use crate::change::{misfit, Asker};
use crate::core::{now, Nexus, Out, Phase, Then, Who, OWN};
use base::{obj, Fault, Value};
use contract::{Kind, Pack, Plan, Sort};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// Name, arguments (`?`: may be left out), help.
pub const COMMANDS: &[(&str, &str, &str)] = &[
    ("core.hello", "client:str?", "says who is at this end; for the log"),
    ("core.info", "", "what is running: versions, generation, uptime, whether a change is on trial"),
    ("core.help", "about:str?", "every command there is, with its arguments; 'about' narrows it down: tone, or tone.play"),
    ("core.sub", "topic:str", "from now on send what happens under a topic: gen.settled, tone.*, *"),
    ("core.unsub", "topic:str", "no more of that"),
    ("core.log", "last:int? who:str?", "the last lines the modules and the core have written"),
    ("core.keep", "", "(for modules) here is my state, in case I crash"),
    ("core.exit", "how:str?", "stop everything: mpc (back to MPC OS, the default), poweroff, restart"),
    ("module.list", "", "all modules, their versions and how they are"),
    ("module.info", "id:str", "everything about one: manifest, contracts, commands, parameters, who it is joined to"),
    ("module.stop", "id:str", "stop one until it is started again"),
    ("module.start", "id:str", "start one that was stopped or given up on"),
    ("module.restart", "id:str", "a new instance of the same version takes over, with the state of the old one"),
    ("pkg.list", "", "all packages on the card"),
    ("pkg.install", "path:str", "put a package file on the card; nothing is started"),
    ("pkg.clean", "keep:int?", "delete packages that the last generations do not use"),
    ("gen.list", "", "all generations: the sets that ran"),
    ("gen.current", "", "the one that runs, and whether it is on trial"),
    ("gen.plan", "add:list? remove:list?", "would this change fit? who gets what from whom, which adapters; nothing is changed"),
    ("gen.switch", "add:list? remove:list? reason:str? wait:bool? fresh:bool?", "change the set while it plays. add: package files, or names (tone, tone@1.2.0). wait: answer after the trial (default) or right after the change. fresh: a new version that cannot read the old state starts from nothing"),
    ("gen.back", "to:int?", "go back to the generation before, or to any"),
    ("gen.confirm", "", "yes, the device can still be reached: ends the trial of a change that asks for it"),
    ("graph.show", "", "the wires, the order of work, and all ports"),
    ("graph.connect", "from:str to:str", "put in a wire: tone:out to host:main"),
    ("graph.disconnect", "from:str to:str", "take a wire out"),
    ("param.list", "module:str?", "all parameters with their ranges and values"),
    ("param.set", "module:str id:str value:num", "set one"),
    ("rt.stats", "", "how long each module takes in a period, and who was late"),
    ("rt.reset", "", "start counting anew"),
];

fn asked<'a>(args: &'a Value, cmd: &str) -> Result<&'a Value, Fault> {
    let known = COMMANDS.iter().find(|c| c.0 == cmd).ok_or(Fault::new("UnknownCommand", format!("there is no {cmd}; try core.help")))?.1;
    let list: Vec<(&str, &str, bool)> = known.split_whitespace().filter_map(|a| a.split_once(':')).map(|(n, t)| (n, t.trim_end_matches('?'), t.ends_with('?'))).collect();
    if cmd == "core.keep" || cmd == "core.hello" {
        return Ok(args);
    }
    if let Some((k, _)) = args.members().iter().find(|(k, _)| !list.iter().any(|(n, ..)| n == k)) {
        return Err(Fault::args(format!("{cmd} knows no argument '{k}'; it takes: {known}")));
    }
    for (n, t, may) in list {
        let v = args.at(n);
        let fits = match t {
            _ if v.is_null() => may,
            "int" => v.int().is_some(),
            "num" => v.num().is_some(),
            "bool" => v.bool().is_some(),
            "list" => matches!(v, Value::Arr(_)),
            _ => v.str().is_some(),
        };
        if !fits {
            return Err(Fault::args(format!("{cmd}: '{n}' has to be there, as {t}")));
        }
    }
    Ok(args)
}

impl Nexus {
    pub fn command(&mut self, conn: u64, who: &Who, id: &Value, cmd: &str, args: &Value) -> Out {
        match self.answer(conn, who, id, cmd, args) {
            Ok(o) => o,
            Err(f) => Out::Now(Err(f)),
        }
    }

    fn module_id(&self, args: &Value) -> Result<String, Fault> {
        let id = args.at("id").text();
        if self.plan.set.get(id).is_some_and(|p| p.manifest.kind != Kind::Core) { Ok(id.into()) } else { Err(Fault::new("NoModule", format!("there is no module '{id}'"))) }
    }

    /// The set after a change, and what it is made of.
    fn planned(&mut self, args: &Value) -> Result<(Plan, Vec<String>), Fault> {
        let mut roots: BTreeMap<String, Pack> = self.plan.set.iter().filter(|(_, p)| p.manifest.kind != Kind::Adapter).map(|(k, p)| (k.clone(), p.clone())).collect();
        let mut what = vec![];
        for r in args.at("remove").list() {
            let r = r.text();
            let p = roots.remove(r).ok_or(Fault::new("NoModule", format!("there is no module '{r}'")))?;
            if p.manifest.kind == Kind::Core {
                return Err(Fault::args("the core can be replaced, but not removed"));
            }
            what.push(format!("without {r}"));
        }
        for a in args.at("add").list() {
            let a = a.text();
            let p = if a.contains('/') || a.ends_with(".pmod") {
                self.install(a)?
            } else {
                self.store.choose(a).ok_or(Fault::new("NoPackage", format!("there is no package '{a}' on the card; see pkg.list")))?
            };
            what.push(format!("{} {}", p.manifest.id, p.manifest.version));
            // adapters are only put on the shelf: the plan takes them if somebody needs them
            if p.manifest.kind != Kind::Adapter {
                roots.insert(p.manifest.id.clone(), p);
            }
        }
        let roots: Vec<Pack> = roots.into_values().collect();
        Ok((contract::plan(&roots, &self.store.list(), &self.plan.set).map_err(misfit)?, what))
    }

    fn install(&mut self, path: &str) -> Result<Pack, Fault> {
        let bytes = std::fs::read(Path::new(path)).map_err(|e| Fault::new("NoPackage", format!("{path}: {e}")))?;
        let p = self.store.install(&bytes).map_err(|e| Fault::new("BadPackage", format!("{path}: {e}")))?;
        self.say("core", format!("installed {} {}", p.manifest.id, p.key()));
        Ok(p)
    }

    /// New versions that could not read the state of the ones they replace.
    fn unreadable(&self, plan: &Plan) -> Vec<String> {
        let one = |(id, p): (&String, &Pack)| {
            let has = self.plan.set.get(id)?;
            (has.key() != p.key() && self.keeps.contains_key(id) && !p.manifest.reads.contains(&has.manifest.schema))
                .then(|| format!("{id} {} cannot read the state of {} (format {}, it reads {:?})", p.manifest.version, has.manifest.version, has.manifest.schema, p.manifest.reads))
        };
        plan.set.iter().filter_map(one).collect()
    }

    fn describe(&self, plan: &Plan) -> Value {
        let mut l: BTreeMap<&str, Vec<String>> = BTreeMap::new();
        for ((m, c), (p, v)) in &plan.binds {
            if !OWN.contains(&c.as_str()) {
                l.entry(m).or_default().push(format!("{c}@{} from {p}", v.short()));
            }
        }
        let step = |id: &String| {
            let (was, is) = (self.plan.set.get(id), plan.set.get(id));
            let v = |p: Option<&Pack>| p.map(|p| p.key());
            (v(was) != v(is)).then(|| obj! { "module" => id, "from" => v(was), "to" => v(is), "gap" => was.is_some() && is.is_some_and(|p| !p.manifest.overlap && p.manifest.kind != Kind::Core) })
        };
        let all: BTreeSet<&String> = self.plan.set.keys().chain(plan.set.keys()).collect();
        obj! { "steps" => all.into_iter().filter_map(step).collect::<Vec<_>>(), "adapters" => plan.adapters.clone(),
               "binds" => Value::Obj(l.into_iter().map(|(k, v)| (k.to_string(), v.into())).collect()), "state" => self.unreadable(plan) }
    }

    fn answer(&mut self, conn: u64, who: &Who, id: &Value, cmd: &str, args: &Value) -> Result<Out, Fault> {
        let args = asked(args, cmd)?;
        let now_ = |v: Value| Ok(Out::Now(Ok(v)));
        let done = || Ok(Out::Now(Ok(Value::Null)));
        // a module may ask to be let in, save itself, listen and look around; changing the system is for people and agents,
        // and for the workbench, which passes on what they want
        match cmd {
            "core.hello" if args.find("instance").is_some() => return self.joined(conn, args).map(|v| Out::Now(Ok(v))),
            "core.hello" => {
                let name = args.at("client").str().unwrap_or("client").to_string();
                if let (Some(c), Who::Client(_)) = (self.conns.get_mut(&conn), who) {
                    c.who = Who::Client(name);
                }
                return now_(obj! { "core" => env!("CARGO_PKG_VERSION"), "gen" => self.gen.as_ref().map(|g| g.n) });
            }
            "core.keep" => {
                if let Who::Module(n) = who {
                    if let Some(i) = self.insts.get_mut(n).filter(|i| i.phase == Phase::Live) {
                        i.turned.clear();
                        self.keeps.insert(i.pack.manifest.id.clone(), (i.pack.manifest.schema, args.clone(), true));
                    }
                }
                return done();
            }
            _ => {}
        }
        let asker = |wait: bool| Some(Asker { conn, id: id.clone(), wait });
        match cmd {
            "core.info" => {
                let trial = self.trial.as_ref().map(|t| obj! { "gen" => t.gen, "back" => t.back, "ms" => (t.until - now()).max(0), "confirm" => t.confirm.is_some() });
                now_(obj! {
                    "core" => env!("CARGO_PKG_VERSION"), "key" => self.core.clone(), "gen" => self.gen.as_ref().map(|g| g.n), "trial" => trial, "changing" => self.change.is_some(),
                    "up_ms" => now() - self.started, "machine" => format!("{}-{}", std::env::consts::ARCH, std::env::consts::OS), "pid" => std::process::id(),
                    "modules" => self.modules().into_iter().map(|m| obj! { "id" => m.at("id"), "version" => m.at("version"), "state" => m.at("state") }).collect::<Vec<_>>(),
                    "root" => self.root.display().to_string(), "run" => self.run.display().to_string(),
                })
            }
            "core.help" => {
                let about = args.at("about").text();
                let mut l: Vec<(String, Value)> = COMMANDS.iter().map(|(n, a, h)| {
                    let a = a.split_whitespace().filter_map(|a| a.split_once(':')).map(|(n, t)| (n.to_string(), obj! { "type" => t.trim_end_matches('?'), "needed" => !t.ends_with('?') })).collect();
                    (n.to_string(), obj! { "help" => *h, "args" => Value::Obj(a) })
                }).collect();
                for i in self.live.values().filter_map(|n| self.insts.get(n)) {
                    let newest = |c: &str| self.plan.provider(c.split('.').next().unwrap_or(""), None).is_some_and(|(p, _)| p == i.pack.manifest.id);
                    l.extend(i.hello.at("commands").members().iter().filter(|(c, _)| newest(c)).cloned());
                }
                l.retain(|(n, _)| about.is_empty() || n == about || n.strip_prefix(about).is_some_and(|r| r.starts_with('.')));
                if l.is_empty() {
                    return Err(Fault::new("UnknownCommand", format!("nothing here is called '{about}'")));
                }
                now_(Value::Obj(l))
            }
            "core.sub" | "core.unsub" => {
                let t = args.at("topic").text().to_string();
                if let Some(c) = self.conns.get_mut(&conn) {
                    c.subs.retain(|s| *s != t);
                    if cmd == "core.sub" {
                        c.subs.push(t);
                    }
                }
                done()
            }
            "core.log" => {
                let (n, who) = (args.at("last").int().unwrap_or(50).clamp(0, 1000) as usize, args.at("who").text());
                let l: Vec<Value> = self.log.iter().filter(|l| who.is_empty() || l.at("who").text().split('#').next() == Some(who) || l.at("who").text() == who).cloned().collect();
                now_(l[l.len().saturating_sub(n)..].to_vec().into())
            }
            "core.exit" => {
                let code = match args.at("how").str() {
                    None | Some("mpc") => 0,
                    Some("poweroff") => 10,
                    Some("restart") => 20,
                    Some(h) => return Err(Fault::args(format!("how: '{h}' is none of mpc, poweroff, restart"))),
                };
                self.reply(conn, id, Ok(Value::Null));
                self.leave(code);
                Ok(Out::Later)
            }
            "module.list" => now_(self.modules().into()),
            "module.info" => {
                let m = self.module_id(args)?;
                let p = &self.plan.set[&m];
                let i = self.live.get(&m).and_then(|n| self.insts.get(n));
                let gets: Vec<String> = self.plan.binds.iter().filter(|((a, _), _)| *a == m).map(|((_, c), (p, v))| format!("{c}@{} from {}", v.short(), if p == "nexus" { "the core" } else { p })).collect();
                let gives: Vec<String> = self.plan.binds.iter().filter(|(_, (p, _))| *p == m).map(|((a, c), (_, v))| format!("{c}@{} to {a}", v.short())).collect();
                let hello = i.map_or(Value::Null, |i| i.hello.clone());
                now_(obj! { "manifest" => &p.manifest.json, "key" => p.key(), "gets" => gets, "gives" => gives, "commands" => hello.at("commands"), "params" => hello.at("params"),
                            "state" => self.keeps.get(&m).map(|(n, v, _)| obj! { "schema" => *n, "state" => v }) })
            }
            "module.stop" => {
                let m = self.module_id(args)?;
                let n = self.live.remove(&m).ok_or_else(|| self.absent(&m))?;
                self.down.insert(m.clone());
                self.wire();
                self.ask(&n, "_.save", Value::new(), Then::Saved(m.clone()), 1_500);
                self.retire(&n);
                self.publish(None, "module.stopped", &obj! { "module" => m });
                done()
            }
            "module.start" => {
                let m = self.module_id(args)?;
                if self.live.contains_key(&m) || self.holding(&m) {
                    return Err(Fault::new("Busy", format!("{m} is running or about to")));
                }
                let p = self.plan.set[&m].clone();
                self.crashes.retain(|(_, c)| *c != m);
                self.failed.remove(&m);
                self.down.remove(&m);
                self.spawn(&p, true).map_err(|e| Fault::new("CannotStart", e))?;
                done()
            }
            "module.restart" => {
                let m = self.module_id(args)?;
                if !self.live.contains_key(&m) {
                    return Err(self.absent(&m));
                }
                self.again(BTreeSet::from([m]), asker(false))?;
                Ok(Out::Later)
            }
            "pkg.list" => {
                let used = |p: &Pack| self.plan.set.get(&p.manifest.id).is_some_and(|q| q.key() == p.key());
                now_(self.store.list().iter().map(|p| p.manifest.brief().with("key", p.key()).with("kind", format!("{:?}", p.manifest.kind).to_lowercase()).with("used", used(p))).collect::<Vec<_>>().into())
            }
            "pkg.install" => {
                let p = self.install(args.at("path").text())?;
                now_(p.manifest.brief().with("key", p.key()))
            }
            "pkg.clean" => now_(self.store.clean(args.at("keep").int().unwrap_or(10).clamp(2, 1000) as usize)?.into()),
            "gen.list" => now_(self.store.gens().iter().map(|g| g.value()).collect::<Vec<_>>().into()),
            "gen.current" => now_(self.gen.as_ref().map_or(Value::Null, |g| g.value()).with("trial", self.trial.is_some()).with("changing", self.change.is_some())),
            "gen.plan" => {
                let (p, _) = self.planned(args)?;
                now_(self.describe(&p))
            }
            "gen.switch" => {
                let (p, what) = self.planned(args)?;
                let bad = self.unreadable(&p);
                if !bad.is_empty() && args.at("fresh").bool() != Some(true) {
                    return Err(Fault::new("StateLost", format!("{}; say \"fresh\":true to start it from nothing", bad.join("; "))));
                }
                if self.describe(&p).at("steps").list().is_empty() {
                    return now_(obj! { "gen" => self.gen.as_ref().map(|g| g.n), "settled" => true, "changed" => Value::Arr(vec![]) });
                }
                let reason = args.at("reason").str().map_or(what.join(", "), String::from);
                self.switch(p, &reason, asker(args.at("wait").bool().unwrap_or(true)))?;
                Ok(Out::Later)
            }
            "gen.back" => {
                let to = args.at("to").int().map(|n| n as u64).or(self.gen.as_ref().and_then(|g| g.parent)).ok_or(Fault::new("NoGeneration", "there is none before this one"))?;
                self.go_back(to, BTreeMap::new(), asker(false), None)?;
                Ok(Out::Later)
            }
            "gen.confirm" => {
                let t = self.trial.as_mut().ok_or(Fault::new("NoTrial", "no change is on trial"))?;
                t.confirm = None;
                now_(obj! { "gen" => t.gen })
            }
            "graph.show" => {
                let g = self.draw(&self.wires)?;
                let name = |s: &u8| self.insts.values().find(|i| i.slot == Some(*s as usize) && i.phase == Phase::Live).map_or(String::new(), |i| i.pack.manifest.id.clone());
                let mut ports = vec![];
                for (id, p) in &self.plan.set {
                    for q in &p.manifest.ports {
                        let sort = match q.sort { Sort::Audio(n) => format!("audio, {n} channels"), Sort::Events => "events".into() };
                        ports.push(obj! { "port" => format!("{id}:{}", q.name), "dir" => if q.dir == contract::Dir::In { "in" } else { "out" }, "sort" => sort });
                    }
                }
                let on = |w: &str| w.split_once(':').is_some_and(|(id, p)| self.live.contains_key(id) && self.plan.set.get(id).is_some_and(|m| m.manifest.port(p).is_some()));
                let wires: Vec<Value> = self.wires.iter().map(|(a, b)| obj! { "from" => a, "to" => b, "live" => on(a) && on(b) }).collect();
                now_(obj! { "wires" => wires, "stages" => g.stages.iter().map(|s| s.iter().map(name).collect::<Vec<_>>()).collect::<Vec<_>>(), "host" => g.host.as_ref().map(name), "driver" => g.driver.as_ref().map(name), "ports" => ports })
            }
            "graph.connect" | "graph.disconnect" => {
                let w = (args.at("from").text().to_string(), args.at("to").text().to_string());
                let mut wires = self.wires.clone();
                let there = wires.iter().position(|x| *x == w);
                if cmd == "graph.connect" {
                    let port = |n: &str| n.split_once(':').and_then(|(id, p)| self.plan.set.get(id)?.manifest.port(p).cloned()).ok_or(Fault::new("NoPort", format!("there is no port '{n}'; see graph.show")));
                    let (a, b) = (port(&w.0)?, port(&w.1)?);
                    if (a.dir, b.dir) != (contract::Dir::Out, contract::Dir::In) || matches!(a.sort, Sort::Events) != matches!(b.sort, Sort::Events) {
                        return Err(Fault::args("a wire goes from an output to an input of the same sort"));
                    }
                    if there.is_none() {
                        wires.push(w);
                    }
                } else {
                    wires.remove(there.ok_or(Fault::new("NoWire", format!("there is no wire from {} to {}", w.0, w.1)))?);
                }
                self.draw(&wires)?;
                self.wires = wires;
                self.wire();
                self.write_wires();
                done()
            }
            "param.list" => {
                let want = args.at("module").text();
                let l: Vec<(String, Value)> = self.live.iter().filter(|(id, _)| want.is_empty() || *id == want).filter_map(|(id, _)| Some((id.clone(), self.params(id)?))).filter(|(_, p)| !p.list().is_empty()).collect();
                now_(Value::Obj(l))
            }
            "param.set" => {
                let m = args.at("module").text().to_string();
                let n = self.live.get(&m).cloned().ok_or_else(|| self.absent(&m))?;
                let p = args.at("id").text().to_string();
                self.ask(&n, "_.set", obj! { "id" => &p, "value" => args.at("value") }, Then::Set(conn, id.clone(), m, p), 5_000);
                Ok(Out::Later)
            }
            "rt.stats" => {
                let b = self.arena.block();
                let period = if b.rate == 0 { 0.0 } else { b.frames as f64 * 1e6 / b.rate as f64 };
                let l: Vec<_> = self.live.iter().filter_map(|(id, n)| Some((id, self.arena.stats(self.insts.get(n)?.slot?)))).collect();
                let us = |ns: u64| (ns as f64 / 10.0).round() / 100.0;
                let (late, out) = (l.iter().map(|(_, s)| s.late).sum::<u64>(), l.iter().filter(|(_, s)| s.left_out).map(|(id, _)| (*id).clone()).collect::<Vec<_>>());
                let l = l.iter().map(|(id, s)| {
                    let mean = |sum: u64| us(sum / s.count.max(1));
                    obj! { "module" => *id, "periods" => s.count, "mean_us" => mean(s.sum), "p99_us" => us(s.quantile(0.99)), "p999_us" => us(s.quantile(0.999)), "worst_us" => us(s.worst),
                           "wake_mean_us" => mean(s.wake_sum), "wake_worst_us" => us(s.wake_worst), "late" => s.late, "left_out" => s.left_out, "events_lost" => s.lost }
                });
                now_(obj! { "period_us" => (period * 10.0).round() / 10.0, "frames" => b.frames, "rate" => b.rate, "sample" => b.sample, "late" => late, "left_out" => out, "modules" => l.collect::<Vec<_>>() })
            }
            "rt.reset" => {
                self.desk.reset_stats()?;
                done()
            }
            _ => Err(Fault::new("UnknownCommand", format!("there is no {cmd}"))),
        }
    }
}
