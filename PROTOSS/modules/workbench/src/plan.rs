//! Test plans: a list of steps in a JSON file, each a command and what is expected of its answer. docs/WORKBENCH.md has the
//! format. The runner uses the same commands as everybody else, so whatever can be done can be tested.

use crate::job::Task;
use base::{obj, Fault, Value};
use module::{Incoming, Link};
use std::collections::BTreeMap;
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Smallest, middle, largest and so on of a list of numbers.
pub fn numbers(l: &[f64]) -> Value {
    let mut s: Vec<f64> = l.iter().copied().filter(|v| v.is_finite()).collect();
    s.sort_by(f64::total_cmp);
    if s.is_empty() {
        return Value::Null;
    }
    let at = |q: f64| s[((s.len() as f64 * q).ceil() as usize).clamp(1, s.len()) - 1];
    let round = |v: f64| if v.fract() == 0.0 { v } else { (v * 1e4).round() / 1e4 };
    obj! { "n" => s.len(), "min" => round(s[0]), "mean" => round(s.iter().sum::<f64>() / s.len() as f64), "median" => round(at(0.5)), "p99" => round(at(0.99)), "p999" => round(at(0.999)), "max" => round(s[s.len() - 1]) }
}

/// Is `got` as it should be?
fn holds(got: Option<&Value>, op: &str, want: &Value) -> Result<bool, Fault> {
    let v = got.unwrap_or(&Value::Null);
    let same = |a: &Value, b: &Value| a == b || a.num().is_some() && a.num() == b.num();
    let num = |f: fn(&f64, &f64) -> bool| v.num().zip(want.num()).is_some_and(|(a, b)| f(&a, &b));
    Ok(match op {
        "==" => same(v, want),
        "!=" => !same(v, want),
        "<" => num(f64::lt),
        "<=" => num(f64::le),
        ">" => num(f64::gt),
        ">=" => num(f64::ge),
        "has" => match v {
            Value::Str(s) => s.contains(want.text()),
            Value::Arr(l) => l.iter().any(|x| same(x, want)),
            _ => v.find(want.text()).is_some(),
        },
        "in" => want.list().iter().any(|x| same(v, x)),
        "exists" => !v.is_null() == want.bool().unwrap_or(true),
        "len" => want.int() == Some(v.list().len().max(v.members().len()) as i64),
        _ => return Err(Fault::args(format!("'{op}' is no comparison; there are == != < <= > >= has in exists len"))),
    })
}

struct Run<'a> {
    task: &'a Task,
    bus: Arc<Link>,
    news: Receiver<Incoming>,
    vars: BTreeMap<String, Value>,
    /// Every value that was saved, under its name, in order.
    saved: BTreeMap<String, Vec<Value>>,
    checks: Vec<Value>,
    failed: usize,
    steps: usize,
    all: usize,
}

/// Steps in a plan, those inside others counted as often as they run. For the progress display only.
fn count(steps: &Value) -> usize {
    steps.list().iter().map(|s| {
        let times = s.at("repeat").int().unwrap_or(1).max(0) as usize * if s.find("for").is_some() { s.at("in").list().len() } else { 1 };
        if s.find("steps").is_some() { count(s.at("steps")) * times } else { 1 }
    }).sum()
}

/// Put in what the names stand for: `"$x"` is the value, `"take-${x}.wav"` a text with it.
fn fill(v: &Value, vars: &BTreeMap<String, Value>) -> Result<Value, Fault> {
    let get = |n: &str| {
        let (name, path) = n.split_once('.').map_or((n, None), |(a, b)| (a, Some(b)));
        let v = vars.get(name).and_then(|v| path.map_or(Some(v), |p| v.path(p)));
        v.ok_or(Fault::args(format!("nothing is called '{n}' here")))
    };
    Ok(match v {
        Value::Str(s) if s.starts_with('$') && !s.starts_with("${") => get(&s[1..])?.clone(),
        Value::Str(s) if s.contains("${") => {
            let (mut out, mut rest) = (String::new(), s.as_str());
            while let Some((a, b)) = rest.split_once("${") {
                let (n, r) = b.split_once('}').ok_or(Fault::args(format!("'{s}': a }} is missing")))?;
                let v = get(n)?;
                out += a;
                out += &v.str().map_or(v.to_string(), String::from);
                rest = r;
            }
            (out + rest).into()
        }
        Value::Arr(l) => Value::Arr(l.iter().map(|v| fill(v, vars)).collect::<Result<_, _>>()?),
        Value::Obj(l) => Value::Obj(l.iter().map(|(k, v)| Ok((k.clone(), fill(v, vars)?))).collect::<Result<_, Fault>>()?),
        v => v.clone(),
    })
}

