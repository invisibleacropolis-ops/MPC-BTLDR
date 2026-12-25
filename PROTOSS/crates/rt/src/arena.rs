//! The shared memory: where everything is, and who may write it.
//!
//! | Region | Written by | Holds |
//! |---|---|---|
//! | Host, 64 KB | the host | the period being played, the wake-up word of each slot, who was late |
//! | Graphs, 64 KB | the core | three graphs; one is played, one may be about to be, one is free to write |
//! | Clock, 64 KB | the keeper of the device's clock | reserved for MPC-SEQ's `SharedClock` (contract `clock`) |
//! | Slots, 64 of 64 KB | the module that has the slot | "done" word, statistics, its audio and its events; a driver's: when its period was due, and what came in |
//!
//! Every module maps all of it for reading and only its own slot for writing, so a stray write cannot reach another module.
#![allow(unsafe_code)]

use crate::beat::Beat;
use crate::driver::Tick;
use crate::event::Event;
use crate::graph::{Graph, GRAPH_WORDS};
use crate::sys;
use crate::{CHANNELS, EVENTS, FRAMES, KEPT};
use std::fs::File;
use std::io;
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::sync::atomic::{fence, AtomicU32, AtomicU64, Ordering::*};

/// Modules with a real-time part at the same time, both versions of one that is being replaced included.
pub const SLOTS: usize = 64;

const REGION: usize = 64 << 10; // a multiple of every page size in use (4, 16 and 64 KB)
const GRAPHS: usize = REGION;
const CLOCK: usize = 2 * REGION;
const SLOT0: usize = 3 * REGION;
const SIZE: usize = SLOT0 + SLOTS * REGION;
const MAGIC: u64 = u64::from_le_bytes(*b"PROTOSS\x01");

// in the host's region
const GO: usize = 1024;
const LATE: usize = 2048;
const LEFT_OUT: usize = 3072;
const ANSWER: usize = 3584; // to which period of the driver, whether there is something to hear, and the host's slot
// in the graphs' region
const NEXT: usize = 0;
const GRAPH0: usize = 4096;
const GRAPH_SIZE: usize = 16 << 10;
// in a slot
const DONE: usize = 0;
const EV_COUNT: usize = 4;
const EV_LOST: usize = 8;
const KEPT_COUNT: usize = 12;
const HOLD: usize = 16; // it cannot start here yet
const STATS: usize = 64;
const HIST: usize = 128;
const TICK: usize = 1024; // a driver's: number, frames, device, latencies; time and position
/// The host's slot: what is to be heard is in these channels, for the driver.
pub(crate) const MIXED: usize = 2;
const AUDIO: usize = 4096;
const EVS: usize = AUDIO + CHANNELS * FRAMES * 4;
const KEPT_EVS: usize = EVS + EVENTS * 32;
const _: () = assert!(KEPT_EVS + KEPT * 32 <= REGION && GRAPH0 + 3 * GRAPH_SIZE <= REGION && GRAPH_WORDS * 4 <= GRAPH_SIZE);

/// Time classes in the statistics: class *n* holds times up to 2^(n/2) µs or so.
pub const CLASSES: usize = 32;

/// A mapped piece of the arena. All access goes through atomics at checked places.
pub struct Map {
    at: *mut u8,
    len: usize,
}
// SAFETY: the memory is shared between processes anyway, and only reached through atomics.
unsafe impl Send for Map {}
unsafe impl Sync for Map {}

impl Map {
    fn new(f: &File, off: usize, len: usize, write: bool) -> io::Result<Map> {
        // SAFETY: a new shared mapping of an open file; the length and offset are multiples of the page size.
        let at = unsafe { sys::mmap(std::ptr::null_mut(), len, 1 | (write as i32) << 1, 1, f.as_raw_fd(), off as i64) };
        if at as isize == -1 { Err(io::Error::last_os_error()) } else { Ok(Map { at: at.cast(), len }) }
    }
    fn w32(&self, off: usize) -> &AtomicU32 {
        assert!(off + 4 <= self.len && off.is_multiple_of(4));
        // SAFETY: inside the mapping, aligned, and never reached in any other way than as an atomic.
        unsafe { AtomicU32::from_ptr(self.at.add(off).cast()) }
    }
    fn w64(&self, off: usize) -> &AtomicU64 {
        assert!(off + 8 <= self.len && off.is_multiple_of(8));
        // SAFETY: as above.
        unsafe { AtomicU64::from_ptr(self.at.add(off).cast()) }
    }
    fn words(&self, off: usize, n: usize) -> &[AtomicU32] {
        assert!(off + 4 * n <= self.len && off.is_multiple_of(4));
        // SAFETY: as above, for `n` words.
        unsafe { std::slice::from_raw_parts(self.at.add(off).cast(), n) }
    }
}
impl Drop for Map {
    fn drop(&mut self) {
        // SAFETY: mapped in `new`, and no reference into it outlives `self`.
        unsafe { sys::munmap(self.at.cast(), self.len) };
    }
}

