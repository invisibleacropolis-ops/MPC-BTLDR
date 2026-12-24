//! Files and programs of the unit.

use crate::sys;
use base::proto::PORTION;
use base::sha256::{hex, Sha256};
use base::{b64, obj, Fault, Value};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Devices that must never be written: a unit with a damaged boot chain cannot be repaired at home.
const HANDS_OFF: [&str; 12] = ["/dev/mmcblk", "/dev/block", "/dev/disk", "/dev/mtd", "/dev/sd", "/dev/mapper", "fastboot", "mkfs", "fdisk", "sgdisk", "parted", "blkdiscard"];

fn io(p: &Path) -> impl Fn(std::io::Error) -> Fault + '_ {
    move |e| Fault::new("Io", format!("{}: {e}", p.display()))
}

/// The real place of a file that is about to be written, if it is one that may be.
fn may_write(p: &str, args: &Value) -> Result<PathBuf, Fault> {
    let p = Path::new(p);
    let no = |why: &str| Err(Fault::new("HandsOff", format!("{}: {why}", p.display())));
    if !p.is_absolute() {
        return Err(Fault::args("path: from the root, like /tmp/x"));
    }
    let (dir, name) = (p.parent().unwrap_or(p), p.file_name().ok_or(Fault::args("path: of a file"))?);
    let place = fs::canonicalize(dir).map_err(io(dir))?.join(name);
    if place.starts_with("/dev") || fs::metadata(&place).is_ok_and(|m| m.file_type().is_block_device() || m.file_type().is_char_device()) {
        return no("devices are not written through the workbench");
    }
    // the start script says which disk is the internal one
    if let (Ok(disk), Some(on)) = (std::env::var("PROTOSS_INTERNAL_DISK"), mounted_from(&place)) {
        if !disk.is_empty() && on.starts_with(&disk) && args.at("internal").bool() != Some(true) {
            return no("this is on the internal storage, which belongs to MPC OS; say \"internal\":true if that is what you want");
        }
    }
    Ok(place)
}

/// The device a path is on.
fn mounted_from(p: &Path) -> Option<String> {
    let l = fs::read_to_string("/proc/self/mountinfo").ok()?;
    let one = |l: &str| {
        let (a, b) = l.split_once(" - ")?;
        Some((PathBuf::from(a.split(' ').nth(4)?), b.split(' ').nth(1)?.to_string()))
    };
    l.lines().filter_map(one).filter(|(at, _)| p.starts_with(at)).max_by_key(|(at, _)| at.components().count()).map(|(_, d)| d)
}

/// Write a file, in portions if it is long. It takes the place of the old one only when it is complete and its sum is right.
pub fn push(a: &Value) -> Result<Value, Fault> {
    let to = may_write(a.at("path").text(), a)?;
    let part = to.with_file_name(format!("{}.part", to.file_name().unwrap_or_default().display()));
    let data = b64::decode(a.at("data").text()).ok_or(Fault::args("data: base64"))?;
    let at = a.at("at").int().unwrap_or(0) as u64;
    let mut f = File::options().create(true).truncate(at == 0).write(true).read(true).open(&part).map_err(io(&part))?;
    if f.metadata().map_err(io(&part))?.len() != at {
        return Err(Fault::args(format!("at: the next byte would be {}", f.metadata()?.len())));
    }
    f.seek(SeekFrom::End(0)).and_then(|_| f.write_all(&data)).map_err(io(&part))?;
    if a.at("end").bool() == Some(false) {
        return Ok(obj! { "at" => at + data.len() as u64 });
    }
    let sum = sum(&part)?;
    if a.at("sha256").str().is_some_and(|s| s != sum) {
        let _ = fs::remove_file(&part);
        return Err(Fault::new("Damaged", format!("{}: arrived with the sum {sum}", to.display())));
    }
    if let Some(m) = a.at("mode").int() {
        f.set_permissions(fs::Permissions::from_mode(m as u32 & 0o777))?;
    }
    f.sync_all().and_then(|_| fs::rename(&part, &to)).map_err(io(&to))?;
    Ok(obj! { "path" => to.display().to_string(), "size" => at + data.len() as u64, "sha256" => sum })
}

