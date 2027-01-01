//! Does what was chosen, one thing after the other, and writes down what it did, so that it can be undone or
//! at least looked up.
use crate::disk::Kind;
use crate::find::{Item, Job, Way};
use crate::fmt::{count, size};
use crate::guard::{self, No, Now, Seen};
use crate::json::{self, J};
use crate::place::{inside, last, up, Mac};
use crate::remove::{self, Care, Going, Tally};
use crate::rules::{self, Back, GIT, TRUST};
use crate::tools::Do;

/// What only the Mac side can do.
pub trait Hands {
    fn now(&self) -> Now;
    /// Moves it to the Trash and tells where it lies there.
    fn trash(&self, p: &str) -> Result<String, String>;
    fn run(&self, d: &Do) -> Result<String, String>;
    /// Room really empty on the disk.
    fn free(&self) -> u64;
    fn time(&self) -> i64;
    /// Makes a copy that macOS keeps in less room.
    fn squeeze(&self, from: &str, to: &str) -> Result<(), String>;
    /// Two files change places in one step.
    fn swap(&self, a: &str, b: &str) -> Result<(), String>;
}

#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub title: String,
    pub app: String,
    pub way: Way,
}

impl Step {
    pub fn of(i: &Item, way: usize) -> Option<Step> {
        Some(Step { title: i.title.clone(), app: i.app.clone(), way: i.ways.get(way)?.clone() })
    }
    pub fn erases(&self) -> bool {
        self.way.jobs.iter().any(|j| matches!(j, Job::Erase { .. }))
    }
    /// Whether something would be gone that nothing brings back.
    pub fn for_good(&self) -> bool {
        self.way.back == Back::Never && self.way.jobs.iter().any(|j| !j.trashes() && !matches!(j, Job::Squeeze { .. }))
    }
    pub fn trashes(&self) -> bool {
        self.way.jobs.iter().any(Job::trashes)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Moved {
    pub from: String,
    pub to: String,
    pub ino: u64,
    pub size: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Done {
    pub title: String,
    pub erased: Tally,
    pub moved: Vec<Moved>,
    /// Files kept in less room now, and how much that gave back.
    pub squeezed: (u64, u64),
    /// Commands that ran.
    pub ran: Vec<String>,
    /// Left as it was, and why.
    pub left: Vec<(String, String)>,
    /// The app could not be taken away.
    pub app_stays: bool,
}
impl Done {
    pub fn nothing(&self) -> bool {
        self.erased.files == 0 && self.moved.is_empty() && self.ran.is_empty() && self.squeezed.0 == 0
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outcome {
    pub when: i64,
    pub before: u64,
    pub after: u64,
    pub done: Vec<Done>,
    pub stopped: bool,
}

pub fn run(mac: &Mac, steps: &[Step], hands: &dyn Hands, going: &Going, tell: &dyn Fn(usize, &str)) -> Outcome {
    use std::sync::atomic::Ordering::Relaxed;
    let mut out = Outcome { when: hands.time(), before: hands.free(), ..Outcome::default() };
    for (n, s) in steps.iter().enumerate() {
        if going.stop.load(Relaxed) {
            out.stopped = true;
            break;
        }
        tell(n, &s.title);
        // Asked anew for each: an app may have been opened meanwhile.
        let now = hands.now();
        let mut d = Done { title: s.title.clone(), ..Done::default() };
        for j in &s.way.jobs {
            if going.stop.load(Relaxed) {
                out.stopped = true;
                break;
            }
            job(mac, s, j, &now, hands, going, &mut d);
        }
        out.done.push(d);
    }
    out.after = hands.free();
    out
}

fn job(mac: &Mac, s: &Step, j: &Job, now: &Now, hands: &dyn Hands, going: &Going, d: &mut Done) {
    match j {
        Job::Erase { rule, path, ino, whole } => {
            let r = rules::by_id(rule);
            let quit = r.is_some_and(|r| r.has(rules::QUIT)) || rule == "avd-state";
            let ok = guard::may_erase(mac, rule, path).and_then(|_| {
                let kind = guard::seen(mac, path).map_or(Kind::Dir, |k| k.kind);
                guard::check(mac, path, Some(Seen { ino: *ino, kind }), now, if quit { &s.app } else { "" })
            });
            let dev = match ok {
                Ok(dev) => dev,
                Err(why) => return d.left.push((path.clone(), why.words())),
            };
            let made = ["project", "avd-state", "oldversion"].contains(&rule.as_str());
            let care = Care { dev, before: r.filter(|r| r.idle > 0).map(|r| hands.time() - r.idle as i64 * 86_400), git: made || r.is_some_and(|r| r.has(GIT)), trust: made || r.is_some_and(|r| r.has(TRUST)), libraries: rule == "trash" };
            match remove::erase(&mac.root, &mac.io(path), care, *whole, going) {
                Ok(t) => {
                    let e = &mut d.erased;
                    e.files += t.files;
                    e.bytes += t.bytes;
                    e.kept += t.kept;
                    e.failed += t.failed;
                    if e.such_as.is_empty() {
                        e.such_as = t.such_as;
                    }
                    if e.why.is_empty() {
                        e.why = t.why;
                    }
                }
                Err(e) => d.left.push((path.clone(), e.to_string())),
            }
        }
        Job::Squeeze { path, ino } => match crate::squeeze::squeeze(mac, hands, path, *ino, now) {
            Ok(n) => {
                if n > 0 {
                    d.squeezed = (d.squeezed.0 + 1, d.squeezed.1 + n);
                    going.bytes.fetch_add(n, std::sync::atomic::Ordering::Relaxed);
                }
            }
            Err(e) => d.left.push((path.clone(), e)),
        },
        Job::Trash { path, ino } | Job::App { path, ino, .. } | Job::Talk { path, ino } => {
            let Some(was) = guard::seen(mac, path) else { return d.left.push((path.clone(), No::NotThere.words())) };
            // When the app itself had to stay, its files stay with it.
            if d.app_stays {
                return d.left.push((path.clone(), "the app is still there".into()));
            }
            let was = Some(Seen { ino: *ino, kind: was.kind });
            let ok = match j {
                Job::App { id, .. } => guard::check_app(mac, path, was, now, id),
                Job::Talk { .. } => guard::check_talk(mac, path, was, now),
                // Whatever the app is: its data is not taken from under it.
                _ => guard::check(mac, path, was, now, if s.app.starts_with("com.google.android.studio") { "" } else { &s.app }),
            };
            if let Err(why) = ok {
                d.app_stays = matches!(j, Job::App { .. });
                return d.left.push((path.clone(), why.words()));
            }
            if guard::in_history(path) {
                return d.left.push((path.clone(), No::InGit.words()));
            }
            // It would only get another name there, and the way back for what was moved before would be lost.
            if guard::in_trash(mac, path) {
                return d.left.push((path.clone(), No::InTrash.words()));
            }
            let size = mac.io(path).symlink_metadata().map(|m| std::os::unix::fs::MetadataExt::blocks(&m) * 512).unwrap_or(0);
            match hands.trash(path) {
                Ok(to) => {
                    // What went has to be what was looked at.
                    if guard::seen(mac, &to).is_some_and(|x| x.ino != *ino) {
                        let back = std::fs::rename(mac.io(&to), mac.io(path)).is_ok();
                        return d.left.push((path.clone(), format!("{}{}", No::Changed.words(), if back { "" } else { "; it is in the Trash" })));
                    }
                    d.moved.push(Moved { from: path.clone(), to, ino: *ino, size });
                }
                Err(e) => {
                    d.app_stays = matches!(j, Job::App { .. });
                    d.left.push((path.clone(), e));
                }
            }
        }
        Job::Tool(t) => match hands.run(t) {
            Ok(_) if t.takes().is_some_and(|p| mac.exists(p)) => d.left.push((t.told(), "the tool said it was done, but it is still there".into())),
            Ok(_) => d.ran.push(t.told()),
            Err(e) => d.left.push((t.told(), e)),
        },
    }
}

/// Takes something out of the Trash again.
pub fn put_back(mac: &Mac, m: &Moved) -> Result<(), String> {
    match guard::seen(mac, &m.to) {
        Some(s) if s.ino == m.ino => {}
        _ => return Err(format!("“{}” is no longer in the Trash", last(&m.from))),
    }
    if mac.exists(&m.from) {
        return Err(format!("something new is called “{}” there now", last(&m.from)));
    }
    let _ = std::fs::create_dir_all(mac.io(up(&m.from)));
    std::fs::rename(mac.io(&m.to), mac.io(&m.from)).map_err(|e| e.to_string())
}

/// Erases for good only what Egret itself moved to the Trash, and only while it is still the same.
pub fn empty_ours(mac: &Mac, all: &[Moved], going: &Going) -> (Tally, usize) {
    use std::os::unix::fs::MetadataExt;
    let (mut t, mut gone) = (Tally::default(), 0);
    for m in all {
        let trash = inside(&m.to, &mac.full("~/.Trash")) || (m.to.starts_with("/Volumes/") && m.to.contains(&format!("/.Trashes/{}/", mac.uid)));
        if !trash || !guard::seen(mac, &m.to).is_some_and(|s| s.ino == m.ino && s.kind != Kind::Link) {
            continue;
        }
        let p = mac.io(&m.to);
        let Ok(meta) = p.symlink_metadata() else { continue };
        // Some disks give a number out again, so the size has to agree too.
        if meta.is_file() && meta.blocks() * 512 != m.size {
            continue;
        }
        if let Ok(x) = remove::erase(&mac.root, &p, Care { dev: meta.dev(), before: None, git: true, trust: true, libraries: true }, true, going) {
            t.files += x.files;
            t.bytes += x.bytes;
            t.failed += x.failed;
            if !mac.exists(&m.to) {
                gone += 1;
            }
        }
    }
    (t, gone)
}

// ---- before and after, in words -----------------------------------------------------------------------------------------

/// What is about to happen, for the question before it does.
pub fn ask(steps: &[Step]) -> (String, String) {
    let frees: u64 = steps.iter().map(|s| s.way.frees).sum();
    let trash: u64 = steps.iter().filter(|s| s.trashes()).map(|s| s.way.frees).sum();
    let mut t = String::new();
    let mut part = |head: &str, v: Vec<&Step>| {
        if v.is_empty() {
            return;
        }
        if !t.is_empty() {
            t.push('\n');
        }
        t.push_str(head);
        t.push('\n');
        for s in v.iter().take(14) {
            t.push_str(&format!("•  {}, {}\n", s.title, size(s.way.frees)));
        }
        if v.len() > 14 {
            t.push_str(&format!("•  and {} more\n", v.len() - 14));
        }
    };
    part("Erased for good. It comes back when it is needed:", steps.iter().filter(|s| s.erases() && s.way.back != Back::Never).collect());
    part("Erased for good. It can't be undone:", steps.iter().filter(|s| s.erases() && s.way.back == Back::Never).collect());
    part("Moved to the Trash, where you can take it back:", steps.iter().filter(|s| s.trashes()).collect());
    part("Cleaned by the tool that made it. It can't be undone:", steps.iter().filter(|s| s.way.jobs.iter().any(|j| matches!(j, Job::Tool(_)))).collect());
    if trash > 0 {
        t.push_str(&format!("\nThe {} in the Trash come free when it is emptied.", size(trash)));
    }
    (format!("Clear {}?", size(frees)), t.trim_end().into())
}

/// What happened, measured and not guessed.
/// The large words, what else is worth saying, and what stayed and why.
pub fn told(o: &Outcome) -> (String, Vec<String>, Vec<String>) {
    let real = o.after.saturating_sub(o.before);
    let moved: usize = o.done.iter().map(|d| d.moved.len()).sum();
    let erased: u64 = o.done.iter().map(|d| d.erased.bytes).sum();
    let ran = o.done.iter().any(|d| !d.ran.is_empty());
    let head = if real >= 10_000_000 {
        format!("{} came free", size(real))
    } else if moved > 0 {
        "Moved to the Trash".into()
    } else if erased > 0 || ran {
        "Cleaned".into()
    } else {
        "Nothing was cleaned".into()
    };
    let mut t = vec![format!("{} of your disk are empty now.", size(o.after))];
    if moved > 0 {
        t.push(format!("{} in the Trash. The room comes free when you empty it.", if moved == 1 { "One thing lies".into() } else { format!("{moved} things lie") }));
    }
    if erased > real + real / 3 + 500_000_000 {
        t.push(format!("I erased {}, but macOS has not given all of it back yet. Snapshots hold what was deleted for up to a day.", size(erased)));
    }
    if ran {
        t.push("Docker and Xcode can take a few minutes to hand their room back.".into());
    }
    let kept: u64 = o.done.iter().map(|d| d.erased.kept).sum();
    if kept > 0 {
        let such = o.done.iter().find(|d| !d.erased.such_as.is_empty()).map_or("", |d| &d.erased.such_as);
        t.push(format!("I left {} that could be yours, such as {such}.", count(kept, "file")));
    }
    let left: Vec<String> = o.done.iter().filter(|d| !d.left.is_empty()).map(|d| format!("{}{} stayed, because {}.", if d.nothing() { "" } else { "Part of " }, d.title, d.left[0].1)).collect();
    let failed: u64 = o.done.iter().map(|d| d.erased.failed).sum();
    if failed > 0 {
        t.push(format!("macOS kept {} it didn't let me erase.", count(failed, "file")));
    }
    if o.stopped {
        t.push("You stopped it before the end.".into());
    }
    (head, t, left)
}

// ---- the record --------------------------------------------------------------------------------------------------------------

pub fn write(all: &[Outcome]) -> String {
    let one = |o: &Outcome| {
        J::Map(vec![
            ("when".into(), json::n(o.when.max(0) as u64)),
            ("before".into(), json::n(o.before)),
            ("after".into(), json::n(o.after)),
            ("done".into(), J::List(o.done.iter().map(|d| {
                J::Map(vec![
                    ("title".into(), json::s(&d.title)),
                    ("files".into(), json::n(d.erased.files)),
                    ("bytes".into(), json::n(d.erased.bytes)),
                    ("squeezed".into(), J::List(vec![json::n(d.squeezed.0), json::n(d.squeezed.1)])),
                    ("ran".into(), J::List(d.ran.iter().map(|r| json::s(r)).collect())),
                    ("moved".into(), J::List(d.moved.iter().map(|m| J::Map(vec![("from".into(), json::s(&m.from)), ("to".into(), json::s(&m.to)), ("ino".into(), json::s(&m.ino.to_string())), ("size".into(), json::n(m.size))])).collect())),
                    ("left".into(), J::List(d.left.iter().map(|l| J::List(vec![json::s(&l.0), json::s(&l.1)])).collect())),
                ])
            }).collect())),
        ])
    };
    J::List(all.iter().map(one).collect()).write()
}

pub fn read(t: &str) -> Vec<Outcome> {
    let Some(j) = json::read(t) else { return vec![] };
    j.list()
        .iter()
        .map(|o| Outcome {
            when: o.get("when").big() as i64,
            before: o.get("before").big(),
            after: o.get("after").big(),
            stopped: false,
            done: o.get("done").list().iter().map(|d| Done {
                app_stays: false,
                title: d.get("title").str().into(),
                erased: Tally { files: d.get("files").big(), bytes: d.get("bytes").big(), ..Tally::default() },
                squeezed: match d.get("squeezed").list() {
                    [a, b] => (a.big(), b.big()),
                    _ => (0, 0),
                },
                ran: d.get("ran").list().iter().map(|r| r.str().into()).collect(),
                moved: d.get("moved").list().iter().map(|m| Moved { from: m.get("from").str().into(), to: m.get("to").str().into(), ino: m.get("ino").str().parse().unwrap_or(0), size: m.get("size").big() }).collect(),
                left: d.get("left").list().iter().filter_map(|l| Some((l.list().first()?.str().into(), l.list().get(1)?.str().into()))).collect(),
            }).collect(),
        })
        .collect()
}