const KNOWN: [&str; 20] = ["do", "time", "args", "expect", "save", "fails", "timeout_ms", "note", "repeat", "for", "in", "steps", "sleep_ms", "wait", "within_ms", "until", "stats", "go_on", "every_ms", "set"];

impl Run<'_> {
    /// One look at the expectations. The first that does not hold.
    fn look(&self, got: &Value, expect: &Value) -> Result<Option<(String, Value)>, Fault> {
        for e in expect.list() {
            let e = fill(e, &self.vars)?;
            let [path, op, want] = e.list() else { return Err(Fault::args(format!("expect: [path, comparison, value], not {e}"))) };
            let g = if path.text().is_empty() { Some(got) } else { got.path(path.text()) };
            if !holds(g, op.text(), want)? {
                return Ok(Some((format!("{} {} {want}", path.text(), op.text()), g.cloned().unwrap_or(Value::Null))));
            }
        }
        Ok(None)
    }

    fn check(&mut self, what: &str, s: &Value, got: &Value) -> Result<(), Fault> {
        if s.at("expect").list().is_empty() {
            return Ok(());
        }
        let bad = self.look(got, s.at("expect"))?;
        self.verdict(what, s, bad);
        Ok(())
    }

    fn verdict(&mut self, what: &str, s: &Value, bad: Option<(String, Value)>) {
        let mut c = obj! { "step" => self.steps, "what" => s.at("note").str().unwrap_or(what), "ok" => bad.is_none() };
        if let Some((want, got)) = bad {
            self.failed += 1;
            c.set("wanted", want);
            c.set("got", got);
        } else if self.checks.len() > 2_000 {
            return; // a long run is remembered by what went wrong
        }
        self.checks.push(c);
    }

    fn save(&mut self, s: &Value, got: &Value) {
        for (name, path) in s.at("save").members() {
            let v = if path.text().is_empty() { Some(got) } else { got.path(path.text()) }.cloned().unwrap_or(Value::Null);
            self.vars.insert(name.clone(), v.clone());
            let l = self.saved.entry(name.clone()).or_default();
            if l.len() < 100_000 {
                l.push(v);
            }
        }
    }

    fn list(&mut self, steps: &Value) -> Result<(), Fault> {
        steps.list().iter().try_for_each(|s| self.step(s))
    }

    fn step(&mut self, s: &Value) -> Result<(), Fault> {
        self.task.sleep(Duration::ZERO)?;
        if let Some((k, _)) = s.members().iter().find(|(k, _)| !KNOWN.contains(&k.as_str())) {
            return Err(Fault::args(format!("a step knows no '{k}'")));
        }
        if s.find("steps").is_some() {
            let one = [Value::Null];
            let over = fill(s.at("in"), &self.vars)?;
            let over = if s.find("for").is_some() { over.list() } else { &one[..] };
            for _ in 0..fill(s.at("repeat"), &self.vars)?.int().unwrap_or(1) {
                for v in over {
                    if let Some(n) = s.at("for").str() {
                        self.vars.insert(n.into(), v.clone());
                    }
                    self.list(s.at("steps"))?;
                }
            }
            return Ok(());
        }
        self.steps += 1;
        if self.steps % 50 == 1 {
            self.task.note(format!("step {} of {}, {} failed", self.steps, self.all, self.failed));
        }
        let within = Duration::from_millis(s.at("within_ms").int().unwrap_or(10_000).max(0) as u64);
        if let Some(ms) = fill(s.at("sleep_ms"), &self.vars)?.num() {
            return self.task.sleep(Duration::from_secs_f64(ms.max(0.0) / 1e3));
        }
        if let Some((n, v)) = s.at("set").members().first() {
            let v = fill(v, &self.vars)?;
            self.vars.insert(n.clone(), v);
            return Ok(());
        }
        if let Some(n) = s.at("stats").str() {
            let l: Vec<f64> = self.saved.get(n).into_iter().flatten().filter_map(Value::num).collect();
            return self.check(n, s, &numbers(&l));
        }
        if let Some(topic) = s.at("wait").str() {
            // something that is published: a note, a pressed pad, the end of a trial
            let end = Instant::now() + within;
            loop {
                self.task.sleep(Duration::ZERO)?;
                let left = end.saturating_duration_since(Instant::now());
                match self.news.recv_timeout(left.min(Duration::from_millis(100))) {
                    Ok(Incoming::Event { topic: t, data }) if t == topic && self.look(&data, s.at("expect"))?.is_none() => {
                        self.save(s, &data);
                        self.verdict(topic, s, None);
                        return Ok(());
                    }
                    _ if left.is_zero() => {
                        self.verdict(topic, s, Some((format!("{topic} within {} ms", within.as_millis()), Value::Null)));
                        return Ok(());
                    }
                    _ => {}
                }
            }
        }
        let cmd = fill(s.at("do"), &self.vars)?;
        let cmd = cmd.str().ok_or(Fault::args(format!("a step needs do, wait, sleep_ms, set, stats or steps: {s}")))?;
        let args = if s.at("args").is_null() { Value::new() } else { fill(s.at("args"), &self.vars)? };
        let patience = Duration::from_millis(s.at("timeout_ms").int().unwrap_or(60_000).max(1) as u64);
        let end = Instant::now() + within;
        loop {
            let from = Instant::now();
            let r = self.bus.call_for(cmd, args.clone(), patience);
            let took = from.elapsed().as_secs_f64() * 1e3;
            // until true: ask again until it is as expected
            if s.at("until").bool() == Some(true) && Instant::now() < end {
                let good = match &r { Ok(v) => self.look(v, s.at("expect"))?.is_none(), Err(_) => false };
                if !good {
                    self.task.sleep(Duration::from_millis(s.at("every_ms").int().unwrap_or(50).max(1) as u64))?;
                    continue;
                }
            }
            if let Some(n) = s.at("time").str() {
                self.saved.entry(n.into()).or_default().push(took.into());
            }
            match (r, s.at("fails").str()) {
                (Ok(v), None) => {
                    self.save(s, &v);
                    return self.check(cmd, s, &v);
                }
                (Ok(v), Some(code)) => self.verdict(cmd, s, Some((format!("to fail with {code}"), v))),
                (Err(e), Some(code)) => self.verdict(cmd, s, (e.code != code).then(|| (format!("to fail with {code}"), e.value()))),
                (Err(e), None) if s.at("go_on").bool() == Some(true) => self.verdict(cmd, s, Some(("an answer".into(), e.value()))),
                (Err(e), None) => return Err(Fault::new(&e.code, format!("step {}: {cmd}: {}", self.steps, e.message)).with(e.details)),
            }
            return Ok(());
        }
    }
}

