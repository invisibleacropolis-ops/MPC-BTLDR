//! Playing: the host's side of a period, and a module's.

use crate::arena::{Arena, Block, Desk2, Slot, SLOTS};
use crate::event::Event;
use crate::graph::Graph;
use crate::{sys, CHANNELS, EVENTS, FRAMES, PARDON, STRIKES};
use std::io;
use std::sync::atomic::{AtomicBool, Ordering::*};

/// What a module hears and says in one period. Ordinary memory of its own; it is copied from and to the arena.
pub struct Io {
    ain: Vec<Vec<f32>>,
    aout: Vec<Vec<f32>>,
    ein: Vec<Event>,
    eout: Vec<Event>,
    lost: u32,
    frames: usize,
    used: usize,
}

impl Io {
    /// `outs` audio channels are written.
    pub fn new(outs: usize) -> Io {
        let ch = |n| (0..n).map(|_| vec![0.0; FRAMES]).collect();
        Io { ain: ch(CHANNELS), aout: ch(CHANNELS), ein: Vec::with_capacity(4 * EVENTS), eout: Vec::with_capacity(EVENTS), lost: 0, frames: 0, used: outs.min(CHANNELS) }
    }
    /// An audio channel that comes in (everything wired to it, added up).
    pub fn input(&self, channel: usize) -> &[f32] {
        &self.ain[channel][..self.frames]
    }
    /// An audio channel that goes out. Silent until something is written.
    pub fn output(&mut self, channel: usize) -> &mut [f32] {
        &mut self.aout[channel][..self.frames]
    }
    /// Two of them at once.
    pub fn stereo(&mut self, first: usize) -> (&mut [f32], &mut [f32]) {
        let (a, b) = self.aout.split_at_mut(first + 1);
        (&mut a[first][..self.frames], &mut b[0][..self.frames])
    }
    /// The events that came in, in order.
    pub fn events(&self) -> &[Event] {
        &self.ein
    }
    /// Send an event. False: there is no room for more in this period.
    pub fn send(&mut self, e: Event) -> bool {
        let fits = self.eout.len() < EVENTS;
        if fits { self.eout.push(e) } else { self.lost += 1 }
        fits
    }

    /// Get ready to write a period of this length.
    pub fn begin(&mut self, frames: usize) {
        self.frames = frames.min(FRAMES);
        self.eout.clear();
        self.lost = 0;
        for a in &mut self.aout[..self.used] {
            a[..self.frames].fill(0.0);
        }
    }

    fn gather(&mut self, a: &Arena, g: &Graph, slot: usize, cycle: u32) {
        self.ain.iter_mut().for_each(|c| c[..self.frames].fill(0.0));
        self.ein.clear();
        for e in &g.edges[slot] {
            // someone who is not done in time is silent
            if a.done(e.from as usize).load(Acquire) != cycle {
                continue;
            }
            for c in 0..e.channels as usize {
                let (from, to) = (e.first as usize + c, e.to as usize + c);
                if from < CHANNELS && to < CHANNELS {
                    a.mix(e.from as usize, from, &mut self.ain[to][..self.frames]);
                }
            }
            if e.channels == 0 {
                for mut ev in a.events(e.from as usize).filter(|ev| ev.port == e.first) {
                    if self.ein.len() < self.ein.capacity() {
                        ev.frame = ev.frame.min(self.frames.saturating_sub(1) as u32);
                        ev.port = e.to;
                        self.ein.push(ev);
                    }
                }
            }
        }
        // by insertion: keeps the order of equals, does not allocate, and is quick on what is nearly in order
        for i in 1..self.ein.len() {
            let mut k = i;
            while k > 0 && self.ein[k - 1].order() > self.ein[k].order() {
                self.ein.swap(k - 1, k);
                k -= 1;
            }
        }
    }

    fn give(&self, s: &Slot) {
        self.aout[..self.used].iter().enumerate().for_each(|(c, a)| s.audio(c, &a[..self.frames]));
        s.events(&self.eout, self.lost);
    }
}

/// The real-time part of a module.
pub trait Node: Send {
    /// Work through a period. No locks, no memory, no files: whoever is late is silent.
    fn play(&mut self, b: &Block, io: &mut Io);
}

/// A module's place at the table.
pub struct Seat {
    arena: Arena,
    slot: usize,
    own: Slot,
    io: Io,
    graph: Graph,
}

impl Seat {
    /// Take slot `slot`, writing `outs` audio channels.
    pub fn take(arena: Arena, slot: usize, outs: usize) -> io::Result<Seat> {
        let own = Slot::new(&arena, slot)?;
        let mut graph = Graph::default();
        graph.stages.resize_with(SLOTS, || Vec::with_capacity(SLOTS));
        Ok(Seat { own, slot, io: Io::new(outs), graph, arena })
    }