/// The period being played.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Block {
    /// Counts periods, wraps around.
    pub cycle: u32,
    /// Length.
    pub frames: u32,
    /// Samples a second.
    pub rate: u32,
    /// Device time of its first sample.
    pub sample: i64,
    /// When that sample is due on [`sys::now`]'s clock.
    pub time: i64,
    /// When everybody has to be done.
    pub deadline: i64,
    /// The device's beat.
    pub beat: Beat,
    /// Not in real time: as fast as it goes, nobody is ever late.
    pub free: bool,
    /// Which of the three graphs is played. The host fills it in.
    pub graph: u32,
    /// The period it is played since (set by the host's side).
    pub since: u32,
}

/// How a slot has been doing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SlotStats {
    /// Periods worked through.
    pub count: u64,
    /// Longest time for one, ns.
    pub worst: u64,
    /// All together, ns.
    pub sum: u64,
    /// Longest time from being woken to running, ns.
    pub wake_worst: u64,
    /// All together, ns.
    pub wake_sum: u64,
    /// Periods it was late for.
    pub late: u64,
    /// The host does not wait for it at present.
    pub left_out: bool,
    /// Events that did not fit.
    pub lost: u32,
    /// How often its time fell into each class ([`class_top`]).
    pub classes: Vec<u32>,
}

/// The upper end of a time class, ns.
pub fn class_top(n: usize) -> u64 {
    (500.0 * 2f64.powf(n as f64 / 2.0)) as u64
}
fn class(ns: u64) -> usize {
    (0..CLASSES - 1).find(|n| ns <= class_top(*n)).unwrap_or(CLASSES - 1)
}

impl SlotStats {
    /// A time that this share of the periods stayed under (0.999), as precisely as the classes allow.
    pub fn quantile(&self, q: f64) -> u64 {
        let all: u64 = self.classes.iter().map(|c| *c as u64).sum();
        let (mut n, want) = (0, (all as f64 * q).ceil() as u64);
        for (i, c) in self.classes.iter().enumerate() {
            n += *c as u64;
            if n >= want && all > 0 {
                return class_top(i).min(self.worst);
            }
        }
        0
    }
}

/// The arena, for reading.
pub struct Arena {
    all: Map,
    file: File,
    /// Where it is.
    pub path: PathBuf,
}

impl Arena {
    /// Make a new one (the core does, once).
    pub fn create(path: &Path) -> io::Result<Arena> {
        let f = File::options().read(true).write(true).create(true).truncate(true).open(path)?;
        f.set_len(SIZE as u64)?;
        Map::new(&f, 0, REGION, true)?.w64(0).store(MAGIC, Release);
        Arena::open(path)
    }

    /// Open the one there is.
    pub fn open(path: &Path) -> io::Result<Arena> {
        let file = File::options().read(true).write(true).open(path)?;
        if file.metadata()?.len() != SIZE as u64 {
            return Err(io::Error::other("the arena has another layout"));
        }
        let all = Map::new(&file, 0, SIZE, false)?;
        if all.w64(0).load(Acquire) != MAGIC {
            return Err(io::Error::other("the arena has another layout"));
        }
        // touch every page now, not in the first period
        (0..SIZE).step_by(4096).for_each(|o| {
            all.w32(o).load(Relaxed);
        });
        Ok(Arena { all, file, path: path.into() })
    }

