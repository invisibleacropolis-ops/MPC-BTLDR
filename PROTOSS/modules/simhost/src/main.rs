//! An audio host without a sound card. It paces the graph on the timer like a device would, and can also run it as fast as
//! it goes, for tests that have to give the same result every time.
//!
//! On the unit the audio module (from MPC-SEQ's `asio`, `audio-alsa`, `usb-uac2` and `clock-master`) takes its place and
//! keeps the same two contracts, `host` and `clock`.

#![forbid(unsafe_code)]

use base::sha256::{hex, Sha256};
use base::{obj, Value};
use module::{run, Ask, Command, Ctx, Module, Reply};
use rt::{sys, Beat, Block, Host};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};

const RATE: u32 = 44_100;

enum Order {
    Beat(Box<dyn Fn(Beat) -> Beat + Send>),
    /// Periods to run at full speed; whom to tell.
    Run(u32, Box<dyn FnOnce(Value) + Send>),
    Quit,
}

#[derive(Default)]
struct Seen {
    beat: Beat,
    sample: i64,
    late: u64,
    behind: u64,
    peak: f32,
    /// So many orders have been carried out.
    orders: u64,
}

struct Sim {
    frames: u32,
    beat: Beat,
    orders: Option<Sender<Order>>,
    ordered: u64,
    seen: Arc<Mutex<Seen>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

fn bpm(v: f64) -> (u32, u32) {
    ((v * 1000.0).round() as u32, 1000)
}

impl Sim {
    fn order(&mut self, o: Order) {
        self.ordered += 1;
        self.orders.as_ref().map(|s| s.send(o));
    }
    /// Change the beat. When this answers it has been done: whoever asks for the time next gets the new one.
    fn change(&mut self, f: impl Fn(Beat) -> Beat + Send + 'static) -> Reply {
        self.order(Order::Beat(Box::new(f)));
        for _ in 0..200 {
            if self.seen.lock().unwrap().orders >= self.ordered {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        Reply::ok(Value::Null)
    }
}

impl Module for Sim {
    fn commands(&self) -> Vec<Command> {
        vec![
            Command::new("host.info", "the device: rate, period, late modules, periods it began too late itself"),
            Command::new("host.run", "let everything fade, then play from the first beat as fast as it goes, and say what came out: the same every time").needs("periods", "int", "how many, up to 1000000"),
            Command::new("clock.now", "device time and beat"),
            Command::new("clock.tempo", "set the tempo").needs("bpm", "num", "beats a minute, 20 to 400"),
            Command::new("clock.start", "the song runs").takes("tick", "int", "from here (960 a beat)"),
            Command::new("clock.stop", "the song stops"),
        ]
    }

    fn call(&mut self, a: &Ask, ctx: &mut Ctx) -> Reply {
        match a.cmd.as_str() {
            "host.info" => {
                let s = self.seen.lock().unwrap();
                Reply::ok(obj! { "device" => "timer", "rate" => RATE, "frames" => self.frames, "sample" => s.sample, "late" => s.late, "behind" => s.behind, "peak" => s.peak })
            }
            "host.run" => {
                let n = a.args.at("periods").int().unwrap_or(0).clamp(1, 1_000_000) as u32;
                let (link, id) = (ctx.link.clone(), a.id.clone());
                self.order(Order::Run(n, Box::new(move |v| link.answer(&id, &Ok(v)))));
                Reply::Later
            }
            "clock.now" => {
                let s = self.seen.lock().unwrap();
                let tick = s.beat.tick_from(s.sample, RATE);
                Reply::ok(obj! { "sample" => s.sample, "tick" => if s.beat.playing { tick } else { s.beat.tick }, "bpm" => s.beat.bpm.0 as f64 / s.beat.bpm.1 as f64, "playing" => s.beat.playing })
            }
            "clock.tempo" => {
                let v = a.args.at("bpm").num().unwrap_or(0.0);
                if !(20.0..=400.0).contains(&v) {
                    return Reply::no("InvalidArgs", "bpm: 20 to 400");
                }
                ctx.dirty();
                self.change(move |b| Beat { bpm: bpm(v), ..b })
            }
            "clock.start" => {
                let from = a.args.at("tick").int();
                ctx.dirty();
                self.change(move |b| Beat { playing: true, tick: from.unwrap_or(b.tick), ..b })
            }
            _ => {
                ctx.dirty();
                self.change(|b| Beat { playing: false, ..b })
            }
        }
    }

    fn save(&self) -> Value {
        let s = self.seen.lock().unwrap();
        let tick = if s.beat.playing { s.beat.tick_from(s.sample, RATE) } else { s.beat.tick };
        obj! { "bpm" => vec![s.beat.bpm.0, s.beat.bpm.1], "playing" => s.beat.playing, "tick" => tick }
    }

    fn load(&mut self, _: i64, v: &Value) -> Result<(), String> {
        let n = |p: &str| v.path(p).and_then(Value::int);
        self.beat = Beat { sample: 0, tick: n("tick").unwrap_or(0), bpm: (n("bpm.0").unwrap_or(120).max(1) as u32, n("bpm.1").unwrap_or(1).max(1) as u32), playing: v.at("playing").bool().unwrap_or(false) };
        Ok(())
    }

    fn start(&mut self, ctx: &mut Ctx) {
        let (tx, rx) = channel();
        self.orders = Some(tx);
        let mut h: Host = ctx.host(0).expect("the arena");
        let (sched, frames, seen, mut beat) = (ctx.sched.clone(), self.frames, self.seen.clone(), self.beat);
        self.thread = Some(std::thread::spawn(move || {
            sched.apply();
            let begin = sys::now();
            // device time counts from when the machine was started, whoever counts it
            let mut sample = (begin as i128 * RATE as i128 / 1_000_000_000) as i64;
            beat.sample = sample;
            let (zero, first) = (begin, sample);
            let (mut late, mut behind, mut peak, mut orders) = (0u64, 0u64, 0f32, 0u64);
            let when = |s: i64| zero + ((s - first) as i128 * 1_000_000_000 / RATE as i128) as i64;
            let mut skew = 0i64; // samples run at full speed do not count on the timer
            loop {
                while let Ok(o) = rx.try_recv() {
                    orders += 1;
                    match o {
                        Order::Quit => return,
                        Order::Beat(f) => {
                            // a new line through the present moment
                            let tick = if beat.playing { beat.tick_from(sample, RATE) } else { beat.tick };
                            let at = if beat.playing { beat.sample_of(tick, RATE) } else { sample };
                            beat = f(Beat { sample: at, tick, ..beat });
                        }
                        Order::Run(n, tell) => {
                            let (mut sum, mut top, mut lates) = (Sha256::default(), 0f32, 0u32);
                            // from silence: sixteen periods without a sound
                            let (was, mut still) = (beat.playing, 0);
                            for _ in 0..40_000 {
                                if still == 16 {
                                    break;
                                }
                                h.cycle(&Block { frames, rate: RATE, sample, time: sys::now(), beat: Beat { playing: false, ..beat }, free: true, ..Block::default() });
                                still = if (0..2).any(|c| h.io.input(c).iter().any(|v| *v != 0.0)) { 0 } else { still + 1 };
                                sample += frames as i64;
                                skew += frames as i64;
                            }
                            let from = sys::now();
                            beat = Beat { sample, tick: 0, playing: true, ..beat };
                            for _ in 0..n {
                                lates += h.cycle(&Block { frames, rate: RATE, sample, time: sys::now(), beat, free: true, ..Block::default() }).late;
                                for c in 0..2 {
                                    for v in h.io.input(c) {
                                        top = top.max(v.abs());
                                        sum.add(&v.to_bits().to_le_bytes());
                                    }
                                }
                                sample += frames as i64;
                                skew += frames as i64;
                            }
                            let (ms, s) = ((sys::now() - from) as f64 / 1e6, n as f64 * frames as f64 / RATE as f64);
                            beat = Beat { sample, tick: beat.tick_from(sample, RATE), playing: was, ..beat };
                            tell(obj! { "from_silence" => still == 16, "hash" => hex(&sum.end()), "peak" => top, "late" => lates, "seconds" => s, "ms" => ms, "times_real" => s * 1e3 / ms });
                        }
                    }
                }
                let time = when(sample - skew);
                sys::sleep_until(time);
                let end = when(sample - skew + frames as i64);
                if sys::now() > end {
                    // too late to begin at all: that much time is lost, and nobody plays it again
                    behind += 1;
                    skew -= frames as i64;
                    continue;
                }
                let r = h.cycle(&Block { frames, rate: RATE, sample, time, deadline: end - (end - time) / 10, beat, ..Block::default() });
                late += r.late as u64;
                peak = (0..2).flat_map(|c| h.io.input(c)).fold(peak * 0.99, |p, v| p.max(v.abs()));
                sample += frames as i64;
                if let Ok(mut s) = seen.try_lock() {
                    *s = Seen { beat, sample, late, behind, peak, orders };
                }
            }
        }));
    }

    fn stop(&mut self, _: &mut Ctx) {
        self.order(Order::Quit);
        self.thread.take().map(|t| t.join());
    }
}

fn main() {
    let frames = std::env::args().skip_while(|a| a != "--frames").nth(1).and_then(|f| f.parse().ok()).unwrap_or(128).clamp(16, rt::FRAMES as u32);
    run(Sim { frames, beat: Beat::default(), orders: None, ordered: 0, seen: Arc::default(), thread: None });
}
