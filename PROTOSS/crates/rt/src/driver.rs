//! The sound card as a client of the clock.
//!
//! The host gives out the periods, whether there is a sound card or not. A driver, in a process of its own, says when its card wants a period
//! and what came in; the host works it through and puts down what is to be heard. If the driver is slow, stops, hangs or dies, the host goes
//! on by the timer: nothing that plays depends on it.

use crate::arena::{Arena, Slot, MIXED};
use crate::{sys, Host};
use std::io;
use std::sync::atomic::{fence, Ordering::*};

/// A period of a sound card that is due.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tick {
    /// When it became due, on [`sys::now`]'s clock.
    pub wake: i64,
    /// The card's count of frames at its start. Frames it skips were lost.
    pub position: i64,
    /// Its length. 0: the card has stopped.
    pub frames: u32,
    /// Which card: each has a crystal of its own.
    pub device: u8,
    /// Frames until something put down is heard.
    pub playback: u32,
    /// Frames since something that comes in has sounded.
    pub capture: u32,
}

/// The driver's side.
pub struct Driver {
    arena: Arena,
    own: Slot,
    n: u32,
}

impl Driver {
    /// In slot `slot`, that of a module with `"driver": true`.
    pub fn take(arena: Arena, slot: usize) -> io::Result<Driver> {
        let own = Slot::new(&arena, slot)?;
        // even: see `Slot::tick`
        Ok(Driver { own, n: arena.ticks(slot).load(Relaxed) & !1, arena })
    }

    /// What came in, before [`Driver::period`]: channel 0 or 1.
    pub fn capture(&self, channel: usize, from: &[f32]) {
        self.own.audio(channel, from);
    }

    /// The card wants a period. Waits for the host until `until`, and says whether [`Driver::mixed`] has something to be heard.
    /// `None`: the host did not answer in time.
    pub fn period(&mut self, t: &Tick, until: i64) -> Option<bool> {
        self.n = self.n.wrapping_add(2);
        self.own.tick(self.n, t);
        let a = self.arena.answer();
        loop {
            let v = a.load(Acquire);
            if v == self.n {
                return Some(self.arena.answered().0);
            }
            if sys::now() >= until {
                return None;
            }
            sys::wait(a, v, until);
        }
    }

    /// What is to be heard, channel 0 or 1.
    pub fn mixed(&self, channel: usize, to: &mut [f32]) {
        to.fill(0.0);
        self.arena.mix(self.arena.answered().1, MIXED + channel, to);
    }

    /// The card has stopped. The host need not find that out by waiting.
    pub fn gone(&mut self) {
        self.n = self.n.wrapping_add(2);
        self.own.tick(self.n, &Tick::default());
    }
}

impl Host {
    /// The slot of the driver there is, as of the last period.
    pub fn driver(&self) -> Option<usize> {
        self.graph.driver.map(usize::from)
    }

    /// The number of the last period the driver in a slot has asked for.
    pub fn asked(&self, slot: usize) -> u32 {
        self.arena.ticks(slot).load(Acquire)
    }

    /// Wait until the driver asks for another one than `seen`, or until `until`: then `None`.
    pub fn wait(&self, slot: usize, seen: u32, until: i64) -> Option<(u32, Tick)> {
        let w = self.arena.ticks(slot);
        loop {
            let n = w.load(Acquire);
            if n != seen && n & 1 == 0 {
                let t = self.arena.tick(slot);
                fence(Acquire);
                if w.load(Relaxed) == n {
                    return Some((n, t));
                }
                continue;
            }
            if sys::now() >= until {
                return None;
            }
            sys::wait(w, n, until);
        }
    }

    /// What the card brings in is what the host's `line` carries in this period.
    pub fn capture(&mut self, slot: usize, frames: u32) {
        self.io.begin(frames as usize);
        for c in 0..2 {
            self.arena.mix(slot, c, self.io.output(c));
        }
    }

    /// Period `n` of the driver is done. `heard`: what the card is to play; `None`: silence.
    pub fn answer(&self, n: u32, heard: Option<[&[f32]; 2]>) {
        heard.iter().flatten().enumerate().for_each(|(c, a)| self.own.audio(MIXED + c, a));
        self.desk.answer(n, heard.is_some(), self.slot);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{arena::Desk, Block, Graph};

    #[test]
    fn a_driver_gets_what_it_asked_for_and_the_host_waits_no_longer_than_it_wants() {
        let p = std::env::temp_dir().join(format!("protoss-driver-{}", std::process::id()));
        let a = Arena::create(&p).unwrap();
        let open = || Arena::open(&p).unwrap();
        Desk::new(&a).unwrap().play(&a, &Graph { driver: Some(5), ..Graph::new(Some(0), &[], &[]).unwrap() });
        let mut h = Host::take(open(), 0, 2).unwrap();
        assert_eq!(h.driver(), None);
        h.cycle(&Block { frames: 64, ..Block::default() });
        assert_eq!(h.driver(), Some(5));
        let seen = h.asked(5);
        let from = sys::now();
        assert!(h.wait(5, seen, from + 5_000_000).is_none() && sys::now() >= from + 5_000_000);
        let mut d = Driver::take(open(), 5).unwrap();
        let t = std::thread::spawn(move || {
            d.capture(0, &[0.25; 64]);
            let tick = Tick { wake: 7, position: 640, frames: 64, device: 3, playback: 128, capture: 64 };
            let heard = d.period(&tick, sys::now() + 2_000_000_000);
            let mut out = [1.0; 64];
            d.mixed(1, &mut out);
            // nobody answers this one
            let alone = d.period(&tick, sys::now() + 5_000_000);
            d.gone();
            (heard, out, alone)
        });
        let (n, tick) = h.wait(5, seen, sys::now() + 2_000_000_000).unwrap();
        assert_eq!((tick.position, tick.frames, tick.device, tick.playback, tick.capture, tick.wake), (640, 64, 3, 128, 64, 7));
        h.capture(5, tick.frames);
        assert_eq!(h.io.output(0), [0.25; 64]);
        h.answer(n, Some([&[0.1; 64], &[0.5; 64]]));
        let (heard, out, alone) = t.join().unwrap();
        assert_eq!((heard, out, alone), (Some(true), [0.5; 64], None));
        assert_eq!(h.wait(5, n, 0).unwrap().1.frames, 0);
        std::fs::remove_file(p).unwrap();
    }
}
