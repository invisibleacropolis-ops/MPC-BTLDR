//! Proving that a set of modules fits together, before anything is touched.

use crate::manifest::{Kind, Version};
use crate::store::Pack;
use base::{obj, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Who gets what from whom.
#[derive(Clone, Debug, Default)]
pub struct Plan {
    /// Everything that will run, adapters included.
    pub set: BTreeMap<String, Pack>,
    /// The adapters among them.
    pub adapters: Vec<String>,
    /// (module, contract) to the module that provides it, and in which version.
    pub binds: BTreeMap<(String, String), (String, Version)>,
}

/// Why a set does not fit.
#[derive(Clone, Debug, PartialEq)]
pub enum Problem {
    /// Nobody provides what a module needs, and no adapter can translate.
    Unmet {
        /// Who needs it.
        module: String,
        /// The contract.
        contract: String,
        /// The version.
        needs: Version,
        /// What there is of it: provider and version.
        have: Vec<(String, Version)>,
    },
    /// Two modules provide the same.
    Clash {
        /// The contract.
        contract: String,
        /// Its major number.
        major: u32,
        /// Both.
        modules: (String, String),
    },
    /// A new version keeps the major number of a contract, but not its promises.
    Broken {
        /// The module.
        module: String,
        /// The contract.
        contract: String,
        /// What is missing.
        misses: Vec<String>,
    },
    /// More than one module drives the audio graph.
    Hosts(String, String),
    /// More than one module drives the sound card.
    Drivers(String, String),
}

impl Problem {
    /// For a program.
    pub fn value(&self) -> Value {
        let v = match self {
            Problem::Unmet { module, contract, needs, have } => {
                let have: Vec<String> = have.iter().map(|(m, v)| format!("{contract}@{} from {m}", v.short())).collect();
                obj! { "problem" => "Unmet", "module" => module, "contract" => contract, "needs" => needs.short(), "have" => have }
            }
            Problem::Clash { contract, major, modules } => obj! { "problem" => "Clash", "contract" => contract, "major" => *major, "modules" => vec![&modules.0, &modules.1] },
            Problem::Broken { module, contract, misses } => obj! { "problem" => "Broken", "module" => module, "contract" => contract, "misses" => misses.clone() },
            Problem::Hosts(a, b) => obj! { "problem" => "Hosts", "modules" => vec![a, b] },
            Problem::Drivers(a, b) => obj! { "problem" => "Drivers", "modules" => vec![a, b] },
        };
        v.with("message", self.to_string())
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Problem::Unmet { module, contract, needs, have } => {
                write!(f, "{module} needs {contract}@{}, ", needs.short())?;
                if have.is_empty() {
                    return write!(f, "which nothing here provides");
                }
                let have: Vec<String> = have.iter().map(|(m, v)| format!("{contract}@{} ({m})", v.short())).collect();
                write!(f, "but there is only {}; upgrade {module} too, or add an adapter", have.join(", "))
            }
            Problem::Clash { contract, major, modules } => write!(f, "{} and {} both provide {contract}@{major}", modules.0, modules.1),
            Problem::Broken { module, contract, misses } => write!(f, "{module} no longer keeps {contract} ({}); that needs a new major number", misses.join("; ")),
            Problem::Hosts(a, b) => write!(f, "{a} and {b} both want to drive the audio graph"),
            Problem::Drivers(a, b) => write!(f, "{a} and {b} both want to drive the sound card"),
        }
    }
}

