//! The door for the computer. Whoever has the token gets a line of their own to the core, and nothing more is done here: the
//! core sees them as it sees anybody else, answers them, and writes down what they ask.

use base::proto::{self, Fault, Lines};
use base::{obj, Value};
use std::io::{self, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::*};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const GUESTS: usize = 16;

pub struct Gate {
    pub at: SocketAddr,
    open: Arc<AtomicBool>,
    pub guests: Arc<AtomicUsize>,
    lines: Arc<Mutex<Vec<TcpStream>>>,
}

impl Gate {
    pub fn open(at: &str, token: String, bus: PathBuf) -> io::Result<Gate> {
        let l = TcpListener::bind(at)?;
        let g = Gate { at: l.local_addr()?, open: Arc::new(AtomicBool::new(true)), guests: Arc::default(), lines: Arc::default() };
        let (open, guests, lines) = (g.open.clone(), g.guests.clone(), g.lines.clone());
        std::thread::spawn(move || {
            for s in l.incoming() {
                if !open.load(SeqCst) {
                    return;
                }
                let Ok(s) = s else {
                    std::thread::sleep(Duration::from_millis(50));
                    continue;
                };
                if guests.load(SeqCst) >= GUESTS {
                    continue;
                }
                guests.fetch_add(1, SeqCst);
                if let Ok(s) = s.try_clone() {
                    lines.lock().unwrap().push(s);
                }
                let (guests, lines, token, bus) = (guests.clone(), lines.clone(), token.clone(), bus.clone());
                std::thread::spawn(move || {
                    let who = s.peer_addr();
                    if let Err(e) = serve(&s, &token, &bus) {
                        println!("{}: {e}", who.as_ref().map_or("someone".into(), |w| w.to_string()));
                    }
                    let _ = s.shutdown(Shutdown::Both);
                    if let Ok(who) = who {
                        lines.lock().unwrap().retain(|l| l.peer_addr().is_ok_and(|p| p != who));
                    }
                    guests.fetch_sub(1, SeqCst);
                });
            }
        });
        Ok(g)
    }

    pub fn close(&self) {
        self.open.store(false, SeqCst);
        let _ = TcpStream::connect_timeout(&self.at, Duration::from_millis(200)); // so that it looks up
        self.lines.lock().unwrap().drain(..).for_each(|l| drop(l.shutdown(Shutdown::Both)));
    }
}

/// Takes as long for a wrong token as for a right one.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (a, b)| d | (a ^ b)) == 0
}

fn serve(s: &TcpStream, token: &str, bus: &PathBuf) -> io::Result<()> {
    let (mut read, mut write) = (s.try_clone()?, s.try_clone()?);
    s.set_nodelay(true)?;
    s.set_read_timeout(Some(Duration::from_secs(5)))?;
    let (mut lines, mut b) = (Lines::default(), [0; 4096]);
    let first = loop {
        let n = read.read(&mut b)?;
        if n == 0 || !lines.add(&b[..n]) || lines.rest().len() > 64 << 10 {
            return Ok(());
        }
        if let Some(l) = lines.next_line() {
            break base::parse(&l).unwrap_or(Value::Null);
        }
    };
    let mut say = |r: Result<Value, Fault>| write.write_all((proto::answer(first.at("id"), &r).to_string() + "\n").as_bytes());
    if first.at("cmd").text() != "auth" || !same(first.at("args").at("token").text(), token) {
        std::thread::sleep(Duration::from_millis(500));
        say(Err(Fault::new("Denied", "first say {\"id\":1,\"cmd\":\"auth\",\"args\":{\"token\":\"...\"}} with the token from the unit; see 'wb pair'")))?;
        return Err(io::Error::other("came without the right token"));
    }
    let mut core = UnixStream::connect(bus)?;
    say(Ok(obj! { "workbench" => env!("CARGO_PKG_VERSION") }))?;
    s.set_read_timeout(None)?;
    let name = first.at("args").at("client").str().unwrap_or("wb");
    core.write_all((proto::request(0, "core.hello", &obj! { "client" => format!("{name}@{}", s.peer_addr()?.ip()) }).to_string() + "\n").as_bytes())?;
    core.write_all(lines.rest())?; // what came along with the token
    let (mut from, mut to) = (core.try_clone()?, s.try_clone()?);
    let back = std::thread::spawn(move || {
        let _ = io::copy(&mut from, &mut to);
        let _ = to.shutdown(Shutdown::Both);
    });
    let _ = io::copy(&mut read, &mut core);
    let _ = core.shutdown(Shutdown::Both);
    let _ = back.join();
    Ok(())
}