pub fn sum(p: &Path) -> Result<String, Fault> {
    let (mut f, mut s, mut b) = (File::open(p).map_err(io(p))?, Sha256::default(), vec![0; 64 << 10]);
    while let n @ 1.. = f.read(&mut b).map_err(io(p))? {
        s.add(&b[..n]);
    }
    Ok(hex(&s.end()))
}

/// A portion of a file. Files of the kernel say they are empty; they are read all the same.
pub fn pull(a: &Value) -> Result<Value, Fault> {
    let p = Path::new(a.at("path").text());
    let (at, max) = (a.at("at").int().unwrap_or(0).max(0) as u64, a.at("max").int().map_or(PORTION, |m| (m.max(1) as usize).min(PORTION)));
    let mut f = File::open(p).map_err(io(p))?;
    if !f.metadata()?.is_file() {
        return Err(Fault::args(format!("{} is not a file", p.display())));
    }
    if at > 0 {
        f.seek(SeekFrom::Start(at)).map_err(io(p))?;
    }
    let mut b = vec![];
    f.take(max as u64).read_to_end(&mut b).map_err(io(p))?;
    Ok(obj! { "data" => b64::encode(&b), "at" => at, "end" => b.len() < max })
}

pub fn ls(a: &Value) -> Result<Value, Fault> {
    let p = Path::new(a.at("path").text());
    let one = |p: &Path| {
        let m = fs::symlink_metadata(p).ok()?;
        let kind = if m.is_dir() { "dir" } else if m.is_symlink() { "link" } else if m.is_file() { "file" } else { "other" };
        let to = fs::read_link(p).ok().map(|t| t.display().to_string());
        Some(obj! { "name" => p.file_name().unwrap_or_default().to_string_lossy().into_owned(), "kind" => kind, "size" => m.len(), "mode" => format!("{:o}", m.mode() & 0o7777), "time" => m.mtime(), "to" => to })
    };
    if !fs::metadata(p).map_err(io(p))?.is_dir() {
        return Ok(vec![one(p).unwrap_or(Value::Null).with("sha256", sum(p).ok())].into());
    }
    let mut l: Vec<PathBuf> = fs::read_dir(p).map_err(io(p))?.flatten().map(|e| e.path()).collect();
    l.sort();
    Ok(l.iter().filter_map(|p| one(p)).collect::<Vec<_>>().into())
}

pub fn rm(a: &Value) -> Result<Value, Fault> {
    let p = may_write(a.at("path").text(), a)?;
    let m = fs::symlink_metadata(&p).map_err(io(&p))?;
    let r = match (m.is_dir(), a.at("all").bool() == Some(true)) {
        (false, _) => fs::remove_file(&p),
        (true, false) => fs::remove_dir(&p), // only if it is empty
        (true, true) => fs::remove_dir_all(&p),
    };
    r.map_err(io(&p)).map(|_| Value::Null)
}

