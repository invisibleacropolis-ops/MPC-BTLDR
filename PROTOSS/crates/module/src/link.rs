//! One end of a connection that speaks the protocol. The same for modules (Unix socket) and for `wb` (network).

use base::proto::{self, Fault, Lines};
use base::Value;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicI64, Ordering::Relaxed};
use std::sync::mpsc::{sync_channel, SyncSender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// What arrives by itself.
#[derive(Clone, Debug, PartialEq)]
pub enum Incoming {
    /// A request.
    Ask(Value),
    /// Something from a topic.
    Event {
        /// Which.
        topic: String,
        /// What.
        data: Value,
    },
    /// The other end is gone.
    Gone,
}

type Waiting = Mutex<Option<HashMap<i64, SyncSender<Result<Value, Fault>>>>>;

/// The end of a connection. Any thread may use it.
pub struct Link {
    out: Mutex<Box<dyn Write + Send>>,
    next: AtomicI64,
    waiting: Waiting, // None: the other end is gone
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Link {
    /// Over any pair of streams. `take` gets what arrives by itself, on a thread of its own; false: enough.
    pub fn new(mut read: impl Read + Send + 'static, write: impl Write + Send + 'static, mut take: impl FnMut(Incoming) -> bool + Send + 'static) -> Arc<Link> {
        let l = Arc::new(Link { out: Mutex::new(Box::new(write)), next: AtomicI64::new(1), waiting: Mutex::new(Some(HashMap::new())) });
        let me = l.clone();
        std::thread::spawn(move || {
            let (mut lines, mut buf) = (Lines::default(), vec![0; 64 << 10]);
            'read: while let Ok(n @ 1..) = read.read(&mut buf) {
                if !lines.add(&buf[..n]) {
                    break;
                }
                while let Some(line) = lines.next_line() {
                    let Ok(v) = base::parse(&line) else { continue };
                    if v.find("ok").is_some() {
                        let w = v.at("id").int().and_then(|id| lock(&me.waiting).as_mut()?.remove(&id));
                        w.map(|w| w.send(proto::result(&v)));
                        continue;
                    }
                    let i = match v.at("sub").str() {
                        Some(t) => Incoming::Event { topic: t.into(), data: v.at("data").clone() },
                        None => Incoming::Ask(v),
                    };
                    if !take(i) {
                        break 'read;
                    }
                }
            }
            // whoever is waiting hears of it, because their sender is dropped
            lock(&me.waiting).take();
            take(Incoming::Gone);
        });
        l
    }

    fn send(&self, v: &Value) -> bool {
        let line = v.to_string() + "\n";
        lock(&self.out).write_all(line.as_bytes()).is_ok()
    }

    /// Ask, and wait for the answer, as long as is usual.
    pub fn call(&self, cmd: &str, args: Value) -> Result<Value, Fault> {
        self.call_for(cmd, args, Duration::from_millis(proto::TIMEOUT_MS))
    }

    /// Ask, and wait at most so long.
    pub fn call_for(&self, cmd: &str, args: Value, patience: Duration) -> Result<Value, Fault> {
        let gone = || Fault::new("Disconnected", "the connection is gone");
        let (id, (tx, rx)) = (self.next.fetch_add(1, Relaxed), sync_channel(1));
        lock(&self.waiting).as_mut().ok_or_else(gone)?.insert(id, tx);
        let q = proto::request(id, cmd, &args).with("timeout_ms", patience.as_millis() as i64);
        let r = if self.send(&q) { rx.recv_timeout(patience + Duration::from_millis(500)) } else { return Err(gone()) };
        if let Some(w) = lock(&self.waiting).as_mut() {
            w.remove(&id);
        }
        use std::sync::mpsc::RecvTimeoutError::*;
        match r {
            Ok(r) => r,
            Err(Timeout) => Err(Fault::new("Timeout", format!("{cmd}: no answer within {} ms", patience.as_millis()))),
            Err(Disconnected) => Err(gone()),
        }
    }

    /// Ask without wanting an answer.
    pub fn tell(&self, cmd: &str, args: Value) {
        self.send(&proto::request(0, cmd, &args));
    }

    /// Answer a request.
    pub fn answer(&self, id: &Value, r: &Result<Value, Fault>) {
        self.send(&proto::answer(id, r));
    }

    /// Tell whoever listens to a topic.
    pub fn publish(&self, topic: &str, data: &Value) {
        self.send(&base::obj! { "pub" => topic, "data" => data });
    }
}
