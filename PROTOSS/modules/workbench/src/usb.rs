//! The USB-C port as a network card (and a MIDI port) for the computer. No driver is needed on the computer: Windows 11,
//! Linux and macOS know this kind of network card (NCM).

use crate::sys;
use std::fs;
use std::net::{Ipv4Addr, UdpSocket};
use std::path::Path;

pub const UNIT: Ipv4Addr = Ipv4Addr::new(10, 77, 0, 1);
const COMPUTER: Ipv4Addr = Ipv4Addr::new(10, 77, 0, 2);
const MASK: Ipv4Addr = Ipv4Addr::new(255, 255, 255, 252);

/// Set the port up. `conf` is `/sys/kernel/config/usb_gadget`, `udc` is `/sys/class/udc`. Gives the name of the interface.
/// If it is there already (from the version of this module before), it is left as it is, so that the computer notices nothing.
pub fn build(conf: &Path, udc: &Path) -> Result<String, String> {
    let g = conf.join("protoss");
    let name = || fs::read_to_string(g.join("functions/ncm.usb0/ifname")).map(|s| s.trim().to_string()).map_err(|e| format!("the network function has no name: {e}"));
    if fs::read_to_string(g.join("UDC")).is_ok_and(|u| !u.trim().is_empty()) {
        return name();
    }
    let port = fs::read_dir(udc).ok().and_then(|l| l.flatten().next()).ok_or(format!("no USB device controller in {}", udc.display()))?.file_name();
    let put = |p: &str, v: &str| fs::write(g.join(p), v).map_err(|e| format!("{p}: {e}"));
    let dir = |p: &str| fs::create_dir_all(g.join(p)).map_err(|e| format!("{p}: {e}"));
    for d in ["strings/0x409", "configs/c.1/strings/0x409", "functions/ncm.usb0", "functions/midi.usb0"] {
        dir(d)?;
    }
    // the kernel's own numbers for a device with several functions
    for (p, v) in [("idVendor", "0x1d6b"), ("idProduct", "0x0104"), ("bcdDevice", "0x0100"), ("bcdUSB", "0x0200"), ("bDeviceClass", "0xEF"), ("bDeviceSubClass", "0x02"), ("bDeviceProtocol", "0x01"),
                   ("strings/0x409/manufacturer", "PROTOSS"), ("strings/0x409/product", "PROTOSS Workbench"), ("strings/0x409/serialnumber", "protoss-1"), ("configs/c.1/strings/0x409/configuration", "Workbench"),
                   ("configs/c.1/MaxPower", "250"),
                   // fixed addresses, so that the computer sees the same card each time
                   ("functions/ncm.usb0/dev_addr", "02:50:54:4f:53:01"), ("functions/ncm.usb0/host_addr", "02:50:54:4f:53:02")] {
        put(p, v)?;
    }
    let _ = put("functions/midi.usb0/id", "PROTOSS");
    // tells Windows which driver to take; the others ignore it
    for (p, v) in [("os_desc/use", "1"), ("os_desc/b_vendor_code", "0xcd"), ("os_desc/qw_sign", "MSFT100"), ("functions/ncm.usb0/os_desc/interface.ncm/compatible_id", "WINNCM")] {
        if let Err(e) = put(p, v) {
            eprintln!("usb: {e} (only Windows would have wanted it)");
        }
    }
    let link = |from: &str, to: &str| match std::os::unix::fs::symlink(g.join(from), g.join(to)) {
        Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => Err(format!("{to}: {e}")),
        _ => Ok(()),
    };
    link("functions/ncm.usb0", "configs/c.1/ncm.usb0")?;
    link("functions/midi.usb0", "configs/c.1/midi.usb0")?;
    let _ = link("configs/c.1", "os_desc/c.1");
    // only one can have the port
    for other in fs::read_dir(conf).into_iter().flatten().flatten().filter(|d| d.file_name() != "protoss") {
        if fs::read_to_string(other.path().join("UDC")).is_ok_and(|u| !u.trim().is_empty()) {
            println!("usb: {} lets go of the port", other.file_name().display());
            let _ = fs::write(other.path().join("UDC"), "\n");
        }
    }
    put("UDC", &port.to_string_lossy())?;
    name()
}

/// Address for the unit, and one for the computer.
pub fn network(name: &str) -> Result<(), String> {
    sys::address(name, UNIT, MASK).map_err(|e| format!("{name}: {e}"))?;
    let s = UdpSocket::bind("0.0.0.0:67").map_err(|e| format!("DHCP: {e}"))?;
    s.set_broadcast(true).and_then(|_| sys::only(&s, name)).map_err(|e| format!("DHCP: {e}"))?;
    std::thread::spawn(move || {
        let mut b = [0; 1500];
        while let Ok((n, _)) = s.recv_from(&mut b) {
            if let Some(r) = lease(&b[..n]) {
                let _ = s.send_to(&r, "255.255.255.255:68");
            }
        }
    });
    Ok(())
}

