//! `module.json`: what a module says about itself.

use base::{obj, Value};
use std::collections::BTreeMap;
use std::fmt;

/// The format of `module.json` and of the life-cycle messages.
pub const FORMAT: i64 = 1;

/// `major.minor.patch`. For contracts only the first two count.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Version(pub u32, pub u32, pub u32);

impl Version {
    /// From `1`, `1.2` or `1.2.3`.
    pub fn read(s: &str) -> Option<Version> {
        let mut n = [0; 3];
        let parts: Vec<&str> = s.split('.').collect();
        if parts.len() > 3 {
            return None;
        }
        for (n, p) in n.iter_mut().zip(&parts) {
            *n = Some(p).filter(|p| !p.is_empty() && p.bytes().all(|c| c.is_ascii_digit()))?.parse().ok()?;
        }
        Some(Version(n[0], n[1], n[2]))
    }
    /// Whether this version of a contract serves someone who was written for `need`: the same major number, and at
    /// least as new.
    pub fn serves(self, need: Version) -> bool {
        self.0 == need.0 && self.1 >= need.1
    }
    /// As contracts are written: `1.2`.
    pub fn short(self) -> String {
        format!("{}.{}", self.0, self.1)
    }
}
impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// What kind of part it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The core itself.
    Core,
    /// A module.
    Module,
    /// A translator between two versions of a contract. The planner adds and removes it by itself.
    Adapter,
}

/// Direction of a port.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    /// Into the module.
    In,
    /// Out of the module.
    Out,
}

/// What goes through a port.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    /// This many channels of samples.
    Audio(u32),
    /// Notes, controllers, parameters.
    Events,
}

/// A place where the module joins the audio graph.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Port {
    /// Its name.
    pub name: String,
    /// In or out.
    pub dir: Dir,
    /// What goes through.
    pub sort: Sort,
    /// Its first channel among the module's channels in this direction (audio), or its number (events).
    pub first: u32,
    /// It takes what was sent in the period before (`"late": true`, only for `in`): a wire back into a module that others work after.
    pub late: bool,
}

/// Everything in `module.json`.
#[derive(Clone, Debug, PartialEq)]
pub struct Manifest {
    /// Its name in the system: lower-case letters, digits, `-`.
    pub id: String,
    /// The module's own version.
    pub version: Version,
    /// One line about it.
    pub about: String,
    /// What it is.
    pub kind: Kind,
    /// The program in the package.
    pub exec: String,
    /// Its arguments.
    pub args: Vec<String>,
    /// The machine it was built for (`aarch64-linux`), or `any`.
    pub target: String,
    /// The contracts it keeps, each in one or more versions.
    pub provides: BTreeMap<String, Vec<Version>>,
    /// The contracts it cannot do without.
    pub requires: BTreeMap<String, Version>,
    /// The contracts it uses if they are there.
    pub wants: BTreeMap<String, Version>,
    /// Its places on the audio graph; none: it has no real-time part.
    pub ports: Vec<Port>,
    /// Wires that are put in when it is first used: from, to.
    pub wires: Vec<(String, String)>,
    /// Drives the graph. At most one may be in a set.
    pub host: bool,
    /// Drives the sound card, and tells the host when it wants a period. At most one may be in a set.
    pub driver: bool,
    /// The new version can run beside the old one until the changeover. False: it holds something only one can hold.
    pub overlap: bool,
    /// The format of the state it saves, and the formats it can read.
    pub schema: i64,
    /// See `schema`.
    pub reads: Vec<i64>,
    /// How long it may take to be ready.
    pub start_ms: u64,
    /// How long it has to run well after a change before the change counts.
    pub settle_ms: u64,
    /// After a change someone has to confirm that the device can still be reached.
    pub confirm: bool,
    /// The whole file.
    pub json: Value,
}

/// Whether a name will do for a module or a contract.
pub fn good_name(s: &str) -> bool {
    !s.is_empty() && s.len() <= 32 && s.starts_with(|c: char| c.is_ascii_lowercase()) && s.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
}

