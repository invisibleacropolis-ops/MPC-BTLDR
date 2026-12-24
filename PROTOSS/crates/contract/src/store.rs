//! Packages and generations on the card.
//!
//! ```text
//! <root>/store/<id>/<version>+<hash>/      a package, unpacked, never changed again
//! <root>/gens/000012.json                  a generation: the packages that ran together
//! <root>/current                           the number of the one in use
//! ```
//!
//! Going back to an old generation needs nothing but its number: everything it ran is still there.

use crate::define::Definition;
use crate::manifest::{Kind, Manifest, Version};
use base::tar::{self, Entry};
use base::{obj, sha256, write_whole, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::{fs, io};

/// An installed package.
#[derive(Clone, Debug)]
pub struct Pack {
    /// What it says about itself.
    pub manifest: Manifest,
    /// The first 12 digits of the digest of its `module.json`, which in turn holds the digests of all its files.
    pub hash: String,
    /// Where it is.
    pub dir: PathBuf,
    /// The contracts it brings along.
    pub contracts: Vec<Definition>,
}

impl Pack {
    /// Which version, exactly: `1.2.0+3f2a...`.
    pub fn key(&self) -> String {
        format!("{}+{}", self.manifest.version, self.hash)
    }
    /// The program to start.
    pub fn exec(&self) -> PathBuf {
        self.dir.join(&self.manifest.exec)
    }
    /// Read an installed package.
    fn open(dir: &Path) -> Result<Pack, String> {
        let text = fs::read_to_string(dir.join("module.json")).map_err(|e| e.to_string())?;
        let manifest = Manifest::read(&text)?;
        let mut contracts = Vec::new();
        for f in manifest.json.at("files").list().iter().map(|f| f.at("path").text()).filter(|p| p.starts_with("contracts/")) {
            contracts.push(Definition::read(&fs::read_to_string(dir.join(f)).map_err(|e| e.to_string())?)?);
        }
        Ok(Pack { manifest, hash: sha256::digest(text.as_bytes())[..12].into(), dir: dir.into(), contracts })
    }
    /// Whether every file is still what was installed.
    pub fn verify(&self) -> Result<(), String> {
        for f in self.manifest.json.at("files").list() {
            let p = f.at("path").text();
            let b = fs::read(self.dir.join(p)).map_err(|e| format!("{p}: {e}"))?;
            if sha256::digest(&b) != f.at("sha256").text() {
                return Err(format!("{p} is damaged"));
            }
        }
        Ok(())
    }
}

fn walk(dir: &Path, at: &str, out: &mut Vec<Entry>) -> io::Result<()> {
    let mut names: Vec<_> = fs::read_dir(dir)?.collect::<Result<_, _>>()?;
    names.sort_by_key(|n| n.file_name());
    for n in names {
        let path = format!("{at}{}", n.file_name().to_string_lossy());
        if n.file_type()?.is_dir() {
            walk(&n.path(), &format!("{path}/"), out)?;
        } else if path != "module.json" {
            out.push(Entry { exec: path.starts_with("bin/"), data: fs::read(n.path())?, path });
        }
    }
    Ok(())
}

/// Make a package from a folder with a `module.json` in it: a name for the file, and what goes into it.
pub fn build(dir: &Path) -> Result<(String, Vec<u8>), String> {
    let text = fs::read_to_string(dir.join("module.json")).map_err(|e| format!("module.json: {e}"))?;
    let mut files = Vec::new();
    walk(dir, "", &mut files).map_err(|e| e.to_string())?;
    seal(base::parse(&text).map_err(|e| e.to_string())?, files)
}

/// Make a package from a module's source folder: its `module.json`, its program from `bins`, the definitions of the contracts it
/// provides from `contracts` (`tone-1.json` is `tone@1`), and its folders `contracts`, `plans` and `files`, if it has them.
pub fn assemble(src: &Path, bins: &Path, contracts: &Path, target: &str) -> Result<(String, Vec<u8>), String> {
    let read = |p: PathBuf| fs::read(&p).map_err(|e| format!("{}: {e}", p.display()));
    let mut json = base::parse(&String::from_utf8_lossy(&read(src.join("module.json"))?)).map_err(|e| format!("module.json: {e}"))?;
    json.set("target", target);
    let m = Manifest::from(json.clone())?;
    let mut files = vec![Entry { data: read(bins.join(m.exec.strip_prefix("bin/").unwrap_or(&m.exec)))?, path: m.exec.clone(), exec: true }];
    for d in ["contracts", "plans", "files"] {
        if src.join(d).is_dir() {
            walk(&src.join(d), &format!("{d}/"), &mut files).map_err(|e| e.to_string())?;
        }
    }
    for (c, v) in m.provides.iter().flat_map(|(c, l)| l.iter().map(move |v| (c, v))).filter(|_| m.kind != Kind::Core) {
        let path = format!("contracts/{c}-{}.json", v.0);
        if !files.iter().any(|f| f.path == path) {
            files.push(Entry { data: read(contracts.join(format!("{c}-{}.json", v.0)))?, path, exec: false });
        }
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    seal(json, files)
}

fn seal(mut json: Value, mut files: Vec<Entry>) -> Result<(String, Vec<u8>), String> {
    let list: Vec<Value> = files.iter().map(|f| obj! { "path" => &f.path, "size" => f.data.len(), "sha256" => sha256::digest(&f.data) }).collect();
    json.set("files", list);
    let m = Manifest::from(json)?;
    files.insert(0, Entry { path: "module.json".into(), exec: false, data: (m.json.pretty() + "\n").into_bytes() });
    let bytes = tar::write(&files).map_err(|p| format!("'{p}' cannot go into a package (100 characters at most)"))?;
    check(&tar::read(&bytes)?)?;
    Ok((format!("{}-{}.pmod", m.id, m.version), bytes))
}

/// Everything that can be known about a package before it is unpacked.
fn check(files: &[Entry]) -> Result<Manifest, String> {
    let first = files.first().filter(|f| f.path == "module.json").ok_or("no package: module.json has to come first")?;
    let m = Manifest::read(std::str::from_utf8(&first.data).map_err(|_| "module.json is no text")?)?;
    let list = m.json.at("files").list();
    if list.len() != files.len() - 1 {
        return Err("the files are not the ones listed in module.json".into());
    }
    for (l, f) in list.iter().zip(&files[1..]) {
        if l.at("path").text() != f.path || l.at("sha256").text() != sha256::digest(&f.data) {
            return Err(format!("{} is not the file listed in module.json", f.path));
        }
    }
    if !files.iter().any(|f| f.path == m.exec && f.exec) {
        return Err(format!("the program {} is not in the package (programs go into bin/)", m.exec));
    }
    let mut defined = BTreeSet::new();
    for f in files.iter().filter(|f| f.path.starts_with("contracts/")) {
        let d = Definition::read(std::str::from_utf8(&f.data).map_err(|_| format!("{} is no text", f.path))?)?;
        if !m.provides.get(&d.name).is_some_and(|v| v.iter().any(|v| (v.0, v.1) == (d.version.0, d.version.1))) {
            return Err(format!("{}: {}@{} is not among what the module provides", f.path, d.name, d.version.short()));
        }
        defined.insert((d.name, d.version.0));
    }
    if m.kind != Kind::Core {
        if let Some((c, v)) = m.provides.iter().flat_map(|(c, v)| v.iter().map(move |v| (c, v))).find(|(c, v)| !defined.contains(&((*c).clone(), v.0))) {
            return Err(format!("no definition of {c}@{} under contracts/", v.short()));
        }
    }
    Ok(m)
}

/// A set of packages that ran together.
#[derive(Clone, Debug, PartialEq)]
pub struct Gen {
    /// Its number.
    pub n: u64,
    /// The one it came from.
    pub parent: Option<u64>,
    /// Why it was made.
    pub reason: String,
    /// When (seconds since 1970).
    pub time: i64,
    /// It has run well. Before that it can be taken back without asking.
    pub settled: bool,
    /// The modules that were asked for: name and [`Pack::key`].
    pub modules: BTreeMap<String, String>,
}

impl Gen {
    /// For the file, and for answers.
    pub fn value(&self) -> Value {
        let m = Value::Obj(self.modules.iter().map(|(k, v)| (k.clone(), v.into())).collect());
        obj! { "n" => self.n, "parent" => self.parent, "reason" => &self.reason, "time" => self.time, "settled" => self.settled, "modules" => m }
    }
    fn read(v: &Value) -> Option<Gen> {
        let modules = v.at("modules").members().iter().map(|(k, v)| Some((k.clone(), v.str()?.to_string()))).collect::<Option<_>>()?;
        Some(Gen { n: v.at("n").int()? as u64, parent: v.at("parent").int().map(|p| p as u64), reason: v.at("reason").text().into(),
                   time: v.at("time").int().unwrap_or(0), settled: v.at("settled").bool()?, modules })
    }
}

/// The card.
#[derive(Clone, Debug)]
pub struct Store {
    /// The folder everything is in.
    pub root: PathBuf,
}

impl Store {
    /// Open, and make the folders if they are not there.
    pub fn open(root: &Path) -> io::Result<Store> {
        for d in ["store", "gens", "state", "log"] {
            fs::create_dir_all(root.join(d))?;
        }
        Ok(Store { root: root.into() })
    }

    /// Unpack a package. Doing it twice does nothing the second time.
    pub fn install(&self, bytes: &[u8]) -> Result<Pack, String> {
        let files = tar::read(bytes)?;
        let m = check(&files)?;
        let key = format!("{}+{}", m.version, &sha256::digest(&files[0].data)[..12]);
        let home = self.root.join("store").join(&m.id);
        let dir = home.join(&key);
        if let Ok(p) = Pack::open(&dir) {
            if p.verify().is_ok() {
                return Ok(p);
            }
        }
        let io = |e: io::Error| format!("the card: {e}");
        let tmp = home.join(format!(".{key}"));
        let _ = fs::remove_dir_all(&tmp);
        for f in &files {
            let p = tmp.join(&f.path);
            fs::create_dir_all(p.parent().unwrap_or(&tmp)).map_err(io)?;
            write_whole(&p, &f.data).map_err(io)?;
            #[cfg(unix)]
            if f.exec {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).map_err(io)?;
            }
        }
        let _ = fs::remove_dir_all(&dir);
        fs::rename(&tmp, &dir).map_err(io)?;
        fs::File::open(&home).and_then(|d| d.sync_all()).map_err(io)?;
        Pack::open(&dir)
    }

    /// An installed package.
    pub fn get(&self, id: &str, key: &str) -> Result<Pack, String> {
        if !tar::safe(id) || !tar::safe(key) {
            return Err(format!("{id} {key}: no such package"));
        }
        Pack::open(&self.root.join("store").join(id).join(key)).map_err(|e| format!("{id} {key}: {e}"))
    }

    /// Everything installed, by name and version. What cannot be read is left out.
    pub fn list(&self) -> Vec<Pack> {
        let dirs = |p: PathBuf| fs::read_dir(p).into_iter().flatten().flatten().filter(|d| !d.file_name().to_string_lossy().starts_with('.')).map(|d| d.path());
        let mut l: Vec<Pack> = dirs(self.root.join("store")).flat_map(dirs).filter_map(|d| Pack::open(&d).ok()).collect();
        l.sort_by(|a, b| (&a.manifest.id, a.manifest.version, &a.hash).cmp(&(&b.manifest.id, b.manifest.version, &b.hash)));
        l
    }

    /// The package meant by `tone` (the newest), `tone@1.2.0`, or `tone@1.2.0+3f2a...`.
    pub fn choose(&self, name: &str) -> Option<Pack> {
        let (id, want) = name.split_once('@').unwrap_or((name, ""));
        let v = Version::read(want.split('+').next().unwrap_or(""));
        let fits = |p: &Pack| p.manifest.id == id && (want.is_empty() || p.key() == want || !want.contains('+') && v == Some(p.manifest.version));
        // of two builds with the same number, the one installed last
        let age = |p: &Pack| fs::metadata(&p.dir).and_then(|m| m.modified()).ok();
        self.list().into_iter().filter(fits).max_by_key(|p| (p.manifest.version, age(p)))
    }

    /// Delete packages that no generation uses any more, after dropping all but the last `keep` generations. Returns
    /// what went.
    pub fn clean(&self, keep: usize) -> io::Result<Vec<String>> {
        let (now, gens) = (self.current(), self.gens());
        let cut = gens.len().saturating_sub(keep.max(2));
        let parent = now.and_then(|n| self.gen(n)).and_then(|g| g.parent);
        let (drop, stay): (Vec<_>, Vec<_>) = gens.into_iter().enumerate().partition(|(i, g)| *i < cut && Some(g.n) != now && Some(g.n) != parent);
        for (_, g) in drop {
            fs::remove_file(self.gen_file(g.n))?;
        }
        let used: BTreeSet<(String, String)> = stay.into_iter().flat_map(|(_, g)| g.modules).collect();
        let mut gone = Vec::new();
        for p in self.list() {
            let id = &p.manifest.id;
            if p.manifest.kind != Kind::Adapter && !used.contains(&(id.clone(), p.key())) {
                fs::remove_dir_all(&p.dir)?;
                gone.push(format!("{id}@{}", p.key()));
            }
        }
        Ok(gone)
    }

    fn gen_file(&self, n: u64) -> PathBuf {
        self.root.join("gens").join(format!("{n:06}.json"))
    }

    /// The number of the generation in use.
    pub fn current(&self) -> Option<u64> {
        fs::read_to_string(self.root.join("current")).ok()?.trim().parse().ok()
    }

    /// Use another one from now on.
    pub fn set_current(&self, n: u64) -> io::Result<()> {
        write_whole(&self.root.join("current"), format!("{n}\n").as_bytes())
    }

    /// A generation.
    pub fn gen(&self, n: u64) -> Option<Gen> {
        Gen::read(&base::parse(&fs::read_to_string(self.gen_file(n)).ok()?).ok()?)
    }

    /// All generations, oldest first.
    pub fn gens(&self) -> Vec<Gen> {
        let names = fs::read_dir(self.root.join("gens")).into_iter().flatten().flatten();
        let mut l: Vec<Gen> = names.filter_map(|f| self.gen(f.file_name().to_str()?.strip_suffix(".json")?.parse().ok()?)).collect();
        l.sort_by_key(|g| g.n);
        l
    }

    /// Write down a new generation. It is not in use yet.
    pub fn add_gen(&self, modules: BTreeMap<String, String>, reason: &str) -> io::Result<Gen> {
        let n = self.gens().last().map_or(1, |g| g.n + 1);
        let g = Gen { n, parent: self.current(), reason: reason.into(), time: base::wall_time(), settled: false, modules };
        self.write_gen(&g)?;
        Ok(g)
    }

    /// Write a generation down again.
    pub fn write_gen(&self, g: &Gen) -> io::Result<()> {
        write_whole(&self.gen_file(g.n), (g.value().pretty() + "\n").as_bytes())
    }

    /// The generation to start with. One that has not settled gets a single try: if the device comes up again without
    /// it having settled, it is the one before it.
    pub fn pick(&self) -> io::Result<Option<Gen>> {
        let Some(g) = self.current().and_then(|n| self.gen(n)) else { return Ok(self.gens().into_iter().rev().find(|g| g.settled)) };
        let file = self.root.join("tries");
        if g.settled {
            return Ok(Some(g));
        }
        let tried = fs::read_to_string(&file).is_ok_and(|t| t.trim() == g.n.to_string());
        if let (true, Some(p)) = (tried, g.parent.and_then(|p| self.gen(p))) {
            self.set_current(p.n)?;
            self.forget_tries()?;
            return Ok(Some(p));
        }
        write_whole(&file, format!("{}\n", g.n).as_bytes())?;
        Ok(Some(g))
    }

    /// See [`Store::pick`].
    pub fn forget_tries(&self) -> io::Result<()> {
        fs::remove_file(self.root.join("tries")).or_else(|e| if e.kind() == io::ErrorKind::NotFound { Ok(()) } else { Err(e) })
    }

    /// The packages of a generation, each checked against its digests.
    pub fn packs(&self, g: &Gen) -> Result<Vec<Pack>, String> {
        g.modules.iter().map(|(id, key)| self.get(id, key).and_then(|p| p.verify().map(|_| p).map_err(|e| format!("{id} {key}: {e}")))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("protoss-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn source(d: &Path, version: &str, program: &str) -> PathBuf {
        let s = d.join("src");
        let _ = fs::remove_dir_all(&s);
        fs::create_dir_all(s.join("bin")).unwrap();
        fs::create_dir_all(s.join("contracts")).unwrap();
        fs::write(s.join("bin/tone"), program).unwrap();
        fs::write(s.join("contracts/tone-1.json"), r#"{"contract":"tone","version":"1.0","commands":{"tone.play":{}}}"#).unwrap();
        fs::write(s.join("module.json"), format!(r#"{{"protoss":1,"id":"tone","version":"{version}","exec":"bin/tone","provides":{{"tone":"1.0"}}}}"#)).unwrap();
        s
    }

    #[test]
    fn a_package_goes_in_whole_or_not_at_all() {
        let d = dir("store");
        let st = Store::open(&d.join("card")).unwrap();
        let (name, b) = build(&source(&d, "1.2.0", "#!/bin/sh")).unwrap();
        assert_eq!(name, "tone-1.2.0.pmod");
        let p = st.install(&b).unwrap();
        assert_eq!(st.install(&b).unwrap().dir, p.dir);
        assert_eq!((p.contracts.len(), st.list().len()), (1, 1));
        assert!(st.install(&b[..b.len() / 2]).is_err());
        // a changed program does not fit the list
        let at = b.windows(9).position(|w| w == b"#!/bin/sh").unwrap();
        let mut bad = b.clone();
        bad[at] = b'?';
        assert!(st.install(&bad).unwrap_err().contains("bin/tone"));
        // damage on the card is seen, and installing again repairs it
        fs::write(p.exec(), "broken").unwrap();
        assert!(p.verify().is_err());
        assert!(st.install(&b).unwrap().verify().is_ok());
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn generations_and_cleaning() {
        let d = dir("gens");
        let st = Store::open(&d.join("card")).unwrap();
        for v in 0..6 {
            let p = st.install(&build(&source(&d, &format!("1.{v}.0"), &format!("v{v}"))).unwrap().1).unwrap();
            let g = st.add_gen(BTreeMap::from([("tone".into(), p.key())]), "test").unwrap();
            assert_eq!(g.parent, st.current());
            st.set_current(g.n).unwrap();
        }
        assert_eq!(st.choose("tone").unwrap().manifest.version, Version(1, 5, 0));
        assert_eq!(st.choose("tone@1.3.0").unwrap().manifest.version, Version(1, 3, 0));
        assert!(st.choose("tone@2").is_none() && st.get("..", "x").is_err());
        st.set_current(2).unwrap(); // gone back: this one and its parent have to stay
        assert_eq!(st.clean(2).unwrap().len(), 2);
        assert_eq!(st.gens().iter().map(|g| g.n).collect::<Vec<_>>(), [1, 2, 5, 6]);
        assert!(st.packs(&st.gen(2).unwrap()).is_ok());
        // a generation that never settled is tried once more after a restart, then given up on
        st.set_current(6).unwrap();
        assert_eq!([st.pick().unwrap().unwrap().n, st.pick().unwrap().unwrap().n, st.current().unwrap()], [6, 5, 5]);
        st.write_gen(&Gen { settled: true, ..st.gen(5).unwrap() }).unwrap();
        assert_eq!([st.pick().unwrap().unwrap().n, st.pick().unwrap().unwrap().n], [5, 5]);
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn a_contract_has_to_be_defined() {
        let d = dir("define");
        let s = source(&d, "1.0.0", "x");
        fs::remove_file(s.join("contracts/tone-1.json")).unwrap();
        assert!(build(&s).unwrap_err().contains("no definition of tone@1.0"));
        fs::remove_dir_all(d).unwrap();
    }
}
