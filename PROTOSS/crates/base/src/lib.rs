//! What everything in PROTOSS stands on. No dependencies, no `unsafe`.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod b64;
pub mod json;
pub mod proto;
pub mod sha256;
pub mod tar;

pub use json::{parse, Value};
pub use proto::Fault;

use std::fs;
use std::io::{self, Write};
use std::path::Path;

/// Write a file so that a power cut leaves either the old one or the new one, never half of one.
pub fn write_whole(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    let tmp = dir.join(format!(".{}.new", path.file_name().and_then(|n| n.to_str()).unwrap_or("file")));
    let mut f = fs::File::create(&tmp)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    drop(f);
    fs::rename(&tmp, path)?;
    fs::File::open(dir)?.sync_all()
}

/// `n` random bytes from the kernel, as hexadecimal digits.
pub fn random_hex(n: usize) -> io::Result<String> {
    let mut b = vec![0u8; n];
    io::Read::read_exact(&mut fs::File::open("/dev/urandom")?, &mut b)?;
    Ok(sha256::hex(&b))
}

/// Seconds since 1970, for logs and file names only. Never for music: that is the device's clock.
pub fn wall_time() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}