/// Fit `roots` (the modules that were asked for) together, with adapters from `shelf` where a version has moved on.
/// `now` is what runs at present: promises made there are held against the new set.
pub fn plan(roots: &[Pack], shelf: &[Pack], now: &BTreeMap<String, Pack>) -> Result<Plan, Vec<Problem>> {
    let mut p = Plan { set: roots.iter().filter(|r| r.manifest.kind != Kind::Adapter).map(|r| (r.manifest.id.clone(), r.clone())).collect(), ..Plan::default() };
    let mut barred = BTreeSet::new();
    let unmet = loop {
        let (unmet, wishes) = p.join();
        // an adapter that lives off itself, round some corners, gives nothing to anyone
        if let Some(a) = p.adapters.iter().find(|a| p.circular(a)).cloned() {
            p.set.remove(&a);
            p.adapters.retain(|x| *x != a);
            barred.insert(a);
            continue;
        }
        let helper = unmet.iter().find_map(|u| {
            let Problem::Unmet { contract, needs, .. } = u else { return None };
            let serves = |s: &&Pack| {
                let m = &s.manifest;
                m.kind == Kind::Adapter && !p.set.contains_key(&m.id) && !barred.contains(&m.id) && m.provides.get(contract).is_some_and(|v| v.iter().any(|v| v.serves(*needs)))
            };
            shelf.iter().filter(serves).max_by_key(|s| s.manifest.version)
        });
        // what a module can do without, but knows how to use, is given to it if that costs nothing more than an adapter
        let helper = helper.or_else(|| {
            let fits = |s: &&Pack| s.manifest.requires.iter().all(|(c, n)| p.set.values().any(|x| x.manifest.provides.get(c).is_some_and(|v| v.iter().any(|v| v.serves(*n)))));
            wishes.iter().find_map(|(contract, needs)| {
                let serves = |s: &&Pack| {
                    let m = &s.manifest;
                    m.kind == Kind::Adapter && !p.set.contains_key(&m.id) && !barred.contains(&m.id) && m.provides.get(contract).is_some_and(|v| v.iter().any(|v| v.serves(*needs)))
                };
                shelf.iter().filter(serves).filter(fits).max_by_key(|s| s.manifest.version)
            })
        });
        match helper {
            Some(h) => {
                p.adapters.push(h.manifest.id.clone());
                p.set.insert(h.manifest.id.clone(), h.clone());
            }
            None => break unmet,
        }
    };
    let mut problems = unmet;
    let mut seen: BTreeMap<(&str, u32), &str> = BTreeMap::new();
    let (mut host, mut driver): (Option<&str>, Option<&str>) = (None, None);
    for (id, s) in &p.set {
        for (c, v) in s.manifest.provides.iter().flat_map(|(c, v)| v.iter().map(move |v| (c, v))) {
            if let Some(other) = seen.insert((c, v.0), id) {
                problems.push(Problem::Clash { contract: c.clone(), major: v.0, modules: (other.into(), id.clone()) });
            }
        }
        if s.manifest.host {
            if let Some(h) = host.replace(id) {
                problems.push(Problem::Hosts(h.into(), id.clone()));
            }
        }
        if s.manifest.driver {
            if let Some(d) = driver.replace(id) {
                problems.push(Problem::Drivers(d.into(), id.clone()));
            }
        }
        if let Some(was) = now.get(id) {
            for (old, new) in was.contracts.iter().flat_map(|o| s.contracts.iter().map(move |n| (o, n))) {
                if old.name == new.name && old.version.0 == new.version.0 && new.version >= old.version {
                    let misses = old.misses(new);
                    if !misses.is_empty() {
                        problems.push(Problem::Broken { module: id.clone(), contract: format!("{}@{}", old.name, old.version.short()), misses });
                    }
                }
            }
        }
    }
    if problems.is_empty() { Ok(p) } else { Err(problems) }
}

impl Plan {
    /// Give everyone what they need. Returns what is missing, and which wishes are open although another version is there.
    fn join(&mut self) -> (Vec<Problem>, Vec<(String, Version)>) {
        self.binds.clear();
        let (mut unmet, mut wishes) = (Vec::new(), Vec::new());
        for (id, s) in &self.set {
            let m = &s.manifest;
            for (must, (c, need)) in m.requires.iter().map(|x| (true, x)).chain(m.wants.iter().map(|x| (false, x))) {
                let all = || self.set.iter().filter(|(i, _)| *i != id).flat_map(|(i, s)| s.manifest.provides.get(c).into_iter().flatten().map(move |v| (i, *v)));
                match all().filter(|(_, v)| v.serves(*need)).max_by_key(|(_, v)| *v) {
                    Some((i, v)) => {
                        self.binds.insert((id.clone(), c.clone()), (i.clone(), v));
                    }
                    None if must => unmet.push(Problem::Unmet { module: id.clone(), contract: c.clone(), needs: *need, have: all().map(|(i, v)| (i.clone(), v)).collect() }),
                    None if all().next().is_some() => wishes.push((c.clone(), *need)),
                    None => {}
                }
            }
        }
        (unmet, wishes)
    }