/// Run a command line, and everything it starts, for at most so long.
pub fn shell(cmd: &str, input: &str, patience: Duration, devices: bool, stop: impl Fn() -> bool) -> Result<Value, Fault> {
    if let Some(w) = HANDS_OFF.iter().find(|w| cmd.contains(*w)) {
        if !devices {
            return Err(Fault::new("HandsOff", format!("'{w}' in a command line can end a unit's life. Say \"devices\":true if it only reads; writing the internal storage is not allowed at all")));
        }
    }
    const MOST: usize = 1 << 20;
    let from = Instant::now();
    let mut c = Command::new("sh").arg("-c").arg(cmd).current_dir("/").process_group(0).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| Fault::new("Io", format!("sh: {e}")))?;
    let (mut stdin, input) = (c.stdin.take(), input.to_string());
    std::thread::spawn(move || stdin.take().map(|mut i| i.write_all(input.as_bytes())));
    // everything is read, so that the program does not stop at a full pipe, but only the end is kept
    fn take(mut r: impl Read + Send + 'static) -> std::sync::mpsc::Receiver<(String, bool)> {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let (mut all, mut b, mut cut) = (vec![], vec![0; 64 << 10], false);
            while let Ok(n @ 1..) = r.read(&mut b) {
                all.extend_from_slice(&b[..n]);
                if all.len() > 2 * MOST {
                    all.drain(..all.len() - MOST);
                    cut = true;
                }
            }
            if all.len() > MOST {
                all.drain(..all.len() - MOST);
                cut = true;
            }
            let _ = tx.send((String::from_utf8_lossy(&all).into_owned(), cut));
        });
        rx
    }
    let (out, err) = (take(c.stdout.take().unwrap()), take(c.stderr.take().unwrap()));
    let mut over = None;
    let status = loop {
        if let Some(s) = c.try_wait()? {
            break s;
        }
        if over.is_none() && (from.elapsed() > patience || stop()) {
            over = Some(if from.elapsed() > patience { "timeout" } else { "cancelled" });
            sys::kill_group(c.id());
        }
        std::thread::sleep(Duration::from_millis(if from.elapsed().as_millis() < 100 { 1 } else { 10 }));
    };
    // something it has left running may still hold the pipes: that is not waited for
    let get = |r: std::sync::mpsc::Receiver<_>| r.recv_timeout(Duration::from_millis(500)).unwrap_or((String::new(), true));
    let ((out, a), (err, b)) = (get(out), get(err));
    Ok(obj! { "status" => status.code(), "stdout" => out, "stderr" => err, "cut" => a || b, "ended" => over, "ms" => from.elapsed().as_millis() as i64 })
}

/// What kind of machine this is, and how it is.
pub fn info() -> Value {
    let get = |p: &str| fs::read_to_string(p).map(|s| s.trim().to_string()).unwrap_or_default();
    let each = |dir: &str, start: &str| -> Vec<PathBuf> {
        let mut l: Vec<_> = fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().strip_prefix(start).is_some_and(|r| r.parse::<u32>().is_ok()))).collect();
        l.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy()[start.len()..].parse::<u32>().unwrap_or(0)));
        l
    };
    let cpus: Vec<Value> = each("/sys/devices/system/cpu", "cpu").iter().map(|p| {
        let f = |n: &str| get(&p.join("cpufreq").join(n).display().to_string());
        let mhz = |n: &str| f(n).parse::<i64>().ok().map(|k| k / 1000);
        obj! { "cpu" => p.file_name().unwrap_or_default().to_string_lossy()[3..].parse::<i64>().unwrap_or(0), "mhz" => mhz("scaling_cur_freq"), "most" => mhz("cpuinfo_max_freq"), "governor" => f("scaling_governor") }
    }).collect();
    let temps = each("/sys/class/thermal", "thermal_zone").iter().filter_map(|p| Some((get(&p.join("type").display().to_string()), Value::from(get(&p.join("temp").display().to_string()).parse::<f64>().ok()? / 1000.0)))).collect();
    let mem = get("/proc/meminfo");
    let kb = |k: &str| mem.lines().find_map(|l| l.strip_prefix(k)?.trim_start_matches(':').split_whitespace().next()?.parse::<i64>().ok()).map(|k| k / 1024);
    // some systems keep the file to themselves, but not the answer
    let kernel = Some(get("/proc/version")).filter(|v| !v.is_empty()).or_else(|| Some(String::from_utf8_lossy(&Command::new("uname").arg("-srvm").output().ok()?.stdout).trim().to_string()));
    obj! { "kernel" => kernel, "model" => get("/proc/device-tree/model").trim_end_matches('\0').to_string(), "up_s" => get("/proc/uptime").split('.').next().unwrap_or("").parse::<i64>().unwrap_or(0),
           "load" => get("/proc/loadavg"), "memory_mb" => obj! { "all" => kb("MemTotal"), "free" => kb("MemAvailable") }, "cpus" => cpus, "temperature_c" => Value::Obj(temps) }
}

