//! The workbench: everything an agent at the computer needs to run, watch, measure, test and change the device.
//!
//! It is a module like any other and can be upgraded like any other, over the very connection it provides. The core does the
//! changing (`gen.switch`), the parameters, the graph and the log; this module adds the way in ([`gate`], [`usb`]), files and
//! programs ([`files`]), long work ([`job`]), test plans ([`plan`]), measurements ([`bench`]) and recordings ([`tap`]).

mod bench;
mod files;
mod gate;
mod job;
mod plan;
mod sys;
mod tap;
mod usb;

use base::{obj, Fault, Value};
use gate::Gate;
use job::Jobs;
use module::{run, Ask, Command, Ctx, Module, Reply};
use rt::Node;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::Ordering::SeqCst;
use std::sync::Arc;
use std::time::Duration;

#[derive(Default)]
struct Workbench {
    gate: Option<Gate>,
    jobs: Option<Jobs>,
    tap: Arc<tap::Tap>,
    data: PathBuf,
    token: String,
    /// The network interface to the computer, once it is up.
    usb: Option<String>,
    /// Why the way in is not open, if it should be.
    trouble: Option<String>,
}

/// `PROTOSS_WORKBENCH` says how to let the computer in. Not set: not at all, until `link.open`.
fn wanted() -> String {
    std::env::var("PROTOSS_WORKBENCH").unwrap_or_default()
}

/// Programs may be run on the unit. On a computer or a phone, where the simulator runs, only if it is asked for.
fn shell_allowed() -> bool {
    wanted() == "usb" || std::env::var("PROTOSS_SHELL").is_ok_and(|v| v == "1")
}

impl Workbench {
    fn jobs(&self) -> &Jobs {
        self.jobs.as_ref().expect("opened")
    }

    /// Let the computer in: over USB, or at an address (for the simulator).
    fn open_gate(&mut self, how: &str) -> Result<Value, Fault> {
        if self.gate.is_some() {
            return Ok(self.link());
        }
        let bus = std::env::var_os("PROTOSS_BUS").unwrap_or_default().into();
        let at = if how == "usb" {
            let no = |e| Fault::new("NoUsb", e);
            let name = usb::build("/sys/kernel/config/usb_gadget".as_ref(), "/sys/class/udc".as_ref()).map_err(no)?;
            if self.usb.is_none() {
                usb::network(&name).map_err(no)?;
                self.usb = Some(name);
            }
            format!("{}:{}", usb::UNIT, base::proto::PORT)
        } else {
            how.to_string()
        };
        let g = Gate::open(&at, self.token.clone(), bus).map_err(|e| Fault::new("NoGate", format!("{at}: {e}")))?;
        println!("open at {}", g.at);
        // for wb on the same machine
        let run = PathBuf::from(std::env::var_os("PROTOSS_RUN").unwrap_or_default());
        let _ = fs::write(run.join("workbench"), obj! { "at" => g.at.to_string(), "token_file" => self.data.join("token").display().to_string() }.to_string());
        self.gate = Some(g);
        self.trouble = None;
        Ok(self.link())
    }

    fn link(&self) -> Value {
        obj! { "open" => self.gate.is_some(), "at" => self.gate.as_ref().map(|g| g.at.to_string()), "guests" => self.gate.as_ref().map(|g| g.guests.load(SeqCst)), "usb" => self.usb.clone(), "trouble" => self.trouble.clone(), "shell" => shell_allowed() }
    }

    /// Plans of this package, and those put into `plans` in this module's data folder.
    fn plans(&self, dir: &std::path::Path) -> Vec<(String, Value)> {
        let mut l = std::collections::BTreeMap::new();
        for d in [dir.join("plans"), self.data.join("plans")] {
            for f in fs::read_dir(d).into_iter().flatten().flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|e| e == "json")) {
                let name = f.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                let v = fs::read_to_string(&f).map_err(|e| e.to_string()).and_then(|t| base::parse(&t).map_err(|e| e.to_string()));
                l.insert(name, v.unwrap_or_else(|e| obj! { "broken" => e }));
            }
        }
        l.into_iter().collect()
    }

    /// The result of a plan: of a job, or the last of a plan by name.
    fn result(&self, which: &Value) -> Result<Value, Fault> {
        let id = which.int().or_else(|| {
            let l = self.jobs().list();
            let of = format!("plan {}", which.text());
            l.list().iter().rev().find(|j| j.at("what").text() == of && ["done", "failed"].contains(&j.at("state").text())).and_then(|j| j.at("job").int())
        });
        let j = self.jobs().get(id.ok_or(Fault::new("NoJob", format!("there is no result for {which}")))?)?;
        if j.at("result").at("plan").is_null() { Err(Fault::args(format!("job {} has no plan's result", j.at("job")))) } else { Ok(j.at("result").clone()) }
    }

    /// Do it on a thread, and answer when it is done.
    fn apart(a: &Ask, ctx: &Ctx, f: impl FnOnce() -> Result<Value, Fault> + Send + 'static) -> Reply {
        let (link, id) = (ctx.link.clone(), a.id.clone());
        std::thread::spawn(move || link.answer(&id, &f()));
        Reply::Later
    }
}