/// Run a plan to its end.
pub fn run(plan: &Value, vars: &Value, task: &Task) -> Result<Value, Fault> {
    let (bus, news) = task.bus()?;
    let info = bus.call("core.info", Value::new())?;
    let mut names: BTreeMap<String, Value> = plan.at("vars").members().iter().cloned().collect();
    for (k, v) in vars.members() {
        if names.insert(k.clone(), v.clone()).is_none() {
            return Err(Fault::args(format!("the plan has no variable '{k}'")));
        }
    }
    let mut r = Run { task, bus, news, vars: names, saved: BTreeMap::new(), checks: vec![], failed: 0, steps: 0, all: count(plan.at("steps")) };
    let mut out = obj! { "plan" => plan.at("name"), "began" => base::wall_time(), "gen" => info.at("gen"), "modules" => info.at("modules"), "machine" => info.at("machine"), "vars" => Value::Obj(r.vars.clone().into_iter().collect()) };
    for t in plan.at("topics").list() {
        r.bus.call("core.sub", obj! { "topic" => t })?;
    }
    // what the plan needs but this unit does not have is no failure
    for c in plan.at("needs").list() {
        let id = c.text();
        if r.bus.call("core.help", obj! { "about" => id }).is_err() {
            out.set("skipped", format!("nothing here provides '{id}'"));
            return Ok(out);
        }
    }
    let end = r.list(plan.at("steps"));
    // clean up even if it was cancelled; then nothing may stop it half-way
    let tidy = plan.at("always").list().iter().filter_map(|s| {
        let args = if s.at("args").is_null() { Value::new() } else { fill(s.at("args"), &r.vars).ok()? };
        r.bus.call(s.at("do").text(), args).err().map(|e| e.to_string())
    }).collect::<Vec<_>>();
    if let Err(e) = &end {
        if e.code == "Cancelled" {
            return Err(e.clone());
        }
        out.set("error", e.value());
    }
    let values = r.saved.iter().map(|(k, l)| {
        let n: Vec<f64> = l.iter().filter_map(Value::num).collect();
        (k.clone(), if n.len() == l.len() && l.len() > 1 { numbers(&n) } else { l.last().cloned().unwrap_or(Value::Null) })
    }).collect();
    out.set("passed", end.is_ok() && r.failed == 0);
    out.set("steps", r.steps);
    out.set("failed", r.failed);
    out.set("values", Value::Obj(values));
    out.set("checks", r.checks);
    if !tidy.is_empty() {
        out.set("not_tidied", tidy);
    }
    Ok(out)
}

