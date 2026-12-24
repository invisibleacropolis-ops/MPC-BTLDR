//! From a module's ordinary threads to its audio thread: events, without either waiting.

use crate::event::Event;
use std::sync::atomic::{AtomicU32, Ordering::*};
use std::sync::{Arc, Mutex};

const ROOM: usize = 256;

/// A queue of events with one end in the audio thread.
#[derive(Clone)]
pub struct Post(Arc<Inner>);

struct Inner {
    write: Mutex<()>, // only among senders; the audio thread never touches it
    head: AtomicU32,
    tail: AtomicU32,
    cells: Vec<[AtomicU32; 8]>,
}

impl Default for Post {
    fn default() -> Self {
        let cells = (0..ROOM).map(|_| std::array::from_fn(|_| AtomicU32::new(0))).collect();
        Post(Arc::new(Inner { write: Mutex::new(()), head: AtomicU32::new(0), tail: AtomicU32::new(0), cells }))
    }
}

impl Post {
    /// Put one in. False: full, the audio thread is not taking any out.
    pub fn send(&self, e: &Event) -> bool {
        let i = &self.0;
        let _one = i.write.lock().unwrap_or_else(|e| e.into_inner());
        let h = i.head.load(Relaxed);
        if h.wrapping_sub(i.tail.load(Acquire)) as usize >= ROOM {
            return false;
        }
        i.cells[h as usize % ROOM].iter().zip(e.pack()).for_each(|(c, v)| c.store(v, Relaxed));
        i.head.store(h.wrapping_add(1), Release);
        true
    }
    /// Take one out. For one thread only.
    pub fn take(&self) -> Option<Event> {
        let i = &self.0;
        let t = i.tail.load(Relaxed);
        if t == i.head.load(Acquire) {
            return None;
        }
        let c = &i.cells[t as usize % ROOM];
        let e = Event::unpack(std::array::from_fn(|k| c[k].load(Relaxed)));
        i.tail.store(t.wrapping_add(1), Release);
        Some(e)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn in_order_and_none_lost() {
        let p = Post::default();
        let q = p.clone();
        let t = std::thread::spawn(move || {
            for n in 0..20_000 {
                while !q.send(&Event { note: n, ..Event::default() }) {
                    std::thread::yield_now();
                }
            }
        });
        for n in 0..20_000 {
            let e = loop {
                match p.take() {
                    Some(e) => break e,
                    None => std::thread::yield_now(),
                }
            };
            assert_eq!(e.note, n);
        }
        t.join().unwrap();
        assert!((0..ROOM).all(|_| p.send(&Event::default())) && !p.send(&Event::default()));
    }
}
