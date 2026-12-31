//! A made-up Mac on this computer's disk: real files, real links, real sizes.
#![allow(dead_code)]
use egret_core::apps::{App, Apps};
use egret_core::clean::Hands;
use egret_core::find::{find, Found, Item, Phone, Volume, World};
use egret_core::guard::Now;
use egret_core::place::Mac;
use egret_core::scan::{scan, Options, Progress, Scan};
use egret_core::tools::{Bins, Do, Docker, Runtime, Sim};
use std::cell::RefCell;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

pub const MB: u64 = 1_000_000;
pub const DAY: i64 = 86_400;
static N: AtomicU32 = AtomicU32::new(0);

pub struct Fake {
    pub mac: Mac,
    pub apps: Apps,
    pub now: i64,
    pub docker: Option<Docker>,
    pub sims: Vec<Sim>,
    pub runtimes: Vec<Runtime>,
    pub snapshots: Vec<String>,
    pub brew: u64,
    pub phones: Vec<Phone>,
    pub drive: Option<String>,
    pub extra_used: u64,
    /// Commands that were run, and files said to be open.
    pub ran: RefCell<Vec<String>>,
    pub open: Vec<(String, String)>,
    pub running: Vec<String>,
    /// Something that goes wrong while a copy is made.
    pub trick: Option<Trick>,
    /// And at the very moment two files change places, the first time.
    pub at_swap: RefCell<Option<Trick>>,
}
pub type Trick = Box<dyn Fn(&Fake, &Path, &Path)>;

impl Drop for Fake {
    fn drop(&mut self) {
        let _ = std::process::Command::new("chmod").args(["-R", "u+rwx"]).arg(&self.mac.root).status();
        let _ = fs::remove_dir_all(&self.mac.root);
    }
}

/// Takes so many bytes on the disk for a file, without writing them.
#[cfg(target_os = "macos")]
fn take_room(fd: i32, bytes: i64) -> bool {
    let mut a = libc::fstore_t { fst_flags: libc::F_ALLOCATEALL, fst_posmode: libc::F_PEOFPOSMODE, fst_offset: 0, fst_length: bytes, fst_bytesalloc: 0 };
    unsafe { libc::fcntl(fd, libc::F_PREALLOCATE, &mut a) != -1 }
}
#[cfg(not(target_os = "macos"))]
fn take_room(fd: i32, bytes: i64) -> bool {
    unsafe { libc::posix_fallocate(fd, 0, bytes) == 0 }
}

pub fn app(id: &str, name: &str) -> App {
    App { id: id.into(), name: name.into(), path: format!("/Applications/{name}.app"), ..App::default() }
}