/// A DHCP server for exactly one computer: the answer to a message, if it needs one. No gateway and no name server are
/// offered, so the computer keeps using its other network for everything else.
fn lease(q: &[u8]) -> Option<Vec<u8>> {
    const COOKIE: [u8; 4] = [99, 130, 83, 99];
    if q.len() < 241 || q[0] != 1 || q[236..240] != COOKIE {
        return None;
    }
    let (mut i, mut kind, mut wants, mut server) = (240, 0, None, None);
    while i < q.len() && q[i] != 255 {
        if q[i] == 0 {
            i += 1;
            continue;
        }
        let v = q.get(i + 2..i + 2 + *q.get(i + 1)? as usize)?;
        match q[i] {
            53 => kind = *v.first()?,
            50 => wants = Some(v),
            54 => server = Some(v),
            _ => {}
        }
        i += 2 + v.len();
    }
    if server.is_some_and(|s| s != UNIT.octets()) {
        return None; // it is talking to another server
    }
    let wants = wants.or(Some(&q[12..16]).filter(|a| **a != [0; 4]));
    let answer = match kind {
        1 => 2,                                                          // discover: offer
        3 if wants.is_none_or(|w| w == COMPUTER.octets()) => 5, // request: yes
        3 => 6,                                                          // request for another address: no
        _ => return None,
    };
    let mut r = vec![0; 240];
    r[..4].copy_from_slice(&[2, 1, 6, 0]);
    r[4..8].copy_from_slice(&q[4..8]); // the number of the conversation
    r[10..12].copy_from_slice(&q[10..12]);
    r[28..44].copy_from_slice(&q[28..44]); // the computer's card
    r[236..].copy_from_slice(&COOKIE);
    r.extend([53, 1, answer, 54, 4]);
    r.extend(UNIT.octets());
    if answer != 6 {
        r[16..20].copy_from_slice(&COMPUTER.octets());
        r[20..24].copy_from_slice(&UNIT.octets());
        r.extend([51, 4, 0, 1, 81, 128, 1, 4]); // for a day; mask
        r.extend(MASK.octets());
    }
    r.push(255);
    r.resize(r.len().max(300), 0);
    Some(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(kind: u8, extra: &[u8]) -> Vec<u8> {
        let mut q = vec![0; 240];
        (q[0], q[1], q[2]) = (1, 1, 6);
        q[4..8].copy_from_slice(&[9, 8, 7, 6]);
        q[28..34].copy_from_slice(&[2, 80, 84, 79, 83, 2]);
        q[236..].copy_from_slice(&[99, 130, 83, 99]);
        q.extend([53, 1, kind]);
        q.extend(extra);
        q.push(255);
        q
    }

    #[test]
    fn one_computer_gets_one_address() {
        let o = lease(&ask(1, &[0, 0, 55, 2, 1, 3])).unwrap();
        assert_eq!((o[0], &o[4..8], &o[16..20], o[242], &o[28..34]), (2, &[9, 8, 7, 6][..], &[10, 77, 0, 2][..], 2, &[2, 80, 84, 79, 83, 2][..]));
        assert_eq!(lease(&ask(3, &[50, 4, 10, 77, 0, 2, 54, 4, 10, 77, 0, 1])).unwrap()[242], 5);
        assert_eq!(lease(&ask(3, &[50, 4, 192, 168, 1, 5])).unwrap()[242], 6);
        assert!(lease(&ask(3, &[54, 4, 192, 168, 1, 1])).is_none());
        // no gateway (3), no name server (6)
        let options: Vec<u8> = { let (mut i, mut l) = (240, vec![]); while o[i] != 255 { l.push(o[i]); i += 2 + o[i + 1] as usize; } l };
        assert_eq!(options, [53, 54, 51, 1]);
        // cut short anywhere, it must not fall over
        let q = ask(3, &[50, 4, 10, 77, 0, 2]);
        (0..q.len()).for_each(|n| drop(lease(&q[..n])));
    }

    #[test]
    fn the_port_is_set_up_once_and_taken_from_others() {
        let d = std::env::temp_dir().join(format!("wbusb-{}", std::process::id()));
        let (conf, udc) = (d.join("usb_gadget"), d.join("udc"));
        fs::create_dir_all(conf.join("akai")).unwrap();
        fs::create_dir_all(udc.join("fc000000.usb")).unwrap();
        fs::write(conf.join("akai/UDC"), "fc000000.usb\n").unwrap();
        assert!(build(&conf, &udc).unwrap_err().contains("no name")); // an ordinary folder makes no ifname by itself
        fs::write(conf.join("protoss/functions/ncm.usb0/ifname"), "usb0\n").unwrap();
        assert_eq!(build(&conf, &udc).unwrap(), "usb0");
        assert_eq!(fs::read_to_string(conf.join("akai/UDC")).unwrap(), "\n");
        assert_eq!(fs::read_to_string(conf.join("protoss/UDC")).unwrap(), "fc000000.usb");
        assert!(fs::symlink_metadata(conf.join("protoss/configs/c.1/ncm.usb0")).unwrap().is_symlink());
        fs::remove_dir_all(d).unwrap();
    }
}
