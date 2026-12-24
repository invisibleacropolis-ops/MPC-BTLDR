//! What an agent does, done the way an agent does it: with `wb`, over the network.

use base::{obj, Value};
use protoss_trials::*;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

#[test]
fn only_with_the_token() {
    let d = Dir::new("token");
    let dev = Device::full(&d.0);
    let v = base::parse(&fs::read_to_string(dev.run.join("workbench")).unwrap()).unwrap();
    let (at, token) = (v.at("at").text().to_string(), fs::read_to_string(v.at("token_file").text()).unwrap());
    let say = |first: &str| {
        let mut s = TcpStream::connect(&at).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        s.write_all(first.as_bytes()).unwrap();
        let mut o = String::new();
        let _ = BufReader::new(&s).read_line(&mut o);
        (o, s)
    };
    for bad in ["{\"id\":1,\"cmd\":\"core.info\"}\n".to_string(), "{\"id\":1,\"cmd\":\"auth\",\"args\":{\"token\":\"\"}}\n".into(), format!("{{\"id\":1,\"cmd\":\"auth\",\"args\":{{\"token\":\"{}\"}}}}\n", "0".repeat(24)), "GET / HTTP/1.1\r\n\r\n".into()] {
        let (o, mut s) = say(&bad);
        assert!(o.contains("Denied"), "{bad}: {o}");
        assert_eq!(s.read(&mut [0; 10]).unwrap_or(0), 0); // and it is put out
    }
    // the token, and at once, on the same line, a question
    let (o, s) = say(&format!("{{\"id\":1,\"cmd\":\"auth\",\"args\":{{\"token\":\"{token}\"}}}}\n{{\"id\":2,\"cmd\":\"gen.current\"}}\n"));
    assert!(o.contains("\"ok\":true"));
    drop(s);
    assert_eq!(dev.wb(&["core.info", "--token", "wrong-wrong-wrong-wrong-"]).0, 2);
    assert_eq!(dev.wb(&["core.info", "--at", "127.0.0.1:1"]).0, 2);
    // what was asked is written down, with who asked
    dev.ok(&["tone.play", "key=61"]);
    let log = fs::read_to_string(dev.root.join("log/audit.log")).unwrap();
    assert!(log.lines().any(|l| l.contains("tone.play") && l.contains("wb@127.0.0.1") && l.contains("61")), "{log}");
    // closed is closed
    dev.ok(&["link.close"]);
    std::thread::sleep(Duration::from_millis(400));
    assert!(TcpStream::connect(&at).is_err());
}

#[test]
fn an_agent_can_do_everything_from_the_command_line() {
    let d = Dir::new("cli");
    let dev = Device::full(&d.0);
    // it can find out by itself what there is
    let help = dev.ok(&["help", "--line"]);
    for c in ["core.info", "gen.switch", "tone.play", "clock.tempo", "sys.sh", "test.run", "tap.record", "file.push"] {
        assert!(help.find(c).is_some(), "{c}");
    }
    assert!(dev.wb(&["help", "tone.play"]).1.contains("key=<int> [vel=<int>]"));
    let (c, _, e) = dev.wb(&["tone.play", "kye=60"]);
    assert!(c == 1 && base::parse(&e).unwrap().path("error.message").unwrap().text().contains("it takes: key, vel"), "{e}");
    dev.ok(&["clock.tempo", "bpm=99.5"]);
    assert_eq!(dev.ok(&["clock.now"]).at("bpm").num(), Some(99.5));
    dev.ok(&["param.set", "module=tone", "id=gain", "value=0.3"]);
    // files, larger than one portion
    let (a, b) = (d.0.join("a.bin"), d.0.join("b.bin"));
    let data: Vec<u8> = (0..1_300_000u32).map(|i| (i.wrapping_mul(i) >> 7) as u8).collect();
    fs::write(&a, &data).unwrap();
    let there = d.0.join("there.bin").display().to_string();
    dev.ok(&["push", a.to_str().unwrap(), &there]);
    dev.ok(&["pull", &there, b.to_str().unwrap()]);
    assert_eq!(fs::read(&b).unwrap(), data);
    // programs
    assert_eq!(dev.wb(&["sh", "echo out; echo err >&2"]), (0, "out\n".into(), "err\n".into()));
    assert_eq!(dev.wb(&["sh", "exit 4"]).0, 1);
    assert!(dev.wb(&["sh", "cat /dev/zero > /dev/mmcblk0"]).2.contains("HandsOff"));
    // while something slow runs, everything else goes on
    let slow = std::thread::scope(|s| {
        let h = s.spawn(|| dev.wb(&["sh", "sleep 1"]));
        std::thread::sleep(Duration::from_millis(200));
        let t = Instant::now();
        dev.ok(&["link.info"]);
        assert!(t.elapsed() < Duration::from_millis(500));
        h.join().unwrap()
    });
    assert_eq!(slow.0, 0);
    // events
    let seen = std::thread::scope(|s| {
        let h = s.spawn(|| dev.wb(&["watch", "job.done", "--count", "1", "--for", "10"]));
        std::thread::sleep(Duration::from_millis(500));
        dev.ok(&["bench", "bus", "ms=100"]);
        h.join().unwrap()
    });
    assert_eq!(base::parse(&seen.1).unwrap().path("data.what").unwrap().text(), "bench bus", "{seen:?}");
}

