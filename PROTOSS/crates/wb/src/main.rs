//! `wb`: the workbench from the computer's side. `wb` alone says what it can do.
//!
//! Made for agents and scripts: one command, one answer in JSON on stdout, errors in JSON on stderr, and an exit code:
//! 0 done, 1 the unit said no, 2 no connection, 3 a test did not pass.

#![forbid(unsafe_code)]

use base::proto::{PORT, PORTION};
use base::{b64, obj, sha256, Fault, Value};
use module::link::{Incoming, Link};
use std::io::{BufRead, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::exit;
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

const HELP: &str = "\
wb: drive a PROTOSS device from here

  wb <command> [name=value ...]         any command of the device: wb tone.play key=60
                                        values are JSON, or else text; name=@file takes the value from a file
  wb help [about]                       every command of the device: wb help gen, wb help tone.play
  wb watch <topic>... [--for s] [--count n]
                                        print what happens, a line each: wb watch 'gen.*' job.done
  wb batch                              one command a line from stdin, one answer a line; stops at an error unless --go-on
  wb sh '<command line>'                run something on the unit; prints what it prints
  wb push <file> <path on the unit>     wb pull <path on the unit> [file]
  wb pack <module folder> --bins <folder with programs> [--contracts folder] [--target aarch64-linux] [--out folder]
                                        make a package
  wb upgrade <package>... [--remove id] [--fresh] [--plan]
                                        change the running system; it goes back by itself if that does not work.
                                        --plan: only say what would happen. --fresh: state that cannot be read is given up
  wb run <plan or file.json> [name=value ...] [--detach]
                                        run a test plan on the unit and print the result
  wb bench <cpu|memory|wake|bus|storage|all> [name=value ...]
  wb record <module:port> <seconds> [file.wav]
  wb wait <job>                         wait for a job, and print it
  wb pair <token> [--at address]        remember the token and the address

  --at <address[:port]>  (WB_AT)        default: what was paired, or 10.77.0.1
  --token <token>        (WB_TOKEN)     default: what was paired
  --run <folder>         (WB_RUN)       a device on this machine: the folder given to 'pylon run'
  --timeout <seconds>                   for the answer; default 10
  --line                                JSON on one line
exit code: 0 done, 1 the unit said no, 2 no connection, 3 a test did not pass";

/// To stdout. If nobody reads on (`wb help | head`), that is the end, and no error.
macro_rules! say {
    ($($a:tt)*) => { if writeln!(std::io::stdout(), $($a)*).is_err() { exit(0) } };
}

struct Fail(i32, Value);
type Res<T> = Result<T, Fail>;

impl From<Fault> for Fail {
    fn from(f: Fault) -> Fail {
        Fail(if f.code == "Disconnected" { 2 } else { 1 }, f.value())
    }
}
impl From<std::io::Error> for Fail {
    fn from(e: std::io::Error) -> Fail {
        Fail(1, Fault::new("Io", e).value())
    }
}
fn wrong(m: impl std::fmt::Display) -> Fail {
    Fail(1, Fault::args(m).value())
}

/// The command line: words, and options that begin with `--`.
#[derive(Default)]
struct Args {
    words: Vec<String>,
    opts: Vec<(String, String)>,
}

impl Args {
    fn read(a: impl Iterator<Item = String>) -> Res<Args> {
        let (mut r, mut a) = (Args::default(), a);
        while let Some(w) = a.next() {
            match w.strip_prefix("--") {
                Some(o) if ["fresh", "plan", "detach", "line", "go-on", "help"].contains(&o) => r.opts.push((o.into(), String::new())),
                Some(o) if ["at", "token", "run", "timeout", "for", "count", "bins", "contracts", "target", "out", "remove"].contains(&o) => {
                    let v = a.next().ok_or(wrong(format!("--{o} needs a value")))?;
                    r.opts.push((o.into(), v));
                }
                Some(o) => return Err(wrong(format!("there is no option --{o}"))),
                None => r.words.push(w),
            }
        }
        Ok(r)
    }
    fn opt(&self, n: &str) -> Option<&str> {
        self.opts.iter().rev().find(|(k, _)| k == n).map(|(_, v)| v.as_str())
    }
    fn num(&self, n: &str) -> Res<Option<f64>> {
        self.opt(n).map(|v| v.parse().map_err(|_| wrong(format!("--{n}: a number")))).transpose()
    }
    fn word(&self, n: usize, what: &str) -> Res<&str> {
        self.words.get(n).map(String::as_str).ok_or_else(|| wrong(format!("{what} is missing; 'wb' alone shows how")))
    }
}

/// `name=value` words as the arguments of a command.
fn named(words: &[String]) -> Res<Value> {
    let mut v = Value::new();
    for w in words {
        if w.starts_with('{') {
            let o = base::parse(w).map_err(|e| wrong(format!("{w}: {e}")))?;
            o.members().iter().for_each(|(k, x)| v.set(k, x.clone()));
            continue;
        }
        let (k, x) = w.split_once('=').ok_or_else(|| wrong(format!("'{w}': arguments look like name=value")))?;
        let read = |t: &str| base::parse(t).unwrap_or_else(|_| t.into());
        v.set(k, match x.strip_prefix('@') {
            Some(f) => read(&std::fs::read_to_string(f).map_err(|e| wrong(format!("{f}: {e}")))?),
            None => read(x),
        });
    }
    Ok(v)
}

fn config() -> PathBuf {
    let home = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").or(std::env::var_os("USERPROFILE")).map(|h| PathBuf::from(h).join(".config")));
    home.unwrap_or_default().join("protoss").join("wb.json")
}

struct Unit {
    link: Arc<Link>,
    news: Receiver<Incoming>,
    patience: Duration,
}

/// Where the unit is, and the token for it.
fn whereabouts(a: &Args) -> Res<(String, String)> {
    let env = |k: &str| std::env::var(k).ok();
    let file = |p: &Path| std::fs::read_to_string(p).ok().and_then(|t| base::parse(&t).ok()).unwrap_or(Value::Null);
    let (mut at, mut token) = (a.opt("at").map(String::from).or_else(|| env("WB_AT")), a.opt("token").map(String::from).or_else(|| env("WB_TOKEN")));
    if let Some(run) = a.opt("run").map(String::from).or_else(|| env("WB_RUN")) {
        let v = file(&Path::new(&run).join("workbench"));
        if v.is_null() {
            return Err(Fail(2, Fault::new("NoWorkbench", format!("in {run} no workbench is open; was the device started with PROTOSS_WORKBENCH=127.0.0.1:0 ?")).value()));
        }
        at = at.or(v.at("at").str().map(String::from));
        token = token.or_else(|| std::fs::read_to_string(v.at("token_file").text()).ok().map(|t| t.trim().into()));
    }
    let paired = file(&config());
    let at = at.or(paired.at("at").str().map(String::from)).unwrap_or("10.77.0.1".into());
    let token = token.or(paired.at("token").str().map(String::from)).ok_or(Fail(2, Fault::new("NotPaired", "say 'wb pair <token>' once; image/build.sh prints the token, and it is in Launchers/01-PROTOSS/token.txt on the card").value()))?;
    Ok((if at.rsplit_once(':').is_some_and(|(_, p)| p.parse::<u16>().is_ok()) { at } else { format!("{at}:{PORT}") }, token))
}

impl Unit {
    fn connect(a: &Args) -> Res<Unit> {
        let (at, token) = whereabouts(a)?;
        let no = |e: String| Fail(2, Fault::new("NoConnection", format!("{at}: {e}")).value());
        let addr = at.to_socket_addrs().map_err(|e| no(e.to_string()))?.next().ok_or(no("no such address".into()))?;
        let s = TcpStream::connect_timeout(&addr, Duration::from_secs(3)).map_err(|e| no(e.to_string()))?;
        s.set_nodelay(true)?;
        let (tx, news) = channel();
        let link = Link::new(s.try_clone()?, s, move |i| tx.send(i).is_ok());
        link.call("auth", obj! { "token" => token, "client" => "wb" }).map_err(|e| Fail(2, e.value()))?;
        let patience = Duration::from_secs_f64(a.num("timeout")?.unwrap_or(10.0).clamp(0.1, 1e6));
        Ok(Unit { link, news, patience })
    }
    fn ask(&self, cmd: &str, args: Value) -> Result<Value, Fault> {
        self.link.call_for(cmd, args, self.patience)
    }
    fn push(&self, from: &Path, to: &str) -> Res<Value> {
        let b = std::fs::read(from).map_err(|e| wrong(format!("{}: {e}", from.display())))?;
        let (sum, mut at) = (sha256::digest(&b), 0);
        #[cfg(unix)]
        let mode = std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(from)?.permissions()) as i64 & 0o777;
        #[cfg(not(unix))]
        let mode = 0o644i64;
        loop {
            let end = (at + PORTION).min(b.len());
            let last = end == b.len();
            let mut a = obj! { "path" => to, "at" => at, "data" => b64::encode(&b[at..end]), "end" => last };
            if last {
                a.set("sha256", sum.as_str());
                a.set("mode", mode);
            }
            let r = self.link.call_for("file.push", a, self.patience.max(Duration::from_secs(30)))?;
            if last {
                return Ok(r);
            }
            at = end;
        }
    }
    fn pull(&self, from: &str, mut to: impl Write) -> Res<u64> {
        let mut at = 0;
        loop {
            let r = self.ask("file.pull", obj! { "path" => from, "at" => at })?;
            let b = b64::decode(r.at("data").text()).ok_or(wrong("what arrived is not base64"))?;
            to.write_all(&b)?;
            at += b.len() as u64;
            if r.at("end").bool() != Some(false) {
                return Ok(at);
            }
        }
    }
    /// A job, once it has ended.
    fn wait(&self, id: i64) -> Res<Value> {
        loop {
            let j = self.link.call_for("job.wait", obj! { "id" => id, "ms" => 20_000 }, Duration::from_secs(30))?;
            if j.at("state").text() != "running" {
                return if j.at("error").is_null() { Ok(j) } else { Err(Fail(1, j)) };
            }
        }
    }
    fn job(&self, cmd: &str, args: Value) -> Res<Value> {
        let id = self.ask(cmd, args)?.at("job").int().unwrap_or(0);
        self.wait(id)
    }
}

