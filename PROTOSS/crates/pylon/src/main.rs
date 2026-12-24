//! `pylon`: the one part that no package replaces, so it is as small as it can be.
//!
//! ```text
//! pylon init <root> <package>...      make a card: install the packages as generation 1
//! pylon run <root> <run>              start the core, and see to it that one runs
//! pylon check <root>                  is there something to start? changes nothing
//! ```
//!
//! If the core cannot live, the generation before gets its turn. If there is none left that works, it ends, and the start script
//! gives the device back to MPC OS.

#![forbid(unsafe_code)]

use contract::{Kind, Store};
use std::collections::BTreeMap;
use std::path::Path;
use std::process::{exit, Command};
use std::time::{Duration, Instant};

/// So many crashes of the core within a minute, and its generation is given up on.
const TRIES: usize = 3;

fn init(root: &Path, files: &[String]) -> Result<(), String> {
    let st = Store::open(root).map_err(|e| e.to_string())?;
    if st.current().is_some() {
        return Err(format!("{} is in use already; upgrade it with 'wb upgrade'", root.display()));
    }
    let mut roots = vec![];
    for f in files {
        let p = st.install(&std::fs::read(f).map_err(|e| format!("{f}: {e}"))?).map_err(|e| format!("{f}: {e}"))?;
        println!("{} {}", p.manifest.id, p.key());
        if p.manifest.kind != Kind::Adapter {
            roots.push(p);
        }
    }
    if !roots.iter().any(|p| p.manifest.kind == Kind::Core) {
        return Err("a card needs a core: add the nexus package".into());
    }
    let plan = contract::plan(&roots, &st.list(), &BTreeMap::new()).map_err(|p| p.iter().map(|p| p.to_string()).collect::<Vec<_>>().join("\n"))?;
    let modules = roots.iter().map(|p| (p.manifest.id.clone(), p.key())).collect();
    let mut g = st.add_gen(modules, "the first").map_err(|e| e.to_string())?;
    g.settled = true;
    st.write_gen(&g).and_then(|_| st.set_current(g.n)).map_err(|e| e.to_string())?;
    println!("generation {} with {} modules", g.n, plan.set.len() - 1);
    Ok(())
}

fn run(root: &Path, mem: &Path) -> Result<i32, String> {
    let st = Store::open(root).map_err(|e| e.to_string())?;
    let mut crashes: Vec<Instant> = vec![];
    loop {
        let g = st.pick().map_err(|e| e.to_string())?.ok_or("there is no generation that works")?;
        let core = st.packs(&g).and_then(|l| l.into_iter().find(|p| p.manifest.kind == Kind::Core).ok_or("it has no core".into()));
        let status = match core {
            Err(e) => Err(e),
            Ok(p) => {
                println!("pylon: generation {}, core {}", g.n, p.key());
                let c = Command::new(p.exec()).args(&p.manifest.args).arg("--root").arg(root).arg("--run").arg(mem).env("PROTOSS_CORE", p.key()).status();
                c.map_err(|e| e.to_string())
            }
        };
        match status.as_ref().map(|s| s.code()) {
            Ok(Some(c @ (0 | 10))) => return Ok(c),
            Ok(Some(20)) => continue,
            _ => {}
        }
        println!("pylon: generation {} does not run: {}", g.n, status.map_or_else(|e| e, |s| s.to_string()));
        crashes.retain(|c| c.elapsed() < Duration::from_secs(60));
        crashes.push(Instant::now());
        // a generation on trial has had its one try; pick() takes the one before. One that had settled gets some more
        if g.settled && crashes.len() >= TRIES {
            let p = g.parent.and_then(|p| st.gen(p)).ok_or("there is no generation left that works")?;
            println!("pylon: back to generation {}", p.n);
            st.set_current(p.n).map_err(|e| e.to_string())?;
            crashes.clear();
        }
        std::thread::sleep(Duration::from_millis(300));
    }
}

fn check(root: &Path) -> Result<(), String> {
    if !root.join("gens").is_dir() {
        return Err(format!("{} is no card", root.display()));
    }
    let st = Store::open(root).map_err(|e| e.to_string())?;
    let g = st.current().and_then(|n| st.gen(n)).ok_or("it has no generation")?;
    for p in st.packs(&g)? {
        p.verify().map_err(|e| format!("{}: {e}", p.key()))?;
        println!("{} {}", p.manifest.id, p.key());
    }
    println!("generation {} is complete", g.n);
    Ok(())
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let r = match a.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["init", root, _, ..] => init(root.as_ref(), &a[2..]).map(|_| 0),
        ["check", root] => check(root.as_ref()).map(|_| 0),
        ["run", root, mem] => run(root.as_ref(), mem.as_ref()),
        _ => Err("usage: pylon init <root> <package>... | pylon run <root> <run> | pylon check <root>".into()),
    };
    exit(r.unwrap_or_else(|e| {
        eprintln!("pylon: {e}");
        1
    }))
}
