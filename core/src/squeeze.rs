//! Keeps text in less room without losing any of it. macOS can hold a file squeezed on the disk and hand it out whole
//! to every program that opens it. The squeezed copy is made beside the file, compared with it letter by letter, and
//! only then put in its place.
use crate::clean::Hands;
use crate::disk;
use crate::guard::{self, No, Now, Seen};
use crate::place::{join, last, up, Mac};
use crate::talks::{self, Bit};
use std::fs::File;
use std::io::Read;
use std::os::unix::fs::{FileExt, MetadataExt, OpenOptionsExt};

/// macOS squeezes this much at a time, each part by itself.
const PART: usize = 64 * 1024;
/// What Egret's copies are called while they are made.
const MARK: &str = ".egret-squeezed-";

/// About how many bytes a squeezed part takes: words seen before cost little, the rest nearly what it did.
fn cost(b: &[u8]) -> usize {
    let mut seen = vec![usize::MAX; 1 << 13];
    let (mut at, mut n, mut plain) = (0, 0, 0);
    while at + 4 <= b.len() {
        let w = u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]);
        let h = (w.wrapping_mul(2_654_435_761) >> 19) as usize;
        let old = std::mem::replace(&mut seen[h], at);
        if old != usize::MAX && b[old..old + 4] == b[at..at + 4] {
            let len = b[at..].iter().zip(&b[old..]).take_while(|(x, y)| x == y).count();
            n += 3 + len / 255;
            at += len;
        } else {
            plain += 1;
            at += 1;
        }
    }
    n + (plain + b.len() - at) * 4 / 5 + 16
}

/// The share of its room a file would still take, from a few places in it.
fn share(mac: &Mac, p: &str) -> Option<f64> {
    let f = File::open(mac.io(p)).ok()?;
    let len = f.metadata().ok()?.len();
    let mut b = vec![0u8; PART];
    let (mut a, mut z) = (0usize, 0usize);
    for i in [1, 4, 7] {
        let n = f.read_at(&mut b, (len / 8 * i) & !(PART as u64 - 1)).ok()?;
        a += n;
        z += cost(&b[..n]).min(n);
    }
    (a > 0).then(|| (z as f64 / a as f64).clamp(0.03, 1.0))
}

/// About how much room squeezing these would give back. The largest are looked into, the rest taken to be alike.
pub fn saves(mac: &Mac, logs: &[Bit]) -> u64 {
    let (mut of, mut left) = (0.0, 0.0);
    let mut sum = 0.0;
    for (i, l) in logs.iter().enumerate() {
        let s = l.size as f64;
        let k = if i < 12 {
            share(mac, &l.path).inspect(|k| {
                of += s;
                left += s * k;
            })
        } else {
            None
        };
        let k = k.unwrap_or(if of > 0.0 { left / of } else { 1.0 });
        // What is hardly smaller is left alone.
        if k < 0.85 {
            sum += s * (1.0 - k);
        }
    }
    sum as u64
}

fn same(a: &File, b: &File) -> std::io::Result<bool> {
    let (mut a, mut b) = (std::io::BufReader::with_capacity(1 << 20, a), std::io::BufReader::with_capacity(1 << 20, b));
    let (mut x, mut y) = (vec![0u8; 1 << 18], vec![0u8; 1 << 18]);
    loop {
        let n = a.read(&mut x)?;
        if n == 0 {
            return Ok(b.read(&mut y)? == 0);
        }
        match b.read_exact(&mut y[..n]) {
            Ok(()) if x[..n] == y[..n] => {}
            Ok(()) => return Ok(false),
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(false),
            Err(e) => return Err(e),
        }
    }
}