    pub(crate) fn go(&self, slot: usize) -> &AtomicU32 {
        self.all.w32(GO + 4 * slot)
    }
    pub(crate) fn done(&self, slot: usize) -> &AtomicU32 {
        self.all.w32(SLOT0 + slot * REGION + DONE)
    }

    /// The period being played.
    pub fn block(&self) -> Block {
        let (w, q) = (|i: usize| self.all.w32(64 + 4 * i).load(Relaxed), |i: usize| self.all.w64(128 + 8 * i).load(Relaxed) as i64);
        Block { cycle: w(0), frames: w(1).min(FRAMES as u32), rate: w(2), free: w(3) != 0, graph: w(4).min(2), since: w(8), sample: q(0), time: q(1), deadline: q(2),
                beat: Beat { sample: q(3), tick: q(4), bpm: (w(5), w(6)), playing: w(7) != 0 } }
    }

    pub(crate) fn fill_graph(&self, n: u32, g: &mut Graph, only: Option<usize>) {
        g.fill(self.all.words(GRAPHS + GRAPH0 + n.min(2) as usize * GRAPH_SIZE, GRAPH_WORDS), only);
    }
    pub(crate) fn next_graph(&self) -> u32 {
        self.all.w32(GRAPHS + NEXT).load(Acquire).min(2)
    }

    /// In its last period it was not ready to start where the song stands.
    pub(crate) fn holds(&self, slot: usize) -> bool {
        self.all.w32(SLOT0 + slot * REGION + HOLD).load(Relaxed) != 0
    }

    pub(crate) fn ticks(&self, slot: usize) -> &AtomicU32 {
        self.all.w32(SLOT0 + slot * REGION + TICK)
    }
    /// What the driver in a slot wants, and the number of it. Even numbers are whole; an odd one is being written.
    pub(crate) fn tick(&self, slot: usize) -> Tick {
        let base = SLOT0 + slot * REGION + TICK;
        let (w, q) = (|i: usize| self.all.w32(base + 4 * i).load(Relaxed), |i: usize| self.all.w64(base + 32 + 8 * i).load(Relaxed) as i64);
        Tick { frames: w(1).min(FRAMES as u32), device: w(2) as u8, playback: w(3), capture: w(4), wake: q(0), position: q(1) }
    }
    pub(crate) fn answer(&self) -> &AtomicU32 {
        self.all.w32(ANSWER)
    }
    /// Whether there is something to hear, and in whose slot.
    pub(crate) fn answered(&self) -> (bool, usize) {
        (self.all.w32(ANSWER + 4).load(Relaxed) != 0, self.all.w32(ANSWER + 8).load(Relaxed) as usize % SLOTS)
    }

    /// Add the audio of a slot's channel to `to`.
    pub(crate) fn mix(&self, slot: usize, channel: usize, to: &mut [f32]) {
        let from = self.all.words(SLOT0 + slot * REGION + AUDIO + channel * FRAMES * 4, to.len().min(FRAMES));
        to.iter_mut().zip(from).for_each(|(t, f)| *t += f32::from_bits(f.load(Relaxed)));
    }

    /// The events a slot has sent.
    pub(crate) fn events(&self, slot: usize) -> impl Iterator<Item = Event> + '_ {
        let base = SLOT0 + slot * REGION;
        let n = self.all.w32(base + EV_COUNT).load(Relaxed).min(EVENTS as u32) as usize;
        self.all.words(base + EVS, n * 8).chunks_exact(8).map(|w| Event::unpack(std::array::from_fn(|i| w[i].load(Relaxed))))
    }

    /// What a slot sent in the periods before, oldest first, and in which.
    pub(crate) fn kept(&self, slot: usize) -> impl Iterator<Item = (u32, Event)> + '_ {
        let base = SLOT0 + slot * REGION;
        let n = self.all.w32(base + KEPT_COUNT).load(Relaxed).min(KEPT as u32) as usize;
        self.all.words(base + KEPT_EVS, n * 8).chunks_exact(8).map(|w| (w[7].load(Relaxed), Event::unpack(std::array::from_fn(|i| w[i].load(Relaxed)))))
    }

    /// How a slot has been doing.
    pub fn stats(&self, slot: usize) -> SlotStats {
        let (base, slot) = (SLOT0 + slot.min(SLOTS - 1) * REGION, slot.min(SLOTS - 1));
        let q = |i: usize| self.all.w64(base + STATS + 8 * i).load(Relaxed);
        SlotStats { count: q(0), worst: q(1), sum: q(2), wake_worst: q(3), wake_sum: q(4), late: self.all.w32(LATE + 4 * slot).load(Relaxed) as u64,
                    left_out: self.all.w32(LEFT_OUT + 4 * slot).load(Relaxed) != 0, lost: self.all.w32(base + EV_LOST).load(Relaxed),
                    classes: self.all.words(base + HIST, CLASSES).iter().map(|c| c.load(Relaxed)).collect() }
    }
}

