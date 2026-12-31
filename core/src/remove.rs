//! Takes things off the disk for good, folder by folder, never through a link, never on to another disk, and
//! leaves what looks like somebody's work even in a place that should hold none.
use crate::disk::flag;
use std::ffi::{CStr, CString};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

#[derive(Clone, Copy, Debug)]
pub struct Care {
    /// The disk it has to stay on.
    pub dev: u64,
    /// Only what was not changed since then.
    pub before: Option<i64>,
    /// Folders with a version history may go.
    pub git: bool,
    /// Files that look like documents, designs or keys may go: they are part of packages.
    pub trust: bool,
    /// Whole libraries of photos, films or passwords may go. Only so in the Trash.
    pub libraries: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tally {
    pub files: u64,
    pub bytes: u64,
    /// Left because it looks like the person's own, with one of them by name.
    pub kept: u64,
    pub such_as: String,
    /// Refused by macOS.
    pub failed: u64,
    pub why: String,
}

#[derive(Default)]
pub struct Going {
    pub bytes: AtomicU64,
    pub stop: AtomicBool,
}

struct Fd(i32);
impl Drop for Fd {
    fn drop(&mut self) {
        unsafe { libc::close(self.0) };
    }
}

fn c(p: &[u8]) -> io::Result<CString> {
    CString::new(p).map_err(|_| io::ErrorKind::InvalidInput.into())
}
fn open_at(dir: i32, name: &CStr) -> io::Result<Fd> {
    let f = unsafe { libc::openat(dir, name.as_ptr(), libc::O_RDONLY | flag::NOFOLLOW | flag::DIRECTORY | flag::CLOEXEC) };
    if f < 0 { Err(io::Error::last_os_error()) } else { Ok(Fd(f)) }
}
fn stat(f: i32) -> io::Result<libc::stat> {
    let mut s: libc::stat = unsafe { std::mem::zeroed() };
    if unsafe { libc::fstat(f, &mut s) } == 0 { Ok(s) } else { Err(io::Error::last_os_error()) }
}
fn stat_at(d: i32, n: &CStr) -> io::Result<libc::stat> {
    let mut s: libc::stat = unsafe { std::mem::zeroed() };
    if unsafe { libc::fstatat(d, n.as_ptr(), &mut s, libc::AT_SYMLINK_NOFOLLOW) } == 0 { Ok(s) } else { Err(io::Error::last_os_error()) }
}

/// Opens a folder so that no part of the way can be a link, not even one put there a moment ago.
fn open_way(root: &Path, p: &Path) -> io::Result<Fd> {
    #[cfg(target_os = "macos")]
    {
        let _ = root;
        const NOFOLLOW_ANY: i32 = 0x2000_0000;
        let f = unsafe { libc::open(c(p.as_os_str().as_bytes())?.as_ptr(), libc::O_RDONLY | NOFOLLOW_ANY | flag::DIRECTORY | flag::CLOEXEC) };
        if f < 0 { Err(io::Error::last_os_error()) } else { Ok(Fd(f)) }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let mut at = open_at(libc::AT_FDCWD, &c(root.as_os_str().as_bytes())?)?;
        for n in p.strip_prefix(root).map_err(|_| io::ErrorKind::InvalidInput)?.components() {
            at = open_at(at.0, &c(n.as_os_str().as_bytes())?)?;
        }
        Ok(at)
    }
}

fn names(f: &Fd) -> io::Result<Vec<CString>> {
    // Reading uses up the handle it is given, so it gets one of its own.
    let own = unsafe { libc::fcntl(f.0, libc::F_DUPFD_CLOEXEC, 0) };
    if own < 0 {
        return Err(io::Error::last_os_error());
    }
    let d = unsafe { libc::fdopendir(own) };
    if d.is_null() {
        let e = io::Error::last_os_error();
        unsafe { libc::close(own) };
        return Err(e);
    }
    let mut v = vec![];
    unsafe {
        libc::rewinddir(d);
        loop {
            let e = libc::readdir(d);
            if e.is_null() {
                break;
            }
            let n = CStr::from_ptr((*e).d_name.as_ptr());
            if n != c"." && n != c".." {
                v.push(n.to_owned());
            }
        }
        libc::closedir(d);
    }
    Ok(v)
}

/// Empties a folder, or takes one file. `root` is where the Mac's disk begins.
pub fn erase(root: &Path, p: &Path, care: Care, whole: bool, going: &Going) -> io::Result<Tally> {
    let mut t = Tally::default();
    let (Some(up), Some(name)) = (p.parent(), p.file_name()) else { return Err(io::ErrorKind::InvalidInput.into()) };
    let up = open_way(root, up)?;
    let name = c(name.as_bytes())?;
    let s = stat_at(up.0, &name)?;
    if s.st_dev as u64 != care.dev {
        return Err(io::ErrorKind::CrossesDevices.into());
    }
    match s.st_mode & libc::S_IFMT {
        libc::S_IFDIR => {
            let empty = folder(up.0, &name, care, &mut t, going, 0);
            if whole && empty {
                gone(up.0, &name, true, 0, &mut t);
            }
        }
        libc::S_IFREG => file(up.0, &name, &s, care, &mut t, going),
        _ => return Err(io::ErrorKind::InvalidInput.into()),
    }
    Ok(t)
}

fn gone(d: i32, n: &CStr, dir: bool, again: u8, t: &mut Tally) -> bool {
    if unsafe { libc::unlinkat(d, n.as_ptr(), if dir { libc::AT_REMOVEDIR } else { 0 }) } == 0 {
        return true;
    }
    let e = io::Error::last_os_error();
    match e.raw_os_error() {
        Some(libc::ENOENT) => return true,
        // Something new was put there meanwhile. It stays.
        Some(libc::ENOTEMPTY) | Some(libc::EEXIST) => return false,
        // Some tools take the right to write away from their own folders (Go does).
        Some(libc::EACCES) if again == 0 => {
            if let Ok(s) = stat(d) {
                if unsafe { libc::fchmod(d, (s.st_mode | 0o700) & 0o7777) } == 0 {
                    return gone(d, n, dir, 1, t);
                }
            }
        }
        _ => {}
    }
    t.failed += 1;
    if t.why.is_empty() {
        t.why = match e.raw_os_error() {
            Some(libc::EACCES) | Some(libc::EPERM) => "macOS did not allow it".into(),
            Some(libc::EROFS) => "that disk can only be read".into(),
            Some(libc::EBUSY) => "it is in use".into(),
            _ => e.to_string(),
        };
    }
    false
}

/// Files nobody should lose because they lay in the wrong folder.
pub fn precious(name: &str) -> bool {
    let Some((stem, ext)) = name.rsplit_once('.') else { return false };
    !stem.is_empty() && ["doc", "docx", "xls", "xlsx", "ppt", "pptx", "pages", "numbers", "key", "odt", "ods", "psd", "psb", "ai", "sketch", "fig", "xd", "indd", "afphoto", "afdesign", "blend", "c4d", "aep", "prproj", "drp", "kra", "procreate", "dwg", "als", "logicx", "band", "jks", "keystore", "p12", "pfx", "p8", "kdbx", "pem", "ppk", "mobileprovision"].contains(&ext.to_lowercase().as_str())
}

fn file(d: i32, n: &CStr, s: &libc::stat, care: Care, t: &mut Tally, going: &Going) {
    let name = n.to_string_lossy();
    if care.before.is_some_and(|b| s.st_mtime as i64 > b) {
        return;
    }
    if !care.trust && precious(&name) {
        t.kept += 1;
        if t.such_as.is_empty() {
            t.such_as = name.into_owned();
        }
        return;
    }
    if gone(d, n, false, 0, t) {
        let b = if s.st_nlink > 1 { 0 } else { s.st_blocks as u64 * 512 };
        t.files += 1;
        t.bytes += b;
        going.bytes.fetch_add(b, Relaxed);
    }
}

/// True when nothing is left in it.
fn folder(up: i32, name: &CStr, care: Care, t: &mut Tally, going: &Going, deep: u32) -> bool {
    if going.stop.load(Relaxed) || deep > 400 {
        return false;
    }
    let called = name.to_string_lossy().to_lowercase();
    if !care.libraries && crate::guard::LIBRARIES.iter().any(|l| called.ends_with(l)) {
        t.kept += 1;
        if t.such_as.is_empty() {
            t.such_as = name.to_string_lossy().into_owned();
        }
        return false;
    }
    let f = match open_at(up, name) {
        Ok(f) => f,
        Err(e) => {
            // Not even its owner may look into it: made so by the tool that filled it.
            let opened = e.raw_os_error() == Some(libc::EACCES) && unsafe { libc::fchmodat(up, name.as_ptr(), 0o700, libc::AT_SYMLINK_NOFOLLOW) } == 0;
            match opened.then(|| open_at(up, name)) {
                Some(Ok(f)) => f,
                _ => {
                    t.failed += 1;
                    if t.why.is_empty() {
                        t.why = "macOS did not allow it".into();
                    }
                    return false;
                }
            }
        }
    };
    if stat(f.0).map_or(true, |s| s.st_dev as u64 != care.dev) {
        return false;
    }
    let Ok(list) = names(&f) else {
        t.failed += 1;
        return false;
    };
    if !care.git && list.iter().any(|n| n.as_c_str() == c".git") {
        t.kept += 1;
        if t.such_as.is_empty() {
            t.such_as = format!("the project {}", name.to_string_lossy());
        }
        return false;
    }
    let mut empty = true;
    for n in &list {
        if going.stop.load(Relaxed) {
            return false;
        }
        let Ok(s) = stat_at(f.0, n) else { continue };
        if s.st_mode & libc::S_IFMT == libc::S_IFDIR {
            let clear = s.st_dev as u64 == care.dev && folder(f.0, n, care, t, going, deep + 1);
            let young = care.before.is_some_and(|b| s.st_mtime as i64 > b);
            if !clear || (young && !list.is_empty()) || !gone(f.0, n, true, 0, t) {
                empty = false;
            }
        } else {
            let (k, x, y) = (t.kept, t.failed, t.files);
            file(f.0, n, &s, care, t, going);
            if t.files == y || t.kept > k || t.failed > x {
                empty = false;
            }
        }
    }
    empty
}
