//! Holds a file squeezed on the disk, in the way macOS does it for its own files, so that every program still reads it
//! whole. `ditto --hfsCompression` makes the same, but gives up on most long conversations and then saves nothing.
//!
//! A squeezed file has no data of its own. Its parts of 64 KB, each squeezed by itself, lie in the resource fork after a
//! list of where each begins, and a small note says how they were squeezed and how long the whole is.
use std::fs::{File, OpenOptions};
use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

const PART: usize = 64 * 1024;
const LZFSE: i32 = 0x801;
/// Parts squeezed with LZFSE, in the resource fork.
const KIND: u32 = 12;
/// A part that begins with this is as it was.
const PLAIN: u8 = 0xff;
const NOTE: &std::ffi::CStr = c"com.apple.decmpfs";
const FORK: &std::ffi::CStr = c"com.apple.ResourceFork";

#[link(name = "compression")]
unsafe extern "C" {
    fn compression_encode_buffer(to: *mut u8, room: usize, from: *const u8, len: usize, scratch: *mut u8, how: i32) -> usize;
}

/// Makes a squeezed copy under a new name, with the same rights, dates and labels.
pub fn squeeze(from: &Path, to: &Path) -> Result<(), String> {
    let e = |e: std::io::Error| e.to_string();
    let mut old = File::open(from).map_err(e)?;
    let len = old.metadata().map_err(e)?.len();
    let new = OpenOptions::new().write(true).create_new(true).open(to).map_err(e)?;
    // What it had besides its text. A file with a resource fork of its own has no place for the parts.
    if unsafe { libc::fgetxattr(old.as_raw_fd(), FORK.as_ptr(), std::ptr::null_mut(), 0, 0, 0) } > 0 {
        return Err("it has a second part of its own".into());
    }
    if unsafe { libc::fcopyfile(old.as_raw_fd(), new.as_raw_fd(), std::ptr::null_mut(), libc::COPYFILE_METADATA) } != 0 {
        return Err(e(std::io::Error::last_os_error()));
    }
    if len == 0 {
        return Ok(());
    }

    let n = len.div_ceil(PART as u64) as usize;
    let fork = OpenOptions::new().write(true).create(true).truncate(false).open(to.join("..namedfork/rsrc")).map_err(e)?;
    let mut out = BufWriter::with_capacity(1 << 20, fork);
    let mut list = Vec::with_capacity((n + 1) * 4);
    out.write_all(&vec![0; (n + 1) * 4]).map_err(e)?;
    let mut at = (n as u64 + 1) * 4;
    let (mut a, mut b) = (vec![0u8; PART], vec![0u8; PART]);
    let place = |at: u64| u32::try_from(at).map(u32::to_le_bytes).map_err(|_| "it is too large to shrink".to_string());
    for i in 0..n {
        let k = PART.min((len - i as u64 * PART as u64) as usize);
        old.read_exact(&mut a[..k]).map_err(e)?;
        list.extend(place(at)?);
        // Nothing comes back when it would not get smaller.
        let z = unsafe { compression_encode_buffer(b.as_mut_ptr(), k - 1, a.as_ptr(), k, std::ptr::null_mut(), LZFSE) };
        if z > 0 {
            out.write_all(&b[..z]).map_err(e)?;
            at += z as u64;
        } else {
            out.write_all(&[PLAIN]).and_then(|_| out.write_all(&a[..k])).map_err(e)?;
            at += k as u64 + 1;
        }
    }
    list.extend(place(at)?);
    out.seek(SeekFrom::Start(0)).and_then(|_| out.write_all(&list)).map_err(e)?;
    out.into_inner().map_err(|x| x.to_string())?.sync_all().map_err(e)?;

    let mut note = Vec::with_capacity(16);
    note.extend(b"fpmc");
    note.extend(KIND.to_le_bytes());
    note.extend(len.to_le_bytes());
    let c = std::ffi::CString::new(to.as_os_str().as_bytes()).map_err(|e| e.to_string())?;
    let ok = unsafe {
        libc::setxattr(c.as_ptr(), NOTE.as_ptr(), note.as_ptr().cast(), note.len(), 0, libc::XATTR_NOFOLLOW | libc::XATTR_SHOWCOMPRESSION) == 0
            && libc::fchflags(new.as_raw_fd(), libc::UF_COMPRESSED) == 0
    };
    if !ok {
        return Err(e(std::io::Error::last_os_error()));
    }
    new.sync_all().map_err(e)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::MetadataExt;

    /// Text like a long conversation: some that repeats, some that hardly squeezes.
    fn talk(len: usize) -> Vec<u8> {
        let (mut v, mut r) = (Vec::with_capacity(len + 200), 7u64);
        while v.len() < len {
            v.extend(b"{\"type\":\"assistant\",\"message\":{\"role\":\"assistant\",\"content\":\"");
            for _ in 0..90 {
                r = r.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                v.push(b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"[(r >> 58) as usize]);
            }
            v.extend(b"\"}}\n");
        }
        v.truncate(len);
        v
    }

    #[test]
    fn whole_smaller_and_still_a_file() {
        let d = std::env::temp_dir().join(format!("egret-pack-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir(&d).unwrap();
        let (a, b) = (d.join("a.jsonl"), d.join("b.jsonl"));
        let noise: Vec<u8> = talk(PART).iter().enumerate().map(|(i, x)| x.wrapping_mul(i as u8 | 1) ^ (i >> 3) as u8).collect();
        for all in [vec![], vec![b'x'], talk(PART - 1), talk(PART), talk(PART + 1), noise, talk(20 << 20)] {
            std::fs::write(&a, &all).unwrap();
            std::fs::set_permissions(&a, std::os::unix::fs::PermissionsExt::from_mode(0o600)).unwrap();
            squeeze(&a, &b).unwrap();
            assert!(std::fs::read(&b).unwrap() == all, "{} bytes", all.len());
            let (x, y) = (a.metadata().unwrap(), b.metadata().unwrap());
            assert_eq!((x.len(), x.mode(), x.uid()), (y.len(), y.mode(), y.uid()));
            if all.len() > 1 << 20 {
                assert!(y.blocks() * 10 < x.blocks() * 8, "{} of {}", y.blocks(), x.blocks());
            }
            // The conversation goes on: a tool adds a line, as to any file.
            OpenOptions::new().append(true).open(&b).unwrap().write_all(b"more\n").unwrap();
            assert!(std::fs::read(&b).unwrap() == [&all[..], b"more\n"].concat(), "{} bytes and more", all.len());
            // A name that is taken is never written over.
            assert!(squeeze(&a, &b).is_err());
            std::fs::remove_file(&b).unwrap();
        }
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// The whole way as the button goes it: found, squeezed, compared, put in its place.
    #[test]
    fn a_conversation_takes_less_room() {
        use egret_core::{clean::Hands, disk, guard::Now, place::Mac, squeeze as core, talks};
        // The way there must hold no link, and /var is one.
        let d = std::env::temp_dir().canonicalize().unwrap().join(format!("egret-way-{}", std::process::id()));
        let p = d.join(".claude/projects/-x/0a1b2c3d-0000-4000-8000-0123456789ab.jsonl");
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        let all = talk(30 << 20);
        std::fs::write(&p, &all).unwrap();
        let then = std::time::SystemTime::now() - std::time::Duration::from_secs(9 * 86_400);
        File::open(&p).unwrap().set_modified(then).unwrap();
        let mac = Mac { root: "/".into(), home: d.to_str().unwrap().into(), uid: unsafe { libc::getuid() } };
        let hands = crate::hands::Real { at: "/".into() };
        let was = p.metadata().unwrap();
        let t = &talks::talks(&mac, hands.time(), &[])[0];
        assert!(t.logs.len() == 1 && t.save > 0);
        let saved = core::squeeze(&mac, &hands, p.to_str().unwrap(), was.ino(), &Now::default()).unwrap();
        let now = p.metadata().unwrap();
        assert!(saved > 5 << 20 && now.blocks() * 512 + saved == was.blocks() * 512, "{saved}");
        assert!(disk::flags(&now) & disk::PACKED != 0 && now.mtime() == was.mtime() && std::fs::read(&p).unwrap() == all);
        assert_eq!(std::fs::read_dir(p.parent().unwrap()).unwrap().count(), 1);
        std::fs::remove_dir_all(&d).unwrap();
    }
}
