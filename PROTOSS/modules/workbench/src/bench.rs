//! What the hardware can do, measured on it.

use crate::job::Task;
use crate::plan::numbers;
use base::sha256::Sha256;
use base::{obj, Fault, Value};
use rt::sys;
use std::fs::File;
use std::hint::black_box;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::time::{Duration, Instant};

pub const ALL: [&str; 5] = ["cpu", "memory", "wake", "bus", "storage"];

/// Run something on a thread of its own, so that where and how it runs ends with it.
fn apart<T: Send>(f: impl FnOnce() -> T + Send) -> Result<T, Fault> {
    std::thread::scope(|s| s.spawn(f).join()).map_err(|_| Fault::new("Panicked", "a measurement has crashed"))
}

/// Repeat for so long; how often a second.
fn rate(d: Duration, mut f: impl FnMut()) -> f64 {
    let (from, mut n) = (Instant::now(), 0u64);
    while from.elapsed() < d {
        f();
        n += 1;
    }
    n as f64 / from.elapsed().as_secs_f64()
}

fn cpus() -> Vec<usize> {
    (0..64).filter(|n| Path::new(&format!("/sys/devices/system/cpu/cpu{n}")).exists()).collect()
}

/// Each processor by itself: hashing, and filters as in a mixer, 64 stereo biquads.
fn cpu(ms: u64, task: &Task) -> Result<Value, Fault> {
    let mut out = vec![];
    for c in cpus() {
        task.sleep(Duration::ZERO)?;
        let r = apart(|| {
            sys::pin(&[c]).ok()?;
            sys::flush_to_zero();
            let d = Duration::from_millis(ms.max(20) / 2);
            let block = vec![7u8; 64 << 10];
            let hash = rate(d, || {
                let mut s = Sha256::default();
                s.add(&block);
                black_box(s.end());
            }) * 65536.0 / 1e6;
            const N: usize = 128;
            let (mut z1, mut z2, mut x) = ([[0f32; 2]; 64], [[0f32; 2]; 64], [[0.1f32; 2]; N]);
            let filters = rate(d, || {
                for (z1, z2) in z1.iter_mut().zip(&mut z2) {
                    for s in x.iter_mut() {
                        for i in 0..2 {
                            let y = 0.2 * s[i] + z1[i];
                            z1[i] = 0.4 * s[i] + 0.36 * y + z2[i];
                            z2[i] = 0.2 * s[i] - 0.19 * y;
                            s[i] = y + 1e-3;
                        }
                    }
                }
                black_box(&mut x);
            });
            // filters that would run at the same time at 44.1 kHz
            Some(obj! { "cpu" => c, "sha256_mb_s" => hash.round(), "stereo_filters" => (filters * 64.0 * N as f64 / 44_100.0).round() })
        })?;
        out.push(r.unwrap_or(obj! { "cpu" => c, "refused" => true }));
    }
    Ok(out.into())
}

/// Copying: within the caches, and outside of them.
fn memory(ms: u64) -> Result<Value, Fault> {
    let one = |kb: usize| {
        let (a, mut b) = (vec![1u8; kb << 10], vec![0u8; kb << 10]);
        (rate(Duration::from_millis(ms / 4), || black_box(&mut b).copy_from_slice(black_box(&a))) * (kb << 10) as f64 / 1e6).round()
    };
    apart(|| obj! { "copy_16k_mb_s" => one(16), "copy_256k_mb_s" => one(256), "copy_2m_mb_s" => one(2048), "copy_32m_mb_s" => one(32 << 10) })
}