impl Module for Workbench {
    fn commands(&self) -> Vec<Command> {
        let c = Command::new;
        vec![
            c("sys.info", "the machine: kernel, processors and their clocks, memory, temperatures"),
            c("sys.threads", "threads with processor, priority and time used").takes("all", "bool", "not only those of PROTOSS"),
            c("sys.sh", "run a command line").needs("cmd", "str", "for sh -c").takes("input", "str", "what it reads").takes("timeout_ms", "int", "then it is ended; 30000 by default").takes("devices", "bool", "yes, it names a disk, and only reads it"),
            c("file.push", "write a file; it takes the place of the old one when it is complete").needs("path", "str", "where to").needs("data", "str", "base64").takes("at", "int", "where this portion begins").takes("end", "bool", "false: more to come")
                .takes("sha256", "str", "the sum of the whole").takes("mode", "int", "permissions; 493 is 755").takes("internal", "bool", "yes, on the internal storage"),
            c("file.pull", "read a portion of a file").needs("path", "str", "which").takes("at", "int", "from here").takes("max", "int", "at most so much"),
            c("file.ls", "what is in a folder; for a file its size and sum").needs("path", "str", "which"),
            c("file.rm", "delete a file or an empty folder").needs("path", "str", "which").takes("all", "bool", "a folder with everything in it").takes("internal", "bool", "yes, on the internal storage"),
            c("job.list", "long work, running and done"),
            c("job.info", "one job with its result").needs("id", "int", "which"),
            c("job.wait", "one job, as soon as it has ended").needs("id", "int", "which").takes("ms", "int", "wait at most so long; 60000 by default"),
            c("job.cancel", "end one").needs("id", "int", "which"),
            c("test.list", "the test plans there are"),
            c("test.run", "run a plan as a job; it goes on without the computer").needs("plan", "any", "its name, or the plan itself").takes("vars", "obj", "other values for its variables"),
            c("test.result", "what came of a plan").needs("of", "any", "a job, or a plan's name for its last run").takes("text", "bool", "as a page to read"),
            c("test.compare", "two results, value by value").needs("a", "any", "a job, or a plan's name").needs("b", "any", "the other"),
            c("bench.run", "measure the machine, as a job").needs("what", "str", "cpu, memory, wake, bus, storage or all").takes("ms", "int", "for so long each; 1000 by default").takes("mb", "int", "storage: how much; 32 by default")
                .takes("period_us", "int", "wake: how often; 1000 by default").takes("fifo", "int", "wake: real-time priority").takes("cpus", "list", "wake: on these processors"),
            c("tap.record", "record an output into a WAV file, as a job, and measure it").needs("from", "str", "a port: tone:out").needs("seconds", "num", "how long").takes("name", "str", "of the file"),
            c("link.info", "the way in: open or not, where, who is there"),
            c("link.open", "let the computer in").takes("how", "str", "usb, or an address such as 127.0.0.1:7477"),
            c("link.close", "let nobody in any more, and put out who is there"),
        ]
    }

