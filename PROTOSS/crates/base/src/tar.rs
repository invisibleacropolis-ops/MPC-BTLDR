//! Plain tar files (ustar): a package can be opened with any tool. Only files, no links, no devices.

/// One file in an archive.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Its path, with `/`.
    pub path: String,
    /// May it be run?
    pub exec: bool,
    /// What is in it.
    pub data: Vec<u8>,
}

/// Whether a path stays inside the folder it is unpacked to.
pub fn safe(p: &str) -> bool {
    !p.is_empty() && !p.starts_with('/') && !p.contains(['\\', '\0']) && p.split('/').all(|s| !s.is_empty() && s != "." && s != "..")
}

/// Files as an archive. The same files always give the same bytes. `Err` names a path that cannot go in.
pub fn write(files: &[Entry]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    for f in files {
        if !safe(&f.path) || f.path.len() > 100 {
            return Err(f.path.clone());
        }
        let mut h = [0u8; 512];
        h[..f.path.len()].copy_from_slice(f.path.as_bytes());
        h[100..108].copy_from_slice(if f.exec { b"0000755\0" } else { b"0000644\0" });
        h[108..116].copy_from_slice(b"0000000\0");
        h[116..124].copy_from_slice(b"0000000\0");
        h[124..136].copy_from_slice(format!("{:011o}\0", f.data.len()).as_bytes());
        h[136..148].copy_from_slice(b"00000000000\0");
        h[148..156].copy_from_slice(b"        ");
        h[156] = b'0';
        h[257..265].copy_from_slice(b"ustar\x0000");
        let sum: u32 = h.iter().map(|b| *b as u32).sum();
        h[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
        out.extend_from_slice(&h);
        out.extend_from_slice(&f.data);
        out.resize(out.len().next_multiple_of(512), 0);
    }
    out.resize(out.len() + 1024, 0);
    Ok(out)
}

fn octal(b: &[u8]) -> Option<usize> {
    let t = std::str::from_utf8(b).ok()?.trim_matches(['\0', ' ']);
    usize::from_str_radix(if t.is_empty() { "0" } else { t }, 8).ok()
}

/// The files of an archive. `Err` says what is wrong with it.
pub fn read(b: &[u8]) -> Result<Vec<Entry>, &'static str> {
    let (mut i, mut out) = (0, Vec::new());
    while let Some(h) = b.get(i..i + 512) {
        if h.iter().all(|b| *b == 0) {
            return Ok(out);
        }
        let sum: usize = h.iter().enumerate().map(|(k, b)| if (148..156).contains(&k) { 32 } else { *b as usize }).sum();
        if octal(&h[148..156]) != Some(sum) {
            return Err("damaged archive");
        }
        let text = |r: std::ops::Range<usize>| std::str::from_utf8(&h[r]).map(|t| t.split('\0').next().unwrap_or("").to_string());
        let (name, prefix) = (text(0..100).map_err(|_| "bad file name")?, text(345..500).map_err(|_| "bad file name")?);
        let path = if prefix.is_empty() { name } else { format!("{prefix}/{name}") };
        let len = octal(&h[124..136]).ok_or("damaged archive")?;
        let data = i.checked_add(512 + len).and_then(|end| b.get(i + 512..end)).ok_or("the archive ends too soon")?;
        match h[156] {
            b'0' | 0 if safe(&path) => out.push(Entry { path, exec: octal(&h[100..108]).unwrap_or(0) & 0o100 != 0, data: data.to_vec() }),
            b'5' => {}
            b'0' | 0 => return Err("a path leads out of the package"),
            _ => return Err("only plain files are allowed"),
        }
        i += 512 + len.next_multiple_of(512);
    }
    Err("the archive ends too soon")
}

#[cfg(test)]
mod tests {
    use super::*;
    fn e(path: &str, n: usize) -> Entry {
        Entry { path: path.into(), exec: n % 2 == 1, data: vec![7; n] }
    }
    #[test]
    fn there_and_back() {
        let f = vec![e("module.json", 0), e("bin/tone", 513), e("a/b/c", 1024)];
        assert_eq!(read(&write(&f).unwrap()).unwrap(), f);
    }
    #[test]
    fn paths_stay_inside() {
        for p in ["/etc/passwd", "../x", "a/../../x", "", "a//b", "./a", "a\\b"] {
            assert!(!safe(p) && write(&[e(p, 1)]).is_err(), "{p}");
        }
        let mut t = write(&[e("aa/x", 1)]).unwrap();
        t[..2].copy_from_slice(b"..");
        assert!(read(&t).is_err()); // the sum is wrong
        let sum: u32 = t[..512].iter().enumerate().map(|(k, b)| if (148..156).contains(&k) { 32 } else { *b as u32 }).sum();
        t[148..155].copy_from_slice(format!("{sum:06o}\0").as_bytes());
        assert_eq!(read(&t), Err("a path leads out of the package"));
    }
    #[test]
    fn damage_is_seen() {
        let t = write(&[e("a", 700)]).unwrap();
        for n in 0..t.len() - 1024 {
            assert!(read(&t[..n]).is_err(), "{n}");
        }
    }
}