/// How late a thread wakes up that sleeps for a period each time, as the audio thread does. In microseconds.
fn wake(ms: u64, a: &Value, task: &Task) -> Result<Value, Fault> {
    let period = a.at("period_us").int().unwrap_or(1000).clamp(100, 1_000_000) * 1000;
    let (fifo, cpus) = (a.at("fifo").int().unwrap_or(0) as i32, a.at("cpus").list().iter().filter_map(|c| c.int().map(|c| c as usize)).collect::<Vec<_>>());
    let (l, refused) = apart(|| {
        let mut refused = vec![];
        if !cpus.is_empty() {
            sys::pin(&cpus).unwrap_or_else(|e| refused.push(format!("processors: {e}")));
        }
        if fifo > 0 {
            sys::set_fifo(fifo).unwrap_or_else(|e| refused.push(format!("priority: {e}")));
        }
        let n = (ms as i64 * 1_000_000 / period).max(10) as usize;
        let mut l = Vec::with_capacity(n);
        let mut at = sys::now() + period;
        while l.len() < n && !task.stopped() {
            sys::sleep_until(at);
            let now = sys::now();
            l.push((now - at) as f64 / 1000.0);
            at = (at + period).max(now);
        }
        (l, refused)
    })?;
    Ok(numbers(&l).with("period_us", period / 1000).with("refused", refused))
}

/// There and back: a question to the core, and one that the core passes on to a module.
fn bus(ms: u64, task: &Task) -> Result<Value, Fault> {
    let (l, _news) = task.bus()?;
    let one = |cmd: &str| -> Result<Value, Fault> {
        let (from, mut v) = (Instant::now(), vec![]);
        while from.elapsed() < Duration::from_millis(ms / 2) {
            let t = Instant::now();
            l.call(cmd, Value::new())?;
            v.push(t.elapsed().as_secs_f64() * 1e6);
        }
        Ok(numbers(&v))
    };
    Ok(obj! { "core_us" => one("gen.current")?, "module_us" => one("link.info")? })
}

/// Writing (until it is really on the card), reading back, and small writes one by one, as when a song is saved.
fn storage(dir: &Path, mb: usize) -> Result<Value, Fault> {
    let p = dir.join("bench.tmp");
    let r = (|| -> std::io::Result<Value> {
        let block: Vec<u8> = (0..1usize << 20).map(|i| ((i * 2_654_435_761) >> 13) as u8).collect();
        let mut f = File::options().create(true).truncate(true).read(true).write(true).open(&p)?;
        let t = Instant::now();
        (0..mb).try_for_each(|_| f.write_all(&block))?;
        f.sync_all()?;
        let write = mb as f64 / t.elapsed().as_secs_f64();
        f.seek(SeekFrom::Start(0))?;
        let (t, mut b) = (Instant::now(), vec![0; 1 << 20]);
        while f.read(&mut b)? > 0 {}
        let read = mb as f64 / t.elapsed().as_secs_f64();
        let mut l = vec![];
        for _ in 0..20 {
            let t = Instant::now();
            f.seek(SeekFrom::Start(0))?;
            f.write_all(&block[..4096])?;
            f.sync_data()?;
            l.push(t.elapsed().as_secs_f64() * 1e3);
        }
        Ok(obj! { "mb" => mb, "write_mb_s" => write.round(), "read_again_mb_s" => read.round(), "save_4k_ms" => numbers(&l) })
    })();
    let _ = std::fs::remove_file(&p);
    r.map_err(|e| Fault::new("Io", format!("{}: {e}", p.display())))
}

/// One measurement, or all.
pub fn run(what: &str, a: &Value, dir: &Path, task: &Task) -> Result<Value, Fault> {
    let ms = a.at("ms").int().unwrap_or(1000).clamp(50, 3_600_000) as u64;
    match what {
        "cpu" => cpu(ms.min(10_000), task),
        "memory" => memory(ms),
        "wake" => wake(ms, a, task),
        "bus" => bus(ms.min(60_000), task),
        "storage" => storage(dir, a.at("mb").int().unwrap_or(32).clamp(1, 4096) as usize),
        "all" => {
            let mut out = Value::new();
            for w in ALL {
                task.note(w);
                out.set(w, run(w, a, dir, task)?);
            }
            Ok(out)
        }
        _ => Err(Fault::args(format!("what: one of {}, all", ALL.join(", ")))),
    }
}
