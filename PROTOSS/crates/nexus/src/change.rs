//! Going from one set of modules to another while the device plays.
//!
//! 1. **Warm**: the new versions are started beside the old ones and say what they can do.
//! 2. **Save**: the old ones hand over their state. From here on requests for them wait.
//! 3. **Clear**: a module that holds something only one can hold (a device) stops before its successor starts.
//! 4. **Load**: the new ones read the state and get ready to play.
//! 5. **Cut**: names, wires and requests move over in one step; the graph changes between two periods.
//! 6. **Trial**: the new set has to run well for a while. If it does not, the old one comes back by itself.
//!
//! Until the cut nothing has happened that anyone could notice, and any failure just ends the attempt.

use crate::core::{now, Nexus, Phase, Then};
use crate::sys;
use base::{obj, Fault, Value};
use contract::{Gen, Kind, Manifest, Plan};
use std::collections::{BTreeMap, BTreeSet};

/// How long someone has to confirm a change that could have cut the line to the device.
const CONFIRM_MS: i64 = 30_000;
/// A new module is too slow if the host has had to leave it out for so long, without a break, and that was the module's own
/// doing: it worked for more than half of each period, or did not finish one at all.
const SLOW_MS: i64 = 700;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// The device has just been turned on. A module that does not start is left out; the others count more.
    Boot,
    /// Something new. It has to prove itself.
    New,
    /// Back to something that has run well.
    Back,
    /// The same versions again, in new instances.
    Again,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Warm,
    Save,
    Clear,
    Load,
}

/// Who wants to know how it went.
#[derive(Clone, Debug, PartialEq)]
pub struct Asker {
    pub conn: u64,
    pub id: Value,
    /// Tell them after the trial, not after the cut.
    pub wait: bool,
}

pub struct Change {
    why: Why,
    to: Plan,
    gen: Option<Gen>,
    stage: Stage,
    /// The new instances, by module.
    fresh: BTreeMap<String, String>,
    /// Modules that must be started after their predecessor has gone.
    after: Vec<String>,
    /// Modules that are not in the new set.
    leave: Vec<String>,
    /// States to use whatever the present instances say.
    given: BTreeMap<String, (i64, Value)>,
    asker: Option<Asker>,
    /// Why this is a step back, if it is.
    reason: Option<Fault>,
}

impl Change {
    /// Whether requests for this module have to wait.
    pub fn holds(&self, id: &str) -> bool {
        self.stage != Stage::Warm && self.fresh.contains_key(id) || self.after.iter().any(|a| a == id) && self.stage != Stage::Warm || self.why == Why::Boot
    }
}

/// A change that has been made, but does not count yet.
#[derive(Clone, Debug)]
pub struct Trial {
    pub gen: u64,
    pub back: Option<u64>,
    /// The modules that are new.
    pub ids: BTreeSet<String>,
    pub until: i64,
    /// The host is leaving out one of them: which, since when, and what it had worked by then (periods, ns).
    pub slow: Option<(String, i64, u64, u64)>,
    /// Someone has to say that they can still reach the device, by this time.
    pub confirm: Option<i64>,
    /// What the old versions had saved.
    pub saved: BTreeMap<String, (i64, Value)>,
    pub asker: Option<Asker>,
}

impl Nexus {
    pub fn begin_boot(&mut self, plan: Plan, gen: Gen) {
        self.begin(Why::Boot, plan, Some(gen), BTreeSet::new(), BTreeMap::new(), None, None);
    }

