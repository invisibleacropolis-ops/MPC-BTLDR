//! Practice module: eight voices that ring and fade. It stands where HARM's voices will be.
//!
//! * `--speak 2`: keeps contract `tone@2`, which says `note` and `level` where `tone@1` said `key` and `vel`.
//! * `--adapt`: is not a sound at all, but the adapter that lets modules written for `tone@1` play a `tone@2`.
//! * `--fail <how>`: misbehaves, so that the core can be tested: `start`, `promise`, `load`, `soon`, `hang`, `slow`.

#![forbid(unsafe_code)]

use base::{obj, Value};
use module::{run, Ask, Command, Ctx, Knobs, Module, Param, Reply};
use rt::{Block, Event, Io, Node, Post, What};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Default)]
struct Voice {
    key: u8,
    phase: f32,
    step: f32,
    amp: f32,
    held: bool,
}

struct Play {
    knobs: Knobs,
    post: Post,
    voices: [Voice; 8],
    slow: bool,
    was: Instant,
}

impl Play {
    fn hear(&mut self, e: &Event, rate: f32) {
        match e.what {
            What::On(v) => {
                // a free voice, or the quietest
                let i = (0..8).min_by(|a, b| self.voices[*a].amp.total_cmp(&self.voices[*b].amp)).unwrap_or(0);
                self.voices[i] = Voice { key: e.key, phase: 0.0, step: 440.0 * 2f32.powf((e.key as f32 - 69.0) / 12.0) / rate, amp: v, held: true };
            }
            What::Off(_) => self.voices.iter_mut().filter(|v| v.key == e.key).for_each(|v| v.held = false),
            What::Quiet => self.voices.iter_mut().for_each(|v| v.held = false),
            What::Param(n, v) if n < 2 => self.knobs.set(n as usize, v),
            _ => {}
        }
    }
}

impl Node for Play {
    fn play(&mut self, b: &Block, io: &mut Io) {
        if self.slow && self.was.elapsed() > Duration::from_millis(300) {
            std::thread::sleep(Duration::from_millis(20));
        }
        let rate = b.rate as f32;
        while let Some(e) = self.post.take() {
            self.hear(&e, rate);
        }
        let (gain, decay) = (self.knobs.get(0), (-1.0 / (self.knobs.get(1) * rate)).exp());
        let fast = (-1.0 / (0.02 * rate)).exp();
        let n = io.output(0).len();
        let mut from = 0;
        // from event to event, so that every note starts on its own sample
        for i in 0..=io.events().len() {
            let e = io.events().get(i).copied();
            let to = e.map_or(n, |e| (e.frame as usize).min(n));
            let (l, r) = io.stereo(0);
            for v in self.voices.iter_mut().filter(|v| v.amp > 0.0) {
                for (l, r) in l[from..to].iter_mut().zip(&mut r[from..to]) {
                    let x = (v.phase * std::f32::consts::TAU).sin() * v.amp * gain;
                    *l += x;
                    *r += x;
                    v.phase = (v.phase + v.step).fract();
                    v.amp *= if v.held { decay } else { fast };
                }
                if v.amp < 1e-4 {
                    *v = Voice::default();
                }
            }
            from = to;
            if let Some(e) = e {
                self.hear(&e, rate);
            }
        }
    }
}

struct Tone {
    speak: i64,
    fail: String,
    post: Post,
    played: i64,
    since: Option<Instant>,
}

impl Module for Tone {
    fn commands(&self) -> Vec<Command> {
        let play = Command::new("tone.play", "a short note");
        let mut l = vec![
            if self.speak == 1 {
                play.needs("key", "int", "MIDI key").takes("vel", "int", "1 to 127")
            } else {
                play.needs("note", "num", "MIDI key, fractions allowed").takes("level", "num", "0 to 1")
            },
            Command::new("tone.count", "how many notes it has been asked to play, in all its versions"),
        ];
        if self.fail == "promise" {
            l.pop();
        }
        l
    }
    fn params(&self) -> Vec<Param> {
        vec![Param { id: "gain", min: 0.0, max: 1.0, default: 0.2, unit: "" }, Param { id: "decay", min: 0.01, max: 10.0, default: 0.4, unit: "s" }]
    }
    fn call(&mut self, a: &Ask, ctx: &mut Ctx) -> Reply {
        if a.cmd == "tone.count" {
            return Reply::ok(obj! { "played" => self.played, "speaks" => self.speak });
        }
        let (key, vel) = match self.speak {
            1 => (a.args.at("key").num(), a.args.at("vel").num().map(|v| v / 127.0)),
            _ => (a.args.at("note").num(), a.args.at("level").num()),
        };
        let key = key.unwrap_or(60.0).clamp(0.0, 127.0).round() as u8;
        self.played += 1;
        ctx.dirty();
        for what in [What::On(vel.unwrap_or(0.8).clamp(0.0, 1.0) as f32), What::Off(0.0)] {
            self.post.send(&Event { key, what, ..Event::default() });
        }
        Reply::ok(Value::Null)
    }
    fn save(&self) -> Value {
        obj! { "played" => self.played }
    }
    fn load(&mut self, _: i64, v: &Value) -> Result<(), String> {
        if self.fail == "load" {
            return Err("as asked".into());
        }
        self.played = v.at("played").int().unwrap_or(0);
        Ok(())
    }
    fn node(&mut self, ctx: &mut Ctx) -> Option<Box<dyn Node>> {
        Some(Box::new(Play { knobs: ctx.knobs.clone(), post: self.post.clone(), voices: Default::default(), slow: self.fail == "slow", was: Instant::now() }))
    }
    fn start(&mut self, _: &mut Ctx) {
        self.since = Some(Instant::now());
    }
    fn every(&self) -> Option<Duration> {
        (!self.fail.is_empty()).then_some(Duration::from_millis(100))
    }
    fn tick(&mut self, _: &mut Ctx) {
        if self.since.is_some_and(|s| s.elapsed() > Duration::from_millis(400)) {
            match self.fail.as_str() {
                "soon" => panic!("as asked"),
                "hang" => std::thread::sleep(Duration::from_secs(3600)),
                _ => {}
            }
        }
    }
}

/// `tone@1` for those who still speak it, played by a `tone@2`.
struct Adapter;

impl Module for Adapter {
    fn commands(&self) -> Vec<Command> {
        vec![Command::new("tone.play", "a short note").needs("key", "int", "MIDI key").takes("vel", "int", "1 to 127"), Command::new("tone.count", "how many notes")]
    }
    fn call(&mut self, a: &Ask, ctx: &mut Ctx) -> Reply {
        let args = match a.cmd.as_str() {
            "tone.play" => obj! { "note" => a.args.at("key").num(), "level" => a.args.at("vel").num().unwrap_or(100.0) / 127.0 },
            _ => Value::new(),
        };
        ctx.link.call_for(&a.cmd, args, a.patience).into()
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let get = |k: &str| a.iter().position(|x| x == k).and_then(|i| a.get(i + 1)).cloned();
    if a.iter().any(|x| x == "--adapt") {
        return run(Adapter);
    }
    let fail = get("--fail").unwrap_or_default();
    if fail == "start" {
        panic!("as asked");
    }
    run(Tone { speak: get("--speak").and_then(|s| s.parse().ok()).unwrap_or(1), fail, post: Post::default(), played: 0, since: None });
}
