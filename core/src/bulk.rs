//! macOS's way of telling about many files in one go (getattrlistbulk), and what APFS knows about files that
//! share their blocks. The numbers are those of Apple's own sys/attr.h and sys/stat.h.
use crate::disk::{Entry, Kind, Shared, CLONED, DATALESS, LINKED, LOOSE};

pub const RETURNED: u32 = 0x8000_0000;
pub const NAME: u32 = 0x1;
pub const OBJTYPE: u32 = 0x8;
pub const CRTIME: u32 = 0x200;
pub const MODTIME: u32 = 0x400;
pub const FLAGS: u32 = 0x4_0000;
pub const FILEID: u32 = 0x200_0000;
pub const ERROR: u32 = 0x2000_0000;
pub const DIR_MOUNTSTATUS: u32 = 0x4;
pub const LINKCOUNT: u32 = 0x1;
pub const TOTALSIZE: u32 = 0x2;
pub const ALLOCSIZE: u32 = 0x4;
pub const CLONEID: u32 = 0x100;
pub const EXT_FLAGS: u32 = 0x200;
pub const REFCNT: u32 = 0x1000;
pub const MAY_SHARE: u64 = 0x1;
pub const SHARES_ALL: u64 = 0x40;

/// Below this, asking macOS for the exact share of a single file is not worth the time.
pub const WORTH_ASKING: u64 = 1 << 20;

struct Cur<'a>(&'a [u8], usize);
impl Cur<'_> {
    fn u32(&mut self) -> Option<u32> {
        let v = self.0.get(self.1..self.1 + 4)?;
        self.1 += 4;
        Some(u32::from_le_bytes(v.try_into().ok()?))
    }
    fn u64(&mut self) -> Option<u64> {
        let v = self.0.get(self.1..self.1 + 8)?;
        self.1 += 8;
        Some(u64::from_le_bytes(v.try_into().ok()?))
    }
}

/// Reads one buffer of answers. `private` tells how much of a file is its own alone.
pub fn parse(buf: &[u8], count: usize, private: &dyn Fn(&str) -> Option<u64>, out: &mut Vec<Entry>) -> Option<()> {
    let mut at = 0;
    for _ in 0..count {
        let len = Cur(buf, at).u32()? as usize;
        if len < 24 {
            return None;
        }
        let e = one(buf.get(at..at + len)?, private)?;
        out.extend(e);
        at += len;
    }
    Some(())
}

/// The outer None means that the answer makes no sense, the inner one that this entry could not be read.
fn one(b: &[u8], private: &dyn Fn(&str) -> Option<u64>) -> Option<Option<Entry>> {
    let mut c = Cur(b, 4);
    let (common, _vol, dir, file, ext) = (c.u32()?, c.u32()?, c.u32()?, c.u32()?, c.u32()?);
    if common & ERROR != 0 && c.u32()? != 0 {
        return Some(None);
    }
    let (mut name, mut odd) = (String::new(), false);
    if common & NAME != 0 {
        let from = c.1;
        let (off, len) = (c.u32()? as i32, c.u32()? as usize);
        let s = from.checked_add_signed(off as isize)?;
        let raw = b.get(s..s.checked_add(len.checked_sub(1)?)?)?;
        match std::str::from_utf8(raw) {
            Ok(t) => name = t.into(),
            Err(_) => (name, odd) = (String::from_utf8_lossy(raw).into_owned(), true),
        }
    }
    let kind = match if common & OBJTYPE != 0 { c.u32()? } else { 0 } {
        1 => Kind::File,
        2 => Kind::Dir,
        5 => Kind::Link,
        _ => Kind::Other,
    };
    let mut time = |on: u32| -> Option<i64> {
        if common & on == 0 {
            return Some(0);
        }
        let t = c.u64()? as i64;
        c.u64()?;
        Some(t)
    };
    let (born, changed) = (time(CRTIME)?, time(MODTIME)?);
    let flags = if common & FLAGS != 0 { c.u32()? } else { 0 };
    let ino = if common & FILEID != 0 { c.u64()? } else { 0 };
    let mount = dir & DIR_MOUNTSTATUS != 0 && c.u32()? & 1 != 0;
    let links = if file & LINKCOUNT != 0 { c.u32()? } else { 1 };
    let listed = if file & TOTALSIZE != 0 { c.u64()? } else { 0 };
    let alloc = if file & ALLOCSIZE != 0 { c.u64()? } else { 0 };
    let clone = if ext & CLONEID != 0 { c.u64()? } else { 0 };
    let extra = if ext & EXT_FLAGS != 0 { c.u64()? } else { 0 };
    let refs = if ext & REFCNT != 0 { c.u32()? } else { 0 };
    let mut shared = None;
    if kind == Kind::File && links > 1 {
        shared = Some(Shared { key: (LINKED, ino), of: links, bytes: alloc });
    } else if kind == Kind::File && extra & MAY_SHARE != 0 && alloc > 0 && clone != 0 {
        let of = if refs == 0 { u32::MAX } else { refs };
        if alloc >= WORTH_ASKING {
            let own = private(&name).unwrap_or(alloc).min(alloc);
            if own < alloc {
                shared = Some(if refs == 1 { Shared { key: (LOOSE, ino), of: u32::MAX, bytes: alloc - own } } else { Shared { key: (CLONED, clone), of, bytes: alloc - own } });
            }
        } else if extra & SHARES_ALL != 0 && refs != 1 {
            shared = Some(Shared { key: (CLONED, clone), of, bytes: alloc });
        }
    }
    Some(Some(Entry { name, kind, alloc: if kind == Kind::Dir { 0 } else { alloc }, listed: if kind == Kind::File { listed } else { 0 }, changed, born, ino, shared, cloud: flags & DATALESS != 0, packed: flags & crate::disk::PACKED != 0, mount, odd }))
}

