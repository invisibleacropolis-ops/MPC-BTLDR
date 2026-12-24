//! The system calls the real-time plane needs, without a crate for them.
#![allow(unsafe_code)]

use std::ffi::{c_int, c_long, c_void};
use std::io;
use std::sync::atomic::AtomicU32;

#[repr(C)]
struct Timespec {
    sec: i64,
    nsec: i64,
}
#[repr(C)]
struct SchedParam {
    priority: c_int,
}

extern "C" {
    fn syscall(n: c_long, ...) -> c_long;
    fn clock_gettime(clock: c_int, t: *mut Timespec) -> c_int;
    fn clock_nanosleep(clock: c_int, flags: c_int, t: *const Timespec, rest: *mut Timespec) -> c_int;
    fn sched_setaffinity(pid: c_int, size: usize, mask: *const u64) -> c_int;
    fn mlockall(flags: c_int) -> c_int;
    pub(crate) fn mmap(at: *mut c_void, len: usize, prot: c_int, flags: c_int, fd: c_int, off: i64) -> *mut c_void;
    pub(crate) fn munmap(at: *mut c_void, len: usize) -> c_int;
}

#[cfg(target_arch = "aarch64")]
const FUTEX: c_long = 98;
#[cfg(target_arch = "x86_64")]
const FUTEX: c_long = 202;
// The kernel is asked directly: in musl, which the unit's programs are built with, `sched_setscheduler` only says that it is
// not implemented.
#[cfg(target_arch = "aarch64")]
const SCHED_SETSCHEDULER: c_long = 119;
#[cfg(target_arch = "x86_64")]
const SCHED_SETSCHEDULER: c_long = 144;
const WAKE: c_int = 1;
const WAIT_BITSET: c_int = 9; // its time limit is a moment on CLOCK_MONOTONIC, not a duration
const MONOTONIC: c_int = 1;

fn spec(ns: i64) -> Timespec {
    Timespec { sec: ns.div_euclid(1_000_000_000), nsec: ns.rem_euclid(1_000_000_000) }
}

/// `CLOCK_MONOTONIC` in nanoseconds: the timer the device's clock stands on.
pub fn now() -> i64 {
    let mut t = Timespec { sec: 0, nsec: 0 };
    // SAFETY: `t` is a valid timespec. This clock always exists.
    unsafe { clock_gettime(MONOTONIC, &mut t) };
    t.sec * 1_000_000_000 + t.nsec
}

/// Sleep until a moment on [`now`]'s clock.
pub fn sleep_until(ns: i64) {
    // SAFETY: `t` outlives the call; no remainder is asked for. A signal ends it early, then it is called again.
    while now() < ns {
        unsafe { clock_nanosleep(MONOTONIC, 1, &spec(ns), std::ptr::null_mut()) };
    }
}

/// Sleep while `word` is `value`, until somebody wakes it or the moment `until` is reached. May also return for no reason.
/// Works between processes.
pub fn wait(word: &AtomicU32, value: u32, until: i64) {
    // SAFETY: the word is aligned and mapped as long as the reference lives; the kernel only reads it.
    unsafe { syscall(FUTEX, word.as_ptr(), WAIT_BITSET, value, &spec(until), std::ptr::null::<u32>(), u32::MAX) };
}

/// Wake whoever sleeps on `word`.
pub fn wake(word: &AtomicU32) {
    // SAFETY: as above; the kernel uses the address only as a name.
    unsafe { syscall(FUTEX, word.as_ptr(), WAKE, i32::MAX) };
}

fn check(r: c_int) -> io::Result<()> {
    if r == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

/// Run the calling thread before everything with a lower number (SCHED_FIFO, 1 to 99). Needs root.
pub fn set_fifo(priority: i32) -> io::Result<()> {
    // SAFETY: 0 is the calling thread; the parameter outlives the call.
    let p = SchedParam { priority: priority.clamp(1, 99) };
    check(unsafe { syscall(SCHED_SETSCHEDULER, 0 as c_int, 1 as c_int, &p) } as c_int)
}

/// Run the calling thread on these processors only.
pub fn pin(cpus: &[usize]) -> io::Result<()> {
    let mut mask = [0u64; 16];
    cpus.iter().filter(|c| **c < 1024).for_each(|c| mask[c / 64] |= 1 << (c % 64));
    // SAFETY: 0 is the calling thread; the mask is as long as the size says.
    check(unsafe { sched_setaffinity(0, size_of_val(&mask), mask.as_ptr()) })
}

/// Keep all memory of this process in RAM, now and later.
pub fn lock_memory() -> io::Result<()> {
    // SAFETY: no pointers.
    check(unsafe { mlockall(3) })
}

/// Tiny numbers count as zero, so that a fading sound does not get dearer to compute. For the calling thread.
pub fn flush_to_zero() {
    #[cfg(target_arch = "aarch64")]
    // SAFETY: only sets bit 24 (FZ) of this thread's floating-point control register.
    unsafe {
        let mut v: u64;
        core::arch::asm!("mrs {}, fpcr", out(reg) v);
        v |= 1 << 24;
        core::arch::asm!("msr fpcr, {}", in(reg) v);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Granted or not depends on who runs the test. But the kernel has to have understood the question.
    #[test]
    fn real_time_priority_reaches_the_kernel() {
        std::thread::spawn(|| {
            if let Err(e) = set_fifo(1) {
                assert_eq!(e.raw_os_error(), Some(1), "{e}"); // EPERM
            }
            pin(&[0]).unwrap();
        })
        .join()
        .unwrap();
    }
}