#[test]
fn it_records_what_is_played() {
    let d = Dir::new("tap");
    let dev = Device::full(&d.0);
    dev.ok(&["param.set", "module=tone", "id=decay", "value=10"]);
    // a held note: steps that are all the same key follow each other closely
    let wav = d.0.join("t.wav");
    dev.ok(&["beat.steps", &format!("steps={:?}", [69; 16])]);
    dev.ok(&["clock.tempo", "bpm=60"]);
    let r = std::thread::scope(|s| {
        let h = s.spawn(|| dev.ok(&["record", "tone:out", "2", wav.to_str().unwrap()]));
        std::thread::sleep(Duration::from_millis(400));
        dev.ok(&["clock.start"]);
        h.join().unwrap()
    });
    assert_eq!((r.at("frames").int(), r.at("lost").int(), r.at("rate").int()), (Some(88_200), Some(0), Some(44_100)), "{r}");
    assert!((-30.0..0.0).contains(&r.at("peak_db").num().unwrap()), "{r}");
    assert!((r.at("hz").num().unwrap() - 440.0).abs() < 25.0, "{r}");
    let b = fs::read(&wav).unwrap();
    assert_eq!((&b[..4], b.len()), (&b"RIFF"[..], 44 + 88_200 * 8));
    // the wire it put in is gone again
    assert_eq!(dev.ok(&["graph.show"]).at("wires").list().len(), 2);
    assert_eq!(dev.wb(&["record", "tone:nothing", "1"]).0, 1);
}

#[test]
fn plans_find_what_is_wrong_and_go_on_alone() {
    let d = Dir::new("plans");
    let dev = Device::full(&d.0);
    assert!(dev.ok(&["test.list"]).list().iter().all(|p| p.at("broken").is_null()));
    for p in [&["run", "smoke"][..], &["run", "same-sound", "periods=1000"], &["run", "swap", "times=4"]] {
        let (c, o, e) = dev.wb(p);
        assert_eq!(c, 0, "{p:?}: {o}{e}");
        assert!(o.contains("passed"));
    }
    // one that does not hold: exit code 3, and a table that says what was wrong
    let p = d.0.join("bad.json");
    fs::write(&p, obj! { "steps" => vec![
        obj! { "do" => "tone.play", "args" => obj! { "key" => 60 } },
        obj! { "do" => "tone.count", "expect" => vec![Value::from(vec![Value::from("played"), "==".into(), 5.into()])], "note" => "five notes" },
        obj! { "do" => "tone.count", "save" => obj! { "n" => "played" } },
    ], "always" => vec![obj! { "do" => "clock.tempo", "args" => obj! { "bpm" => 77 } }] }.to_string()).unwrap();
    let (c, o, _) = dev.wb(&["run", p.to_str().unwrap()]);
    assert!(c == 3 && o.contains("| 2 | five notes | played == 5 | 1 |") && o.contains("| n | 1 |"), "{c} {o}");
    assert_eq!(dev.ok(&["clock.now"]).at("bpm").num(), Some(77.0));
    // detached, with nobody connected; then stopped, and tidied up
    let j = dev.ok(&["run", "soak", "seconds=100", "--detach"]).at("job").clone();
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(dev.ok(&["clock.now"]).at("playing").bool(), Some(true));
    dev.ok(&["job.cancel", &format!("id={j}")]);
    assert_eq!(dev.wb(&["wait", &j.to_string()]).0, 1);
    assert_eq!(dev.ok(&["clock.now"]).at("playing").bool(), Some(false));
    assert_eq!(dev.ok(&["job.info", &format!("id={j}")]).at("state").text(), "cancelled");
    // two runs side by side
    dev.wb(&["run", "same-sound", "periods=1000"]);
    let c = dev.ok(&["test.compare", "a=2", "b=same-sound"]);
    assert!(c.at("values").list().iter().any(|v| v.at("value").text() == "times_real.median"), "{c}");
}

#[test]
fn the_workbench_is_upgraded_over_its_own_line() {
    let d = Dir::new("self");
    let dev = Device::full(&d.0);
    let new = |v: &str, f: &dyn Fn(&mut Value)| pack(&d.0, "modules/workbench", |j| { j.set("version", v); j.set("settle_ms", 500); f(j) }).display().to_string();
    dev.ok(&["clock.start"]);
    dev.ok(&["bench", "bus", "ms=100"]);
    let good = new("0.2.0", &|_| {});
    let plan = dev.ok(&["upgrade", &good, "--plan"]);
    assert_eq!(plan.path("steps.0.gap").unwrap().bool(), Some(true), "{plan}");
    let r = dev.ok(&["upgrade", &good]);
    assert_eq!((r.at("gen").int(), r.at("settled").bool()), (Some(2), Some(true)), "{r}");
    // the work of the one before is still known
    assert_eq!(dev.ok(&["job.info", "id=1"]).at("state").text(), "done");
    // one through which nobody gets in: the old one comes back by itself, and wb says why
    let bad = new("0.3.0", &|j| j.set("exec", "bin/protoss-tone"));
    let (c, _, e) = dev.wb(&["upgrade", &bad]);
    assert!(c == 1 && e.contains("RolledBack") && e.contains("promise"), "{e}");
    assert_eq!(dev.ok(&["gen.current"]).at("n").int(), Some(2));
    // modules, too, of course; and the packages that were sent are not left lying about
    let r = dev.ok(&["upgrade", &tone(&d.0, "2.0.0", &["--speak", "2"]).display().to_string(), &adapter(&d.0).display().to_string()]);
    assert_eq!(r.at("steps").list().len(), 2, "{r}");
    dev.ok(&["tone.play", "note=60.5"]);
    assert!(fs::read_dir(&dev.run).unwrap().flatten().all(|f| !f.file_name().to_string_lossy().ends_with(".pmod")));
}