    /// Go to a set. `force`: modules that get a new instance even if their version stays.
    #[allow(clippy::too_many_arguments)]
    fn begin(&mut self, why: Why, to: Plan, gen: Option<Gen>, force: BTreeSet<String>, given: BTreeMap<String, (i64, Value)>, asker: Option<Asker>, reason: Option<Fault>) {
        let mut c = Change { why, stage: Stage::Warm, fresh: BTreeMap::new(), after: vec![], leave: vec![], given, asker, reason, gen, to: Plan::default() };
        c.leave = self.live.keys().filter(|id| !to.set.contains_key(*id)).cloned().collect();
        let mut problem = None;
        for (id, p) in to.set.iter().filter(|(_, p)| p.manifest.kind != Kind::Core) {
            let same = self.live.contains_key(id) && self.plan.set.get(id).is_some_and(|q| q.key() == p.key());
            if same && !force.contains(id) || !force.contains(id) && self.down.contains(id) && self.plan.set.get(id).is_some_and(|q| q.key() == p.key()) {
                continue;
            }
            if !p.manifest.overlap && self.live.contains_key(id) {
                c.after.push(id.clone());
                continue;
            }
            match self.spawn(p, false) {
                Ok(n) => drop(c.fresh.insert(id.clone(), n)),
                Err(e) if why == Why::Boot => self.give_up(id, &e),
                Err(e) => problem = Some(Fault::new("CannotStart", format!("{id}: {e}"))),
            }
        }
        c.to = to;
        self.change = Some(c);
        if let Some(f) = problem {
            self.abandon(f);
        }
    }

    /// Put a new set to work. The answer comes later.
    pub fn switch(&mut self, plan: Plan, reason: &str, asker: Option<Asker>) -> Result<(), Fault> {
        self.idle()?;
        let modules = plan.set.iter().filter(|(_, p)| p.manifest.kind != Kind::Adapter).map(|(id, p)| (id.clone(), p.key())).collect();
        let gen = self.store.add_gen(modules, reason)?;
        self.say("core", format!("generation {}: {reason}", gen.n));
        self.begin(Why::New, plan, Some(gen), BTreeSet::new(), BTreeMap::new(), asker, None);
        Ok(())
    }

    /// Go back to a generation that has run before.
    pub fn go_back(&mut self, n: u64, given: BTreeMap<String, (i64, Value)>, asker: Option<Asker>, reason: Option<Fault>) -> Result<(), Fault> {
        self.idle()?;
        let bad = |e| Fault::new("NoGeneration", e);
        let g = self.store.gen(n).ok_or(bad(format!("there is no generation {n}")))?;
        let packs = self.store.packs(&g).map_err(bad)?;
        let plan = contract::plan(&packs, &self.store.list(), &BTreeMap::new()).map_err(misfit)?;
        self.say("core", format!("back to generation {n}"));
        self.begin(Why::Back, plan, Some(g), BTreeSet::new(), given, asker, reason);
        Ok(())
    }

    /// New instances of modules, in the same version.
    pub fn again(&mut self, ids: BTreeSet<String>, asker: Option<Asker>) -> Result<(), Fault> {
        self.idle()?;
        let plan = self.plan.clone();
        self.begin(Why::Again, plan, None, ids, BTreeMap::new(), asker, None);
        Ok(())
    }

    fn idle(&self) -> Result<(), Fault> {
        let busy = |m: &str| Err(Fault::new("Busy", m));
        match (&self.change, &self.trial) {
            (Some(_), _) => busy("another change is under way"),
            (_, Some(t)) => busy(&format!("generation {} is still on trial; wait for gen.settled, or confirm it", t.gen)),
            _ if self.leaving.is_some() => busy("the device is being turned off"),
            _ => Ok(()),
        }
    }

    /// End an attempt before the cut. Everything is as it was.
    fn abandon(&mut self, f: Fault) {
        let Some(c) = self.change.take() else { return };
        for n in c.fresh.values() {
            if let Some(i) = self.insts.get_mut(n) {
                i.phase = Phase::Stopping;
                sys::end(i.pid);
            }
        }
        self.say("core", format!("the change is off: {f}"));
        // those that had to go first come back
        for id in &c.after {
            if !self.live.contains_key(id) {
                if let Some(p) = self.plan.set.get(id).cloned() {
                    if let Err(e) = self.spawn(&p, true) {
                        self.give_up(id, &e);
                    }
                }
            }
        }
        self.publish(None, "gen.off", &f.value());
        if let Some(a) = c.asker {
            self.reply(a.conn, &a.id, Err(f));
        }
        self.release();
    }