fn show(v: &Value, line: bool) {
    let mut out = std::io::stdout().lock();
    let _ = match v {
        Value::Null => return,
        Value::Str(s) => writeln!(out, "{}", s.trim_end()),
        v if line => writeln!(out, "{v}"),
        v => writeln!(out, "{}", v.pretty().trim_end()),
    };
}

/// Put packages to work. The connection may break on the way, because the workbench itself can be among them.
fn upgrade(a: &Args) -> Res<Value> {
    let u = Unit::connect(a)?;
    let info = u.ask("core.info", Value::new())?;
    let before = info.at("gen").clone();
    let mut add = vec![];
    for f in &a.words[1..] {
        // a file from here, or the name of a package that is on the card already
        if f.contains('/') || f.ends_with(".pmod") {
            let name = Path::new(f).file_name().unwrap_or_default().to_string_lossy().into_owned();
            let to = format!("{}/{name}", info.at("run").text());
            eprintln!("sending {name}");
            u.push(Path::new(f), &to)?;
            add.push(to);
        } else {
            add.push(f.clone());
        }
    }
    let remove: Vec<&str> = a.opts.iter().filter(|(k, _)| k == "remove").map(|(_, v)| v.as_str()).collect();
    if add.is_empty() && remove.is_empty() {
        return Err(wrong("which package?"));
    }
    let what = obj! { "add" => add.clone(), "remove" => remove };
    let plan = u.ask("gen.plan", what.clone())?;
    let tidy = |u: &Unit| add.iter().filter(|p| p.contains('/')).for_each(|p| drop(u.ask("file.rm", obj! { "path" => p.as_str() })));
    if a.opt("plan").is_some() {
        tidy(&u);
        return Ok(plan);
    }
    if a.opt("fresh").is_none() && !plan.at("state").list().is_empty() {
        tidy(&u);
        return Err(Fail(1, Fault::new("StateLost", "some state cannot be read by the new version; --fresh gives it up").with(plan.at("state").clone()).value()));
    }
    if plan.at("steps").list().is_empty() {
        tidy(&u);
        return Ok(obj! { "gen" => before, "changed" => Value::Arr(vec![]) });
    }
    for s in plan.at("steps").list() {
        let v = |k: &str| s.at(k).str().map_or("nothing".into(), |v| v.split('+').next().unwrap_or(v).to_string());
        eprintln!("{}: {} -> {}", s.at("module").text(), v("from"), v("to"));
    }
    let what = what.with("wait", false).with("fresh", a.opt("fresh").is_some());
    let mut unit = match u.link.call_for("gen.switch", what, Duration::from_secs(60)) {
        Ok(_) => Some(u),
        Err(e) if e.code == "Disconnected" => None, // the workbench was changed, or the core did not live
        Err(e) => {
            tidy(&u);
            return Err(e.into());
        }
    };
    let end = Instant::now() + Duration::from_secs(60);
    let mut sure = false;
    loop {
        if Instant::now() > end {
            return Err(Fail(2, Fault::new("NoConnection", "the device has not come back within a minute; it goes back to the version before by itself, so try 'wb gen.current' later").value()));
        }
        let Some(u) = &unit else {
            std::thread::sleep(Duration::from_millis(100));
            unit = Unit::connect(a).ok();
            continue;
        };
        let g = match u.ask("gen.current", Value::new()) {
            Ok(g) => g,
            Err(_) => {
                unit = None;
                continue;
            }
        };
        if g.at("changing").bool() == Some(true) {
            std::thread::sleep(Duration::from_millis(50));
            continue;
        }
        if *g.at("n") == before {
            tidy(u);
            let log = u.ask("core.log", obj! { "last" => 15 }).unwrap_or(Value::Null);
            return Err(Fail(1, Fault::new("RolledBack", format!("it did not work; generation {before} is back")).with(obj! { "log" => log }).value()));
        }
        if g.at("trial").bool() != Some(true) {
            tidy(u);
            return Ok(obj! { "gen" => g.at("n"), "before" => before, "settled" => g.at("settled"), "steps" => plan.at("steps") });
        }
        if !sure {
            // being here is the proof that the device can still be reached
            sure = u.ask("gen.confirm", Value::new()).is_ok();
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn go(a: &Args) -> Res<Value> {
    let Some(cmd) = a.words.first().filter(|_| a.opt("help").is_none()) else {
        say!("{HELP}");
        return Ok(Value::Null);
    };
    match cmd.as_str() {
        "pair" => {
            let mut b = Args { words: vec![], opts: a.opts.clone() };
            let mut v = std::fs::read_to_string(config()).ok().and_then(|t| base::parse(&t).ok()).unwrap_or_default();
            v.set("token", a.word(1, "the token")?.trim());
            if let Some(at) = a.opt("at") {
                v.set("at", at);
            }
            b.opts.push(("token".into(), v.at("token").text().into()));
            std::fs::create_dir_all(config().parent().unwrap_or(Path::new(".")))?;
            base::write_whole(&config(), v.pretty().as_bytes())?;
            let u = Unit::connect(&b)?; // remembered even if the unit is not there yet
            Ok(u.ask("core.info", Value::new())?)
        }
        "pack" => {
            let src = Path::new(a.word(1, "the module's folder")?);
            let bins = a.opt("bins").ok_or(wrong("--bins: the folder with the programs, such as target/release"))?;
            let contracts = a.opt("contracts").map_or_else(|| src.join("../../contracts"), PathBuf::from);
            let (name, b) = contract::store::assemble(src, bins.as_ref(), &contracts, a.opt("target").unwrap_or("aarch64-linux")).map_err(wrong)?;
            let out = Path::new(a.opt("out").unwrap_or("."));
            std::fs::create_dir_all(out)?;
            let to = out.join(&name);
            base::write_whole(&to, &b)?;
            Ok(obj! { "package" => to.display().to_string(), "size" => b.len(), "sha256" => sha256::digest(&b) })
        }
        "upgrade" => upgrade(a),
        "help" => {
            let u = Unit::connect(a)?;
            let v = u.ask("core.help", a.words.get(1).map_or(Value::new(), |w| obj! { "about" => w }))?;
            if a.opt("line").is_some() {
                return Ok(v);
            }
            for (n, c) in v.members() {
                let l: Vec<String> = c.at("args").members().iter().map(|(k, x)| if x.at("needed").bool() == Some(true) { format!("{k}=<{}>", x.at("type").text()) } else { format!("[{k}=<{}>]", x.at("type").text()) }).collect();
                say!("{n} {}\n    {}", l.join(" "), c.at("help").text());
                if a.words.len() > 1 {
                    c.at("args").members().iter().filter(|(_, x)| x.at("help").str().is_some()).for_each(|(k, x)| say!("    {k}: {}", x.at("help").text()));
                }
            }
            Ok(Value::Null)
        }
        "watch" => {
            let u = Unit::connect(a)?;
            a.word(1, "a topic")?;
            for t in &a.words[1..] {
                u.ask("core.sub", obj! { "topic" => t })?;
            }
            let end = a.num("for")?.map(|s| Instant::now() + Duration::from_secs_f64(s.clamp(0.0, 1e8)));
            let mut left = a.num("count")?.map_or(u64::MAX, |c| c as u64);
            while left > 0 {
                let d = end.map_or(Duration::from_secs(3600), |e| e.saturating_duration_since(Instant::now()));
                match u.news.recv_timeout(d) {
                    Ok(Incoming::Event { topic, data }) => {
                        say!("{}", obj! { "topic" => topic, "data" => data });
                        std::io::stdout().flush()?;
                        left -= 1;
                    }
                    Ok(Incoming::Gone) => return Err(Fail(2, Fault::new("Disconnected", "the connection is gone").value())),
                    Ok(_) => {}
                    Err(_) if end.is_some_and(|e| Instant::now() >= e) => break,
                    Err(_) => {}
                }
            }
            Ok(Value::Null)
        }
        "batch" => {
            let u = Unit::connect(a)?;
            let mut bad = 0;
            for l in std::io::stdin().lock().lines() {
                let l = l?;
                let l = l.trim();
                if l.is_empty() || l.starts_with('#') {
                    continue;
                }
                let (c, args) = if l.starts_with('{') {
                    let v = base::parse(l).map_err(|e| wrong(format!("{l}: {e}")))?;
                    (v.at("cmd").text().to_string(), if v.at("args").is_null() { Value::new() } else { v.at("args").clone() })
                } else {
                    let w: Vec<String> = l.split_whitespace().map(String::from).collect();
                    (w[0].clone(), named(&w[1..])?)
                };
                match u.ask(&c, args) {
                    Ok(v) => say!("{}", obj! { "cmd" => c, "ok" => true, "result" => v }),
                    Err(e) => {
                        say!("{}", obj! { "cmd" => c, "ok" => false, "error" => e.value() });
                        bad += 1;
                        if a.opt("go-on").is_none() {
                            break;
                        }
                    }
                }
            }
            if bad > 0 { Err(Fail(1, Value::Null)) } else { Ok(Value::Null) }
        }
        "sh" => {
            let u = Unit::connect(a)?;
            let ms = u.patience.as_millis() as i64;
            let r = u.link.call_for("sys.sh", obj! { "cmd" => a.words[1..].join(" "), "timeout_ms" => ms }, u.patience + Duration::from_secs(3))?;
            let _ = std::io::stdout().write_all(r.at("stdout").text().as_bytes());
            eprint!("{}", r.at("stderr").text());
            match (r.at("status").int(), r.at("ended").str()) {
                (Some(0), None) => Ok(Value::Null),
                (s, e) => Err(Fail(1, obj! { "status" => s, "ended" => e.map(String::from) })),
            }
        }
        "push" => Unit::connect(a)?.push(Path::new(a.word(1, "the file")?), a.word(2, "the path on the unit")?),
        "pull" => {
            let (u, from) = (Unit::connect(a)?, a.word(1, "the path on the unit")?);
            let to = a.words.get(2).cloned().unwrap_or_else(|| from.rsplit('/').next().unwrap_or("file").into());
            if to == "-" {
                return u.pull(from, std::io::stdout().lock()).map(|_| Value::Null);
            }
            let n = u.pull(from, std::fs::File::create(&to)?)?;
            Ok(obj! { "file" => to, "size" => n })
        }
        "wait" => {
            let id = a.word(1, "the job")?.parse().map_err(|_| wrong("the job is a number"))?;
            Unit::connect(a)?.wait(id)
        }
        "run" => {
            let (u, p) = (Unit::connect(a)?, a.word(1, "the plan")?);
            let plan = if p.ends_with(".json") {
                let t = std::fs::read_to_string(p).map_err(|e| wrong(format!("{p}: {e}")))?;
                let v = base::parse(&t).map_err(|e| wrong(format!("{p}: {e}")))?;
                let name = Path::new(p).file_stem().unwrap_or_default().to_string_lossy().into_owned();
                if v.at("name").str().is_some() { v } else { v.with("name", name) }
            } else {
                p.into()
            };
            let j = u.ask("test.run", obj! { "plan" => plan, "vars" => named(&a.words[2..])? })?;
            if a.opt("detach").is_some() {
                return Ok(j);
            }
            let r = u.wait(j.at("job").int().unwrap_or(0))?;
            show(&if a.opt("line").is_some() { r.at("result").clone() } else { u.ask("test.result", obj! { "of" => j.at("job"), "text" => true })? }, true);
            if r.at("state").text() == "done" { Ok(Value::Null) } else { Err(Fail(3, Value::Null)) }
        }
        "bench" => Ok(Unit::connect(a)?.job("bench.run", named(&a.words[2..])?.with("what", a.word(1, "what to measure")?))?.at("result").clone()),
        "record" => {
            let u = Unit::connect(a)?;
            let s: f64 = a.word(2, "how many seconds")?.parse().map_err(|_| wrong("seconds: a number"))?;
            let r = u.job("tap.record", obj! { "from" => a.word(1, "the port")?, "seconds" => s })?.at("result").clone();
            if let Some(f) = a.words.get(3) {
                u.pull(r.at("file").text(), std::fs::File::create(f)?)?;
                return Ok(r.with("here", f.as_str()));
            }
            Ok(r)
        }
        c if c.contains('.') => {
            let args = named(&a.words[1..])?;
            match Unit::connect(a)?.ask(c, args) {
                // it has done what it was told, and the line went with it
                Err(e) if e.code == "Disconnected" && ["core.exit", "link.close"].contains(&c) => Ok(Value::Null),
                r => Ok(r?),
            }
        }
        c => Err(wrong(format!("'{c}' is nothing wb knows; commands of the device have a dot, like core.info"))),
    }
}

fn main() {
    let r = Args::read(std::env::args().skip(1)).and_then(|a| go(&a).map(|v| show(&v, a.opt("line").is_some())));
    if let Err(Fail(code, v)) = r {
        if !v.is_null() {
            eprintln!("{}", obj! { "error" => v });
        }
        exit(code);
    }
}