/// The core's side: writes graphs, and hands out empty slots.
pub struct Desk(Map, File);

impl Desk {
    /// On the arena.
    pub fn new(a: &Arena) -> io::Result<Desk> {
        Ok(Desk(Map::new(&a.file, GRAPHS, REGION, true)?, a.file.try_clone()?))
    }

    /// Play this graph from the next period on. Never waits: of the three places, one is neither played nor next.
    pub fn play(&self, a: &Arena, g: &Graph) {
        let (now, next) = (a.block().graph, a.next_graph());
        let free = (0..3).find(|n| *n != now && *n != next).unwrap_or(0);
        g.pack(self.0.words(GRAPH0 + free as usize * GRAPH_SIZE, GRAPH_WORDS));
        self.0.w32(NEXT).store(free, Release);
    }

    /// Forget what the last module left in a slot.
    pub fn clear(&self, slot: usize) -> io::Result<()> {
        let s = Map::new(&self.1, SLOT0 + slot * REGION, REGION, true)?;
        s.words(0, REGION / 4).iter().for_each(|w| w.store(0, Relaxed));
        let h = Map::new(&self.1, 0, REGION, true)?;
        h.w32(LATE + 4 * slot).store(0, Relaxed);
        h.w32(LEFT_OUT + 4 * slot).store(0, Relaxed);
        Ok(())
    }

    /// Start counting anew in every slot.
    pub fn reset_stats(&self) -> io::Result<()> {
        for s in 0..SLOTS {
            let m = Map::new(&self.1, SLOT0 + s * REGION, REGION, true)?;
            m.words(STATS, (HIST - STATS) / 4 + CLASSES).iter().for_each(|w| w.store(0, Relaxed));
            m.w32(EV_LOST).store(0, Relaxed);
        }
        let h = Map::new(&self.1, 0, REGION, true)?;
        (0..SLOTS).for_each(|s| h.w32(LATE + 4 * s).store(0, Relaxed));
        Ok(())
    }
}

/// A module's own slot, for writing.
pub(crate) struct Slot(Map);

