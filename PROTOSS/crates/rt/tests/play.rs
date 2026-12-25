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
    (to, Edge { from, first: 0, to: 0, channels: 2, late: false })
}
fn events(from: u8, to: u8) -> (u8, Edge) {
    (to, Edge { from, first: 0, to: 0, channels: 0, late: false })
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
fn two_who_hear_each_other() {
    let (p, a, d) = arena("late");
    let quit = Arc::new(AtomicBool::new(false));
    // 1 says which period it is; 2 answers with what it heard; 1 hears that in the next period, at the same frame
    let heard = Arc::new(std::sync::Mutex::new(Vec::new()));
    let h2 = heard.clone();
    let t = [
        seat(&p, 1, &quit, move |b, io| {
            h2.lock().unwrap().push((b.sample / 128, io.events().iter().map(|e| (e.key as i64, e.frame)).collect::<Vec<_>>()));
            io.send(Event { frame: 5, key: (b.sample / 128) as u8, ..Event::default() });
        }),
        seat(&p, 2, &quit, |_, io| for e in io.events().to_vec() { io.send(e); }),
    ];
    let back = (1, Edge { late: true, ..events(2, 1).1 });
    d.play(&a, &Graph::new(Some(0), &[0, 1, 2], &[events(1, 2), back]).unwrap());
    let mut h = Host::take(Arena::open(&p).unwrap(), 0, 2).unwrap();
    (0..100i64).for_each(|n| assert_eq!(h.cycle(&free(n * 128)).late, 0));
    let l = heard.lock().unwrap();
    assert!(l[0].1.is_empty() && l.len() == 100 && l[1..].iter().all(|(n, e)| e[..] == [(n - 1, 5)]), "{l:?}");
    quit.store(true, Relaxed);
    t.into_iter().for_each(|t| t.join().unwrap());
    std::fs::remove_file(p).unwrap();
}

#[test]
fn a_note_is_not_lost_with_a_late_period() {
    let (p, a, d) = arena("missed");
    let quit = Arc::new(AtomicBool::new(false));
    // 1 sends a start and an end in every period, and is slow now and then; so is 2, who listens
    let heard = Arc::new(std::sync::Mutex::new(Vec::new()));
    let h2 = heard.clone();
    let note = |n: i64, what| Event { note: n as u32, what, ..Event::default() };
    let slow = |n: i64, every: i64, at: i64| if n % every == at { std::thread::sleep(Duration::from_millis(12)) };
    let t = [
        seat(&p, 1, &quit, move |b, io| {
            let n = b.sample / 128;
            io.send(note(n, What::On(1.0)));
            io.send(Event { frame: 100, ..note(n, What::Off(0.0)) });
            slow(n, 10, 3);
        }),
        seat(&p, 2, &quit, move |b, io| {
            h2.lock().unwrap().extend(io.events().iter().map(|e| (e.note, matches!(e.what, What::On(_)))));
            slow(b.sample / 128, 14, 5);
        }),
    ];
    d.play(&a, &Graph::new(Some(0), &[0, 1, 2], &[events(1, 2)]).unwrap());
    let mut h = Host::take(Arena::open(&p).unwrap(), 0, 2).unwrap();
    let mut late = 0;
    for n in 0..200i64 {
        // the last ones without haste, so that everything has arrived at the end
        let b = Block { sample: n * 128, ..if n < 190 { timed(8) } else { free(0) } };
        late += h.cycle(&b).late;
        std::thread::sleep(Duration::from_millis(if n < 190 { 1 } else { 15 }));
    }
    quit.store(true, Relaxed);
    t.into_iter().for_each(|t| t.join().unwrap());
    let l = heard.lock().unwrap();
    assert!(late >= 20, "{late}");
    // each once, in order, its start before its end. What 1 slept through it never sent.
    assert!(l.chunks(2).all(|c| c[0] == (c[1].0, true) && !c[1].1), "{l:?}");
    assert!(l.windows(2).all(|w| w[1].0 >= w[0].0) && l.len() as u64 == 2 * a.stats(1).count, "{} of {}: {l:?}", l.len(), 2 * a.stats(1).count);
    std::fs::remove_file(p).unwrap();
}

#[test]
fn who_oversleeps_the_first_period_still_hears_it() {
    let (p, a, d) = arena("first");
    let quit = Arc::new(AtomicBool::new(false));
    let heard = Arc::new(std::sync::Mutex::new(Vec::new()));
    let h2 = heard.clone();
    let one = seat(&p, 1, &quit, |b, io| { io.send(Event { note: b.cycle, what: What::On(1.0), ..Event::default() }); });
    // before 2 is wired in, 1 plays for nobody
    d.play(&a, &Graph::new(Some(0), &[0, 1], &[]).unwrap());
    let mut h = Host::take(Arena::open(&p).unwrap(), 0, 2).unwrap();
    (0..5i64).for_each(|n| { h.cycle(&free(n * 128)); });
    d.play(&a, &Graph::new(Some(0), &[0, 1, 2], &[events(1, 2)]).unwrap());
    (5..7i64).for_each(|n| { h.cycle(&Block { sample: n * 128, ..timed(10) }); });
    let two = seat(&p, 2, &quit, move |_, io| h2.lock().unwrap().extend(io.events().iter().map(|e| e.note)));
    (7..12i64).for_each(|n| { h.cycle(&free(n * 128)); });
    quit.store(true, Relaxed);
    [one, two].into_iter().for_each(|t| t.join().unwrap());
    assert_eq!(*heard.lock().unwrap(), (6..=12).collect::<Vec<u32>>());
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

#[test]
fn whoever_is_not_ready_says_so_for_that_period_only() {
    let (p, a, d) = arena("hold");
    let quit = Arc::new(AtomicBool::new(false));
    let t = [
        seat(&p, 1, &quit, |b, io| if b.sample / 128 % 3 == 1 { io.hold() }),
        seat(&p, 2, &quit, |b, io| if b.sample / 128 % 5 == 1 { io.hold() }),
    ];
    d.play(&a, &Graph::new(Some(0), &[0, 1, 2], &[audio(1, 0), audio(2, 0)]).unwrap());
    let mut h = Host::take(Arena::open(&p).unwrap(), 0, 2).unwrap();
    for n in 0..60i64 {
        assert_eq!(h.cycle(&free(n * 128)).holds, (n % 3 == 1) as u32 + (n % 5 == 1) as u32, "period {n}");
    }
    quit.store(true, Relaxed);
    t.into_iter().for_each(|t| t.join().unwrap());
    std::fs::remove_file(p).unwrap();
}