    /// An instance has died. True: it belonged to a change that is under way, and that has been dealt with.
    pub fn change_lost(&mut self, inst: &str, how: &str) -> bool {
        let Some(id) = self.change.as_ref().and_then(|c| c.fresh.iter().find(|(_, n)| *n == inst).map(|(id, _)| id.clone())) else { return false };
        if self.change.as_ref().is_some_and(|c| c.why == Why::Boot) {
            if let Some(c) = &mut self.change {
                c.fresh.remove(&id);
            }
            self.give_up(&id, how);
            return true;
        }
        let log = self.tail(inst, 10);
        self.abandon(Fault::new("UpgradeFailed", format!("the new {id} {how} before it was ready; the one before goes on")).with(obj! { "module" => id, "log" => log }));
        true
    }

    /// Take the next step, if everything for it is there.
    pub fn advance(&mut self) {
        while self.step() {}
        self.judge();
    }

    fn step(&mut self) -> bool {
        let Some(c) = &self.change else { return false };
        let all = |p: Phase| c.fresh.values().all(|n| self.insts.get(n).is_some_and(|i| i.phase == p));
        let saving = || self.pending.values().any(|p| matches!(p.then, Then::Saved(_)));
        match c.stage {
            Stage::Warm if all(Phase::Joined) => {
                // a core that starts everything anew needs the state of all, not only of those that are replaced
                let anew = c.to.set.values().any(|p| p.manifest.kind == Kind::Core && p.manifest.args.iter().any(|a| a == "--fresh") && self.core.as_ref().is_some_and(|k| *k != p.key()));
                let mut ids: BTreeSet<String> = c.fresh.keys().chain(&c.after).chain(&c.leave).cloned().collect();
                if anew {
                    ids.extend(self.live.keys().cloned());
                }
                ids.retain(|id| !c.given.contains_key(id));
                for id in ids {
                    if let Some(n) = self.live.get(&id).cloned() {
                        self.ask(&n, "_.save", Value::new(), Then::Saved(id), 3_000);
                    }
                }
                self.stage(Stage::Save)
            }
            Stage::Save if !saving() => {
                let after = c.after.clone();
                let gone: Vec<String> = after.iter().filter_map(|id| self.live.remove(id)).collect();
                if !gone.is_empty() {
                    self.wire(); // so that nobody waits for them on the graph
                }
                for n in gone {
                    self.retire(&n);
                }
                self.stage(Stage::Clear)
            }
            Stage::Clear if !c.after.iter().any(|id| self.insts.values().any(|i| i.pack.manifest.id == *id && i.phase == Phase::Stopping)) => {
                for id in c.after.clone() {
                    if c.fresh.contains_key(&id) {
                        continue;
                    }
                    let Some(p) = c.to.set.get(&id).cloned() else { continue };
                    return match self.spawn(&p, false) {
                        Ok(n) => {
                            if let Some(c) = &mut self.change {
                                c.fresh.insert(id, n);
                            }
                            true
                        }
                        Err(e) => {
                            self.abandon(Fault::new("CannotStart", format!("{id}: {e}")));
                            false
                        }
                    };
                }
                if !all(Phase::Joined) {
                    return false;
                }
                let given = c.given.clone();
                let l: Vec<(String, Manifest)> = c.fresh.iter().map(|(id, n)| (n.clone(), c.to.set[id].manifest.clone())).collect();
                for (n, m) in l {
                    let s = given.get(&m.id).filter(|(s, _)| m.reads.contains(s)).cloned().or_else(|| self.state_for(&m));
                    self.load(&n, s);
                }
                self.stage(Stage::Load)
            }
            Stage::Load if all(Phase::Ready) => {
                self.cut();
                false
            }
            _ => false,
        }
    }

