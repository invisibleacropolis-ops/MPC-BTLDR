//! Practice module: sixteen steps, a note on each that has one, on the device's beat. It stands where MPC-SEQ will be.

#![forbid(unsafe_code)]

use base::Value;
use module::{run, Ask, Command, Ctx, Module, Reply};
use rt::{Block, Event, Io, Node, What};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

const STEP: i64 = 240;

#[derive(Clone)]
struct Steps(Arc<[AtomicU32; 16]>); // a key, or 0

struct Beat(Steps);

struct Play {
    steps: Steps,
    /// The key that sounds, and the tick it ends at.
    on: Option<(u8, i64)>,
}

impl Node for Play {
    fn play(&mut self, b: &Block, io: &mut Io) {
        let end = |frame, key| Event { frame, key, what: What::Off(0.0), ..Event::default() };
        if !b.beat.playing {
            if let Some((k, _)) = self.on.take() {
                io.send(end(0, k));
            }
            return;
        }
        let frame = |t| (b.beat.sample_of(t, b.rate) - b.sample).max(0) as u32;
        for t in b.beat.tick_from(b.sample, b.rate)..b.beat.tick_from(b.sample + b.frames as i64, b.rate) {
            // also if time has jumped past the end of the note
            if let Some((k, at)) = self.on {
                if t >= at || t < at - STEP {
                    self.on = None;
                    io.send(end(frame(t), k));
                }
            }
            if t.rem_euclid(STEP) == 0 {
                let key = self.steps.0[(t.div_euclid(STEP).rem_euclid(16)) as usize].load(Relaxed) as u8;
                if key > 0 {
                    io.send(Event { frame: frame(t), key, what: What::On(0.8), ..Event::default() });
                    self.on = Some((key, t + STEP / 2));
                }
            }
        }
    }
}

impl Beat {
    fn set(&self, v: &Value) -> Result<(), String> {
        let l: Option<Vec<u32>> = v.list().iter().map(|k| k.int().filter(|k| (0..128).contains(k)).map(|k| k as u32)).collect();
        let l = l.filter(|l| l.len() == 16).ok_or("steps: 16 keys from 0 to 127, 0 is a rest")?;
        self.0 .0.iter().zip(l).for_each(|(s, k)| s.store(k, Relaxed));
        Ok(())
    }
}

impl Module for Beat {
    fn commands(&self) -> Vec<Command> {
        vec![Command::new("beat.steps", "read or set the sixteen steps").takes("steps", "list", "16 keys, 0 is a rest")]
    }
    fn call(&mut self, a: &Ask, ctx: &mut Ctx) -> Reply {
        if let Some(s) = a.args.find("steps") {
            if let Err(e) = self.set(s) {
                return Reply::no("InvalidArgs", e);
            }
            ctx.dirty();
        }
        Reply::ok(self.save())
    }
    fn save(&self) -> Value {
        self.0 .0.iter().map(|s| s.load(Relaxed)).collect::<Vec<_>>().into()
    }
    fn load(&mut self, _: i64, v: &Value) -> Result<(), String> {
        self.set(v)
    }
    fn node(&mut self, _: &mut Ctx) -> Option<Box<dyn Node>> {
        Some(Box::new(Play { steps: self.0.clone(), on: None }))
    }
}

fn main() {
    let first = [48, 0, 0, 60, 0, 0, 55, 0, 48, 0, 60, 0, 63, 0, 55, 0];
    run(Beat(Steps(Arc::new(first.map(AtomicU32::new)))));
}
