//! Listening in: a place on the audio graph that everything can be wired to, and that writes down what it hears.

use crate::job::Task;
use base::sha256::{hex, Sha256};
use base::{obj, Fault, Value};
use rt::{Block, Io, Node};
use std::fs::File;
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, AtomicU64, Ordering::*};
use std::sync::Arc;
use std::time::Duration;

/// Three seconds of stereo.
const ROOM: usize = 1 << 18;
const IN: &str = "workbench:tap";

pub struct Tap {
    cells: Vec<AtomicU32>,
    head: AtomicU64,
    tail: AtomicU64,
    on: AtomicBool,
    first: AtomicI64,
    rate: AtomicU32,
    lost: AtomicU64,
    busy: AtomicBool,
}

impl Default for Tap {
    fn default() -> Tap {
        Tap { cells: (0..ROOM).map(|_| AtomicU32::new(0)).collect(), head: 0.into(), tail: 0.into(), on: false.into(), first: (-1).into(), rate: 0.into(), lost: 0.into(), busy: false.into() }
    }
}

pub struct Ear(pub Arc<Tap>);

impl Node for Ear {
    fn play(&mut self, b: &Block, io: &mut Io) {
        let t = &self.0;
        if !t.on.load(Acquire) {
            return;
        }
        let (h, n) = (t.head.load(Relaxed), 2 * b.frames as u64);
        while h + n - t.tail.load(Acquire) > ROOM as u64 {
            // at full speed there is time to wait for the writer; in real time there is none
            if !b.free || !t.on.load(Acquire) {
                t.lost.fetch_add(b.frames as u64, Relaxed);
                return;
            }
            std::thread::sleep(Duration::from_micros(200));
        }
        let (l, r) = (io.input(0), io.input(1));
        for i in 0..b.frames as usize {
            t.cells[(h as usize + 2 * i) % ROOM].store(l[i].to_bits(), Relaxed);
            t.cells[(h as usize + 2 * i + 1) % ROOM].store(r[i].to_bits(), Relaxed);
        }
        let _ = t.first.compare_exchange(-1, b.sample, Relaxed, Relaxed);
        t.rate.store(b.rate, Relaxed);
        t.head.store(h + n, Release);
    }
}

/// Record so many seconds of an output into a WAV file, and say what is in it.
pub fn record(t: &Tap, from: &str, seconds: f64, path: &Path, task: &Task) -> Result<Value, Fault> {
    if t.busy.swap(true, SeqCst) {
        return Err(Fault::new("Busy", "something is being recorded already"));
    }
    let r = (|| {
        let (bus, _news) = task.bus()?;
        let graph = bus.call("graph.show", Value::new())?;
        for w in graph.at("wires").list().iter().filter(|w| w.at("to").text() == IN) {
            bus.call("graph.disconnect", obj! { "from" => w.at("from"), "to" => IN })?;
        }
        let wire = obj! { "from" => from, "to" => IN };
        bus.call("graph.connect", wire.clone())?;
        std::thread::sleep(Duration::from_millis(30)); // until the graph with this wire plays
        t.tail.store(t.head.load(Acquire), Release);
        t.lost.store(0, Relaxed);
        t.first.store(-1, Relaxed);
        t.on.store(true, Release);
        let r = write(t, seconds, path, task);
        t.on.store(false, Release);
        bus.call("graph.disconnect", wire)?;
        r
    })();
    t.busy.store(false, SeqCst);
    r
}

fn write(t: &Tap, seconds: f64, path: &Path, task: &Task) -> Result<Value, Fault> {
    let mut f = BufWriter::new(File::create(path).map_err(|e| Fault::new("Io", format!("{}: {e}", path.display())))?);
    f.write_all(&[0; 44])?;
    let (mut n, mut want, mut quiet) = (0u64, u64::MAX, 0);
    let (mut sum, mut top, mut square) = (Sha256::default(), 0f32, 0f64);
    // rising zero crossings of the left side, for the pitch
    let (mut last, mut first_up, mut last_up, mut ups) = (0f32, None, 0f64, 0u32);
    while n < want {
        task.sleep(Duration::ZERO)?;
        let (h, tail) = (t.head.load(Acquire), t.tail.load(Relaxed));
        if h == tail {
            quiet += 1;
            if quiet > 1500 {
                return Err(Fault::new("Silent", "the audio graph does not run"));
            }
            std::thread::sleep(Duration::from_millis(2));
            continue;
        }
        quiet = 0;
        if want == u64::MAX {
            want = (seconds * t.rate.load(Relaxed) as f64).round().max(1.0) as u64;
        }
        let take = (h - tail).min(2 * (want - n));
        for i in 0..take {
            let v = f32::from_bits(t.cells[(tail + i) as usize % ROOM].load(Relaxed));
            f.write_all(&v.to_le_bytes())?;
            sum.add(&v.to_bits().to_le_bytes());
            top = top.max(v.abs());
            square += (v * v) as f64;
            if i % 2 == 0 {
                if last < 0.0 && v >= 0.0 {
                    let at = (n + i / 2) as f64 - (v / (v - last)) as f64;
                    first_up.get_or_insert(at);
                    (last_up, ups) = (at, ups + 1);
                }
                last = v;
            }
        }
        n += take / 2;
        t.tail.store(tail + take, Release);
    }
    let (rate, size) = (t.rate.load(Relaxed), (n * 8) as u32);
    let mut head = vec![];
    head.extend(b"RIFF");
    head.extend((size + 36).to_le_bytes());
    head.extend(b"WAVEfmt ");
    head.extend(16u32.to_le_bytes());
    head.extend([3, 0, 2, 0]); // floating point, stereo
    head.extend(rate.to_le_bytes());
    head.extend((rate * 8).to_le_bytes());
    head.extend([8, 0, 32, 0]);
    head.extend(b"data");
    head.extend(size.to_le_bytes());
    f.seek(SeekFrom::Start(0))?;
    f.write_all(&head)?;
    f.flush()?;
    let db = |v: f64| if v > 0.0 { Value::from((v.log10() * 2000.0).round() / 100.0) } else { Value::Null };
    let hz = first_up.filter(|_| ups > 2).map(|a| ((ups - 1) as f64 / (last_up - a) * rate as f64 * 100.0).round() / 100.0);
    Ok(obj! { "file" => path.display().to_string(), "frames" => n, "rate" => rate, "first_sample" => t.first.load(Relaxed), "lost" => t.lost.load(Relaxed), "peak_db" => db(top as f64), "rms_db" => db((square / (2 * n).max(1) as f64).sqrt()),
              "hz" => hz, "sound_sha256" => hex(&sum.end()) })
}