#[cfg(target_os = "macos")]
pub use on_mac::*;

#[cfg(target_os = "macos")]
mod on_mac {
    use super::*;
    use std::cell::RefCell;
    use std::ffi::{c_char, c_void, CString};
    use std::fs::File;
    use std::os::fd::AsRawFd;
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;
    use std::sync::atomic::{AtomicU8, Ordering::Relaxed};

    #[repr(C)]
    struct AttrList {
        count: u16,
        reserved: u16,
        common: u32,
        vol: u32,
        dir: u32,
        file: u32,
        fork: u32,
    }
    extern "C" {
        fn getattrlistbulk(fd: i32, list: *const AttrList, buf: *mut c_void, size: usize, opts: u64) -> i32;
        fn getattrlist(p: *const c_char, list: *const AttrList, buf: *mut c_void, size: usize, opts: u32) -> i32;
    }
    const NOFOLLOW: u32 = 0x1;
    const EXTENDED: u32 = 0x20;

    /// How much macOS is asked: 0 with everything on shared blocks, 1 without the number of clones, 2 plainly,
    /// 3 not at all this way. Goes up when macOS refuses.
    pub static LEVEL: AtomicU8 = AtomicU8::new(0);

    thread_local!(static BUF: RefCell<Vec<u64>> = RefCell::new(vec![0; 32 * 1024]));

    pub fn list(f: &File, at: &Path, out: &mut Vec<Entry>) -> bool {
        let level = LEVEL.load(Relaxed);
        if level > 2 {
            return false;
        }
        let fork = [CLONEID | EXT_FLAGS | REFCNT, CLONEID | EXT_FLAGS, 0][level as usize];
        let want = AttrList { count: 5, reserved: 0, common: RETURNED | NAME | ERROR | OBJTYPE | CRTIME | MODTIME | FLAGS | FILEID, vol: 0, dir: DIR_MOUNTSTATUS, file: LINKCOUNT | TOTALSIZE | ALLOCSIZE, fork };
        let opts = if fork == 0 { 0 } else { EXTENDED as u64 };
        let private = |n: &str| private_size(&at.join(n));
        BUF.with(|b| {
            let mut b = b.borrow_mut();
            let size = b.len() * 8;
            loop {
                let n = unsafe { getattrlistbulk(f.as_raw_fd(), &want, b.as_mut_ptr().cast(), size, opts) };
                if n == 0 {
                    return true;
                }
                if n < 0 {
                    // 22 is "invalid": this macOS or this disk doesn't know one of the questions.
                    if out.is_empty() && std::io::Error::last_os_error().raw_os_error() == Some(22) {
                        LEVEL.compare_exchange(level, level + 1, Relaxed, Relaxed).ok();
                        drop(b);
                        return level < 2 && self::list(f, at, out);
                    }
                    return false;
                }
                let bytes = unsafe { std::slice::from_raw_parts(b.as_ptr().cast::<u8>(), size) };
                if parse(bytes, n as usize, &private, out).is_none() {
                    LEVEL.store(3, Relaxed);
                    return false;
                }
            }
        })
    }

    /// Holds what macOS tells in one go against what it tells about each file alone. Should they not agree, the
    /// slower way is taken from then on. Gives back how many were compared, how many differed, and by how much
    /// the room they take did, in bytes.
    pub fn compare(dirs: &[&Path]) -> (usize, usize, i64) {
        let (mut n, mut bad, mut size, mut off) = (0, 0, 0, 0i64);
        for d in dirs {
            let mut v = vec![];
            let Ok(f) = crate::disk::open_dir(d) else { continue };
            if !list(&f, d, &mut v) {
                continue;
            }
            for e in v.iter().filter(|e| !e.odd && !e.mount).take(400) {
                let Ok(m) = d.join(&e.name).symlink_metadata() else { continue };
                let one = crate::disk::from_meta(e.name.clone(), false, &m, 0);
                n += 1;
                // A file can be written to between the two questions, so its size counts for little.
                if one.ino != e.ino || one.kind != e.kind {
                    bad += 1;
                } else if e.changed == one.changed && one.listed != e.listed {
                    size += 1;
                }
                off += e.alloc as i64 - one.alloc as i64;
            }
        }
        if n > 20 && (bad * 10 > n || size * 2 > n) {
            LEVEL.store(3, Relaxed);
        }
        (n, bad + size, off)
    }

