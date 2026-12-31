//! Goes through a whole disk with several threads and adds up what each folder really takes. Small things are
//! added to their folder and forgotten, so a disk with millions of files stays small in memory.
use crate::disk::{self, Entry, Kind, Shared};
use crate::place::{join, Mac};
use crate::projects;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed, Ordering::SeqCst};
use std::sync::{Arc, Condvar, Mutex};

/// Signs that something of the person's own making lies in a folder.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Work {
    pub documents: u32,
    pub designs: u32,
    pub media: u32,
    /// Keys that sign apps or open doors. Losing one can't be mended.
    pub keys: u32,
    /// Folders with their own version history (git).
    pub repos: u32,
    /// One of them, to show.
    pub such_as: String,
}
impl Work {
    pub fn any(&self) -> u32 {
        self.documents + self.designs + self.keys + self.repos
    }
    fn add(&mut self, o: Work) {
        self.documents += o.documents;
        self.designs += o.designs;
        self.media += o.media;
        self.keys += o.keys;
        self.repos += o.repos;
        if self.such_as.is_empty() || (o.keys > 0 && !o.such_as.is_empty()) {
            self.such_as = o.such_as;
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Node {
    pub name: String,
    pub kind: Kind,
    /// Room taken on the disk. Files with several names or copies that share their blocks count once.
    pub size: u64,
    /// The part of it that comes free when this, and nothing else, goes.
    pub frees: u64,
    /// The size as a list would show it.
    pub listed: u64,
    pub files: u64,
    /// The latest change of a file inside, leaving out what tools make by themselves.
    pub changed: i64,
    pub born: i64,
    /// Size of what is only in the cloud.
    pub cloud: u64,
    /// Folders inside that macOS did not let Egret see.
    pub closed: u32,
    pub ino: u64,
    pub odd: bool,
    pub work: Option<Box<Work>>,
    /// The larger things inside, largest first.
    pub kids: Vec<Node>,
}

impl Node {
    pub fn kid(&self, name: &str) -> Option<&Node> {
        self.kids.iter().find(|k| k.name == name).or_else(|| {
            let l = name.to_lowercase();
            self.kids.iter().find(|k| k.name.to_lowercase() == l)
        })
    }
    /// The node at this place below this one.
    pub fn at(&self, p: &str) -> Option<&Node> {
        p.split('/').filter(|c| !c.is_empty()).try_fold(self, |n, c| n.kid(c))
    }
    pub fn work(&self) -> Work {
        self.work.as_deref().cloned().unwrap_or_default()
    }
}

#[derive(Default)]
pub struct Progress {
    pub files: AtomicU64,
    pub bytes: AtomicU64,
    pub stop: AtomicBool,
    pub place: Mutex<String>,
}

#[derive(Clone)]
pub struct Scan {
    pub top: Node,
    /// Places macOS kept closed, the first few hundred.
    pub closed: Vec<String>,
    pub projects: Vec<projects::Spot>,
    pub secs: f64,
    pub stopped: bool,
}

pub struct Options {
    /// The folder to open, and what the Mac calls it.
    pub open: PathBuf,
    pub called: String,
    /// Places left out, as the Mac names them.
    pub skip: Vec<String>,
    pub threads: usize,
    /// Folders and files smaller than this are only added up.
    pub small_dir: u64,
    pub small_file: u64,
}

impl Options {
    pub fn whole(mac: &Mac) -> Options {
        let data = mac.root.join("System/Volumes/Data");
        let open = if mac.root == Path::new("/") && data.is_dir() { data } else { mac.root.clone() };
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(2, 8);
        Options { open, called: "/".into(), skip: vec!["/System/Volumes".into(), "/Volumes".into(), "/dev".into()], threads, small_dir: 1_000_000, small_file: 2_000_000 }
    }
    pub fn drive(at: &str, mac: &Mac) -> Options {
        Options { open: mac.io(at), called: at.into(), skip: vec![], ..Options::whole(mac) }
    }
}

#[derive(Default)]
struct Sum {
    size: u64,
    frees: u64,
    listed: u64,
    files: u64,
    changed: i64,
    cloud: u64,
    closed: u32,
    work: Work,
    kids: Vec<Node>,
    /// Shared blocks some of whose other holders have not been met yet: how many were, and how much it is.
    shared: HashMap<(u8, u64), (u32, u32, u64)>,
}

impl Sum {
    fn meet(&mut self, key: (u8, u64), seen: u32, of: u32, bytes: u64) {
        let e = self.shared.entry(key).or_insert((0, of, 0));
        if e.0 > 0 {
            // Counted on both sides, but it is there only once.
            self.size -= bytes.min(e.2);
        }
        e.0 += seen;
        e.2 = e.2.max(bytes);
        if e.0 >= e.1 && e.1 != u32::MAX {
            self.frees += e.2;
            self.shared.remove(&key);
        }
    }
    fn file(&mut self, e: &Entry) {
        self.files += 1;
        self.listed += e.listed;
        self.size += e.alloc;
        match e.shared {
            Some(Shared { key, of, bytes }) => {
                self.frees += e.alloc - bytes.min(e.alloc);
                self.meet(key, 1, of, bytes);
            }
            None => self.frees += e.alloc,
        }
        if e.cloud {
            self.cloud += e.listed;
        }
    }
    fn fold(&mut self, mut o: Sum, changes: bool) {
        self.size += o.size;
        self.frees += o.frees;
        self.listed += o.listed;
        self.files += o.files;
        self.cloud += o.cloud;
        self.closed += o.closed;
        if changes {
            self.changed = self.changed.max(o.changed);
        }
        self.work.add(std::mem::take(&mut o.work));
        // The smaller lot goes into the larger one.
        if o.shared.len() > self.shared.len() {
            std::mem::swap(&mut self.shared, &mut o.shared);
        }
        for (k, (seen, of, bytes)) in o.shared {
            self.meet(k, seen, of, bytes);
        }
    }
}

struct Dir {
    parent: Option<Arc<Dir>>,
    left: AtomicUsize,
    sum: Mutex<Sum>,
    entry: Entry,
    path: String,
    /// Made by a tool: what changes in there says nothing about the person's own work.
    made: bool,
    /// The outermost such folder, or a version history.
    aside: bool,
}

struct Pool<'a> {
    todo: Mutex<Vec<Arc<Dir>>>,
    bell: Condvar,
    busy: AtomicUsize,
    done: Mutex<Option<Node>>,
    closed: Mutex<Vec<String>>,
    spots: Mutex<Vec<projects::Spot>>,
    opts: &'a Options,
    dev: u64,
    pro: &'a Progress,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn scan(opts: &Options, pro: &Progress) -> std::io::Result<Scan> {
    use std::os::unix::fs::MetadataExt;
    let from = std::time::Instant::now();
    let meta = disk::open_dir(&opts.open)?.metadata()?;
    let entry = disk::from_meta(opts.called.clone(), false, &meta, meta.dev());
    let top = Arc::new(Dir { parent: None, left: AtomicUsize::new(1), sum: Mutex::default(), entry, path: opts.called.clone(), made: false, aside: false });
    let pool = Pool { todo: Mutex::new(vec![top]), bell: Condvar::new(), busy: AtomicUsize::new(1), done: Mutex::default(), closed: Mutex::default(), spots: Mutex::default(), opts, dev: meta.dev(), pro };
    std::thread::scope(|s| {
        for _ in 0..opts.threads.max(1) {
            s.spawn(|| pool.work());
        }
    });
    let mut spots = std::mem::take(&mut *lock(&pool.spots));
    spots.sort_by(|a, b| a.path.cmp(&b.path));
    let mut closed = std::mem::take(&mut *lock(&pool.closed));
    closed.sort();
    let top = lock(&pool.done).take().ok_or(std::io::ErrorKind::Interrupted)?;
    Ok(Scan { top, closed, projects: spots, secs: from.elapsed().as_secs_f64(), stopped: pro.stop.load(Relaxed) })
}

impl Pool<'_> {
    fn work(&self) {
        let mut list = vec![];
        loop {
            let d = {
                let mut t = lock(&self.todo);
                loop {
                    if let Some(d) = t.pop() {
                        break d;
                    }
                    if self.busy.load(SeqCst) == 0 {
                        return;
                    }
                    t = self.bell.wait(t).unwrap_or_else(|e| e.into_inner());
                }
            };
            self.look(&d, &mut list);
            self.finish(d);
            if self.busy.fetch_sub(1, SeqCst) == 1 {
                let _t = lock(&self.todo);
                self.bell.notify_all();
            }
        }
    }

    fn look(&self, d: &Arc<Dir>, list: &mut Vec<Entry>) {
        if self.pro.stop.load(Relaxed) {
            return;
        }
        let rel = d.path[self.opts.called.len()..].trim_start_matches('/');
        let at = if rel.is_empty() { self.opts.open.clone() } else { self.opts.open.join(rel) };
        if d.path.matches('/').count() <= 5 {
            *lock(&self.pro.place) = d.path.clone();
        }
        list.clear();
        match disk::list(&at, list) {
            // Another disk was put here: not ours to count.
            Ok(dev) if dev != self.dev => return,
            Ok(_) => {}
            Err(e) => {
                if e.kind() != std::io::ErrorKind::NotFound {
                    lock(&d.sum).closed += 1;
                    let mut c = lock(&self.closed);
                    if c.len() < 300 {
                        c.push(d.path.clone());
                    }
                }
                return;
            }
        }
        let mut made: Vec<&'static str> = vec![];
        if !d.made {
            if let Some(s) = projects::spot(&d.path, list) {
                made = s.made.clone();
                lock(&self.spots).push(s);
            }
        }
        let (mut sum, mut dirs) = (Sum::default(), vec![]);
        let mut bytes = 0;
        for e in list.drain(..) {
            if e.kind == Kind::Dir {
                let path = join(&d.path, &e.name);
                if e.mount || e.cloud || e.odd || self.opts.skip.contains(&path) {
                    // Opening a folder that is only in the cloud would download it.
                    continue;
                }
                let git = e.name == ".git";
                if git && !d.made {
                    sum.work.repos += 1;
                }
                let aside = git || made.iter().any(|m| *m == e.name);
                dirs.push(Arc::new(Dir { parent: Some(d.clone()), left: AtomicUsize::new(1), sum: Mutex::default(), made: d.made || aside, aside, path, entry: e }));
                continue;
            }
            sum.file(&e);
            bytes += e.alloc;
            if e.kind != Kind::File {
                continue;
            }
            if e.name != ".DS_Store" {
                sum.changed = sum.changed.max(e.changed);
            }
            if !d.made {
                mark(&mut sum.work, &e.name);
            }
            if e.alloc >= self.opts.small_file {
                let frees = e.alloc - e.shared.filter(|s| s.of > 1).map_or(0, |s| s.bytes).min(e.alloc);
                sum.kids.push(Node { kind: e.kind, size: e.alloc, frees, listed: e.listed, files: 1, changed: e.changed, born: e.born, cloud: 0, closed: 0, ino: e.ino, odd: e.odd, work: None, kids: vec![], name: e.name });
            }
        }
        self.pro.files.fetch_add(sum.files, Relaxed);
        self.pro.bytes.fetch_add(bytes, Relaxed);
        {
            let mut s = lock(&d.sum);
            let kids = std::mem::take(&mut sum.kids);
            s.fold(sum, true);
            s.kids.extend(kids);
        }
        if !dirs.is_empty() {
            d.left.fetch_add(dirs.len(), SeqCst);
            self.busy.fetch_add(dirs.len(), SeqCst);
            lock(&self.todo).extend(dirs);
            self.bell.notify_all();
        }
    }

    /// Once everything inside a folder is added up, it goes to the folder around it.
    fn finish(&self, d: Arc<Dir>) {
        let mut d = d;
        while d.left.fetch_sub(1, SeqCst) == 1 {
            let mut s = std::mem::take(&mut *lock(&d.sum));
            let mut kids = std::mem::take(&mut s.kids);
            kids.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.name.cmp(&b.name)));
            kids.shrink_to_fit();
            let work = (s.work != Work::default()).then(|| Box::new(s.work.clone()));
            let node = Node { name: d.entry.name.clone(), kind: Kind::Dir, size: s.size, frees: s.frees, listed: s.listed, files: s.files, changed: s.changed, born: d.entry.born, cloud: s.cloud, closed: s.closed, ino: d.entry.ino, odd: d.entry.odd, work, kids };
            let Some(p) = d.parent.clone() else {
                *lock(&self.done) = Some(node);
                return;
            };
            {
                let mut ps = lock(&p.sum);
                ps.fold(s, !d.aside);
                // The Trash is always in it, since Egret will put things there.
                if node.size >= self.opts.small_dir || node.cloud >= self.opts.small_dir || node.name == ".Trash" {
                    ps.kids.push(node);
                }
            }
            d = p;
        }
    }
}