impl Slot {
    pub fn new(a: &Arena, slot: usize) -> io::Result<Slot> {
        if slot >= SLOTS {
            return Err(io::Error::other("no such slot"));
        }
        let m = Map::new(&a.file, SLOT0 + slot * REGION, REGION, true)?;
        // written once now, so that the first period does not have to fetch the pages
        (0..REGION).step_by(4096).for_each(|o| m.w32(o).store(m.w32(o).load(Relaxed), Relaxed));
        Ok(Slot(m))
    }
    pub fn audio(&self, channel: usize, from: &[f32]) {
        let to = self.0.words(AUDIO + channel * FRAMES * 4, from.len().min(FRAMES));
        to.iter().zip(from).for_each(|(t, f)| t.store(f.to_bits(), Relaxed));
    }
    pub fn tick(&self, n: u32, t: &Tick) {
        self.0.w32(TICK).store(n.wrapping_sub(1), Relaxed);
        fence(Release);
        [t.frames, t.device as u32, t.playback, t.capture].into_iter().enumerate().for_each(|(i, v)| self.0.w32(TICK + 4 * (i + 1)).store(v, Relaxed));
        [t.wake, t.position].into_iter().enumerate().for_each(|(i, v)| self.0.w64(TICK + 32 + 8 * i).store(v as u64, Relaxed));
        self.0.w32(TICK).store(n, Release);
        sys::wake(self.0.w32(TICK));
    }
    pub fn events(&self, evs: &[Event], lost: u32) {
        let n = evs.len().min(EVENTS);
        self.0.words(EVS, n * 8).chunks_exact(8).zip(evs).for_each(|(w, e)| w.iter().zip(e.pack()).for_each(|(w, v)| w.store(v, Relaxed)));
        self.0.w32(EV_COUNT).store(n as u32, Relaxed);
        if lost > 0 {
            self.0.w32(EV_LOST).fetch_add(lost, Relaxed);
        }
    }
    pub fn kept<'a>(&self, evs: impl Iterator<Item = &'a (u32, Event)>) {
        let mut n = 0;
        for (w, (cycle, e)) in self.0.words(KEPT_EVS, KEPT * 8).chunks_exact(8).zip(evs) {
            w.iter().zip(e.pack()).for_each(|(w, v)| w.store(v, Relaxed));
            w[7].store(*cycle, Relaxed);
            n += 1;
        }
        self.0.w32(KEPT_COUNT).store(n, Relaxed);
    }
    pub fn count(&self, took: i64, wake: i64) {
        let (t, w, q) = (took.max(0) as u64, wake.max(0) as u64, |i: usize| self.0.w64(STATS + 8 * i));
        q(0).fetch_add(1, Relaxed);
        q(1).fetch_max(t, Relaxed);
        q(2).fetch_add(t, Relaxed);
        q(3).fetch_max(w, Relaxed);
        q(4).fetch_add(w, Relaxed);
        self.0.w32(HIST + 4 * class(t)).fetch_add(1, Relaxed);
    }
    pub fn hold(&self, on: bool) {
        self.0.w32(HOLD).store(on as u32, Relaxed);
    }
    pub fn done(&self, cycle: u32) {
        self.0.w32(DONE).store(cycle, Release);
        sys::wake(self.0.w32(DONE));
    }
}

/// The host's region, for writing.
pub(crate) struct Desk2(Map);

impl Desk2 {
    pub fn new(a: &Arena) -> io::Result<Desk2> {
        Ok(Desk2(Map::new(&a.file, 0, REGION, true)?))
    }
    pub fn block(&self, b: &Block) {
        let (w, q) = (|i: usize, v: u32| self.0.w32(64 + 4 * i).store(v, Relaxed), |i: usize, v: i64| self.0.w64(128 + 8 * i).store(v as u64, Relaxed));
        [b.cycle, b.frames, b.rate, b.free as u32, b.graph, b.beat.bpm.0, b.beat.bpm.1, b.beat.playing as u32, b.since].into_iter().enumerate().for_each(|(i, v)| w(i, v));
        [b.sample, b.time, b.deadline, b.beat.sample, b.beat.tick].into_iter().enumerate().for_each(|(i, v)| q(i, v));
    }
    pub fn go(&self, slot: usize, cycle: u32) {
        self.0.w32(GO + 4 * slot).store(cycle, Release);
        sys::wake(self.0.w32(GO + 4 * slot));
    }
    pub fn answer(&self, n: u32, heard: bool, slot: usize) {
        self.0.w32(ANSWER + 4).store(heard as u32, Relaxed);
        self.0.w32(ANSWER + 8).store(slot as u32, Relaxed);
        self.0.w32(ANSWER).store(n, Release);
        sys::wake(self.0.w32(ANSWER));
    }
    pub fn late(&self, slot: usize) {
        self.0.w32(LATE + 4 * slot).fetch_add(1, Relaxed);
    }
    pub fn left_out(&self, slot: usize) -> bool {
        self.0.w32(LEFT_OUT + 4 * slot).load(Relaxed) != 0
    }
    pub fn leave_out(&self, slot: usize, out: bool) {
        self.0.w32(LEFT_OUT + 4 * slot).store(out as u32, Relaxed);
    }
}

/// Where the device's clock is published ([`Arena`]'s third region), for the module that keeps it: 64 KB, zero at first.
pub fn clock_page(a: &Arena, write: bool) -> io::Result<Map> {
    Map::new(&a.file, CLOCK, REGION, write)
}

impl Map {
    /// The words of a [`clock_page`].
    pub fn quads(&self) -> &[AtomicU64] {
        // SAFETY: the whole mapping, aligned, as atomics only.
        unsafe { std::slice::from_raw_parts(self.at.cast(), self.len / 8) }
    }
}
