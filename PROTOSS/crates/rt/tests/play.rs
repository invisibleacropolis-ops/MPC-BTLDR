//! The graph at work, with threads in the place of processes: they share nothing but the arena.

use protoss_rt::arena::Desk;
use protoss_rt::*;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::*};
use std::sync::Arc;
use std::time::Duration;

fn arena(name: &str) -> (PathBuf, Arena, Desk) {
    let p = std::env::temp_dir().join(format!("protoss-arena-{name}-{}", std::process::id()));
    let a = Arena::create(&p).unwrap();
    let d = Desk::new(&a).unwrap();
    (p, a, d)
}

struct F<T: FnMut(&Block, &mut Io) + Send>(T);
impl<T: FnMut(&Block, &mut Io) + Send> Node for F<T> {
    fn play(&mut self, b: &Block, io: &mut Io) {
        (self.0)(b, io)
    }
}

fn seat(p: &Path, slot: usize, quit: &Arc<AtomicBool>, f: impl FnMut(&Block, &mut Io) + Send + 'static) -> std::thread::JoinHandle<()> {
    let (mut s, q) = (Seat::take(Arena::open(p).unwrap(), slot, 2).unwrap(), quit.clone());
    let t = std::thread::spawn(move || s.run(&mut F(f), &q));
    std::thread::sleep(Duration::from_millis(5));
    t
}

fn audio(from: u8, to: u8) -> (u8, Edge) {
    (to, Edge { from, first: 0, to: 0, channels: 2 })
}
fn events(from: u8, to: u8) -> (u8, Edge) {
    (to, Edge { from, first: 0, to: 0, channels: 0 })
}
fn free(sample: i64) -> Block {
    Block { frames: 128, rate: 44_100, sample, free: true, ..Block::default() }
}
fn timed(ms: i64) -> Block {
    let now = sys::now();
    Block { frames: 128, rate: 44_100, time: now, deadline: now + ms * 1_000_000, ..Block::default() }
}

#[test]
fn notes_and_audio_go_through_in_the_same_period() {
    let (p, a, d) = arena("through");
    let quit = Arc::new(AtomicBool::new(false));
    // 1 sends an event at frame 7; 2 turns it into a click; 3 doubles it; the host hears 3
    let t = [
        seat(&p, 1, &quit, |b, io| { io.send(Event { frame: 7 + (b.sample / 128 % 5) as u32, what: What::On(0.25), ..Event::default() }); }),
        seat(&p, 2, &quit, |_, io| for e in io.events().to_vec() { if let What::On(v) = e.what { io.output(0)[e.frame as usize] = v } }),
        seat(&p, 3, &quit, |_, io| { let x: Vec<f32> = io.input(0).iter().map(|v| v * 2.0).collect(); io.output(0).copy_from_slice(&x) }),
    ];
    d.play(&a, &Graph::new(Some(0), &[0, 1, 2, 3], &[events(1, 2), audio(2, 3), audio(3, 0)]).unwrap());
    let mut h = Host::take(Arena::open(&p).unwrap(), 0, 2).unwrap();
    for n in 0..500i64 {
        assert_eq!(h.cycle(&free(n * 128)).late, 0);
        let at = 7 + (n % 5) as usize;
        assert!(h.io.input(0).iter().enumerate().all(|(i, v)| *v == if i == at { 0.5 } else { 0.0 }), "period {n}");
    }
    assert_eq!(a.stats(2).count, 500);
    quit.store(true, Relaxed);
    t.into_iter().for_each(|t| t.join().unwrap());
    std::fs::remove_file(p).unwrap();
}

#[test]
fn a_new_version_takes_over_between_two_samples() {
    let (p, a, d) = arena("swap");
    let quit = Arc::new(AtomicBool::new(false));
    let ramp = |g: f32| move |b: &Block, io: &mut Io| for (i, o) in io.output(0).iter_mut().enumerate() { *o = g * (b.sample + i as i64) as f32 };
    let t = [seat(&p, 1, &quit, ramp(1.0)), seat(&p, 2, &quit, ramp(-1.0))];
    let play = |s: u8| d.play(&a, &Graph::new(Some(0), &[0, s], &[audio(s, 0)]).unwrap());
    play(1);
    let mut h = Host::take(Arena::open(&p).unwrap(), 0, 0).unwrap();
    for n in 0..200i64 {
        if n % 10 == 0 {
            play(1 + (n / 10 % 2) as u8);
        }
        h.cycle(&free(n * 128));
        let sign = if n / 10 % 2 == 0 { 1.0 } else { -1.0 };
        assert!(h.io.input(0).iter().enumerate().all(|(i, v)| *v == sign * (n * 128 + i as i64) as f32), "period {n}");
    }
    quit.store(true, Relaxed);
    t.into_iter().for_each(|t| t.join().unwrap());
    std::fs::remove_file(p).unwrap();
}

#[test]
fn who_hangs_is_silent_and_left_out_and_comes_back() {
    let (p, a, d) = arena("hang");
    let quit = Arc::new(AtomicBool::new(false));
    let stuck = Arc::new(AtomicU32::new(0));
    let s = stuck.clone();
    let t = [
        seat(&p, 1, &quit, |_, io| io.output(0).fill(1.0)),
        seat(&p, 2, &quit, move |_, io| {
            while s.load(Relaxed) == 1 {
                std::thread::sleep(Duration::from_millis(1));
            }
            io.output(0).fill(10.0)
        }),
    ];
    d.play(&a, &Graph::new(Some(0), &[0, 1, 2], &[audio(1, 0), audio(2, 0)]).unwrap());
    let mut h = Host::take(Arena::open(&p).unwrap(), 0, 0).unwrap();
    let mut heard = |ms| { let r = h.cycle(&timed(ms)); (h.io.input(0)[5], r) };
    assert_eq!(heard(500).0, 11.0);
    stuck.store(1, Relaxed);
    let lates: u32 = (0..20).map(|_| { let (v, r) = heard(20); assert_eq!(v, 1.0); r.late }).sum();
    assert_eq!(lates, STRIKES); // after that nobody waits for it
    assert!(a.stats(2).left_out && a.stats(2).late == STRIKES as u64);
    assert!(heard(1000).1.took < 200_000_000, "waited for one that is left out");
    stuck.store(0, Relaxed);
    std::thread::sleep(Duration::from_millis(20));
    // on a busy computer a period may be missed, and then the count begins again
    let from = std::time::Instant::now();
    while a.stats(2).left_out {
        assert!(from.elapsed() < Duration::from_secs(20), "never let back in");
        heard(500);
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(heard(500).0, 11.0);
    assert!(!a.stats(2).left_out);
    quit.store(true, Relaxed);
    t.into_iter().for_each(|t| t.join().unwrap());
    std::fs::remove_file(p).unwrap();
}