fn mark(w: &mut Work, name: &str) {
    let Some((stem, ext)) = name.rsplit_once('.') else { return };
    if stem.is_empty() || ext.len() > 14 || !ext.is_ascii() {
        return;
    }
    let mut b = [0u8; 14];
    b[..ext.len()].copy_from_slice(ext.as_bytes());
    b[..ext.len()].make_ascii_lowercase();
    let n = match &b[..ext.len()] {
        b"doc" | b"docx" | b"xls" | b"xlsx" | b"ppt" | b"pptx" | b"pages" | b"numbers" | b"key" | b"odt" | b"ods" | b"rtf" | b"epub" => {
            // "key" is both a slide show and a secret; either is worth keeping.
            &mut w.documents
        }
        b"psd" | b"psb" | b"ai" | b"sketch" | b"fig" | b"xd" | b"indd" | b"afphoto" | b"afdesign" | b"af" | b"blend" | b"ma" | b"mb" | b"max" | b"c4d" | b"aep" | b"prproj" | b"drp" | b"veg" | b"kra" | b"clip" | b"procreate" | b"skp" | b"dwg" | b"als" | b"flp" | b"logicx" | b"band" => &mut w.designs,
        b"mov" | b"mp4" | b"m4v" | b"mkv" | b"avi" | b"cr2" | b"cr3" | b"nef" | b"arw" | b"dng" | b"heic" | b"raf" => &mut w.media,
        b"jks" | b"keystore" | b"p12" | b"pfx" | b"p8" | b"mobileprovision" | b"kdbx" | b"pem" | b"ppk" | b"wallet" => &mut w.keys,
        _ => return,
    };
    *n += 1;
    if w.such_as.is_empty() {
        w.such_as = name.into();
    }
}