/// A result for people.
pub fn report(r: &Value) -> String {
    let mut s = format!("# {}: {}\n\n", r.at("plan").text(), if r.find("skipped").is_some() { "skipped" } else if r.at("passed").bool() == Some(true) { "passed" } else { "FAILED" });
    let modules: Vec<String> = r.at("modules").list().iter().map(|m| format!("{} {}", m.at("id").text(), m.at("version").text())).collect();
    s += &format!("Generation {} on {} ({}), {} steps, {} checks failed.\n", r.at("gen"), r.at("machine").text(), modules.join(", "), r.at("steps"), r.at("failed"));
    if let Some(w) = r.at("skipped").str() {
        s += &format!("\nSkipped: {w}\n");
    }
    if !r.at("error").is_null() {
        s += &format!("\nStopped: {}\n", r.at("error").at("message").text());
    }
    let bad: Vec<&Value> = r.at("checks").list().iter().filter(|c| c.at("ok").bool() == Some(false)).collect();
    if !bad.is_empty() {
        s += "\n| Step | What | Wanted | Got |\n|---|---|---|---|\n";
        let cell = |v: &Value| v.str().map_or(v.to_string(), String::from).replace('|', "\\|").chars().take(200).collect::<String>();
        bad.iter().take(50).for_each(|c| s += &format!("| {} | {} | {} | {} |\n", c.at("step"), cell(c.at("what")), cell(c.at("wanted")), cell(c.at("got"))));
    }
    if !r.at("values").members().is_empty() {
        s += "\n| Value | |\n|---|---|\n";
        for (k, v) in r.at("values").members() {
            let l: Vec<String> = if v.members().is_empty() { vec![v.to_string()] } else { v.members().iter().map(|(k, v)| format!("{k} {v}")).collect() };
            s += &format!("| {k} | {} |\n", l.join(", ").replace('|', "\\|").chars().take(300).collect::<String>());
        }
    }
    s
}

/// Two results side by side: how every number has changed.
pub fn compare(a: &Value, b: &Value) -> Value {
    fn walk(at: &str, a: &Value, b: &Value, out: &mut Vec<Value>) {
        if let (Some(x), Some(y)) = (a.num(), b.num()) {
            let percent = (x != 0.0).then(|| ((y / x - 1.0) * 1000.0).round() / 10.0);
            out.push(obj! { "value" => at, "a" => x, "b" => y, "percent" => percent });
        }
        for (k, v) in a.members().iter().filter(|(k, _)| k != "n") {
            let at = if at.is_empty() { k.clone() } else { format!("{at}.{k}") };
            walk(&at, v, b.at(k), out);
        }
    }
    let mut l = vec![];
    walk("", a.at("values"), b.at("values"), &mut l);
    obj! { "a" => obj! { "plan" => a.at("plan"), "gen" => a.at("gen"), "passed" => a.at("passed") }, "b" => obj! { "plan" => b.at("plan"), "gen" => b.at("gen"), "passed" => b.at("passed") }, "values" => l }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_filled_in() {
        let vars = BTreeMap::from([("n".to_string(), Value::from(7)), ("o".to_string(), obj! { "a" => vec![1, 2] })]);
        let f = |v: Value| fill(&v, &vars);
        assert_eq!(f(obj! { "x" => vec!["$n", "take-${n}-${o.a.1}.wav", "plain"], "y" => "$o.a" }).unwrap(), obj! { "x" => vec![Value::from(7), "take-7-2.wav".into(), "plain".into()], "y" => vec![1, 2] });
        assert!(f("$gone".into()).is_err() && f("${n".into()).is_err());
    }

    #[test]
    fn comparisons_and_statistics() {
        let h = |v: Value, op: &str, w: Value| holds(Some(&v), op, &w).unwrap();
        assert!(h(1.into(), "==", 1.0.into()) && h(3.into(), "<", 3.5.into()) && !h("x".into(), "<", 1.into()) && h("hello".into(), "has", "ell".into()) && h(2.into(), "in", vec![1, 2].into()));
        assert!(h(vec![1, 2].into(), "len", 2.into()) && holds(None, "exists", &false.into()).unwrap() && holds(None, "=~", &1.into()).is_err());
        let n = numbers(&(1..=1000).map(f64::from).collect::<Vec<_>>());
        assert_eq!([n.at("min"), n.at("median"), n.at("p99"), n.at("p999"), n.at("max")].map(|v| v.num().unwrap()), [1.0, 500.0, 990.0, 999.0, 1000.0]);
        let c = compare(&obj! { "values" => obj! { "x" => numbers(&[2.0, 4.0]) } }, &obj! { "values" => obj! { "x" => numbers(&[3.0, 4.0]) } });
        assert_eq!(c.path("values.0.percent").unwrap().num(), Some(50.0));
    }
}
