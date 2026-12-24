//! The few system calls that the standard library does not offer.

use std::ffi::{c_int, c_ulong, c_void};
use std::io;
use std::net::{Ipv4Addr, UdpSocket};
use std::os::fd::AsRawFd;

unsafe extern "C" {
    fn kill(pid: c_int, sig: c_int) -> c_int;
    fn ioctl(fd: c_int, req: c_ulong, ...) -> c_int;
    fn setsockopt(fd: c_int, level: c_int, name: c_int, val: *const c_void, len: u32) -> c_int;
}

fn ok(r: c_int) -> io::Result<()> {
    if r < 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
}

/// End a whole process group.
pub fn kill_group(pid: u32) {
    if pid > 1 {
        // SAFETY: no memory is involved. The group is one this module has made.
        unsafe { kill(-(pid as c_int), 9) };
    }
}

fn request(name: &str) -> [u8; 40] {
    let mut r = [0; 40]; // struct ifreq
    r[..name.len().min(15)].copy_from_slice(&name.as_bytes()[..name.len().min(15)]);
    r
}

/// Give a network interface its address, and switch it on.
pub fn address(name: &str, ip: Ipv4Addr, mask: Ipv4Addr) -> io::Result<()> {
    let s = UdpSocket::bind("0.0.0.0:0")?;
    let set = |what: c_ulong, a: Ipv4Addr| {
        let mut r = request(name);
        r[16..18].copy_from_slice(&2u16.to_ne_bytes()); // AF_INET
        r[20..24].copy_from_slice(&a.octets());
        // SAFETY: `r` is as large as the ifreq the kernel reads and writes.
        ok(unsafe { ioctl(s.as_raw_fd(), what, r.as_mut_ptr()) })
    };
    set(0x8916, ip)?; // SIOCSIFADDR
    set(0x891c, mask)?; // SIOCSIFNETMASK
    let mut r = request(name);
    // SAFETY: as above.
    ok(unsafe { ioctl(s.as_raw_fd(), 0x8913, r.as_mut_ptr()) })?; // SIOCGIFFLAGS
    r[16] |= 1; // IFF_UP
    // SAFETY: as above.
    ok(unsafe { ioctl(s.as_raw_fd(), 0x8914, r.as_mut_ptr()) }) // SIOCSIFFLAGS
}

/// Let a socket use only this interface.
pub fn only(s: &UdpSocket, name: &str) -> io::Result<()> {
    // SAFETY: the pointer and the length describe `name`.
    ok(unsafe { setsockopt(s.as_raw_fd(), 1, 25, name.as_ptr().cast(), name.len() as u32) }) // SOL_SOCKET, SO_BINDTODEVICE
}