    fn stage(&mut self, s: Stage) -> bool {
        if let Some(c) = &mut self.change {
            c.stage = s;
        }
        true
    }

    fn cut(&mut self) {
        let Some(c) = self.change.take() else { return };
        let before = std::mem::replace(&mut self.plan, c.to);
        let mut old: Vec<String> = c.leave.iter().filter_map(|id| self.live.remove(id)).collect();
        for n in c.fresh.values() {
            old.extend(self.take_over(n));
        }
        let mut new_wires = false;
        for w in self.plan.set.values().flat_map(|p| p.manifest.wires.clone()).collect::<Vec<_>>() {
            if !self.offered.contains(&w) {
                self.offered.push(w.clone());
                self.wires.push(w);
                new_wires = true;
            }
        }
        if new_wires {
            self.write_wires();
        }
        self.wire();
        for n in old {
            self.retire(&n);
        }
        // anything the old versions had saved is needed if they have to come back
        let saved: BTreeMap<_, _> = c.fresh.keys().filter(|id| before.set.contains_key(*id)).filter_map(|id| Some((id.clone(), self.keeps.get(id).map(|(n, v, _)| (*n, v.clone()))?))).collect();
        self.write_keeps();
        let ids: BTreeSet<String> = c.fresh.keys().cloned().collect();
        let mut done = obj! { "changed" => ids.iter().collect::<Vec<_>>().into_iter().cloned().collect::<Vec<String>>(), "adapters" => self.plan.adapters.clone() };
        let mut asker = c.asker;
        if let Some(g) = c.gen {
            if c.why != Why::Boot {
                if let Err(e) = self.store.set_current(g.n) {
                    self.say("core", format!("generation {} could not be written down: {e}", g.n));
                }
            }
            done.set("gen", g.n);
            done.set("settled", g.settled);
            if !g.settled {
                let on = |f: &dyn Fn(&Manifest) -> bool| self.plan.set.iter().any(|(id, p)| ids.contains(id) && f(&p.manifest));
                let settle = self.plan.set.iter().filter(|(id, _)| ids.contains(*id)).map(|(_, p)| p.manifest.settle_ms).max().unwrap_or(3_000) as i64;
                let confirm = (c.why == Why::New && on(&|m| m.confirm)).then(|| now() + CONFIRM_MS);
                let back = if c.why == Why::Boot { g.parent } else { self.gen.as_ref().map(|g| g.n) };
                let later = asker.take_if(|a| a.wait && confirm.is_none());
                self.trial = Some(Trial { gen: g.n, back, ids, until: now() + settle, slow: None, confirm, saved, asker: later });
                done.set("confirm", confirm.is_some());
            }
            self.gen = Some(g);
        }
        self.say("core", format!("changed: {done}"));
        self.publish(None, "gen.changed", &done);
        if let Some(a) = asker {
            self.reply(a.conn, &a.id, c.reason.map_or(Ok(done), Err));
        }
        self.release();
        self.renew();
    }

    /// If the new generation has another core, let it take the place of this one. The modules go on meanwhile.
    fn renew(&mut self) {
        let Some(p) = self.plan.set.values().find(|p| p.manifest.kind == Kind::Core).cloned() else { return };
        if self.core.as_ref().is_none_or(|c| *c == p.key()) {
            return;
        }
        self.say("core", format!("making way for the core {}", p.key()));
        let e = self.hand_over(&p);
        // still here: it did not work
        self.say("core", format!("the new core could not be started: {e}"));
        self.fail_trial(format!("the new core could not be started: {e}"));
    }

    /// A module has died that the trial is about. True: so the trial has failed, and that has been dealt with.
    pub fn trial_lost(&mut self, id: &str, how: &str) -> bool {
        if self.trial.as_ref().is_some_and(|t| t.back.is_some() && t.ids.contains(id)) {
            self.fail_trial(how.into());
            return true;
        }
        false
    }

