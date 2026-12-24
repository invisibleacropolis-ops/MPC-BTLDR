//! The system calls the core needs, without a crate for them.
#![allow(unsafe_code)]

use std::ffi::{c_int, c_ulong};
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::process::CommandExt;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

/// One entry of `poll(2)`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Poll {
    fd: c_int,
    want: i16,
    got: i16,
}

extern "C" {
    fn poll(p: *mut Poll, n: c_ulong, ms: c_int) -> c_int;
    fn fcntl(fd: c_int, cmd: c_int, ...) -> c_int;
    fn waitpid(pid: c_int, status: *mut c_int, flags: c_int) -> c_int;
    fn kill(pid: c_int, sig: c_int) -> c_int;
    fn prctl(what: c_int, ...) -> c_int;
    fn signal(sig: c_int, f: usize) -> usize;
}

impl Poll {
    /// Wait until something can be read, or also until something can be written.
    pub fn new(fd: &impl AsRawFd, write: bool) -> Poll {
        Poll { fd: fd.as_raw_fd(), want: 1 | (write as i16) << 2, got: 0 }
    }
    /// Something can be read, or the other end is gone.
    pub fn readable(&self) -> bool {
        self.got & !4 != 0
    }
    /// There is room to write.
    pub fn writable(&self) -> bool {
        self.got & 4 != 0
    }
}

/// Sleep until one of them is ready, a signal comes, or the time is over.
pub fn wait(p: &mut [Poll], ms: i32) {
    // SAFETY: a slice of the C structure with its length.
    unsafe { poll(p.as_mut_ptr(), p.len() as c_ulong, ms) };
}

/// How a child ended, if it has.
pub fn ended(pid: i32) -> Option<String> {
    let mut s = 0;
    // SAFETY: `s` is valid; the pid is one of our children, so nobody else can have waited for it.
    match unsafe { waitpid(pid, &mut s, 1) } {
        0 => None,
        n if n == pid && s & 0x7f == 0 => Some(match s >> 8 & 0xff {
            0 => "ended".into(),
            101 => "panicked".into(),
            c => format!("ended with code {c}"),
        }),
        n if n == pid => Some(format!("killed by signal {}", s & 0x7f)),
        _ => Some("is gone".into()),
    }
}

/// End a child at once.
pub fn end(pid: i32) {
    if pid > 1 {
        // SAFETY: no pointers; a pid of ours that has not been waited for cannot belong to anyone else.
        unsafe { kill(pid, 9) };
    }
}

/// The child is to die with the core, however that happens, and not before: when the whole unit is told to stop, only the core
/// listens, and it lets the modules save first.
pub fn tie(c: &mut Command) -> &mut Command {
    // SAFETY: prctl and signal are safe to call between fork and exec.
    unsafe {
        c.pre_exec(|| {
            prctl(1, 9 as c_ulong);
            signal(15, 1);
            signal(2, 1);
            Ok(())
        })
    }
}

/// Whether a file stays open when another program takes the place of this one.
pub fn survive(fd: &impl AsRawFd, yes: bool) -> io::Result<()> {
    // SAFETY: F_SETFD with a flag, on an open descriptor.
    if unsafe { fcntl(fd.as_raw_fd(), 2, (!yes) as c_int) } < 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
}

/// A descriptor handed over by the core that was here before.
pub fn inherit(fd: RawFd) -> io::Result<OwnedFd> {
    // SAFETY: F_GETFD only looks. Then the descriptor is open, and by the hand-over file it is ours alone.
    if fd < 3 || unsafe { fcntl(fd, 1) } < 0 {
        return Err(io::Error::other(format!("descriptor {fd} did not come along")));
    }
    let f = unsafe { OwnedFd::from_raw_fd(fd) };
    survive(&f, false)?;
    Ok(f)
}

static ASKED: AtomicBool = AtomicBool::new(false);
extern "C" fn on_term(_: c_int) {
    ASKED.store(true, Relaxed);
}
/// From now on SIGTERM and SIGINT are only noted.
pub fn catch_term() {
    let f: extern "C" fn(c_int) = on_term;
    // SAFETY: the handler only stores to an atomic.
    unsafe {
        signal(15, f as usize);
        signal(2, f as usize);
    }
}
/// Whether one of them has come.
pub fn term() -> bool {
    ASKED.load(Relaxed)
}