fn versions(v: &Value, what: &str) -> Result<BTreeMap<String, Vec<Version>>, String> {
    let mut m = BTreeMap::new();
    for (k, v) in v.members() {
        if !good_name(k) {
            return Err(format!("{what}: '{k}' is no name for a contract"));
        }
        let one = [v.clone()];
        let l = if let Value::Arr(a) = v { a.as_slice() } else { &one };
        let l: Option<Vec<Version>> = l.iter().map(|v| Version::read(v.text())).collect();
        m.insert(k.clone(), l.filter(|l| !l.is_empty()).ok_or(format!("{what}.{k}: expected a version such as \"1.0\""))?);
    }
    Ok(m)
}

impl Manifest {
    /// Read `module.json`. `Err` says what is wrong in it.
    pub fn read(text: &str) -> Result<Manifest, String> {
        Manifest::from(base::parse(text).map_err(|e| e.to_string())?)
    }

    /// From the parsed file.
    pub fn from(j: Value) -> Result<Manifest, String> {
        if j.at("protoss").int() != Some(FORMAT) {
            return Err(format!("\"protoss\" has to be {FORMAT}: the format of this file"));
        }
        let id = j.at("id").text().to_string();
        if !good_name(&id) {
            return Err(format!("id: '{id}' has to be lower-case letters, digits and '-', 32 at most"));
        }
        let kind = match j.at("kind").str() {
            None | Some("module") => Kind::Module,
            Some("adapter") => Kind::Adapter,
            Some("core") => Kind::Core,
            Some(k) => return Err(format!("kind: '{k}' is none of module, adapter, core")),
        };
        let exec = j.at("exec").text().to_string();
        if !base::tar::safe(&exec) {
            return Err("exec: the path of the program inside the package".into());
        }
        let one = |m: BTreeMap<String, Vec<Version>>| m.into_iter().map(|(k, v)| (k, v[0])).collect::<BTreeMap<_, _>>();
        let provides = versions(j.at("provides"), "provides")?;
        for (c, v) in &provides {
            if v.iter().enumerate().any(|(i, a)| v[..i].iter().any(|b| a.0 == b.0)) {
                return Err(format!("provides.{c}: one version for each major number"));
            }
        }
        let mut ports = Vec::new();
        let mut next = [[0; 2]; 2];
        for p in j.at("ports").list() {
            let name = p.at("name").text().to_string();
            let dir = match p.at("dir").text() {
                "in" => Dir::In,
                "out" => Dir::Out,
                _ => return Err(format!("ports: {name}: dir is \"in\" or \"out\"")),
            };
            let (sort, kind, n) = match p.at("sort").text() {
                "audio" => {
                    let n = p.at("channels").int().unwrap_or(2);
                    if !(1..=8).contains(&n) {
                        return Err(format!("ports: {name}: 1 to 8 channels"));
                    }
                    (Sort::Audio(n as u32), 0, n as u32)
                }
                "events" => (Sort::Events, 1, 1),
                _ => return Err(format!("ports: {name}: sort is \"audio\" or \"events\"")),
            };
            if !good_name(&name) || ports.iter().any(|q: &Port| q.name == name) {
                return Err(format!("ports: '{name}' is no name, or there twice"));
            }
            let first = &mut next[(dir == Dir::Out) as usize][kind];
            let late = p.at("late").bool() == Some(true);
            if late && dir == Dir::Out {
                return Err(format!("ports: {name}: only what comes in can be late"));
            }
            ports.push(Port { name, dir, sort, first: *first, late });
            *first += n;
            if *first > 8 {
                return Err("ports: 8 audio channels and 8 event ports in each direction at most".into());
            }
        }
        let wires = j.at("wires").list().iter().map(|w| match w.list() {
            [a, b] => Ok((a.text().to_string(), b.text().to_string())),
            _ => Err("wires: a list of pairs, [\"from:port\", \"to:port\"]".to_string()),
        });
        let ms = |k: &str, d: u64, most: u64| j.at(k).int().map_or(d, |v| v.clamp(0, most as i64) as u64);
        let schema = j.path("state.schema").and_then(Value::int).unwrap_or(1);
        let mut reads: Vec<i64> = j.path("state.reads").map_or(vec![], |l| l.list().iter().filter_map(Value::int).collect());
        if !reads.contains(&schema) {
            reads.push(schema);
        }
        if (!ports.is_empty() || ["host", "driver"].iter().any(|k| j.at(k).bool() == Some(true))) && j.at("requires").at("rt").is_null() {
            // otherwise nobody could tell which modules a change of the shared memory concerns
            return Err("requires: a module with ports needs \"rt\"".into());
        }
        Ok(Manifest {
            version: Version::read(j.at("version").text()).ok_or("version: expected \"1.2.3\"")?,
            about: j.at("about").text().into(),
            args: j.at("args").list().iter().map(|a| a.text().to_string()).collect(),
            target: j.at("target").str().unwrap_or("any").into(),
            requires: one(versions(j.at("requires"), "requires")?),
            wants: one(versions(j.at("wants"), "wants")?),
            wires: wires.collect::<Result<_, _>>()?,
            host: j.at("host").bool().unwrap_or(false),
            driver: j.at("driver").bool().unwrap_or(false),
            overlap: match j.at("handover").str() {
                None | Some("overlap") => true,
                Some("exclusive") => false,
                Some(h) => return Err(format!("handover: '{h}' is none of overlap, exclusive")),
            },
            start_ms: ms("start_ms", 5_000, 120_000),
            settle_ms: ms("settle_ms", 3_000, 600_000),
            confirm: j.at("confirm").bool().unwrap_or(false),
            id, kind, exec, provides, ports, schema, reads,
            json: j,
        })
    }

