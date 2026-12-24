//! Work that takes longer. It goes on if the computer is unplugged, and what came of it can be asked for later.

use base::{obj, Fault, Value};
use module::{Incoming, Link};
use std::collections::BTreeMap;
use std::fs;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::*};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// So many are remembered.
const KEEP: usize = 200;

struct Job {
    about: Value,
    stop: Arc<AtomicBool>,
}

struct Inner {
    list: Mutex<BTreeMap<i64, Job>>,
    news: Condvar,
    dir: PathBuf,
    link: Arc<Link>,
    bus: PathBuf,
}

#[derive(Clone)]
pub struct Jobs(Arc<Inner>);

/// What a job has at hand.
pub struct Task {
    pub id: i64,
    stop: Arc<AtomicBool>,
    jobs: Jobs,
}

impl Task {
    pub fn stopped(&self) -> bool {
        self.stop.load(Relaxed)
    }
    /// Sleep, unless told to stop.
    pub fn sleep(&self, d: Duration) -> Result<(), Fault> {
        let end = Instant::now() + d;
        loop {
            if self.stopped() {
                return Err(Fault::new("Cancelled", "somebody has ended this job"));
            }
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(());
            }
            std::thread::sleep(left.min(Duration::from_millis(50)));
        }
    }
    /// How far it is.
    pub fn note(&self, n: impl Into<Value>) {
        let n = n.into();
        if let Some(j) = self.jobs.0.list.lock().unwrap().get_mut(&self.id) {
            j.about.set("progress", n.clone());
        }
        self.jobs.0.link.publish("job.progress", &obj! { "job" => self.id, "progress" => n });
    }
    /// A line of its own to the core. Through it a job can do whatever a person at the computer can.
    pub fn bus(&self) -> Result<(Arc<Link>, Receiver<Incoming>), Fault> {
        let s = UnixStream::connect(&self.jobs.0.bus)?;
        let (tx, rx) = channel();
        let l = Link::new(s.try_clone()?, s, move |i| tx.send(i).is_ok());
        l.call("core.hello", obj! { "client" => format!("job {}", self.id) })?;
        Ok((l, rx))
    }
}

impl Jobs {
    pub fn new(dir: PathBuf, link: Arc<Link>) -> Jobs {
        let _ = fs::create_dir_all(&dir);
        let mut list = BTreeMap::new();
        for f in fs::read_dir(&dir).into_iter().flatten().flatten() {
            if let Some(mut about) = fs::read_to_string(f.path()).ok().and_then(|t| base::parse(&t).ok()) {
                if about.at("state").text() == "running" {
                    about.set("state", "interrupted");
                }
                list.insert(about.at("job").int().unwrap_or(0), Job { about, stop: Arc::default() });
            }
        }
        while list.len() > KEEP {
            let (n, _) = list.pop_first().unwrap();
            let _ = fs::remove_file(dir.join(format!("{n}.json")));
        }
        let bus = std::env::var_os("PROTOSS_BUS").unwrap_or_default().into();
        Jobs(Arc::new(Inner { list: Mutex::new(list), news: Condvar::new(), dir, link, bus }))
    }

    /// Begin something. The answer is its number.
    pub fn begin(&self, what: &str, f: impl FnOnce(&Task) -> Result<Value, Fault> + Send + 'static) -> Value {
        let mut l = self.0.list.lock().unwrap();
        let id = l.last_key_value().map_or(1, |(n, _)| n + 1);
        let stop = Arc::new(AtomicBool::new(false));
        let about = obj! { "job" => id, "what" => what, "state" => "running", "began" => base::wall_time() };
        self.write(id, &about);
        l.insert(id, Job { about, stop: stop.clone() });
        drop(l);
        let t = Task { id, stop, jobs: self.clone() };
        std::thread::spawn(move || {
            let from = Instant::now();
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(&t))).unwrap_or(Err(Fault::new("Panicked", "the job has crashed; see core.log")));
            t.jobs.end(t.id, r, from.elapsed());
        });
        obj! { "job" => id }
    }

    fn end(&self, id: i64, r: Result<Value, Fault>, took: Duration) {
        let mut l = self.0.list.lock().unwrap();
        let Some(j) = l.get_mut(&id) else { return };
        j.about.set("ms", took.as_millis() as i64);
        match r {
            Ok(v) => {
                j.about.set("state", if v.find("passed").and_then(Value::bool) == Some(false) { "failed" } else { "done" });
                j.about.set("result", v);
            }
            Err(e) => {
                j.about.set("state", if e.code == "Cancelled" { "cancelled" } else { "failed" });
                j.about.set("error", e.value());
            }
        }
        self.write(id, &j.about);
        self.0.link.publish("job.done", &obj! { "job" => id, "what" => j.about.at("what"), "state" => j.about.at("state") });
        self.0.news.notify_all();
    }

    fn write(&self, id: i64, v: &Value) {
        if let Err(e) = base::write_whole(&self.0.dir.join(format!("{id}.json")), v.pretty().as_bytes()) {
            eprintln!("job {id} could not be written down: {e}");
        }
    }

    pub fn list(&self) -> Value {
        let short = |j: &Job| Value::Obj(j.about.members().iter().filter(|(k, _)| k != "result" && k != "error").cloned().collect());
        self.0.list.lock().unwrap().values().map(short).collect::<Vec<_>>().into()
    }

    pub fn get(&self, id: i64) -> Result<Value, Fault> {
        self.0.list.lock().unwrap().get(&id).map(|j| j.about.clone()).ok_or(Fault::new("NoJob", format!("there is no job {id}")))
    }

    /// Everything about it once it has ended, or after so long.
    pub fn wait(&self, id: i64, patience: Duration) -> Result<Value, Fault> {
        let end = Instant::now() + patience;
        let mut l = self.0.list.lock().unwrap();
        loop {
            let a = l.get(&id).map(|j| j.about.clone()).ok_or(Fault::new("NoJob", format!("there is no job {id}")))?;
            let left = end.saturating_duration_since(Instant::now());
            if a.at("state").text() != "running" || left.is_zero() {
                return Ok(a);
            }
            l = self.0.news.wait_timeout(l, left).unwrap().0;
        }
    }

    pub fn cancel(&self, id: i64) -> Result<Value, Fault> {
        let l = self.0.list.lock().unwrap();
        l.get(&id).ok_or(Fault::new("NoJob", format!("there is no job {id}")))?.stop.store(true, Relaxed);
        Ok(Value::Null)
    }
}