    /// Play until `quit`. Called on a thread of its own.
    pub fn run(&mut self, node: &mut dyn Node, quit: &AtomicBool) {
        let go = self.arena.go(self.slot);
        let mut seen = go.load(Acquire);
        while !quit.load(Relaxed) {
            let cycle = go.load(Acquire);
            if cycle == seen {
                sys::wait(go, seen, sys::now() + 200_000_000);
                continue;
            }
            seen = cycle;
            let from = sys::now();
            let b = self.arena.block();
            self.arena.fill_graph(b.graph, &mut self.graph, Some(self.slot));
            self.io.begin(b.frames as usize);
            self.io.gather(&self.arena, &self.graph, self.slot, cycle);
            node.play(&b, &mut self.io);
            self.io.give(&self.own);
            let end = sys::now();
            self.own.count(end - from, from - b.time.min(from));
            self.own.done(cycle);
        }
    }
}

/// What came of a period.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// Modules that were late.
    pub late: u32,
    /// Time from start to end, ns.
    pub took: i64,
}

/// The host's side: called once a period by whoever owns the audio device.
pub struct Host {
    arena: Arena,
    desk: Desk2,
    slot: usize,
    own: Slot,
    /// What the device brings in goes into its outputs before [`Host::cycle`]; what is to be heard is in its inputs after it.
    pub io: Io,
    graph: Graph,
    playing: u32,
    cycle: u32,
    strikes: [u32; SLOTS],
    good: [u32; SLOTS],
}

impl Host {
    /// Take the host's place, in slot `slot`, bringing in `outs` audio channels.
    pub fn take(arena: Arena, slot: usize, outs: usize) -> io::Result<Host> {
        let cycle = arena.block().cycle; // where the one before stopped, so that nobody sees a number twice
        let mut graph = Graph::default();
        // room for the most stages there can be: nothing is allocated while playing
        graph.stages.resize_with(SLOTS, || Vec::with_capacity(SLOTS));
        Ok(Host { desk: Desk2::new(&arena)?, own: Slot::new(&arena, slot)?, slot, io: Io::new(outs), graph, playing: u32::MAX, cycle, strikes: [0; SLOTS], good: [0; SLOTS], arena })
    }

    /// Play a period. `b` says when it is; its `deadline` is when the last one has to be done.
    pub fn cycle(&mut self, b: &Block) -> Report {
        let start = sys::now();
        self.cycle = self.cycle.wrapping_add(1);
        let next = self.arena.next_graph();
        if next != self.playing {
            self.arena.fill_graph(next, &mut self.graph, None);
            self.playing = next;
        }
        let b = Block { cycle: self.cycle, graph: next, frames: b.frames.min(FRAMES as u32), ..*b };
        self.io.give(&self.own);
        self.desk.block(&b);
        self.own.done(self.cycle);
        let mut late = 0;
        let stages = self.graph.stages.iter().filter(|s| !s.is_empty()).count();
        for (n, stage) in self.graph.stages.iter().filter(|s| !s.is_empty()).enumerate() {
            for s in stage {
                let s = *s as usize;
                // the core has cleared the slot: somebody else has it now, and begins with a clean sheet
                if self.strikes[s] >= STRIKES && !self.desk.left_out(s) {
                    self.strikes[s] = 0;
                }
                // on time in the last period?
                if self.strikes[s] >= STRIKES {
                    let good = self.arena.done(s).load(Relaxed) == self.cycle.wrapping_sub(1);
                    self.good[s] = if good { self.good[s] + 1 } else { 0 };
                    if self.good[s] >= PARDON {
                        self.strikes[s] = 0;
                        self.desk.leave_out(s, false);
                    }
                }
                self.desk.go(s, self.cycle);
            }
            // nobody may use up the time of the stages after them
            let now = sys::now();
            let share = if n + 1 == stages { b.deadline } else { now + (b.deadline - now).max(0) * 6 / 10 };
            let until = if b.free { now + 2_000_000_000 } else { share };
            for s in stage.iter().map(|s| *s as usize) {
                if self.strikes[s] >= STRIKES && !b.free {
                    continue;
                }
                let done = self.arena.done(s);
                let mut on_time = true;
                loop {
                    let d = done.load(Acquire);
                    if d == self.cycle {
                        break;
                    }
                    if sys::now() >= until {
                        on_time = false;
                        break;
                    }
                    sys::wait(done, d, until);
                }
                if on_time {
                    self.strikes[s] = 0;
                    continue;
                }
                late += 1;
                self.desk.late(s);
                self.strikes[s] += 1;
                if self.strikes[s] == STRIKES {
                    self.good[s] = 0;
                    self.desk.leave_out(s, true);
                }
            }
        }
        let frames = b.frames as usize;
        self.io.begin(frames);
        self.io.gather(&self.arena, &self.graph, self.slot, self.cycle);
        let took = sys::now() - start;
        self.own.count(took, 0);
        Report { late, took }
    }
}
