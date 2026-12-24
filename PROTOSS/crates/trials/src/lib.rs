//! A device in a folder: a card, the core, and modules, all as real processes. For the tests.
//!
//! The programs have to be there: `cargo build --workspace` first.

use base::{obj, Fault, Value};
use module::{Incoming, Link};
use std::fs;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Where cargo puts the programs.
pub fn bins() -> PathBuf {
    let mut p = std::env::current_exe().unwrap();
    while p.pop() {
        if p.join("protoss-nexus").is_file() && p.join("protoss-tone").is_file() {
            return p;
        }
    }
    panic!("the programs are not there: run 'cargo build --workspace' first")
}

/// The folder with the sources.
pub fn source() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A folder of its own for a test, deleted at the end.
pub struct Dir(pub PathBuf);
impl Dir {
    pub fn new(name: &str) -> Dir {
        let d = std::env::temp_dir().join(format!("pt-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        Dir(d)
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Make a package from a module's folder in the sources (or anywhere: an absolute path), with changes to its `module.json`.
pub fn pack(to: &Path, from: &str, change: impl Fn(&mut Value)) -> PathBuf {
    let src = source().join(from);
    let mut j = base::parse(&fs::read_to_string(src.join("module.json")).unwrap()).unwrap();
    change(&mut j);
    let d = to.join(format!("build-{}", base::random_hex(4).unwrap()));
    fs::create_dir_all(d.join("bin")).unwrap();
    fs::create_dir_all(d.join("contracts")).unwrap();
    let exec = j.at("exec").text().to_string();
    fs::copy(bins().join(exec.strip_prefix("bin/").unwrap()), d.join(&exec)).unwrap();
    if j.at("kind").text() != "core" {
        for (c, v) in j.at("provides").members() {
            let one = [v.clone()];
            for v in if v.list().is_empty() { &one[..] } else { v.list() } {
                let f = format!("{c}-{}.json", v.text().split('.').next().unwrap());
                // modules of another repository have their contracts beside them
                let own = src.join("../contracts").join(&f);
                fs::copy(if own.is_file() { own } else { source().join("contracts").join(&f) }, d.join("contracts").join(&f)).unwrap();
            }
        }
    }
    if let Ok(l) = fs::read_dir(src.join("plans")) {
        fs::create_dir_all(d.join("plans")).unwrap();
        for f in l.flatten() {
            fs::copy(f.path(), d.join("plans").join(f.file_name())).unwrap();
        }
    }
    fs::write(d.join("module.json"), j.pretty()).unwrap();
    let (name, b) = contract::store::build(&d).unwrap();
    let f = d.join(name);
    fs::write(&f, b).unwrap();
    f
}

/// `tone` in another version, perhaps one that misbehaves.
pub fn tone(to: &Path, version: &str, args: &[&str]) -> PathBuf {
    pack(to, "modules/tone", |j| {
        j.set("version", version);
        j.set("args", args.to_vec());
        j.set("settle_ms", 1500);
        if args.contains(&"2") {
            j.set("provides", obj! { "tone" => "2.0" });
        }
    })
}

/// The adapter from `tone@2` to `tone@1`.
pub fn adapter(to: &Path) -> PathBuf {
    pack(to, "modules/tone", |j| {
        for (k, v) in [("id", "tone-1on2"), ("kind", "adapter"), ("version", "1.0.0")] {
            j.set(k, v);
        }
        j.set("args", vec!["--adapt"]);
        j.set("requires", obj! { "core" => "1.0", "tone" => "2.0" });
        j.set("ports", Value::Arr(vec![]));
        j.set("wires", Value::Arr(vec![]));
    })
}

/// The audio host for tests: periods of 12 ms. Where the tests run nobody grants real-time priority, and a busy phone or a
/// build server cannot keep 3 ms without it. How short a period may be is for the unit to say (docs/ON_DEVICE.md).
fn calm(j: &mut Value) {
    j.set("settle_ms", 1500);
    j.set("args", vec!["--frames", "512"]);
}

/// A running device.
pub struct Device {
    pub dir: PathBuf,
    pub root: PathBuf,
    pub run: PathBuf,
    pub pylon: Child,
}

impl Device {
    /// Make a card with these packages and switch the device on.
    pub fn start(dir: &Path, packages: &[PathBuf]) -> Device {
        let (root, run) = (dir.join("card"), dir.join("run"));
        let o = Command::new(bins().join("protoss-pylon")).arg("init").arg(&root).args(packages).output().unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        Device::on(dir, root, run)
    }
    /// Switch it on.
    pub fn on(dir: &Path, root: PathBuf, run: PathBuf) -> Device {
        let _ = fs::remove_file(run.join("workbench"));
        let _ = fs::remove_file(run.join("bus.sock"));
        let log = fs::File::options().create(true).append(true).open(dir.join("log.txt")).unwrap();
        let pylon = Command::new(bins().join("protoss-pylon")).arg("run").arg(&root).arg(&run).env("PROTOSS_WORKBENCH", "127.0.0.1:0").env("PROTOSS_SHELL", "1").stdin(Stdio::null()).stdout(log.try_clone().unwrap()).stderr(log).spawn().unwrap();
        Device { dir: dir.into(), root, run, pylon }
    }
    /// The usual set: core, audio host, steps, voices.
    pub fn usual(dir: &Path) -> Device {
        let quick = |j: &mut Value| j.set("settle_ms", 1500);
        let calm = |j: &mut Value| calm(j);
        Device::start(dir, &[pack(dir, "crates/nexus", quick), pack(dir, "modules/simhost", calm), pack(dir, "modules/beat", quick), pack(dir, "modules/tone", quick)])
    }
    /// The usual set and the workbench: with its way in open, on this machine only.
    pub fn full(dir: &Path) -> Device {
        let quick = |j: &mut Value| j.set("settle_ms", 1500);
        let calm = |j: &mut Value| calm(j);
        let dev = Device::start(dir, &[pack(dir, "crates/nexus", quick), pack(dir, "modules/simhost", calm), pack(dir, "modules/beat", quick), pack(dir, "modules/tone", quick), pack(dir, "modules/workbench", quick)]);
        drop(dev.connect());
        let from = Instant::now();
        while !dev.run.join("workbench").is_file() {
            assert!(from.elapsed() < Duration::from_secs(10), "the workbench does not open");
            std::thread::sleep(Duration::from_millis(20));
        }
        dev
    }
    /// `wb`, as an agent uses it: exit code, stdout, stderr.
    pub fn wb(&self, args: &[&str]) -> (i32, String, String) {
        let o = Command::new(bins().join("protoss-wb")).args(args).arg("--run").arg(&self.run).env("HOME", &self.dir).env_remove("XDG_CONFIG_HOME").stdin(Stdio::null()).output().unwrap();
        (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&o.stdout).into_owned(), String::from_utf8_lossy(&o.stderr).into_owned())
    }
    /// `wb`, when it has to work: its answer.
    #[track_caller]
    pub fn ok(&self, args: &[&str]) -> Value {
        let (c, o, e) = self.wb(args);
        assert_eq!(c, 0, "wb {args:?}: {o}{e}");
        base::parse(&o).unwrap_or_else(|_| o.trim_end().into())
    }
    /// Connect to the core, once it is there and all modules are up.
    pub fn connect(&self) -> Agent {
        let from = Instant::now();
        loop {
            if let Ok(s) = UnixStream::connect(self.run.join("bus.sock")) {
                let (tx, rx) = channel();
                let a = Agent { link: Link::new(s.try_clone().unwrap(), s, move |m| tx.send(m).is_ok()), events: rx };
                let up = |a: &Agent| a.ask("module.list", obj! {}).is_ok_and(|l| !l.list().is_empty() && l.list().iter().all(|m| m.at("state").text() != "starting"));
                if up(&a) {
                    return a;
                }
            }
            assert!(from.elapsed() < Duration::from_secs(20), "it does not come up:\n{}", self.log());
            std::thread::sleep(Duration::from_millis(30));
        }
    }
    pub fn log(&self) -> String {
        fs::read_to_string(self.dir.join("log.txt")).unwrap_or_default()
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!("--- log\n{}", self.log());
        }
        if let Ok(s) = UnixStream::connect(self.run.join("bus.sock")) {
            Link::new(s.try_clone().unwrap(), s, |_| true).tell("core.exit", obj! {});
        }
        let from = Instant::now();
        while from.elapsed() < Duration::from_secs(5) {
            if self.pylon.try_wait().is_ok_and(|s| s.is_some()) {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = self.pylon.kill();
        let _ = self.pylon.wait();
    }
}

/// Someone who talks to the core.
pub struct Agent {
    pub link: Arc<Link>,
    pub events: Receiver<Incoming>,
}

impl Agent {
    pub fn ask(&self, cmd: &str, args: Value) -> Result<Value, Fault> {
        self.link.call_for(cmd, args, Duration::from_secs(40))
    }
    #[track_caller]
    pub fn do_(&self, cmd: &str, args: Value) -> Value {
        self.ask(cmd, args.clone()).unwrap_or_else(|e| panic!("{cmd} {args}: {e} {}", e.details))
    }
    /// Change the set; the answer after the trial.
    pub fn switch(&self, add: &[&Path]) -> Result<Value, Fault> {
        self.ask("gen.switch", obj! { "add" => add.iter().map(|p| p.display().to_string()).collect::<Vec<_>>() })
    }
    /// The next event under a topic.
    #[track_caller]
    pub fn event(&self, topic: &str) -> Value {
        let from = Instant::now();
        loop {
            match self.events.recv_timeout(Duration::from_secs(20).saturating_sub(from.elapsed())) {
                Ok(Incoming::Event { topic: t, data }) if t == topic => return data,
                Ok(_) => {}
                Err(_) => panic!("nothing came under {topic}"),
            }
        }
    }
    /// Version and state of a module.
    pub fn module(&self, id: &str) -> (String, String) {
        let l = self.do_("module.list", obj! {});
        let m = l.list().iter().find(|m| m.at("id").text() == id).cloned().unwrap_or(Value::Null);
        (m.at("version").text().into(), m.at("state").text().into())
    }
}