    /// What comes free when this one file goes.
    pub fn private_size(p: &Path) -> Option<u64> {
        let c = CString::new(p.as_os_str().as_bytes()).ok()?;
        let want = AttrList { count: 5, reserved: 0, common: 0, vol: 0, dir: 0, file: 0, fork: 0x8 };
        let mut b = [0u32; 4];
        let r = unsafe { getattrlist(c.as_ptr(), &want, b.as_mut_ptr().cast(), 16, NOFOLLOW | EXTENDED) };
        (r == 0 && b[0] >= 12).then(|| b[1] as u64 | (b[2] as u64) << 32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct F<'a>(&'a str, u32, u32, u64, u64, u64, u64, u32);
    /// Writes an answer the way macOS packs it.
    fn pack(f: &F) -> Vec<u8> {
        let F(name, kind, links, alloc, listed, clone, extra, refs) = *f;
        let mut b: Vec<u8> = vec![0; 4];
        let file = if kind == 1 { LINKCOUNT | TOTALSIZE | ALLOCSIZE } else { 0 };
        let dir = if kind == 2 { DIR_MOUNTSTATUS } else { 0 };
        for x in [RETURNED | NAME | OBJTYPE | CRTIME | MODTIME | FLAGS | FILEID, 0, dir, file, CLONEID | EXT_FLAGS | REFCNT] {
            b.extend(x.to_le_bytes());
        }
        let r = b.len();
        b.extend([0; 8]);
        b.extend(kind.to_le_bytes());
        for t in [100u64, 0, 200, 0] {
            b.extend(t.to_le_bytes());
        }
        b.extend(0u32.to_le_bytes());
        b.extend(77u64.to_le_bytes());
        if kind == 2 {
            b.extend(0u32.to_le_bytes());
        } else {
            b.extend(links.to_le_bytes());
            b.extend(listed.to_le_bytes());
            b.extend(alloc.to_le_bytes());
        }
        b.extend(clone.to_le_bytes());
        b.extend(extra.to_le_bytes());
        b.extend(refs.to_le_bytes());
        let off = (b.len() - r) as i32;
        b[r..r + 4].copy_from_slice(&off.to_le_bytes());
        b[r + 4..r + 8].copy_from_slice(&(name.len() as u32 + 1).to_le_bytes());
        b.extend(name.as_bytes());
        b.push(0);
        while b.len() % 8 != 0 {
            b.push(0);
        }
        let n = b.len() as u32;
        b[..4].copy_from_slice(&n.to_le_bytes());
        b
    }

    #[test]
    fn reads_what_macos_packs() {
        let mut b = vec![];
        let m = 1u64 << 20;
        for f in [F("plain.txt", 1, 1, 4096, 10, 5, 0, 1), F("ফোল্ডার", 2, 0, 0, 0, 0, 0, 0), F("linked", 1, 3, 8192, 8000, 9, 0, 1), F("clone big", 1, 1, 50 * m, 50 * m, 42, MAY_SHARE, 2), F("clone small", 1, 1, 4096, 4000, 43, MAY_SHARE | SHARES_ALL, 4), F("once cloned", 1, 1, 9 * m, 9 * m, 44, MAY_SHARE, 1)] {
            b.extend(pack(&f));
        }
        b.extend([0; 64]);
        let mut v = vec![];
        parse(&b, 6, &|n| Some(if n == "clone big" { m } else { 9 * m }), &mut v).unwrap();
        assert_eq!(v.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["plain.txt", "ফোল্ডার", "linked", "clone big", "clone small", "once cloned"]);
        assert_eq!((v[0].alloc, v[0].listed, v[0].changed, v[0].born, v[0].ino), (4096, 10, 200, 100, 77));
        assert_eq!(v[1].kind, Kind::Dir);
        assert_eq!(v[2].shared, Some(Shared { key: (LINKED, 77), of: 3, bytes: 8192 }));
        assert_eq!(v[3].shared, Some(Shared { key: (CLONED, 42), of: 2, bytes: 49 * m }));
        assert_eq!(v[4].shared, Some(Shared { key: (CLONED, 43), of: 4, bytes: 4096 }));
        // All of it turned out to be its own.
        assert_eq!(v[5].shared, None);
    }

    #[test]
    fn nonsense_never_reads_past_the_end() {
        let good = pack(&F("x", 1, 1, 4096, 10, 5, 0, 1));
        for cut in 0..good.len() {
            let _ = parse(&good[..cut], 1, &|_| None, &mut vec![]);
        }
        for i in 0..good.len() {
            for v in [0u8, 0x7F, 0xFF] {
                let mut b = good.clone();
                b[i] = v;
                let _ = parse(&b, 1, &|_| None, &mut vec![]);
            }
        }
    }
}
