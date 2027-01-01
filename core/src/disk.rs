//! Looking into one folder. On a Mac this asks for many entries at once, which is what makes a whole disk
//! readable in seconds; elsewhere, and where that is refused, the ordinary way.
use std::fs::File;
use std::io;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::Path;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    File,
    Dir,
    Link,
    #[default]
    Other,
}

/// Blocks a file has in common with others. They only come free when the last of the others goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shared {
    /// Which files belong together.
    pub key: (u8, u64),
    /// How many there are on the whole disk; `u32::MAX` when macOS does not say.
    pub of: u32,
    /// How much they share.
    pub bytes: u64,
}
pub const LINKED: u8 = 1;
pub const CLONED: u8 = 2;
pub const LOOSE: u8 = 3;

#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    pub kind: Kind,
    /// Room taken on the disk, with everything it shares.
    pub alloc: u64,
    /// The size as listed, which can be far larger or smaller.
    pub listed: u64,
    pub changed: i64,
    pub born: i64,
    pub ino: u64,
    pub shared: Option<Shared>,
    /// Only a stand-in for something kept in iCloud or another cloud. Opening it would download it.
    pub cloud: bool,
    /// macOS keeps it squeezed already.
    pub packed: bool,
    /// Another disk begins here.
    pub mount: bool,
    /// Its name is not proper text, so Egret can't name it back to macOS and leaves it alone.
    pub odd: bool,
}

#[cfg(target_os = "macos")]
pub mod flag {
    pub const NOFOLLOW: i32 = 0x100;
    pub const DIRECTORY: i32 = 0x10_0000;
    pub const CLOEXEC: i32 = 0x100_0000;
}
#[cfg(not(target_os = "macos"))]
pub mod flag {
    pub const NOFOLLOW: i32 = 0o400_000;
    pub const DIRECTORY: i32 = 0o200_000;
    pub const CLOEXEC: i32 = 0o2_000_000;
}

/// Opens a folder, never through a link in the last place.
pub fn open_dir(p: &Path) -> io::Result<File> {
    std::fs::OpenOptions::new().read(true).custom_flags(flag::NOFOLLOW | flag::DIRECTORY).open(p)
}

/// The disk a folder is on, and what is in it.
pub fn list(p: &Path, out: &mut Vec<Entry>) -> io::Result<u64> {
    let f = open_dir(p)?;
    let dev = f.metadata()?.dev();
    #[cfg(target_os = "macos")]
    if crate::bulk::list(&f, p, out) {
        return Ok(dev);
    }
    out.clear();
    drop(f);
    for e in std::fs::read_dir(p)? {
        let e = e?;
        let Ok(m) = e.metadata() else { continue };
        let (name, odd) = match e.file_name().into_string() {
            Ok(n) => (n, false),
            Err(n) => (n.to_string_lossy().into_owned(), true),
        };
        out.push(from_meta(name, odd, &m, dev));
    }
    Ok(dev)
}

pub fn from_meta(name: String, odd: bool, m: &std::fs::Metadata, dev: u64) -> Entry {
    let t = m.file_type();
    let kind = if t.is_dir() {
        Kind::Dir
    } else if t.is_symlink() {
        Kind::Link
    } else if t.is_file() {
        Kind::File
    } else {
        Kind::Other
    };
    let alloc = if kind == Kind::Dir { 0 } else { m.blocks() * 512 };
    let shared = (kind == Kind::File && m.nlink() > 1).then(|| Shared { key: (LINKED, m.ino()), of: m.nlink().min(u32::MAX as u64 - 1) as u32, bytes: alloc });
    Entry { name, kind, alloc, listed: if kind == Kind::File { m.len() } else { 0 }, changed: m.mtime(), born: born(m), ino: m.ino(), shared, cloud: cloud(m), packed: flags(m) & PACKED != 0, mount: kind == Kind::Dir && m.dev() != dev, odd }
}

fn born(m: &std::fs::Metadata) -> i64 {
    let t = m.created().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(m.mtime(), |d| d.as_secs() as i64);
    // macOS moves this date back with an older "changed" date. Linux, where only the tests run, doesn't.
    if cfg!(target_os = "macos") { t } else { t.min(m.mtime()) }
}

pub const DATALESS: u32 = 0x4000_0000;
pub const PACKED: u32 = 0x20;

fn cloud(m: &std::fs::Metadata) -> bool {
    flags(m) & DATALESS != 0
}
/// The marks macOS puts on a file.
#[cfg(target_os = "macos")]
pub fn flags(m: &std::fs::Metadata) -> u32 {
    std::os::macos::fs::MetadataExt::st_flags(m)
}
#[cfg(not(target_os = "macos"))]
pub fn flags(_m: &std::fs::Metadata) -> u32 {
    0
}