impl Fake {
    pub fn new() -> Fake {
        let base = std::env::var("EGRET_TMP").unwrap_or_else(|_| "/var/tmp".into());
        let root = PathBuf::from(format!("{base}/egret-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
        fs::create_dir_all(root.join("Users/j")).unwrap();
        let root = root.canonicalize().unwrap();
        let uid = fs::metadata(&root).unwrap().uid();
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
        let f = Fake { mac: Mac { root, home: "/Users/j".into(), uid }, apps: Apps { sure: true, ..Apps::default() }, now, docker: None, sims: vec![], runtimes: vec![], snapshots: vec![], brew: 0, phones: vec![], drive: None, extra_used: 0, ran: RefCell::default(), open: vec![], running: vec![], trick: None, at_swap: RefCell::default() };
        for d in ["~/Library/Caches", "~/Library/Application Support", "~/Library/Containers", "~/Documents", "~/Downloads", "~/.Trash", "/Applications", "/Volumes"] {
            f.dir(d);
        }
        f
    }
    pub fn io(&self, p: &str) -> PathBuf {
        self.mac.io(&self.mac.full(p))
    }
    pub fn dir(&self, p: &str) -> &Self {
        fs::create_dir_all(self.io(p)).unwrap();
        self
    }
    /// A file with so many bytes really taken on the disk.
    pub fn file(&self, p: &str, bytes: u64) -> &Self {
        self.sparse(p, bytes, bytes)
    }
    /// Looks `listed` large, takes `real`.
    pub fn sparse(&self, p: &str, listed: u64, real: u64) -> &Self {
        use std::os::fd::AsRawFd;
        let io = self.io(p);
        fs::create_dir_all(io.parent().unwrap()).unwrap();
        let f = fs::File::create(&io).unwrap();
        if real > 0 {
            assert!(take_room(f.as_raw_fd(), real as i64), "no room for the made-up disk");
        }
        f.set_len(listed).unwrap();
        self
    }
    pub fn text(&self, p: &str, t: impl AsRef<[u8]>) -> &Self {
        let io = self.io(p);
        fs::create_dir_all(io.parent().unwrap()).unwrap();
        fs::write(io, t).unwrap();
        self
    }
    /// Writes over the beginning of a file.
    pub fn begins(&self, p: &str, at: u64, t: &[u8]) -> &Self {
        use std::os::unix::fs::FileExt;
        fs::OpenOptions::new().write(true).open(self.io(p)).unwrap().write_all_at(t, at).unwrap();
        self
    }
    pub fn link(&self, p: &str, to: &str) -> &Self {
        let io = self.io(p);
        fs::create_dir_all(io.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(to, io).unwrap();
        self
    }
    /// A link that works here too, since the made-up disk lies in a folder.
    pub fn real_link(&self, p: &str, to: &str) -> &Self {
        let io = self.io(p);
        fs::create_dir_all(io.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(self.io(to), io).unwrap();
        self
    }
    pub fn hard(&self, p: &str, to: &str) -> &Self {
        let io = self.io(p);
        fs::create_dir_all(io.parent().unwrap()).unwrap();
        fs::hard_link(self.io(to), io).unwrap();
        self
    }
    /// Makes everything in there look as old as this.
    pub fn old(&self, p: &str, days: i64) -> &Self {
        fn go(p: &Path, t: i64) {
            let m = p.symlink_metadata().unwrap();
            if m.is_dir() {
                for e in fs::read_dir(p).unwrap() {
                    go(&e.unwrap().path(), t);
                }
            }
            let c = std::ffi::CString::new(p.to_str().unwrap()).unwrap();
            let ts = libc::timespec { tv_sec: t, tv_nsec: 0 };
            unsafe { libc::utimensat(libc::AT_FDCWD, c.as_ptr(), [ts, ts].as_ptr(), libc::AT_SYMLINK_NOFOLLOW) };
        }
        go(&self.io(p), self.now - days * DAY);
        self
    }
    pub fn there(&self, p: &str) -> bool {
        self.mac.exists(&self.mac.full(p))
    }
    pub fn has(&mut self, id: &str, name: &str) -> &mut Self {
        self.apps.all.push(app(id, name));
        self
    }

    pub fn scan(&self) -> Scan {
        let o = match &self.drive {
            Some(d) => Options::drive(d, &self.mac),
            None => Options::whole(&self.mac),
        };
        scan(&o, &Progress::default()).unwrap()
    }
    pub fn find(&self) -> Found {
        self.find_in(&self.scan())
    }
    pub fn find_in(&self, s: &Scan) -> Found {
        let mut apps = self.apps.clone();
        apps.running = self.running.clone();
        apps.commands = egret_core::apps::commands(&self.mac);
        find(&World { mac: &self.mac, scan: s, apps: &apps, now: self.now, drive: self.drive.clone(), volume: Volume { total: 245_000 * MB, free: 29_000 * MB, easy: 29_000 * MB, used: s.top.size + self.extra_used, others: vec![] }, docker: self.docker.clone(), bins: Bins { docker: Some("/usr/local/bin/docker".into()), brew: Some("/opt/homebrew/bin/brew".into()), npm: Some("/opt/homebrew/bin/npm".into()), conda: Some("/opt/homebrew/bin/conda".into()) }, sims: self.sims.clone(), runtimes: self.runtimes.clone(), snapshots: self.snapshots.clone(), brew: self.brew, phones: self.phones.clone(), talks: &egret_core::talks::talks(&self.mac, self.now, &[]) })
    }
    /// Every file with its size, link or not, to compare before and after.
    pub fn all(&self) -> Vec<String> {
        fn go(p: &Path, root: &Path, v: &mut Vec<String>) {
            let Ok(m) = p.symlink_metadata() else { return };
            if m.is_dir() {
                let Ok(d) = fs::read_dir(p) else { return };
                for e in d.flatten() {
                    go(&e.path(), root, v);
                }
            } else {
                v.push(format!("/{} {}", p.strip_prefix(root).unwrap().display(), m.len()));
            }
        }
        let mut v = vec![];
        go(&self.mac.root, &self.mac.root, &mut v);
        v.sort();
        v
    }
}

impl Hands for Fake {
    fn now(&self) -> Now {
        Now { open: self.open.iter().map(|o| (self.mac.full(&o.0), o.1.clone())).collect(), running: self.running.clone() }
    }
    fn trash(&self, p: &str) -> Result<String, String> {
        let n = p.rsplit('/').next().unwrap();
        for i in 0..1000 {
            let to = format!("{}/.Trash/{n}{}", self.mac.home, if i == 0 { String::new() } else { format!(" {i}") });
            if !self.mac.exists(&to) {
                fs::rename(self.mac.io(p), self.mac.io(&to)).map_err(|e| e.to_string())?;
                return Ok(to);
            }
        }
        Err("full".into())
    }
    fn run(&self, d: &Do) -> Result<String, String> {
        self.ran.borrow_mut().push(d.told());
        Ok(String::new())
    }
    fn free(&self) -> u64 {
        0
    }
    fn time(&self) -> i64 {
        self.now
    }
    /// A copy with holes where there were zeros: here that is what takes less room.
    fn squeeze(&self, from: &str, to: &str) -> Result<(), String> {
        use std::os::unix::fs::FileExt;
        let (a, b) = (self.mac.io(from), self.mac.io(to));
        let all = fs::read(&a).map_err(|e| e.to_string())?;
        let f = fs::File::create(&b).map_err(|e| e.to_string())?;
        f.set_len(all.len() as u64).unwrap();
        for (i, c) in all.chunks(4096).enumerate() {
            if c.iter().any(|x| *x != 0) {
                f.write_all_at(c, i as u64 * 4096).unwrap();
            }
        }
        // APFS fills the holes of a small file, so there they are made afterwards.
        #[cfg(target_os = "macos")]
        for (i, c) in all.chunks(4096).enumerate() {
            use std::os::fd::AsRawFd;
            if c.len() == 4096 && c.iter().all(|x| *x == 0) {
                let hole = libc::fpunchhole_t { fp_flags: 0, reserved: 0, fp_offset: i as i64 * 4096, fp_length: 4096 };
                assert_eq!(unsafe { libc::fcntl(f.as_raw_fd(), libc::F_PUNCHHOLE, &hole) }, 0);
            }
        }
        let m = fs::metadata(&a).unwrap();
        f.set_permissions(m.permissions()).unwrap();
        if let Some(t) = &self.trick {
            t(self, &a, &b);
        }
        Ok(())
    }
    fn swap(&self, a: &str, b: &str) -> Result<(), String> {
        let t = self.at_swap.borrow_mut().take();
        if let Some(t) = t {
            t(self, &self.mac.io(a), &self.mac.io(b));
        }
        let c = |p: &str| std::ffi::CString::new(self.mac.io(p).to_str().unwrap()).unwrap();
        let (a, b) = (c(a), c(b));
        #[cfg(target_os = "macos")]
        let r = unsafe { libc::renamex_np(a.as_ptr(), b.as_ptr(), libc::RENAME_SWAP) };
        #[cfg(not(target_os = "macos"))]
        let r = unsafe { libc::renameat2(libc::AT_FDCWD, a.as_ptr(), libc::AT_FDCWD, b.as_ptr(), libc::RENAME_EXCHANGE) };
        if r == 0 { Ok(()) } else { Err(std::io::Error::last_os_error().to_string()) }
    }
}

pub fn get<'a>(f: &'a Found, id: &str) -> &'a Item {
    f.items.iter().find(|i| i.id == id).unwrap_or_else(|| panic!("no {id} in {:#?}", f.items.iter().map(|i| &i.id).collect::<Vec<_>>()))
}
pub fn none(f: &Found, id: &str) -> bool {
    !f.items.iter().any(|i| i.id.starts_with(id))
}
pub fn near(a: u64, b: u64) -> bool {
    a.abs_diff(b) < b / 50 + 200_000
}