    /// Whether an adapter gets what it needs, through adapters only, from itself.
    fn circular(&self, start: &str) -> bool {
        let next = |a: &str| self.binds.iter().filter(|((m, _), _)| m == a).map(|(_, (p, _))| p.clone()).filter(|p| self.adapters.contains(p)).collect::<Vec<_>>();
        let (mut todo, mut seen) = (next(start), BTreeSet::new());
        while let Some(a) = todo.pop() {
            if a == start {
                return true;
            }
            if seen.insert(a.clone()) {
                todo.extend(next(&a));
            }
        }
        false
    }

    /// The module that provides a contract: the major number asked for, or the newest.
    pub fn provider(&self, contract: &str, major: Option<u32>) -> Option<(&str, Version)> {
        let all = self.set.iter().flat_map(|(i, s)| s.manifest.provides.get(contract).into_iter().flatten().map(move |v| (i.as_str(), *v)));
        all.filter(|(_, v)| major.is_none_or(|m| v.0 == m)).max_by_key(|(_, v)| *v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::Manifest;
    use crate::Definition;

    fn pack(id: &str, kind: &str, provides: &str, requires: &str) -> Pack {
        let t = format!(r#"{{"protoss":1,"id":"{id}","kind":"{kind}","version":"1.0.0","exec":"x","provides":{{{provides}}},"requires":{{{requires}}}}}"#);
        Pack { manifest: Manifest::read(&t).unwrap(), hash: String::new(), dir: Default::default(), contracts: vec![] }
    }
    fn none() -> BTreeMap<String, Pack> {
        BTreeMap::new()
    }

    #[test]
    fn everyone_finds_what_they_need() {
        let (seq, voice) = (pack("seq", "module", "", r#""voice":"1.1""#), pack("voice", "module", r#""voice":"1.4""#, ""));
        let p = plan(&[seq, voice], &[], &none()).unwrap();
        assert_eq!(p.binds[&("seq".into(), "voice".into())], ("voice".into(), Version(1, 4, 0)));
        assert_eq!(p.provider("voice", Some(2)), None);
    }

    #[test]
    fn adapters_bridge_a_new_major_version_even_twice() {
        let seq = pack("seq", "module", "", r#""voice":"1.0""#);
        let voice = pack("voice", "module", r#""voice":"3.0""#, "");
        let shelf = [pack("v21", "adapter", r#""voice":"1.2""#, r#""voice":"2.0""#), pack("v32", "adapter", r#""voice":"2.0""#, r#""voice":"3.0""#), pack("other", "adapter", r#""x":"1.0""#, "")];
        let p = plan(&[seq.clone(), voice.clone()], &shelf, &none()).unwrap();
        assert_eq!(p.adapters, ["v21", "v32"]);
        assert_eq!(p.binds[&("seq".into(), "voice".into())].0, "v21");
        // without the second one it does not fit, and says why
        let e = plan(&[seq, voice.clone()], &shelf[..1], &none()).unwrap_err();
        assert!(matches!(&e[0], Problem::Unmet { module, needs: Version(2, 0, 0), .. } if module == "v21"), "{e:?}");
        // once nobody needs them they are not there
        let new = pack("seq", "module", "", r#""voice":"3.0""#);
        assert!(plan(&[new, voice], &shelf, &none()).unwrap().adapters.is_empty());
    }

    #[test]
    fn adapters_cannot_live_off_each_other() {
        let seq = pack("seq", "module", "", r#""voice":"1.0""#);
        let shelf = [pack("up", "adapter", r#""voice":"1.0""#, r#""voice":"2.0""#), pack("down", "adapter", r#""voice":"2.0""#, r#""voice":"1.0""#)];
        assert!(plan(&[seq], &shelf, &none()).is_err());
    }

    #[test]
    fn clashes_and_broken_promises_are_found() {
        let (a, b) = (pack("a", "module", r#""voice":"1.0""#, ""), pack("b", "module", r#""voice":["1.2","2.0"]"#, ""));
        assert!(matches!(plan(&[a.clone(), b], &[], &none()).unwrap_err()[..], [Problem::Clash { major: 1, .. }]));
        let def = |c: &str| Definition::read(&format!(r#"{{"contract":"voice","version":"1.0","commands":{{{c}}}}}"#)).unwrap();
        let old = Pack { contracts: vec![def(r#""voice.play":{}"#)], ..a.clone() };
        let new = Pack { contracts: vec![def("")], ..a };
        assert!(matches!(plan(&[new], &[], &BTreeMap::from([("a".into(), old)])).unwrap_err()[..], [Problem::Broken { .. }]));
    }
}