    /// A port by its name.
    pub fn port(&self, name: &str) -> Option<&Port> {
        self.ports.iter().find(|p| p.name == name)
    }

    /// In a few words.
    pub fn brief(&self) -> Value {
        let list = |m: &BTreeMap<String, Version>| m.iter().map(|(c, v)| format!("{c}@{}", v.short())).collect::<Vec<_>>();
        let provides: Vec<String> = self.provides.iter().flat_map(|(c, v)| v.iter().map(move |v| format!("{c}@{}", v.short()))).collect();
        obj! { "id" => &self.id, "version" => self.version.to_string(), "about" => &self.about, "provides" => provides, "requires" => list(&self.requires) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_compared_as_numbers() {
        let v = |s| Version::read(s).unwrap();
        assert!(v("1.10") > v("1.9.7") && v("1.3").serves(v("1.2")) && !v("1.1").serves(v("1.2")) && !v("2.5").serves(v("1.2")));
        assert!(["", "1.", "a", "1.2.3.4", "-1", "1.+2"].iter().all(|s| Version::read(s).is_none()));
    }

    #[test]
    fn mistakes_are_named() {
        let ok = r#"{"protoss":1,"id":"tone","version":"1.0.0","exec":"bin/tone","provides":{"tone":["1.0","2.1"]},"requires":{"rt":"1.0"},
                     "ports":[{"name":"a","dir":"out","sort":"audio","channels":2},{"name":"b","dir":"out","sort":"audio","channels":1},{"name":"n","dir":"in","sort":"events"}]}"#;
        let m = Manifest::read(ok).unwrap();
        assert_eq!((m.port("b").unwrap().first, m.reads.clone(), m.overlap), (2, vec![1], true));
        for (from, to, says) in [("\"tone\",\"ver", "\"Tone\",\"ver", "id:"), ("1.0.0", "x", "version:"), ("bin/tone", "../tone", "exec:"), ("\"2.1\"", "\"1.1\"", "provides.tone"),
                                 ("\"channels\":2", "\"channels\":9", "channels"), ("\"events\"", "\"cv\"", "sort"), ("\"protoss\":1", "\"protoss\":2", "protoss")] {
            let e = Manifest::read(&ok.replacen(from, to, 1)).unwrap_err();
            assert!(e.contains(says), "{e}");
        }
    }
}