    fn open(&mut self, ctx: &mut Ctx) -> Result<(), String> {
        self.data = ctx.data.clone();
        for d in ["plans", "takes"] {
            fs::create_dir_all(self.data.join(d)).map_err(|e| e.to_string())?;
        }
        let f = self.data.join("token");
        self.token = fs::read_to_string(&f).unwrap_or_default().trim().into();
        if self.token.len() < 16 {
            self.token = base::random_hex(12).map_err(|e| e.to_string())?;
            base::write_whole(&f, self.token.as_bytes()).map_err(|e| e.to_string())?;
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&f, fs::Permissions::from_mode(0o600));
        }
        Ok(())
    }

    fn node(&mut self, _: &mut Ctx) -> Option<Box<dyn Node>> {
        Some(Box::new(tap::Ear(self.tap.clone())))
    }

    fn start(&mut self, ctx: &mut Ctx) {
        // only now, because until now another version may still have been writing there
        self.jobs = Some(Jobs::new(self.data.join("jobs"), ctx.link.clone()));
        if !wanted().is_empty() {
            if let Err(e) = self.open_gate(&wanted()) {
                eprintln!("nobody can get in: {e}");
                self.trouble = Some(e.to_string());
            }
        }
    }

    fn stop(&mut self, _: &mut Ctx) {
        // the USB network stays up, so that the computer finds the next version where this one was
        self.gate.take().inspect(Gate::close);
    }

    /// The controller may not have been there yet: try again.
    fn every(&self) -> Option<Duration> {
        Some(Duration::from_secs(2))
    }
    fn tick(&mut self, _: &mut Ctx) {
        if self.trouble.is_some() && self.gate.is_none() {
            if let Err(e) = self.open_gate(&wanted()) {
                self.trouble = Some(e.to_string());
            }
        }
    }

    fn call(&mut self, a: &Ask, ctx: &mut Ctx) -> Reply {
        if self.jobs.is_none() {
            return Reply::no("Unavailable", "the workbench has not started yet");
        }
        let v = a.args.clone();
        match a.cmd.as_str() {
            "sys.info" => Self::apart(a, ctx, || Ok(files::info())),
            "sys.threads" => Self::apart(a, ctx, move || Ok(files::threads(v.at("all").bool() == Some(true)))),
            "sys.sh" if !shell_allowed() => Reply::no("Denied", "this is not the unit: programs are run only if PROTOSS_SHELL=1 was set when it was started"),
            "sys.sh" => Self::apart(a, ctx, move || {
                let ms = v.at("timeout_ms").int().unwrap_or(30_000).max(1) as u64;
                files::shell(v.at("cmd").text(), v.at("input").text(), Duration::from_millis(ms), v.at("devices").bool() == Some(true), || false)
            }),
            "file.push" => Self::apart(a, ctx, move || files::push(&v)),
            "file.pull" => Self::apart(a, ctx, move || files::pull(&v)),
            "file.ls" => Self::apart(a, ctx, move || files::ls(&v)),
            "file.rm" => Self::apart(a, ctx, move || files::rm(&v)),
            "job.list" => Reply::ok(self.jobs().list()),
            "job.info" => self.jobs().get(v.at("id").int().unwrap_or(0)).into(),
            "job.wait" => {
                let j = self.jobs().clone();
                let ms = v.at("ms").int().unwrap_or(60_000).max(0) as u64;
                let ms = Duration::from_millis(ms).min(a.patience.saturating_sub(Duration::from_millis(200)));
                Self::apart(a, ctx, move || j.wait(v.at("id").int().unwrap_or(0), ms))
            }
            "job.cancel" => self.jobs().cancel(v.at("id").int().unwrap_or(0)).into(),
            "test.list" => {
                let l = self.plans(&ctx.dir).into_iter().map(|(n, p)| obj! { "name" => n, "about" => p.at("about"), "vars" => p.at("vars"), "needs" => p.at("needs"), "broken" => p.at("broken") });
                Reply::ok(l.collect::<Vec<_>>())
            }
            "test.run" => {
                let p = match v.at("plan") {
                    Value::Str(n) => match self.plans(&ctx.dir).into_iter().find(|(m, _)| m == n) {
                        Some((_, p)) if p.at("steps").list().is_empty() => return Reply::no("BadPlan", format!("{n} has no steps: {}", p.at("broken").text())),
                        Some((_, p)) => p.with("name", n.as_str()),
                        None => return Reply::no("NoPlan", format!("there is no plan '{n}'; see test.list")),
                    },
                    p if p.at("steps").list().is_empty() => return Reply::no("BadPlan", "it has no steps"),
                    p if p.at("name").str().is_none() => p.clone().with("name", "unnamed"),
                    p => p.clone(),
                };
                let what = format!("plan {}", p.at("name").text());
                Reply::ok(self.jobs().begin(&what, move |t| plan::run(&p, v.at("vars"), t)))
            }
            "test.result" => self.result(v.at("of")).map(|r| if v.at("text").bool() == Some(true) { plan::report(&r).into() } else { r }).into(),
            "test.compare" => self.result(v.at("a")).and_then(|x| Ok(plan::compare(&x, &self.result(v.at("b"))?))).into(),
            "bench.run" => {
                let (what, dir) = (v.at("what").text().to_string(), self.data.clone());
                if what != "all" && !bench::ALL.contains(&what.as_str()) {
                    return Reply::no("InvalidArgs", format!("what: one of {}, all", bench::ALL.join(", ")));
                }
                Reply::ok(self.jobs().begin(&format!("bench {what}"), move |t| bench::run(&what, &v, &dir, t)))
            }
            "tap.record" => {
                let (from, s, tap) = (v.at("from").text().to_string(), v.at("seconds").num().unwrap_or(0.0), self.tap.clone());
                let name = v.at("name").str().map_or(format!("take-{}.wav", base::wall_time()), String::from);
                if !(0.001..=3600.0).contains(&s) || name.contains('/') || name.starts_with('.') {
                    return Reply::no("InvalidArgs", "seconds: up to 3600; name: of a file, without a folder");
                }
                let p = self.data.join("takes").join(name);
                Reply::ok(self.jobs().begin(&format!("record {from}"), move |t| tap::record(&tap, &from, s, &p, t)))
            }
            "link.info" => Reply::ok(self.link()),
            "link.open" => {
                let how = v.at("how").str().map_or_else(|| if wanted().is_empty() { "usb".into() } else { wanted() }, String::from);
                self.open_gate(&how).into()
            }
            _ => {
                self.trouble = None;
                // the answer has to get out first
                let g = self.gate.take();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(200));
                    g.inspect(Gate::close)
                });
                Reply::ok(Value::Null)
            }
        }
    }
}

fn main() {
    run(Workbench::default());
}