/// Squeezes one file and tells how much room came free. Whatever goes wrong, the file stays as it was.
pub fn squeeze(mac: &Mac, hands: &dyn Hands, p: &str, ino: u64, now: &Now) -> Result<u64, String> {
    if !talks::is_log(mac, p) || last(p).starts_with(MARK) {
        return Err(No::NoRule.words());
    }
    guard::sound(mac, p, Some(Seen { ino, kind: disk::Kind::File }), now, "").map_err(|e| e.words())?;
    let io = mac.io(p);
    let old = std::fs::OpenOptions::new().read(true).custom_flags(disk::flag::NOFOLLOW).open(&io).map_err(|e| e.to_string())?;
    let was = old.metadata().map_err(|e| e.to_string())?;
    if was.ino() != ino || !was.is_file() {
        return Err(No::Changed.words());
    }
    if disk::flags(&was) & disk::PACKED != 0 {
        return Ok(0);
    }
    if was.nlink() != 1 {
        return Err("it has a second name somewhere".into());
    }
    if hands.time() - was.mtime() < talks::STILL {
        return Err("it changed not long ago".into());
    }
    let there = |m: &std::fs::Metadata| m.ino() == was.ino() && m.len() == was.len() && m.mtime() == was.mtime() && m.mtime_nsec() == was.mtime_nsec();
    let copy = join(up(p), &format!("{MARK}{ino}"));
    let cio = mac.io(&copy);
    // Left from a time when Egret was stopped in the middle.
    let _ = std::fs::remove_file(&cio);
    let gone = |why: String| {
        let _ = std::fs::remove_file(&cio);
        Err(why)
    };
    if let Err(e) = hands.squeeze(p, &copy) {
        return gone(e);
    }
    let check = || -> Result<Option<u64>, String> {
        let new = std::fs::OpenOptions::new().read(true).custom_flags(disk::flag::NOFOLLOW).open(&cio).map_err(|e| e.to_string())?;
        let m = new.metadata().map_err(|e| e.to_string())?;
        if !m.is_file() || m.len() != was.len() || m.uid() != was.uid() || m.mode() != was.mode() {
            return Err("the smaller copy was not the same".into());
        }
        if m.blocks() * 10 > was.blocks() * 9 {
            return Ok(None);
        }
        if !same(&old, &new).map_err(|e| e.to_string())? {
            return Err("the smaller copy was not the same".into());
        }
        // Its age stays what it was: tools go by it.
        if m.mtime() != was.mtime() || m.mtime_nsec() != was.mtime_nsec() {
            let t = was.modified().map_err(|e| e.to_string())?;
            File::open(&cio).and_then(|f| f.set_modified(t)).map_err(|e| e.to_string())?;
        }
        Ok(Some((was.blocks() - m.blocks()) * 512))
    };
    let saved = match check() {
        Ok(Some(n)) => n,
        // Nothing to win.
        Ok(None) => {
            let _ = std::fs::remove_file(&cio);
            return Ok(0);
        }
        Err(e) => return gone(e),
    };
    if !old.metadata().is_ok_and(|m| there(&m)) || !io.symlink_metadata().is_ok_and(|m| there(&m)) {
        return gone(No::Changed.words());
    }
    // Both change places in one step, so that there is a whole file under this name at every moment.
    if let Err(e) = hands.swap(p, &copy) {
        return gone(e);
    }
    // Something wrote to the old one in that very moment: it comes back.
    if !old.metadata().is_ok_and(|m| there(&m)) {
        return match hands.swap(p, &copy) {
            Ok(()) => gone(No::Changed.words()),
            Err(e) => Err(e),
        };
    }
    std::fs::remove_file(&cio).map_err(|e| e.to_string())?;
    Ok(saved)
}

/// Copies left behind when Egret was stopped in the middle. The files they were made of are whole, always.
pub fn left_over(mac: &Mac) -> Vec<String> {
    let mut v = vec![];
    let mut at = vec![(mac.full("~/.claude/projects"), 0), (mac.full("~/.codex/sessions"), 0), (mac.full("~/.codex/archived_sessions"), 0), (mac.full("~/.gemini/antigravity-cli/brain"), 0), (mac.full("~/.gemini/antigravity/brain"), 0)];
    while let Some((d, deep)) = at.pop() {
        let mut l = vec![];
        if disk::list(&mac.io(&d), &mut l).is_err() {
            continue;
        }
        for e in l.iter().filter(|e| !e.odd && !e.mount) {
            let p = join(&d, &e.name);
            if e.kind == disk::Kind::Dir && deep < 6 {
                at.push((p, deep + 1));
            } else if e.kind == disk::Kind::File && e.name.strip_prefix(MARK).is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit())) {
                v.push(p);
            }
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn guesses_are_near() {
        let words = "{\"type\":\"user\",\"cwd\":\"/Users/j/code\",\"n\":".repeat(3000);
        assert!(cost(&words.as_bytes()[..PART]) < PART / 8);
        // What is random already can't be squeezed.
        let mut x = 88_172_645_463_325_252u64;
        let b: Vec<u8> = (0..PART).map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x as u8
        }).collect();
        assert!(cost(&b) > PART * 3 / 4);
    }
}