/// Threads with their processor and priority, those of PROTOSS by default.
pub fn threads(all: bool) -> Value {
    let mut l = vec![];
    for p in fs::read_dir("/proc").into_iter().flatten().flatten().filter(|p| p.file_name().to_string_lossy().parse::<u32>().is_ok()) {
        let line = fs::read(p.path().join("cmdline")).map(|b| String::from_utf8_lossy(&b).replace('\0', " ")).unwrap_or_default();
        if !all && !line.contains("protoss") {
            continue;
        }
        for t in fs::read_dir(p.path().join("task")).into_iter().flatten().flatten() {
            let s = fs::read_to_string(t.path().join("stat")).unwrap_or_default();
            let Some((name, rest)) = s.rsplit_once(')') else { continue };
            let f: Vec<&str> = rest.split_whitespace().collect();
            let n = |i: usize| f.get(i).and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
            // fields 14, 15 (time), 39 (processor), 40 (priority), 41 (policy) of proc(5), counted from the one after the name
            l.push(obj! { "pid" => p.file_name().to_string_lossy().parse::<i64>().unwrap_or(0), "tid" => t.file_name().to_string_lossy().parse::<i64>().unwrap_or(0), "name" => name.split_once('(').map_or("", |n| n.1),
                          "program" => line.split(' ').next().unwrap_or(""), "ticks" => n(11) + n(12), "cpu" => n(36), "fifo" => n(37), "policy" => ["other", "fifo", "rr", "batch", "", "idle", "deadline"].get(n(38) as usize).copied().unwrap_or("") });
        }
    }
    l.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_there_whole_or_not_at_all() {
        let d = std::env::temp_dir().join(format!("wbfiles-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let p = d.join("x").display().to_string();
        let part = |at: i64, d: &[u8], end: bool| obj! { "path" => &p, "at" => at, "data" => b64::encode(d), "end" => end, "sha256" => base::sha256::digest(b"hello world"), "mode" => 0o700 };
        push(&part(0, b"hello ", false)).unwrap();
        assert!(!Path::new(&p).exists());
        assert!(push(&part(3, b"", false)).unwrap_err().message.contains("next byte would be 6"));
        push(&part(6, b"world", true)).unwrap();
        assert_eq!(b64::decode(pull(&obj! { "path" => &p, "at" => 6 }).unwrap().at("data").text()).unwrap(), b"world");
        assert_eq!(push(&part(0, b"rubbish", true)).unwrap_err().code, "Damaged");
        assert_eq!(fs::read(&p).unwrap(), b"hello world");
        assert!(rm(&obj! { "path" => d.display().to_string() }).is_err()); // not empty
        rm(&obj! { "path" => d.display().to_string(), "all" => true }).unwrap();
        for bad in ["/dev/null", "/dev/mmcblk0", "/proc/self/root/dev/null"] {
            assert_eq!(push(&obj! { "path" => bad, "data" => "" }).unwrap_err().code, "HandsOff", "{bad}");
        }
    }

    #[test]
    fn a_command_line_ends_when_its_time_is_up() {
        let run = |c: &str, ms| shell(c, "in", Duration::from_millis(ms), false, || false);
        let r = run("cat; echo err >&2; exit 3", 5000).unwrap();
        assert_eq!((r.at("stdout").text(), r.at("stderr").text(), r.at("status").int()), ("in", "err\n", Some(3)));
        let t = Instant::now();
        let r = run("sleep 30 & sleep 30", 100).unwrap();
        assert!(t.elapsed() < Duration::from_secs(5) && r.at("ended").text() == "timeout");
        assert_eq!(run("dd if=x of=/dev/mmcblk0", 100).unwrap_err().code, "HandsOff");
    }
}