    pub fn fail_trial(&mut self, why: String) {
        let Some(t) = self.trial.take() else { return };
        let Some(back) = t.back else { return };
        self.say("core", format!("generation {} has failed: {why}", t.gen));
        let _ = self.store.set_current(back);
        let log = t.ids.iter().flat_map(|id| self.log.iter().filter(move |l| l.at("who").text().split('#').next() == Some(id))).cloned().collect::<Vec<_>>();
        let log = log[log.len().saturating_sub(12)..].to_vec();
        let f = Fault::new("RolledBack", format!("{why}; generation {back} is back")).with(obj! { "failed" => t.gen, "gen" => back, "log" => log });
        self.publish(None, "gen.back", &f.value());
        let asker = t.asker.clone();
        if let Err(e) = self.go_back(back, t.saved, t.asker, Some(f)) {
            self.say("core", format!("could not go back: {e}"));
            if let Some(a) = asker {
                self.reply(a.conn, &a.id, Err(e));
            }
        }
    }

    /// Is the trial over, and how did it go?
    fn judge(&mut self) {
        if self.change.is_some() {
            return;
        }
        let Some(t) = &self.trial else { return };
        let n = now();
        let left_out = |id: &String| {
            let s = self.arena.stats(self.live.get(id).and_then(|n| self.insts.get(n)?.slot)?);
            s.left_out.then(|| (id.clone(), n, s.count, s.sum))
        };
        let slow = t.ids.iter().find_map(left_out).map(|is| match &t.slow {
            Some(was) if was.0 == is.0 => (was.clone(), is),
            _ => (is.clone(), is),
        });
        if let (Some((was, is)), Some(_)) = (&slow, t.back) {
            let (b, periods) = (self.arena.block(), is.2 - was.2);
            let half = b.frames as u64 * 500_000_000 / b.rate.max(1) as u64;
            if n - was.1 >= SLOW_MS && (periods == 0 || (is.3 - was.3) / periods > half) {
                return self.fail_trial(format!("{} is too slow for the audio graph", is.0));
            }
        }
        // a module that is left out has to be looked at for long enough before the change can count
        let open = slow.as_ref().is_some_and(|(was, _)| n - was.1 < SLOW_MS + 100) && t.back.is_some();
        if let Some(t) = &mut self.trial {
            t.slow = slow.map(|(was, _)| was);
        }
        let Some(t) = &self.trial else { return };
        if n < t.until || open {
            return;
        }
        match t.confirm {
            Some(by) if n >= by => self.fail_trial("nobody has confirmed that the device can still be reached".into()),
            Some(_) => {}
            None => self.settle(),
        }
    }

    /// The generation counts from now on.
    fn settle(&mut self) {
        let Some(t) = self.trial.take() else { return };
        if let Some(g) = self.gen.as_mut().filter(|g| g.n == t.gen) {
            g.settled = true;
            let g = g.clone();
            if let Err(e) = self.store.write_gen(&g).and_then(|_| self.store.forget_tries()) {
                self.say("core", format!("generation {} could not be written down: {e}", g.n));
            }
        }
        self.say("core", format!("generation {} has settled", t.gen));
        let v = obj! { "gen" => t.gen, "settled" => true, "changed" => t.ids.into_iter().collect::<Vec<_>>(), "adapters" => self.plan.adapters.clone() };
        self.publish(None, "gen.settled", &v);
        if let Some(a) = t.asker {
            self.reply(a.conn, &a.id, Ok(v));
        }
    }
}

/// Why a set does not fit, as a fault.
pub fn misfit(p: Vec<contract::Problem>) -> Fault {
    let m: Vec<String> = p.iter().map(|p| p.to_string()).collect();
    Fault::new("DoesNotFit", m.join("; ")).with(obj! { "problems" => p.iter().map(|p| p.value()).collect::<Vec<_>>() })
}
