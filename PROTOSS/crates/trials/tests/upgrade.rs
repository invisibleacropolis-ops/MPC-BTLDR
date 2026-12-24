//! Changing the running system, and everything that can go wrong with it.

use base::{obj, Value};
use protoss_trials::*;
use std::path::Path;
use std::time::{Duration, Instant};

fn eventually(what: &str, mut f: impl FnMut() -> bool) {
    let from = Instant::now();
    while !f() {
        assert!(from.elapsed() < Duration::from_secs(20), "never: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_module_is_replaced_while_it_plays_and_its_state_goes_along() {
    let d = Dir::new("swap");
    let dev = Device::usual(&d.0);
    let a = dev.connect();
    a.do_("clock.start", obj! {});
    a.do_("param.set", obj! { "module" => "tone", "id" => "gain", "value" => 0.5 });
    (0..3).for_each(|_| drop(a.do_("tone.play", obj! { "key" => 60 })));
    // keep asking all through the change: every single request has to be answered
    let b = dev.connect();
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let s = stop.clone();
    let asker = std::thread::spawn(move || {
        let mut n = 0;
        while !s.load(std::sync::atomic::Ordering::Relaxed) {
            b.do_("tone.play", obj! { "key" => 64 });
            n += 1;
            std::thread::sleep(Duration::from_millis(1));
        }
        n
    });
    std::thread::sleep(Duration::from_millis(100));
    let r = a.switch(&[&tone(&d.0, "0.2.0", &[])]).unwrap();
    assert_eq!((r.at("gen").int(), r.at("settled").bool()), (Some(2), Some(true)));
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let asked = asker.join().unwrap();
    assert!(asked > 20);
    assert_eq!(a.module("tone"), ("0.2.0".into(), "live".into()));
    // the new version has counted on from where the old one was, and no request was lost or done twice
    assert_eq!(a.do_("tone.count", obj! {}).at("played").int(), Some(3 + asked));
    let info = a.do_("module.info", obj! { "id" => "tone" });
    assert_eq!(info.path("state.state.params.gain").and_then(Value::num), Some(0.5));
    // nobody else was touched
    assert_eq!(a.do_("core.log", obj! { "who" => "beat" }), Value::Arr(vec![]));
    // and back
    a.do_("gen.back", obj! {});
    assert_eq!(a.module("tone").0, "0.1.0");
    assert_eq!(a.do_("tone.count", obj! {}).at("played").int(), Some(3 + asked));
}

#[test]
fn an_upgrade_that_does_not_work_undoes_itself() {
    let d = Dir::new("undo");
    let dev = Device::usual(&d.0);
    let a = dev.connect();
    a.do_("tone.play", obj! { "key" => 60 });
    let instance = |a: &Agent| a.do_("module.list", obj! {}).list().iter().find(|m| m.at("id").text() == "tone").unwrap().at("instance").clone();
    let first = instance(&a);
    // these never get as far as the changeover: the old instance does not even notice
    for how in ["start", "promise", "load"] {
        let e = a.switch(&[&tone(&d.0, "0.2.0", &["--fail", how])]).unwrap_err();
        assert_eq!(e.code, "UpgradeFailed", "{how}: {e}");
        assert_eq!((instance(&a), a.do_("gen.current", obj! {}).at("n").int()), (first.clone(), Some(1)), "{how}");
    }
    // these look well at first: the trial catches them, and the version before comes back
    a.do_("clock.start", obj! {});
    for how in ["soon", "slow"] {
        let e = a.switch(&[&tone(&d.0, "0.2.0", &["--fail", how])]).unwrap_err();
        assert_eq!(e.code, "RolledBack", "{how}: {e}");
        assert_eq!((a.module("tone"), a.do_("gen.current", obj! {}).at("n").int()), (("0.1.0".into(), "live".into()), Some(1)), "{how}");
        assert_eq!(a.do_("tone.count", obj! {}).at("played").int(), Some(1), "{how}");
    }
    assert_eq!(std::fs::read_to_string(dev.root.join("current")).unwrap(), "1\n");
}

#[test]
fn a_new_major_version_needs_its_adapter() {
    let d = Dir::new("adapt");
    let dev = Device::usual(&d.0);
    let a = dev.connect();
    a.do_("tone.play", obj! { "key" => 60 });
    // beat only *wants* tone@1; a module that cannot do without it stands in the way
    let needy = pack(&d.0, "modules/beat", |j| { j.set("version", "0.2.0"); j.set("requires", obj! { "core" => "1.0", "rt" => "1.0", "tone" => "1.0" }); j.set("wants", obj! {}) });
    a.switch(&[&needy]).unwrap();
    let two = tone(&d.0, "2.0.0", &["--speak", "2"]);
    let e = a.switch(&[&two]).unwrap_err();
    assert_eq!((e.code.as_str(), e.details.path("problems.0.module").unwrap().text()), ("DoesNotFit", "beat"), "{e}");
    let r = a.switch(&[&two, &adapter(&d.0)]).unwrap();
    assert_eq!(r.at("adapters").list(), [Value::from("tone-1on2")]);
    // new speech and old speech reach the same voices, and nobody counts from nothing
    a.do_("tone.play", obj! { "note" => 60.5 });
    a.do_("tone@1.play", obj! { "key" => 60 });
    assert_eq!(a.do_("tone@1.count", obj! {}).at("played").int(), Some(3));
    assert_eq!(a.ask("tone.play", obj! { "key" => 60 }).unwrap_err().code, "InvalidArgs");
    // once beat speaks tone@2 the adapter goes by itself
    let new = pack(&d.0, "modules/beat", |j| { j.set("version", "0.3.0"); j.set("requires", obj! { "core" => "1.0", "rt" => "1.0", "tone" => "2.0" }); j.set("wants", obj! {}) });
    let r = a.switch(&[&new]).unwrap();
    assert!(r.at("adapters").list().is_empty());
    eventually("the adapter is gone", || a.module("tone-1on2").0.is_empty());
}

#[test]
fn a_crash_is_one_modules_own_affair() {
    let d = Dir::new("crash");
    let dev = Device::usual(&d.0);
    let a = dev.connect();
    a.do_("tone.play", obj! { "key" => 60 });
    a.do_("clock.start", obj! {});
    eventually("the state is kept", || !a.do_("module.info", obj! { "id" => "tone" }).at("state").is_null());
    let pid = |id: &str| a.do_("module.list", obj! {}).list().iter().find(|m| m.at("id").text() == id).unwrap().at("pid").int();
    let others = (pid("beat"), pid("audio"));
    let kill = |id: &str| std::process::Command::new("kill").arg("-9").arg(pid(id).unwrap().to_string()).status().unwrap();
    let before = a.do_("host.info", obj! {}).at("sample").int().unwrap();
    kill("tone");
    eventually("tone is back", || a.module("tone").1 == "live" && a.ask("tone.count", obj! {}).is_ok());
    assert_eq!(a.do_("tone.count", obj! {}).at("played").int(), Some(1));
    assert_eq!((pid("beat"), pid("audio")), others);
    assert!(a.do_("host.info", obj! {}).at("sample").int().unwrap() > before);
    // one that keeps crashing is given up on, the rest plays on, and it can be brought back by hand
    a.do_("core.sub", obj! { "topic" => "module.*" });
    for _ in 0..3 {
        eventually("tone is there", || pid("tone").is_some());
        kill("tone");
        a.event("module.crashed");
    }
    a.event("module.failed");
    assert_eq!(a.ask("tone.count", obj! {}).unwrap_err().code, "Unavailable");
    assert_eq!((pid("beat"), pid("audio")), others);
    a.do_("module.start", obj! { "id" => "tone" });
    assert_eq!(a.do_("tone.count", obj! {}).at("played").int(), Some(1));
    // turned off on purpose, everybody hears of it as well
    a.do_("module.stop", obj! { "id" => "tone" });
    assert_eq!(a.event("module.stopped").at("module").text(), "tone");
}

#[test]
fn the_core_itself_is_replaced_under_the_playing_modules() {
    let d = Dir::new("core");
    let dev = Device::usual(&d.0);
    let a = dev.connect();
    a.do_("clock.start", obj! {});
    a.do_("core.sub", obj! { "topic" => "gen.*" });
    let pids = |a: &Agent| a.do_("module.list", obj! {}).list().iter().map(|m| m.at("pid").int().unwrap()).collect::<Vec<_>>();
    let (before, core) = (pids(&a), a.do_("core.info", obj! {}).at("pid").clone());
    a.do_("rt.reset", obj! {});
    let new = pack(&d.0, "crates/nexus", |j| { j.set("version", "0.2.0"); j.set("settle_ms", 1000) });
    let r = a.switch(&[&new]).unwrap(); // on the same connection, answered by the new core
    assert_eq!(r.at("settled").bool(), Some(true));
    assert_eq!(a.event("gen.settled").at("gen").int(), Some(2));
    let info = a.do_("core.info", obj! {});
    assert!(info.at("key").text().starts_with("0.2.0+"), "{info}");
    assert_eq!((pids(&a), info.at("pid").clone()), (before, core));
    a.do_("tone.play", obj! { "key" => 60 });
    // a core that dies takes its generation with it: pylon goes back
    let bad = pack(&d.0, "crates/nexus", |j| { j.set("version", "0.3.0"); j.set("exec", "bin/protoss-tone") });
    let _ = a.switch(&[&bad]);
    let b = dev.connect();
    assert_eq!(b.do_("gen.current", obj! {}).at("n").int(), Some(2));
    assert_eq!(b.do_("tone.count", obj! {}).at("played").int(), Some(1));
}

#[test]
fn a_core_with_another_foundation_starts_everything_anew() {
    let d = Dir::new("fresh");
    let dev = Device::usual(&d.0);
    let a = dev.connect();
    a.do_("tone.play", obj! { "key" => 60 });
    a.do_("clock.tempo", obj! { "bpm" => 88 });
    // the foundation and a module that stands on it go in together
    let new = pack(&d.0, "crates/nexus", |j| { j.set("version", "0.2.0"); j.set("args", vec!["--fresh"]); j.set("settle_ms", 500) });
    let t = Instant::now();
    assert_eq!(a.switch(&[&new, &tone(&d.0, "0.2.0", &[])]).unwrap_err().code, "Disconnected");
    let b = dev.connect();
    println!("back after {:?}", t.elapsed());
    assert!(t.elapsed() < Duration::from_secs(5));
    eventually("it has settled", || b.do_("gen.current", obj! {}).at("settled").bool() == Some(true));
    assert_eq!((b.do_("gen.current", obj! {}).at("n").int(), b.module("tone")), (Some(2), ("0.2.0".into(), "live".into())));
    assert!(b.do_("core.info", obj! {}).at("key").text().starts_with("0.2.0+"));
    assert_eq!((b.do_("tone.count", obj! {}).at("played").int(), b.do_("clock.now", obj! {}).at("bpm").num()), (Some(1), Some(88.0)));
}

#[test]
fn what_was_set_up_is_there_after_switching_off_and_on() {
    let d = Dir::new("again");
    let steps: Vec<i64> = (40..56).collect();
    let (root, run) = {
        let dev = Device::usual(&d.0);
        let a = dev.connect();
        a.do_("beat.steps", obj! { "steps" => steps.clone() });
        a.do_("clock.tempo", obj! { "bpm" => 133.7 });
        a.do_("graph.disconnect", obj! { "from" => "beat:notes", "to" => "tone:notes" });
        assert_eq!(a.ask("graph.connect", obj! { "from" => "tone:out", "to" => "tone:notes" }).unwrap_err().code, "InvalidArgs");
        a.switch(&[&tone(&d.0, "0.2.0", &[])]).unwrap();
        (dev.root.clone(), dev.run.clone())
    };
    let dev = Device::on(&d.0, root.clone(), run.clone());
    let a = dev.connect();
    assert_eq!(a.do_("beat.steps", obj! {}), steps.clone().into());
    assert_eq!(a.do_("clock.now", obj! {}).at("bpm").num(), Some(133.7));
    assert_eq!(a.do_("graph.show", obj! {}).at("wires").list().len(), 1);
    assert_eq!(a.module("tone").0, "0.2.0");
    drop((a, dev));
    // the power goes while a generation is on trial: it is tried once more, then the one before is used
    let bad = tone(&d.0, "0.9.0", &["--fail", "soon"]);
    let st = contract::Store::open(&root).unwrap();
    let p = st.install(&std::fs::read(bad).unwrap()).unwrap();
    let mut m = st.gen(2).unwrap().modules;
    m.insert("tone".into(), p.key());
    let g = st.add_gen(m, "never settled").unwrap();
    st.set_current(g.n).unwrap();
    let dev = Device::on(&d.0, root, run);
    let a = dev.connect();
    eventually("the one before is back", || a.do_("gen.current", obj! {}).at("n").int() == Some(2) && a.module("tone") == ("0.2.0".into(), "live".into()));
}

#[test]
fn the_same_input_gives_the_same_sound() {
    let d = Dir::new("same");
    let dev = Device::usual(&d.0);
    let a = dev.connect();
    let one = |a: &Agent| {
        let r = a.do_("host.run", obj! { "periods" => 3000 });
        assert!(r.at("peak").num().unwrap() > 0.05 && r.at("late").int() == Some(0) && r.at("from_silence").bool() == Some(true), "{r}");
        r.at("hash").clone()
    };
    let x = one(&a);
    a.do_("clock.start", obj! {}); // whatever was playing before does not matter
    a.do_("tone.play", obj! { "key" => 90 });
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(one(&a), x);
    // the same program in a new instance sounds the same, too; another setting does not
    a.do_("module.restart", obj! { "id" => "tone" });
    assert_eq!(one(&a), x);
    let gain = |a: &Agent| a.do_("param.list", obj! {}).at("tone").list().iter().find(|p| p.at("id").text() == "gain").and_then(|p| p.at("value").num());
    assert!(gain(&a).is_some(), "before it was ever set: the default");
    a.do_("param.set", obj! { "module" => "tone", "id" => "gain", "value" => 0.21 });
    assert!(gain(&a).is_some_and(|v| (v - 0.21).abs() < 1e-6));
    assert_ne!(one(&a), x);
}

#[test]
fn nobody_gets_in_the_way_of_the_core() {
    let d = Dir::new("rude");
    let dev = Device::usual(&d.0);
    let a = dev.connect();
    // a stranger cannot pretend to be a module
    assert_eq!(a.ask("core.hello", obj! { "instance" => "tone#3", "key" => "guess" }).unwrap_err().code, "Denied");
    assert_eq!(a.ask("nothing.here", obj! {}).unwrap_err().code, "UnknownCommand");
    assert_eq!(a.ask("gen.switch", obj! { "ad" => Value::Arr(vec![]) }).unwrap_err().code, "InvalidArgs");
    assert_eq!(a.ask("gen.switch", obj! { "remove" => vec!["nexus"] }).unwrap_err().code, "InvalidArgs");
    assert_eq!(a.switch(&[Path::new("/nowhere/x.pmod")]).unwrap_err().code, "NoPackage");
    // rubbish on the line is answered, and the line goes on
    use std::io::{BufRead, BufReader, Write};
    let mut s = std::os::unix::net::UnixStream::connect(dev.run.join("bus.sock")).unwrap();
    s.write_all(b"what?\n\xff\xfe{}\n[1,2]\n{\"cmd\":7}\n{\"id\":\"x\",\"cmd\":\"core.info\"}\n").unwrap();
    let mut l = BufReader::new(s).lines().map(|l| base::parse(&l.unwrap()).unwrap());
    (0..4).for_each(|_| assert_eq!(l.next().unwrap().path("error.code").unwrap().text(), "BadMessage"));
    assert_eq!(l.next().unwrap().at("ok").bool(), Some(true));
    // a module that hangs is found out and replaced; meanwhile everyone else is answered at once
    let mut lazy = tone(&d.0, "0.2.0", &["--fail", "hang"]);
    lazy = { let _ = &lazy; pack(&d.0, "modules/tone", |j| { j.set("version", "0.2.0"); j.set("args", vec!["--fail", "hang"]); j.set("settle_ms", 100) }) };
    a.switch(&[&lazy]).unwrap(); // hangs only after its trial
    std::thread::sleep(Duration::from_millis(700));
    let t = Instant::now();
    a.do_("beat.steps", obj! {});
    assert!(t.elapsed() < Duration::from_millis(300));
    a.do_("core.sub", obj! { "topic" => "module.crashed" });
    assert!(a.event("module.crashed").at("how").text().contains("signal 9"));
    a.do_("gen.back", obj! {});
    assert_eq!(a.module("tone"), ("0.1.0".into(), "live".into()));
}
