//! Playing: the host's side of a period, and a module's.

use crate::arena::{Arena, Block, Desk2, Slot, SLOTS};
use crate::event::{Event, What};
use crate::graph::Graph;
use crate::{sys, CHANNELS, EVENTS, FRAMES, KEPT, PARDON, STRIKES};
use std::collections::VecDeque;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering::*};

/// A note that begins so many periods late does not begin any more.
const STALE: u32 = 8;
/// Everything else (above all the end of a note) is kept so long.
const OLD: u32 = 64;

/// What a module hears and says in one period. Ordinary memory of its own; it is copied from and to the arena.
pub struct Io {
    ain: Vec<Vec<f32>>,
    aout: Vec<Vec<f32>>,
    ein: Vec<Event>,
    eout: Vec<Event>,
    lost: u32,
    hold: bool,
    frames: usize,
    used: usize,
    /// The last period whose events were heard, of every slot; for ports that hear the same period, and for those that hear the one before.
    heard: Option<[[u32; SLOTS]; 2]>,
    /// What was sent in the last periods.
    kept: VecDeque<(u32, Event)>,
}

impl Io {
    /// `outs` audio channels are written.
    pub fn new(outs: usize) -> Io {
        let ch = |n| (0..n).map(|_| vec![0.0; FRAMES]).collect();
        Io { ain: ch(CHANNELS), aout: ch(CHANNELS), ein: Vec::with_capacity(4 * EVENTS), eout: Vec::with_capacity(EVENTS), lost: 0, hold: false, frames: 0, used: outs.min(CHANNELS),
             heard: None, kept: VecDeque::with_capacity(KEPT) }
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

    /// The song must not start here yet: something that has to be there with its first sample is still being fetched. Said anew in every period while
    /// it is so. Whoever keeps the transport waits, but not for ever; a song that runs already is not stopped by it.
    pub fn hold(&mut self) {
        self.hold = true;
    }

    /// Get ready to write a period of this length.
    pub fn begin(&mut self, frames: usize) {
        self.frames = frames.min(FRAMES);
        self.eout.clear();
        (self.lost, self.hold) = (0, false);
        for a in &mut self.aout[..self.used] {
            a[..self.frames].fill(0.0);
        }
    }

    fn gather(&mut self, a: &Arena, g: &Graph, slot: usize, b: &Block) {
        let cycle = b.cycle;
        self.ain.iter_mut().for_each(|c| c[..self.frames].fill(0.0));
        self.ein.clear();
        let now = [cycle, cycle.wrapping_sub(1)];
        // who has just come hears what is sent since it was wired in, also if it slept through its first period
        let before = *self.heard.get_or_insert([0, 1].map(|late| [b.since.wrapping_sub(1 + late); SLOTS]));
        // Sound that comes too late is silence, but a note must not get lost, and still less the end of one: what a listener missed comes first
        // in the next period it hears. Those it is not wired to do not interest it.
        let mut after = now.map(|c| [c; SLOTS]);
        for e in g.edges[slot].iter().filter(|e| e.channels == 0) {
            let (late, from) = (e.late as usize, e.from as usize % SLOTS);
            let (want, last) = (now[late], before[late][from]);
            if a.done(from).load(Acquire) != want {
                after[late][from] = last;
                continue;
            }
            if last == want.wrapping_sub(1) {
                continue;
            }
            for (c, mut ev) in a.kept(from).filter(|(c, ev)| ev.port == e.first && (c.wrapping_sub(last) as i32) > 0 && (want.wrapping_sub(*c) as i32) > 0) {
                if self.ein.len() < self.ein.capacity() && !(want.wrapping_sub(c) > STALE && matches!(ev.what, What::On(_))) {
                    (ev.frame, ev.port) = (0, e.to);
                    self.ein.push(ev);
                }
            }
        }
        self.heard = Some(after);
        let missed = self.ein.len();
        for e in &g.edges[slot] {
            // someone who is not done in time is silent; for events that is decided above, once
            let on_time = if e.channels == 0 { after[e.late as usize][e.from as usize % SLOTS] == now[e.late as usize] } else { a.done(e.from as usize).load(Acquire) == now[e.late as usize] };
            if !on_time {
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
        for i in missed + 1..self.ein.len() {
            let mut k = i;
            while k > missed && self.ein[k - 1].order() > self.ein[k].order() {
                self.ein.swap(k - 1, k);
                k -= 1;
            }
        }
    }

    fn give(&mut self, s: &Slot, cycle: u32) {
        self.aout[..self.used].iter().enumerate().for_each(|(c, a)| s.audio(c, &a[..self.frames]));
        s.events(&self.eout, self.lost);
        s.hold(self.hold);
        let age = |c: u32| cycle.wrapping_sub(c);
        while self.kept.front().is_some_and(|k| age(k.0) > OLD) {
            self.kept.pop_front();
        }
        s.kept(self.kept.iter());
        for e in &self.eout {
            if self.kept.len() == KEPT {
                self.kept.pop_front();
            }
            self.kept.push_back((cycle, *e));
        }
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
            self.io.gather(&self.arena, &self.graph, self.slot, &b);
            node.play(&b, &mut self.io);
            self.io.give(&self.own, cycle);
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
    /// Modules that are not ready for the song to start ([`Io::hold`]).
    pub holds: u32,
    /// Time from start to end, ns.
    pub took: i64,
}

/// The host's side: called once a period by whoever owns the audio device.
pub struct Host {
    pub(crate) arena: Arena,
    pub(crate) desk: Desk2,
    pub(crate) slot: usize,
    pub(crate) own: Slot,
    /// What the device brings in goes into its outputs before [`Host::cycle`]; what is to be heard is in its inputs after it.
    pub io: Io,
    pub(crate) graph: Graph,
    playing: u32,
    since: u32,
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
        Ok(Host { desk: Desk2::new(&arena)?, own: Slot::new(&arena, slot)?, slot, io: Io::new(outs), graph, playing: u32::MAX, since: 0, cycle, strikes: [0; SLOTS], good: [0; SLOTS], arena })
    }

    /// Play a period. `b` says when it is; its `deadline` is when the last one has to be done.
    pub fn cycle(&mut self, b: &Block) -> Report {
        let start = sys::now();
        self.cycle = self.cycle.wrapping_add(1);
        let next = self.arena.next_graph();
        if next != self.playing {
            self.arena.fill_graph(next, &mut self.graph, None);
            (self.playing, self.since) = (next, self.cycle);
        }
        let b = Block { cycle: self.cycle, graph: next, since: self.since, frames: b.frames.min(FRAMES as u32), ..*b };
        self.io.give(&self.own, self.cycle);
        self.desk.block(&b);
        self.own.done(self.cycle);
        let (mut late, mut holds) = (0, 0);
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
                    holds += self.arena.holds(s) as u32;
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
        self.io.gather(&self.arena, &self.graph, self.slot, &b);
        let took = sys::now() - start;
        self.own.count(took, 0);
        Report { late, holds, took }
    }
}
