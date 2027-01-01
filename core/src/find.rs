//! Turns a scanned disk into things a person can decide about: what it is, whose it is, what happens if it
//! goes, how sure that is, and the right way to clear it.
use crate::apps::{Apps, Here, Owner};
use crate::disk::Kind;
use crate::fmt::{self, ago, count, days, pretty, size, GB, MB};
use crate::guard;
use crate::place::{fits, in_or_at, inside, join, last, up, Mac};
use crate::projects::{self, Kept, Spot};
use crate::rules::{self, Back, Cat, Class, How, Rule, BY_APP, EACH, FAMILY, QUIT, RULES, TRUST, WHOLE};
use crate::scan::{Node, Scan};
use crate::sniff::{self, Is};
use crate::tools::{Bins, Do, Docker, Runtime, Sim};
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Sure {
    Low,
    Fair,
    High,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Job {
    /// What is in it goes for good, by the rule of this name. `whole`: the thing itself too.
    Erase { rule: String, path: String, ino: u64, whole: bool },
    Trash { path: String, ino: u64 },
    /// An app, to the Trash. It has rules of its own, since nothing else may touch the Applications folder.
    App { path: String, ino: u64, id: String },
    /// One conversation with an AI agent, or a file of it, to the Trash.
    Talk { path: String, ino: u64 },
    /// Kept in less room. Nothing in it changes.
    Squeeze { path: String, ino: u64 },
    Tool(Do),
}

impl Job {
    pub fn path(&self) -> Option<&str> {
        match self {
            Job::Erase { path, .. } | Job::Trash { path, .. } | Job::App { path, .. } | Job::Talk { path, .. } | Job::Squeeze { path, .. } => Some(path),
            Job::Tool(_) => None,
        }
    }
    pub fn trashes(&self) -> bool {
        matches!(self, Job::Trash { .. } | Job::App { .. } | Job::Talk { .. })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Way {
    /// What the button says.
    pub name: String,
    pub gone: String,
    pub frees: u64,
    pub back: Back,
    pub jobs: Vec<Job>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub name: String,
    pub path: String,
    pub size: u64,
    pub note: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: String,
    pub title: String,
    pub what: String,
    pub owner: String,
    /// Bundle id, for the picture and to see whether the app is open.
    pub app: String,
    pub cat: Cat,
    pub class: Class,
    pub size: u64,
    pub frees: u64,
    pub listed: u64,
    pub changed: i64,
    pub sure: Sure,
    /// How Egret knows.
    pub why: Vec<String>,
    /// Advice, and how to do it where Egret does not.
    pub hint: String,
    pub parts: Vec<Part>,
    /// Where it is, for Finder.
    pub place: String,
    pub ways: Vec<Way>,
    /// Name of the app that has to be closed first.
    pub open: Option<String>,
    /// Chosen to begin with.
    pub ticked: bool,
    /// The size is only the most it can be.
    pub upto: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Volume {
    pub total: u64,
    /// Really empty.
    pub free: u64,
    /// With what macOS throws out by itself when room is needed. Finder shows this one.
    pub easy: u64,
    /// Taken on the disk that was looked through.
    pub used: u64,
    /// The other parts of the same disk, such as macOS itself.
    pub others: Vec<(String, u64)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Phone {
    pub path: String,
    pub name: String,
    pub date: i64,
}

pub struct World<'a> {
    pub mac: &'a Mac,
    pub scan: &'a Scan,
    pub apps: &'a Apps,
    pub now: i64,
    /// Where the disk is that was looked through, when it is not the Mac's own.
    pub drive: Option<String>,
    pub volume: Volume,
    pub docker: Option<Docker>,
    pub bins: Bins,
    pub sims: Vec<Sim>,
    pub runtimes: Vec<Runtime>,
    pub snapshots: Vec<String>,
    pub brew: u64,
    pub phones: Vec<Phone>,
    pub talks: &'a [crate::talks::Talk],
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bucket {
    pub name: String,
    pub size: u64,
    pub parts: Vec<Part>,
}

#[derive(Clone, Debug, Default)]
pub struct Found {
    /// Largest gain first within each class.
    pub items: Vec<Item>,
    /// Room taken by kind; everything on the disk is in one of them.
    pub kinds: Vec<(Cat, u64)>,
    /// The same disk the way System Settings sorts it.
    pub buckets: Vec<Bucket>,
    /// Things worth knowing that are no items.
    pub notes: Vec<String>,
    /// The apps on this disk with all that belongs to them, largest first.
    pub apps: Vec<crate::roster::Card>,
    pub seen: u64,
    /// Taken, but not to be found in any folder.
    pub unseen: u64,
    pub closed: usize,
}

/// Smallest thing worth a line.
const LEAST: u64 = 20 * MB;

/// Folders in which a tool keeps one version beside the other.
pub struct Old {
    pub at: &'static str,
    /// Only names that begin so.
    pub like: &'static str,
    pub title: &'static str,
    pub what: &'static str,
    pub gone: &'static str,
    pub who: (&'static str, &'static str),
}
pub static OLD_VERSIONS: &[Old] = &[
    Old { at: "~/.local/share/claude/versions", like: "*", title: "Older versions of Claude Code", what: "Claude Code updates itself and leaves the versions before.", gone: "Nothing changes. The version you use stays.", who: ("com.anthropic.claudefordesktop", "Claude") },
    Old { at: "~/Library/Application Support/Claude/claude-code", like: "*", title: "Older versions of Claude Code in the Claude app", what: "The Claude app brings its own Claude Code and leaves earlier versions.", gone: "Nothing changes. The newest version stays.", who: ("com.anthropic.claudefordesktop", "Claude") },
    Old { at: "~/Library/Application Support/Claude/claude-code-vm", like: "*", title: "Older versions of Claude Code for Claude's virtual computer", what: "The Claude app keeps a copy of Claude Code for its virtual computer and leaves earlier versions.", gone: "Nothing changes. The newest version stays.", who: ("com.anthropic.claudefordesktop", "Claude") },
    Old { at: "~/.gradle/wrapper/dists", like: "gradle-*", title: "Older versions of Gradle", what: "Each Android project asks for its own version of Gradle, and all of them stay.", gone: "A project that still asks for one of these downloads it again.", who: ("", "Gradle (Android builds)") },
    Old { at: "~/.gradle/caches", like: "#", title: "What older Gradle versions prepared", what: "Every version of Gradle keeps its own prepared files.", gone: "A project that still uses an older version prepares them again.", who: ("", "Gradle (Android builds)") },
    Old { at: "~/.cache/codex-runtimes", like: "*", title: "Older parts of Codex", what: "Codex keeps the programs it works with, one version beside the other.", gone: "Nothing changes. The newest version stays.", who: ("com.openai.codex", "Codex") },
];

/// Sorts "8.10" after "8.9".
fn version_key(n: &str) -> Vec<u64> {
    n.split(|c: char| !c.is_ascii_digit()).filter(|p| !p.is_empty()).map(|p| p.parse().unwrap_or(u64::MAX)).collect()
}

fn versions(mac: &Mac, o: &Old) -> Vec<String> {
    let mut v: Vec<String> = mac.names(&mac.full(o.at)).into_iter().filter(|n| !n.starts_with('.') && if o.like == "#" { n.starts_with(|c: char| c.is_ascii_digit()) } else { fits(o.like, n) } && n.contains(|c: char| c.is_ascii_digit())).collect();
    v.sort_by_key(|n| version_key(n));
    v
}

/// Whether this is the version in use: the newest one, one a link leads to, or one a known project asks for.
pub fn in_use_version(mac: &Mac, p: &str) -> bool {
    let (d, n) = (up(p), last(p));
    let Some(o) = OLD_VERSIONS.iter().find(|o| mac.full(o.at) == d) else { return true };
    let all = versions(mac, o);
    if !all.iter().any(|x| x == n) || all.last().is_some_and(|x| x == n || version_key(x) == version_key(n)) {
        return true;
    }
    ["~/.local/bin/claude", "~/.claude/local/claude", "/opt/homebrew/bin/claude", "/usr/local/bin/claude"].iter().any(|l| mac.link(&mac.full(l)).is_some_and(|t| in_or_at(&t, p)))
}

// ---- what is taken already ----------------------------------------------------------------------------------------

/// Places that belong to an item, so that nothing is counted or offered twice.
#[derive(Default)]
struct Claims(BTreeMap<String, (u64, u64)>);
impl Claims {
    fn add(&mut self, p: &str, n: &Node) {
        self.0.insert(p.into(), (n.size, n.frees));
    }
    /// It, or something around it, is taken.
    fn has(&self, p: &str) -> bool {
        let mut at = p;
        loop {
            if self.0.contains_key(at) {
                return true;
            }
            if at.len() <= 1 {
                return false;
            }
            at = up(at);
        }
    }
    /// How much of what is inside is taken: size, and what would come free.
    fn within(&self, p: &str) -> (u64, u64) {
        let (from, to) = (if p == "/" { "/".to_string() } else { format!("{p}/") }, if p == "/" { "0".to_string() } else { format!("{p}0") });
        let mut sum = (0, 0);
        let mut around = String::new();
        for (k, v) in self.0.range(from..to) {
            if !around.is_empty() && inside(k, &around) {
                continue;
            }
            around = k.clone();
            sum = (sum.0 + v.0, sum.1 + v.1);
        }
        sum
    }
    fn left(&self, p: &str, n: &Node) -> u64 {
        if self.has(p) { 0 } else { n.size.saturating_sub(self.within(p).0) }
    }
}

/// Everything in the scan that fits a pattern.
pub fn matches<'a>(top: &'a Node, pat: &str) -> Vec<(String, &'a Node)> {
    let called = top.name.as_str();
    let rest = if called == "/" {
        pat.trim_start_matches('/')
    } else if in_or_at(pat, called) {
        pat[called.len()..].trim_start_matches('/')
    } else {
        return vec![];
    };
    let mut v = vec![(called.to_string(), top)];
    for c in rest.split('/').filter(|c| !c.is_empty()) {
        v = v.into_iter().flat_map(|(p, n)| n.kids.iter().filter(|k| fits(c, &k.name)).map(move |k| (join(&p, &k.name), k)).collect::<Vec<_>>()).collect();
        if v.is_empty() {
            break;
        }
    }
    v
}

pub fn node<'a>(top: &'a Node, p: &str) -> Option<&'a Node> {
    let called = top.name.as_str();
    if !in_or_at(p, called) {
        return None;
    }
    top.at(if called == "/" { p } else { &p[called.len()..] })
}

/// A place, and the rule that knows it.
type Hit<'a> = (&'static Rule, String, &'a Node);

struct Finder<'a> {
    w: &'a World<'a>,
    claims: Claims,
    items: Vec<Item>,
    notes: Vec<String>,
}

pub fn find(w: &World) -> Found {
    let mut f = Finder { w, claims: Claims::default(), items: vec![], notes: vec![] };
    f.docker();
    f.emulators();
    f.sdk();
    f.simulators();
    f.phones();
    f.old_versions();
    f.talks();
    f.projects();
    f.brew();
    f.rules();
    f.left_behind();
    f.snapshots();
    f.installers();
    f.big_files();
    let apps = crate::roster::roster(w);
    f.idle_apps(&apps);
    f.known();
    f.the_rest();
    f.finish(apps)
}

fn item(id: String, title: String, what: &str, owner: (&str, &str), cat: Cat, class: Class) -> Item {
    Item { id, title, what: what.into(), app: owner.0.into(), owner: owner.1.into(), cat, class, size: 0, frees: 0, listed: 0, changed: 0, sure: Sure::High, why: vec![], hint: String::new(), parts: vec![], place: String::new(), ways: vec![], open: None, ticked: false, upto: false }
}

impl Item {
    fn takes(&mut self, p: &str, n: &Node, size: u64, frees: u64, name: String) {
        self.size += size;
        self.frees += frees;
        self.listed += n.listed;
        self.changed = self.changed.max(n.changed);
        if self.place.is_empty() {
            self.place = p.into();
        }
        self.parts.push(Part { name, path: p.into(), size, note: String::new() });
    }
}

const TO_TRASH: &str = "Move to Trash";

impl<'a> Finder<'a> {
    fn top(&self) -> &'a Node {
        &self.w.scan.top
    }
    fn at(&self, p: &str) -> Option<(String, &'a Node)> {
        let p = self.w.mac.full(p);
        node(self.top(), &p).map(|n| (p, n))
    }
    fn here(&self, id: &str) -> bool {
        self.w.apps.by_id(id).is_some()
    }
    fn when(&self, t: i64) -> String {
        ago(t, self.w.now)
    }

    fn add(&mut self, mut i: Item) {
        if i.size < LEAST && !i.upto && i.ways.iter().all(|w| w.frees < LEAST) {
            return;
        }
        i.parts.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.name.cmp(&b.name)));
        if let Some(p) = i.parts.first().filter(|_| i.parts.len() > 1 && i.place.is_empty()) {
            i.place = p.path.clone();
        }
        if i.app.is_empty() || !self.w.apps.runs(&i.app) {
            i.open = None;
        } else if i.open.is_none() && i.ways.iter().any(|w| w.jobs.iter().any(|j| matches!(j, Job::Erase { .. }))) && i.class != Class::Keep {
            let quit = i.ways.iter().flat_map(|w| &w.jobs).any(|j| matches!(j, Job::Erase { rule, .. } if rule == "avd-state" || rules::by_id(rule).is_some_and(|r| r.has(QUIT))));
            i.open = quit.then(|| i.owner.clone());
        }
        // Listed and real size far apart: say so, since that is what confuses people.
        if i.listed > i.size + i.size / 4 + 500 * MB && i.size > 0 {
            i.why.push(format!("Lists show it as {}, but it really takes {}", size(i.listed), size(i.size)));
        }
        if i.frees + i.size / 20 + 10 * MB < i.size && i.ways.iter().any(|w| w.jobs.iter().any(|j| !matches!(j, Job::Tool(_)))) {
            i.why.push(format!("It shares part of its room with other files, so {} would come free", size(i.frees)));
        }
        i.ticked = i.class == Class::Safe && i.sure == Sure::High && i.open.is_none() && !i.ways.is_empty();
        self.items.push(i);
    }

    // ---- Docker -------------------------------------------------------------------------------------------------

    fn docker(&mut self) {
        let Some((home, all)) = self.at("~/Library/Containers/com.docker.docker") else { return };
        if all.size < LEAST {
            return;
        }
        let disk = ["Data/vms/0/data/Docker.raw", "Data/vms/0/data/Docker.qcow2", "Data/vms/0/Docker.raw", "Data/vms/0/Docker.qcow2", "Data/com.docker.driver.amd64-linux/Docker.qcow2"].iter().find_map(|d| all.at(d).map(|n| (join(&home, d), n)));
        let owner = ("com.docker.docker", "Docker");
        let there = self.here(owner.0) || self.w.docker.is_some();
        let mut i = item("docker".into(), "Docker's disk".into(), "One large file with every container, image and database you made in Docker. macOS counts it as Documents or System Data, so it is hard to find.", owner, Cat::Machines, Class::Ask);
        i.takes(&home, all, all.size, all.frees, "Everything Docker keeps".into());
        if let Some((p, n)) = &disk {
            i.place = p.clone();
            i.changed = n.changed;
            i.why.push("It is the file only Docker uses for its Linux machine".into());
        }
        let ino = all.ino;
        if !there {
            i.title = "Docker's disk, left behind".into();
            i.what = "Docker is no longer on this Mac, but its one large file with containers, images and databases stayed. macOS counts it as Documents or System Data.".into();
            i.sure = if self.w.apps.sure { Sure::High } else { Sure::Fair };
            i.why.push(if self.w.apps.sure { "I found no Docker on this Mac".into() } else { "I found no Docker, but a drive with apps on it may be unplugged".into() });
            i.ways.push(Way { name: TO_TRASH.into(), gone: "Every container, image and database made in Docker is lost. If you install Docker again, it starts empty.".into(), frees: all.frees, back: Back::Never, jobs: vec![Job::Trash { path: home.clone(), ino }] });
        } else if let Some(d) = &self.w.docker {
            let part = |n: &str, s: &crate::tools::Store| Part { name: n.into(), path: String::new(), size: s.size, note: if s.count == 0 { "none".into() } else { format!("{} in use of {}", s.in_use, s.count) } };
            i.parts = vec![part("Images", &d.images), part("Containers", &d.containers), part("Volumes (databases and files)", &d.volumes), part("Build leftovers", &d.cache)];
            i.why.push("I asked Docker what nothing uses any more".into());
            let mut way = |name: &str, gone: &str, frees: u64, back, act| {
                if frees >= MB {
                    i.ways.push(Way { name: name.into(), gone: gone.into(), frees, back, jobs: vec![Job::Tool(Do::Docker(act))] });
                }
            };
            way("Clear build leftovers", "The next docker build takes longer, once. Containers, images and databases stay.", d.cache.loose, Back::Itself, "builder-all");
            way("Remove images nothing uses", "Images no container uses are removed. Those from the internet are downloaded again when needed. Those you built yourself have to be built again.", d.images.loose, Back::Download, "image-all");
            way("Remove stopped containers", "Containers that aren't running are removed. Files saved only inside one, and not in a volume, are lost.", d.containers.loose, Back::Never, "container");
            i.hint = "I never remove volumes, because databases live there. Docker hands freed room back to the Mac within a few minutes.".into();
        } else {
            i.hint = "Open Docker and look again: then I can ask it what nothing uses any more, and clear that without losing a container.".into();
            if !self.w.apps.runs(owner.0) {
                i.ways.push(Way { name: "Move the whole disk to Trash".into(), gone: "Every container, image and database in Docker is lost. Docker starts empty next time.".into(), frees: disk.as_ref().map_or(0, |d| d.1.frees), back: Back::Never, jobs: disk.iter().map(|(p, n)| Job::Trash { path: p.clone(), ino: n.ino }).collect() });
            }
        }
        self.claims.add(&home, all);
        self.add(i);
        for r in ["~/Library/Group Containers/group.com.docker"] {
            if let Some((p, n)) = self.at(r) {
                self.claims.add(&p, n);
            }
        }
    }

    // ---- Android --------------------------------------------------------------------------------------------------

    fn emulators(&mut self) {
        let mac = self.w.mac;
        let studio = ("com.google.android.studio", "Android emulator");
        let mut states = item("avd-state".into(), "Saved states of Android emulators".into(), "When you close an emulator it saves its whole memory, so that it opens quickly.", studio, Cat::Machines, Class::Safe);
        states.why.push("Android's emulator writes these by itself at each close".into());
        let mut gone_jobs = vec![];
        for (p, n) in matches(self.top(), &mac.full("~/.android/avd/*.avd")) {
            let name = last(&p).trim_end_matches(".avd").to_string();
            let conf = mac.read(&join(&p, "config.ini"), 1 << 20).unwrap_or_default();
            let get = |k: &str| conf.lines().find_map(|l| l.split_once('=').filter(|x| x.0.trim() == k).map(|x| x.1.trim().to_string()));
            let shown = get("avd.ini.displayname").filter(|x| !x.is_empty()).unwrap_or_else(|| name.replace('_', " "));
            if let Some(s) = n.at("snapshots/default_boot") {
                let sp = join(&p, "snapshots/default_boot");
                states.takes(&sp, s, s.size, s.frees, shown.clone());
                gone_jobs.push(Job::Erase { rule: "avd-state".into(), path: sp.clone(), ino: s.ino, whole: true });
                self.claims.add(&sp, s);
            }
            let (ts, tf) = self.claims.within(&p);
            let mut i = item(format!("avd|{name}"), format!("Android emulator “{shown}”"), "A pretend Android phone with its own storage: the apps you installed on it and their data. Its file only ever grows, also when you delete things in the phone.", studio, Cat::Machines, Class::Ask);
            i.takes(&p, n, n.size.saturating_sub(ts), n.frees.saturating_sub(tf), shown.clone());
            i.parts = n.kids.iter().filter(|k| k.name != "snapshots").take(6).map(|k| Part { name: avd_file(&k.name), path: join(&p, &k.name), size: k.size, note: String::new() }).collect();
            if let Some(a) = get("image.sysdir.1") {
                i.why.push(format!("Its settings file says it runs {}", android_name(&a)));
            }
            i.why.push(format!("You last used it {}", self.when(n.changed)));
            let data: Vec<_> = n.kids.iter().filter(|k| ["userdata-qemu.img", "userdata-qemu.img.qcow2", "cache.img", "cache.img.qcow2", "snapshots"].contains(&k.name.as_str())).collect();
            let frees: u64 = data.iter().filter(|k| k.name != "snapshots").map(|k| k.frees).sum();
            if frees > LEAST {
                i.ways.push(Way { name: "Reset it like new".into(), gone: "The apps and data on this pretend phone are lost. The phone itself stays and starts fresh.".into(), frees, back: Back::Never, jobs: data.iter().map(|k| Job::Trash { path: join(&p, &k.name), ino: k.ino }).collect() });
            }
            let mut jobs = vec![Job::Trash { path: p.clone(), ino: n.ino }];
            let ini = format!("{}/{name}.ini", up(&p));
            if let Some(s) = guard::seen(mac, &ini) {
                jobs.push(Job::Trash { path: ini, ino: s.ino });
            }
            i.ways.push(Way { name: "Remove this emulator".into(), gone: "The pretend phone with its apps and data is gone. You can make a new one in Android Studio.".into(), frees: n.frees, back: Back::Never, jobs });
            self.claims.add(&p, n);
            self.add(i);
        }
        if !gone_jobs.is_empty() {
            states.ways.push(Way { name: "Clear".into(), gone: "Each emulator takes about a minute longer the next time it opens. Apps and data on it stay.".into(), frees: states.frees, back: Back::Itself, jobs: gone_jobs });
            self.add(states);
        }
        if let Some(to) = mac.link(&mac.full("~/.android")).or_else(|| mac.link(&mac.full("~/.android/avd"))) {
            self.notes.push(format!("Your Android emulators are kept at {}, so they take no room here.", mac.short(&to)));
        }
    }

    fn sdk(&mut self) {
        let mac = self.w.mac;
        for l in ["~/Library/Android", "~/Library/Android/sdk"] {
            if let Some(to) = mac.link(&mac.full(l)) {
                if !in_or_at(&to, &self.top().name) || self.top().name == "/" && to.starts_with("/Volumes/") {
                    self.notes.push(format!("Android's tools are kept at {}, so they take no room on this disk.", mac.short(&to)));
                }
                break;
            }
        }
        // Wherever it is: known by what is in it.
        let mut sdks = vec![];
        look_for(self.top(), &self.top().name.clone(), &mut |p, n| {
            let sdk = n.kids.iter().any(|k| k.kind == Kind::Dir && ["system-images", "ndk", "platforms"].contains(&k.name.as_str())) && (mac.exists(&join(p, "platform-tools")) || mac.exists(&join(p, "licenses")));
            if sdk {
                sdks.push((p.to_string(), n));
            }
            !sdk && n.size > 200 * MB && !p.ends_with("/node_modules")
        });
        let used: Vec<String> = mac.names(&mac.full("~/.android/avd")).iter().filter(|n| n.ends_with(".avd")).filter_map(|n| mac.read(&mac.full(&format!("~/.android/avd/{n}/config.ini")), 1 << 20)).flat_map(|c| c.lines().filter_map(|l| l.split_once('=')).filter(|x| x.0.trim().starts_with("image.sysdir")).map(|x| x.1.trim().trim_matches('/').to_string()).collect::<Vec<_>>()).collect();
        let who = ("com.google.android.studio", "Android Studio");
        for (p, n) in sdks {
            let mut i = item(format!("sysimages|{p}"), "Android versions no emulator uses".into(), "Android Studio downloads a whole Android system for each kind of emulator, and leaves it when the emulator goes.", who, Cat::Developer, Class::Ask);
            let mut jobs = vec![];
            for (sp, s) in matches_from(&p, n, "system-images/*/*/*") {
                let rel = sp[p.len()..].trim_matches('/').to_string();
                if used.iter().any(|u| *u == rel) {
                    continue;
                }
                i.takes(&sp, s, s.size, s.frees, android_name(&rel));
                jobs.push(Job::Trash { path: sp.clone(), ino: s.ino });
                self.claims.add(&sp, s);
            }
            if !jobs.is_empty() {
                i.why.push(if used.is_empty() { "You have no emulators".into() } else { format!("None of your {} uses them", count(used.len() as u64, "emulator")) });
                i.ways.push(Way { name: TO_TRASH.into(), gone: "Android Studio downloads one again if you make an emulator with it.".into(), frees: i.frees, back: Back::Download, jobs });
                self.add(i);
            }
            let mut old: Vec<_> = n.kid("ndk").map(|k| k.kids.iter().collect()).unwrap_or_default();
            old.sort_by_key(|k: &&Node| version_key(&k.name));
            old.pop();
            if !old.is_empty() {
                let mut i = item(format!("ndk|{p}"), "Older versions of Android's C++ tools (NDK)".into(), "Needed only by projects with C or C++ code, each for one version.", who, Cat::Developer, Class::Ask);
                let mut jobs = vec![];
                for k in old {
                    let kp = format!("{p}/ndk/{}", k.name);
                    i.takes(&kp, k, k.size, k.frees, format!("NDK {}", k.name));
                    jobs.push(Job::Trash { path: kp.clone(), ino: k.ino });
                    self.claims.add(&kp, k);
                }
                i.why.push("A newer version is there too and stays".into());
                i.ways.push(Way { name: TO_TRASH.into(), gone: "A project that asks for one of them downloads it again at its next build.".into(), frees: i.frees, back: Back::Download, jobs });
                self.add(i);
            }
            let rest = self.claims.left(&p, n);
            let mut i = item(format!("sdk|{p}"), "Android's building tools (SDK)".into(), "What Android Studio needs to build and run your apps.", who, Cat::Developer, Class::Keep);
            i.takes(&p, n, rest, 0, "The SDK".into());
            i.parts = n.kids.iter().take(6).map(|k| Part { name: k.name.clone(), path: join(&p, &k.name), size: k.size, note: String::new() }).collect();
            i.hint = "Remove versions you no longer build for in Android Studio, under Settings, Languages & Frameworks, Android SDK.".into();
            self.claims.add(&p, n);
            self.add(i);
        }
    }

    // ---- Apple's simulators -------------------------------------------------------------------------------------------

    fn simulators(&mut self) {
        let xcode = ("com.apple.dt.Xcode", "Xcode");
        let mut dead = item("simgone".into(), "Simulators that can't start any more".into(), "Pretend iPhones and iPads whose version of iOS is no longer on this Mac.", xcode, Cat::Machines, Class::Ask);
        let sims = self.w.sims.clone();
        for s in &sims {
            let Some((p, n)) = self.at(&format!("~/Library/Developer/CoreSimulator/Devices/{}", s.id)) else { continue };
            let name = format!("{} ({})", s.name, s.system);
            if !s.there {
                dead.takes(&p, n, n.size, n.frees, name);
            } else if n.size > 500 * MB {
                let mut i = item(format!("sim|{}", s.id), format!("Simulator “{name}”"), "A pretend iPhone or iPad with the apps you tried on it and their data.", xcode, Cat::Machines, Class::Ask);
                i.takes(&p, n, n.size, n.frees, name);
                i.why.push("Xcode has it in its list".into());
                if s.on {
                    i.hint = "It is running at the moment.".into();
                } else {
                    i.ways.push(Way { name: "Remove this simulator".into(), gone: "The apps and data on it are lost. Xcode can make a new one in a moment.".into(), frees: n.frees, back: Back::Never, jobs: vec![Job::Tool(Do::SimDelete(s.id.clone()))] });
                }
                self.add(i);
            } else {
                continue;
            }
            self.claims.add(&p, n);
        }
        if !dead.parts.is_empty() {
            dead.why.push("Xcode marks them as unavailable".into());
            dead.ways.push(Way { name: "Remove them".into(), gone: "Apps and data on them are lost. They could only start again if you install that version of iOS again.".into(), frees: dead.frees, back: Back::Never, jobs: vec![Job::Tool(Do::SimGone)] });
            self.add(dead);
        }
        for r in self.w.runtimes.clone() {
            let mut i = item(format!("runtime|{}", r.id), format!("{} for the simulator", r.name), "A whole iOS that Xcode downloaded for its pretend iPhones.", xcode, Cat::Machines, Class::Ask);
            i.size = r.size;
            i.frees = r.size;
            i.listed = r.size;
            i.why.push("Xcode has it in its list".into());
            if r.can_go {
                i.ways.push(Way { name: "Remove it".into(), gone: format!("Simulators with {} can't start until Xcode downloads it again, under Settings, Components.", r.name), frees: r.size, back: Back::Download, jobs: vec![Job::Tool(Do::SimRuntime(r.id.clone()))] });
            }
            self.add(i);
        }
    }

    fn phones(&mut self) {
        for (p, n) in matches(self.top(), &self.w.mac.full("~/Library/Application Support/MobileSync/Backup/*")) {
            let known = self.w.phones.iter().find(|b| b.path == p);
            let name = known.map(|b| b.name.clone()).filter(|x| !x.is_empty()).unwrap_or_else(|| "an iPhone or iPad".into());
            let date = known.map(|b| b.date).filter(|d| *d > 0).unwrap_or(n.changed);
            let mut i = item(format!("phone|{}", last(&p)), format!("Backup of {name}"), "A copy of a phone or tablet, made by Finder or iTunes.", ("", "macOS"), Cat::Backups, Class::Ask);
            i.takes(&p, n, n.size, n.frees, name);
            i.changed = date;
            i.why.push(format!("It was made {}", self.when(date)));
            i.hint = "Keep it unless the phone is backed up in iCloud or you no longer have it.".into();
            i.ways.push(Way { name: TO_TRASH.into(), gone: "You could not restore the phone from it.".into(), frees: n.frees, back: Back::Never, jobs: vec![Job::Trash { path: p.clone(), ino: n.ino }] });
            self.claims.add(&p, n);
            self.add(i);
        }
    }

    fn old_versions(&mut self) {
        let mac = self.w.mac;
        // Versions of Gradle that the projects found here still ask for.
        let mut asked = vec![];
        for s in self.w.scan.projects.iter().filter(|s| s.kind == projects::Sort::Gradle) {
            if let Some(t) = mac.read(&join(&s.path, "gradle/wrapper/gradle-wrapper.properties"), 1 << 16) {
                asked.extend(t.lines().filter(|l| l.starts_with("distributionUrl")).filter_map(|l| l.rsplit('/').next()).map(|n| n.trim().trim_end_matches(".zip").to_string()));
            }
        }
        for o in OLD_VERSIONS {
            let d = mac.full(o.at);
            if mac.link(&d).is_some() {
                continue;
            }
            let mut i = item(format!("oldversion|{}", o.at), o.title.into(), o.what, o.who, Cat::Developer, Class::Safe);
            let mut jobs = vec![];
            for v in versions(mac, o) {
                let p = join(&d, &v);
                if in_use_version(mac, &p) || asked.contains(&v) || self.claims.has(&p) || (o.like == "#" && asked.iter().any(|a| a.contains(&format!("-{v}-")))) {
                    continue;
                }
                let Some(n) = node(self.top(), &p) else { continue };
                i.takes(&p, n, n.size, n.frees, v.clone());
                jobs.push(Job::Erase { rule: "oldversion".into(), path: p.clone(), ino: n.ino, whole: true });
                self.claims.add(&p, n);
            }
            if !jobs.is_empty() {
                i.why.push("A newer version is there and stays".into());
                i.ways.push(Way { name: "Clear".into(), gone: o.gone.into(), frees: i.frees, back: Back::Download, jobs });
                self.add(i);
            }
        }
    }

    // ---- projects ------------------------------------------------------------------------------------------------------

    fn projects(&mut self) {
        let mac = self.w.mac;
        let spots: Vec<&Spot> = self.w.scan.projects.iter().filter(|s| own_project(mac, &s.path)).collect();
        let all: Vec<Spot> = spots.iter().map(|s| (*s).clone()).collect();
        let mut by: BTreeMap<String, Vec<&Spot>> = BTreeMap::new();
        for s in &all {
            by.entry(projects::root(&all, s).to_string()).or_default().push(s);
        }
        let mut small = item("projects".into(), "Made files in smaller projects".into(), "What building tools put into your projects: packages, prepared files and results of past builds. None of it is your own code.", ("", "Building tools"), Cat::Developer, Class::Ask);
        small.why.push("Each lies in a project and holds the tool's own traces, and git doesn't keep it".into());
        let mut small_jobs = vec![];
        for (root, spots) in by {
            let kind = spots.iter().map(|s| s.kind).min().unwrap_or(projects::Sort::Web);
            let name = projects::title(&root);
            let mut i = item(format!("project|{root}"), format!("Made files in your project “{name}”"), "", ("", kind.name()), Cat::Developer, Class::Ask);
            let mut jobs = vec![];
            let mut skipped = 0;
            for s in &spots {
                for m in &s.made {
                    let d = join(&s.path, m);
                    let Some(whole) = node(self.top(), &d).filter(|n| n.size >= 5 * MB) else { continue };
                    let _ = whole;
                    for p in projects::parts(mac, &s.path, m) {
                        let Some(n) = node(self.top(), &p).filter(|n| n.size >= MB) else { continue };
                        if self.claims.has(&p) {
                            continue;
                        }
                        if projects::in_git(mac, &p) != Kept::No {
                            skipped += 1;
                            continue;
                        }
                        i.takes(&p, n, n.size, n.frees, p[root.len()..].trim_matches('/').to_string());
                        jobs.push(Job::Erase { rule: "project".into(), path: p.clone(), ino: n.ino, whole: true });
                        self.claims.add(&p, n);
                    }
                }
            }
            if jobs.is_empty() {
                continue;
            }
            let last_work = node(self.top(), &root).map_or(0, |n| n.changed);
            i.changed = last_work;
            i.place = root.clone();
            if i.size < 250 * MB {
                small.size += i.size;
                small.frees += i.frees;
                small.listed += i.listed;
                small.changed = small.changed.max(last_work);
                small.parts.push(Part { name, path: root, size: i.size, note: format!("last changed {}", self.when(last_work)) });
                small_jobs.extend(jobs);
                continue;
            }
            let a = if kind.name().starts_with(['A', 'E', 'I', 'O', 'U']) && !kind.name().starts_with("Un") { "an" } else { "a" };
            i.what = format!("Packages, prepared files and results of past builds in {a} {}. None of it is your own code.", kind.name());
            i.why.push(format!("You last worked on the project {}", self.when(last_work)));
            i.why.push("It holds the tool's own traces, and git doesn't keep it".into());
            if skipped > 0 {
                i.why.push("Folders that git keeps are left out".into());
            }
            i.ways.push(Way { name: "Clear".into(), gone: kind.again().into(), frees: i.frees, back: Back::Download, jobs });
            self.add(i);
        }
        if !small_jobs.is_empty() {
            small.title = format!("Made files in {}", count(small.parts.len() as u64, "smaller project"));
            small.ways.push(Way { name: "Clear".into(), gone: "Each comes back at the next install and build of that project, which needs the internet and some time.".into(), frees: small.frees, back: Back::Download, jobs: small_jobs });
            self.add(small);
        }
    }

    fn brew(&mut self) {
        if self.w.brew >= LEAST && self.w.bins.brew.is_some() {
            let mut i = item("brew".into(), "Older versions of Homebrew programs".into(), "Homebrew keeps the version before each update.", ("", "Homebrew"), Cat::Developer, Class::Safe);
            i.size = self.w.brew;
            i.frees = self.w.brew;
            i.listed = self.w.brew;
            i.place = "/opt/homebrew/Cellar".into();
            i.why.push("Homebrew itself says that these can go".into());
            i.ways.push(Way { name: "Clear".into(), gone: "Nothing changes. The versions you use stay.".into(), frees: self.w.brew, back: Back::Download, jobs: vec![Job::Tool(Do::Brew)] });
            // Its downloads are part of what Homebrew counts.
            if let Some((p, n)) = self.at("~/Library/Caches/Homebrew") {
                if n.size <= self.w.brew {
                    self.claims.add(&p, n);
                }
            }
            self.add(i);
        }
    }

    // ---- what the rules say ------------------------------------------------------------------------------------------------

    /// The places a rule speaks of that nothing else has taken.
    /// Where a rule applies: the place that fits it, and the part of it that is free to go.
    fn places(&self, r: &'static Rule) -> Vec<(String, String, &'a Node)> {
        let mut found: Vec<(String, &'a Node)> = vec![];
        for a in r.at {
            if a.starts_with("{drive}") && self.w.drive.is_none() {
                continue;
            }
            let pat = rules::spelled(self.w.mac, a, self.w.drive.as_deref().unwrap_or(""));
            for (p, n) in matches(self.top(), &pat) {
                if self.claims.has(&p) || n.odd || found.iter().any(|f| in_or_at(&p, &f.0)) {
                    continue;
                }
                if ["appcaches", "temp", "webcache", "webcode", "logs"].contains(&r.id) && rules::left_alone(&p) {
                    continue;
                }
                if !r.proof.is_empty() && !r.proof.iter().any(|x| self.w.mac.exists(&join(&p, x))) {
                    continue;
                }
                if r.id == "updates" && waiting(n, self.w.now, 0) {
                    continue;
                }
                if r.idle > 0 && n.kind == Kind::File && days(n.changed, self.w.now) < r.idle as i64 {
                    continue;
                }
                found.push((p, n));
            }
        }
        // Something known lies inside: only what is around it belongs to this rule.
        let mut whole = vec![];
        for (p, n) in found {
            if r.how == How::Look || self.claims.within(&p).0 == 0 {
                whole.push((p.clone(), p, n));
            } else {
                let mut v = vec![];
                around(&self.claims, &p, n, &mut v);
                whole.extend(v.into_iter().map(|(x, n)| (p.clone(), x, n)));
            }
        }
        whole
    }

    fn rules(&mut self) {
        let mut family = false;
        for r in RULES {
            if r.has(BY_APP) {
                // All caches of one app make one line, whichever rule knows them.
                let mut list = vec![];
                if r.has(FAMILY) {
                    if family {
                        continue;
                    }
                    family = true;
                    for x in RULES.iter().filter(|x| x.has(FAMILY)) {
                        for (_, p, n) in self.places(x) {
                            self.claims.add(&p, n);
                            list.push((x, p, n));
                        }
                    }
                    for x in &list {
                        self.claims.0.remove(&x.1);
                    }
                } else {
                    list.extend(self.places(r).into_iter().map(|(_, p, n)| (r, p, n)));
                }
                self.by_app(r, list);
                continue;
            }
            let whole = self.places(r);
            if whole.is_empty() {
                continue;
            }
            let of = |p: &str| if r.who.1.is_empty() { app_for(self.w, p) } else { Owner { id: r.who.0.into(), name: r.who.1.into(), here: Here::Yes } };
            if r.has(EACH) {
                // What is left of one place stays together, under that place's name.
                let mut by: Vec<(String, Vec<Hit>)> = vec![];
                for (base, p, n) in whole {
                    match by.iter_mut().find(|b| b.0 == base) {
                        Some(b) => b.1.push((r, p, n)),
                        None => by.push((base, vec![(r, p, n)])),
                    }
                }
                for (base, list) in by {
                    let o = of(&base);
                    self.by_owner(&o, format!("{}|{}", r.id, base), r.title.replace("{}", &title_of(r, &base, self.w)), list);
                }
            } else {
                let o = of(&whole[0].0);
                self.by_owner(&o, r.id.into(), r.title.into(), whole.into_iter().map(|(_, p, n)| (r, p, n)).collect());
            }
        }
    }

    fn by_app(&mut self, r: &'static Rule, list: Vec<Hit<'a>>) {
        let mut by: BTreeMap<String, (Owner, Vec<Hit<'a>>)> = BTreeMap::new();
        for h in list {
            let o = app_for(self.w, &h.1);
            by.entry(o.name.clone()).or_insert_with(|| (o, vec![])).1.push(h);
        }
        let sum = |l: &[Hit]| l.iter().map(|x| x.2.size).sum::<u64>();
        let small = by.values().filter(|x| sum(&x.1) < 150 * MB).count();
        let mut few = vec![];
        for (name, (o, list)) in by {
            if r.title.contains("{}") && (small == 1 || sum(&list) >= 150 * MB) {
                self.by_owner(&o, format!("{}|{name}", if r.has(FAMILY) { "cache" } else { r.id }), r.title.replace("{}", &name), list);
            } else {
                few.extend(list.into_iter().map(|h| (o.clone(), h)));
            }
        }
        self.few(r, few);
    }

    fn by_owner(&mut self, o: &Owner, id: String, title: String, list: Vec<Hit<'a>>) {
        let r = list[0].0;
        let mut i = item(id, title, r.what, (&o.id, &o.name), r.cat, r.class);
        let mut jobs = vec![];
        let mut works = crate::scan::Work::default();
        for (r, p, n) in list {
            let (ts, tf) = self.claims.within(&p);
            let (s, f) = (n.size.saturating_sub(ts), n.frees.saturating_sub(tf));
            if s == 0 {
                continue;
            }
            let part = self.part_name(r, &p);
            i.takes(&p, n, s, f, part);
            match r.how {
                How::Erase => jobs.push(Job::Erase { rule: r.id.into(), path: p.clone(), ino: n.ino, whole: r.has(WHOLE) }),
                How::Trash => jobs.push(Job::Trash { path: p.clone(), ino: n.ino }),
                How::Look => {}
            }
            if !r.has(TRUST) {
                let w = n.work();
                works.documents += w.documents;
                works.designs += w.designs;
                works.keys += w.keys;
                works.repos += w.repos;
                if works.such_as.is_empty() {
                    works.such_as = w.such_as;
                }
            }
            self.claims.add(&p, n);
        }
        if r.id == "dotcache" {
            i.sure = Sure::Fair;
            i.why.push("I went by its place, not by its name".into());
        } else if r.id != "trash" {
            i.why.push(match r.class {
                _ if r.has(BY_APP) => "macOS sets this kind of place aside for things that can be made again".to_string(),
                _ if !r.who.1.is_empty() && !r.who.0.is_empty() => format!("Only {} keeps things in this place", r.who.1),
                _ => "I know this place and what is kept there".into(),
            });
        }
        if r.idle > 0 {
            i.why.push(format!("Only what nobody touched for {}", count(r.idle as u64, "day")));
        }
        if i.changed > 0 && r.class != Class::Safe {
            i.why.push(format!("Last changed {}", self.when(i.changed)));
        }
        if works.any() > 0 && r.class != Class::Keep {
            i.sure = Sure::Fair;
            let such = if works.such_as.is_empty() { "a project with its own history".into() } else { works.such_as.clone() };
            let n = count(works.any() as u64, "file");
            i.hint = if r.how == How::Erase { format!("It holds {n} that could be yours, such as {such}. {} when you clear this.", if works.any() == 1 { "It stays" } else { "They stay" }) } else { format!("It holds {n} that could be yours, such as {such}. Look inside first.") };
        }
        if r.id == "conda" && self.w.bins.conda.is_some() {
            i.ways.push(Way { name: "Clean".into(), gone: "Conda clears what none of your environments uses, and downloads it again when you ask for it.".into(), frees: i.frees, back: Back::Download, jobs: vec![Job::Tool(Do::Conda)] });
        } else if r.how == How::Look {
            i.hint = r.gone.into();
        } else {
            let name = match (r.id, r.how) {
                ("trash", _) => "Empty the Trash",
                (_, How::Erase) => "Clear",
                _ => TO_TRASH,
            };
            i.ways.push(Way { name: name.into(), gone: r.gone.into(), frees: i.frees, back: r.back, jobs });
        }
        if r.id == "trash" {
            if let Some((p, n)) = self.at(&i.place.clone()) {
                i.parts = n.kids.iter().take(12).map(|k| Part { name: k.name.clone(), path: join(&p, &k.name), size: k.size, note: String::new() }).collect();
            }
        }
        self.add(i);
    }

    /// Many apps with a little each make one line.
    fn few(&mut self, r: &'static Rule, list: Vec<(Owner, Hit<'a>)>) {
        // Those of open apps stand apart, so that the others can go at once.
        for open in [false, true] {
            let part: Vec<_> = list.iter().filter(|x| (r.has(QUIT) && self.w.apps.runs(&x.0.id)) == open).cloned().collect();
            if part.is_empty() {
                continue;
            }
            let mut names: Vec<String> = part.iter().map(|x| x.0.name.clone()).collect();
            names.sort();
            names.dedup();
            let n = names.len();
            let title = if !r.title.contains("{}") {
                r.title.to_string()
            } else if n == 1 {
                r.title.replace("{}", &names[0])
            } else if open {
                format!("Small caches of {n} apps that are open")
            } else {
                format!("Small caches of {n} apps")
            };
            let mut i = item(format!("{}|{}", r.id, if open { "open" } else { "few" }), title, r.what, ("", if n == 1 { &names[0] } else { "Several apps" }), r.cat, r.class);
            let mut jobs = vec![];
            let mut sums: BTreeMap<String, u64> = BTreeMap::new();
            i.why.push("macOS sets this kind of place aside for things that can be made again".into());
            if r.idle > 0 {
                i.why.push(format!("Only what nobody touched for {}", count(r.idle as u64, "day")));
            }
            for (o, (r, p, n)) in &part {
                let (ts, tf) = self.claims.within(p);
                i.takes(p, n, n.size.saturating_sub(ts), n.frees.saturating_sub(tf), o.name.clone());
                *sums.entry(o.name.clone()).or_default() += n.size.saturating_sub(ts);
                if n.work().any() > 0 && !r.has(TRUST) {
                    i.hint = "Files in them that could be yours, such as documents, stay.".into();
                }
                jobs.push(Job::Erase { rule: r.id.into(), path: p.clone(), ino: n.ino, whole: r.has(WHOLE) });
                self.claims.add(p, n);
            }
            i.parts = sums.into_iter().map(|(name, size)| Part { name, path: String::new(), size, note: String::new() }).collect();
            i.ways.push(Way { name: "Clear".into(), gone: r.gone.into(), frees: i.frees, back: r.back, jobs });
            let some = open.then(|| fmt::list(&names.iter().take(3).cloned().chain((n > 3).then(|| format!("{} more", n - 3))).collect::<Vec<_>>()));
            self.add(i);
            if let (Some(s), Some(i)) = (some, self.items.last_mut().filter(|i| i.id.ends_with("|open"))) {
                i.open = Some(s);
                i.ticked = false;
            }
        }
    }

    fn part_name(&self, r: &Rule, p: &str) -> String {
        if r.has(EACH) || r.at.len() == 1 && !r.at[0].contains('*') { title_of(r, p, self.w) } else { self.w.mac.short(p) }
    }

    // ---- what removed apps left --------------------------------------------------------------------------------------------------

    fn left_behind(&mut self) {
        let mac = self.w.mac;
        let mut by: BTreeMap<String, (Owner, Vec<(String, &Node)>)> = BTreeMap::new();
        for d in ["~/Library/Application Support", "~/Library/Containers", "~/Library/Group Containers"] {
            for (p, n) in matches(self.top(), &mac.full(&format!("{d}/*"))) {
                if n.kind != Kind::Dir || n.odd || self.claims.has(&p) || guard::never(mac, &p) || self.claims.left(&p, n) < MB {
                    continue;
                }
                let o = self.w.apps.owner(&n.name);
                if o.here == Here::No {
                    by.entry(o.name.clone()).or_insert_with(|| (o, vec![])).1.push((p, n));
                }
            }
        }
        for (name, (o, list)) in by {
            let mut i = item(format!("left|{name}"), format!("{name}'s leftovers"), "", (&o.id, &name), Cat::AppData, Class::Ask);
            let mut work = crate::scan::Work::default();
            let mut jobs = vec![];
            for (p, n) in list {
                let (ts, tf) = self.claims.within(&p);
                i.takes(&p, n, n.size.saturating_sub(ts), n.frees.saturating_sub(tf), mac.short(&p));
                jobs.push(Job::Trash { path: p.clone(), ino: n.ino });
                let w = n.work();
                work.documents += w.documents + w.designs + w.keys + w.repos + w.media;
                if work.such_as.is_empty() {
                    work.such_as = w.such_as;
                }
                self.claims.add(&p, n);
            }
            i.what = format!("Settings, data and downloads of {name}, which is no longer on this Mac. They stay when an app is thrown away.");
            i.sure = if o.id.is_empty() { Sure::Fair } else { Sure::High };
            i.why.push(format!("I found no app called {name}, on this Mac or on a drive that is plugged in"));
            if i.changed > 0 {
                i.why.push(format!("Nothing in it changed since {}", self.when(i.changed)));
                if days(i.changed, self.w.now) < 14 {
                    // Something still writes there. That does not fit with an app that is gone.
                    i.sure = Sure::Low;
                    i.why.push("Something wrote to it in the last two weeks, so part of it may still be in use".into());
                }
            }
            i.hint = if work.documents > 0 {
                format!("It holds {} that could be yours, such as {}. Look inside first.", count(work.documents as u64, "file"), if work.such_as.is_empty() { "a project".into() } else { work.such_as.clone() })
            } else {
                "If you plan to install the app again, keep it: its settings are in here.".into()
            };
            i.ways.push(Way { name: TO_TRASH.into(), gone: format!("If you install {name} again, it starts as new. Chats, projects or settings kept only here are lost."), frees: i.frees, back: Back::Never, jobs });
            self.add(i);
        }
    }

    /// Conversations with AI agents: the ones long left alone, and text that could take less room.
    fn talks(&mut self) {
        const LONG: i64 = 60;
        let quiet: Vec<_> = self.w.talks.iter().filter(|t| !t.warm(self.w.now)).collect();
        let who = |v: &[&crate::talks::Talk]| {
            let mut n: Vec<&'static str> = v.iter().map(|t| t.maker.name()).collect();
            n.sort();
            n.dedup();
            n.into_iter().map(String::from).collect::<Vec<_>>()
        };
        let app = |v: &[&crate::talks::Talk]| v.first().map_or("", |t| t.maker.app());

        let (held, old): (Vec<_>, Vec<_>) = quiet.iter().copied().filter(|t| days(t.used, self.w.now) >= LONG).partition(|t| t.holds().is_some());
        if !old.is_empty() {
            let mut i = item("oldtalks".into(), "Old conversations with AI agents".into(), "Conversations you left alone for two months. Those with pictures, films or other files made in them are not among these.", (app(&old), &fmt::list(&who(&old))), Cat::Ai, Class::Ask);
            let mut jobs = vec![];
            for t in &old {
                i.changed = i.changed.max(t.used);
                i.size += t.size;
                i.parts.push(Part { name: t.title.clone(), path: t.bits[0].path.clone(), size: t.size, note: self.when(t.used) });
                for b in &t.bits {
                    jobs.push(Job::Talk { path: b.path.clone(), ino: b.ino });
                    if let Some(n) = node(self.top(), &b.path) {
                        self.claims.add(&b.path, n);
                    }
                }
            }
            i.frees = i.size;
            i.listed = i.size;
            i.place = i.parts.first().map(|p| up(&p.path).to_string()).unwrap_or_default();
            i.why.push(format!("{} that nothing touched for {LONG} days", count(old.len() as u64, "conversation")));
            if !held.is_empty() {
                i.why.push(format!("{} more {} files made in them, so I leave those out. They are under AI Chats", held.len(), if held.len() == 1 { "holds" } else { "hold" }));
            }
            i.ways.push(Way { name: TO_TRASH.into(), gone: "You can't go back to those conversations. Your projects stay as they are.".into(), frees: i.frees, back: Back::Never, jobs });
            self.add(i);
        }

        // Those that may go don't need it, but nobody knows yet whether they will.
        let logs: Vec<_> = quiet.iter().copied().filter(|t| t.save > 0).collect();
        let save: u64 = logs.iter().map(|t| t.save).sum();
        if save >= 100 * MB {
            let all: u64 = logs.iter().flat_map(|t| &t.logs).map(|l| l.size).sum();
            let mut i = item("squeeze".into(), "Shrink your AI conversations".into(), "They are long text, and macOS can keep text in far less room. Nothing is removed: every conversation opens and goes on as before.", (app(&logs), &fmt::list(&who(&logs))), Cat::Ai, Class::Ask);
            i.why.push(format!("{} of text that lay still for days. I looked into the largest to see how much smaller it gets", size(all)));
            i.changed = logs.iter().map(|t| t.used).max().unwrap_or(0);
            i.parts = logs.iter().map(|t| Part { name: t.title.clone(), path: t.logs[0].path.clone(), size: t.logs.iter().map(|l| l.size).sum(), note: String::new() }).collect();
            i.ways.push(Way { name: "Shrink".into(), gone: "Nothing goes. I make each smaller copy beside the file, compare the two letter by letter, and only then let it take the file's place.".into(), frees: save, back: Back::Never, jobs: logs.iter().flat_map(|t| &t.logs).map(|l| Job::Squeeze { path: l.path.clone(), ino: l.ino }).collect() });
            self.add(i);
        }
    }

    fn snapshots(&mut self) {
        if self.w.snapshots.is_empty() || self.w.drive.is_some() {
            return;
        }
        let n = self.w.snapshots.len() as u64;
        let mut i = item("snapshots".into(), format!("{} of this Mac", count(n, "snapshot")), "Time Machine freezes the disk every hour. What you delete stays inside the snapshot, so its room doesn't come free until the snapshot goes.", ("", "Time Machine"), Cat::MacOs, Class::Ask);
        i.upto = true;
        i.size = self.unseen();
        i.frees = i.size;
        i.listed = i.size;
        i.why.push("macOS doesn't say how large a snapshot is. This is all the room that no folder accounts for".into());
        i.parts = self.w.snapshots.iter().map(|d| Part { name: format!("{} at {}:{}", &d[..10], &d[11..13], &d[13..15]), path: String::new(), size: 0, note: String::new() }).collect();
        i.hint = "macOS removes each after about a day, or sooner when room runs out.".into();
        i.ways.push(Way { name: "Remove them".into(), gone: "You can't go back to how the Mac was in these hours, unless your backup disk has it. Backups on that disk stay.".into(), frees: i.size, back: Back::Never, jobs: self.w.snapshots.iter().map(|d| Job::Tool(Do::Snapshot(d.clone()))).collect() });
        self.add(i);
    }
    fn unseen(&self) -> u64 {
        self.w.volume.used.saturating_sub(self.top().size)
    }

    // ---- the person's own large files ---------------------------------------------------------------------------------------------

    fn installers(&mut self) {
        let mac = self.w.mac;
        let mut i = item("installers".into(), "Installers in your Downloads".into(), "Disk images and packages that apps come in. Once the app is installed they aren't needed.", ("", "You"), Cat::Files, Class::Ask);
        let mut jobs = vec![];
        for d in ["~/Downloads", "~/Desktop"] {
            let Some((d, n)) = self.at(d) else { continue };
            for k in &n.kids {
                let l = k.name.to_lowercase();
                if k.kind != Kind::File || k.odd || !(l.ends_with(".dmg") || l.ends_with(".pkg") || l.ends_with(".xip") || l.ends_with(".mpkg")) || days(k.born.max(k.changed), self.w.now) < 7 {
                    continue;
                }
                let p = join(&d, &k.name);
                let stem = crate::apps::plain(k.name.rsplit_once('.').map_or(k.name.as_str(), |x| x.0).split(|c: char| c == '-' || c == '_' || c.is_ascii_digit()).next().unwrap_or(""));
                let app = self.w.apps.all.iter().find(|a| stem.len() > 2 && crate::apps::plain(&a.name) == stem);
                i.takes(&p, k, k.size, k.frees, k.name.clone());
                if let (Some(a), Some(part)) = (app, i.parts.last_mut()) {
                    part.note = format!("{} is installed", a.name);
                }
                jobs.push(Job::Trash { path: p.clone(), ino: k.ino });
                self.claims.add(&p, k);
            }
        }
        if !jobs.is_empty() {
            i.place = mac.full("~/Downloads");
            i.why.push("All of them are more than a week old".into());
            i.ways.push(Way { name: TO_TRASH.into(), gone: "Download an installer again if you ever need it. One you got only once, or paid for, is worth keeping.".into(), frees: i.frees, back: Back::Download, jobs });
            self.add(i);
        }
    }

    fn big_files(&mut self) {
        let mac = self.w.mac;
        let mut big = vec![];
        look_for(self.top(), &self.top().name.clone(), &mut |p, n| {
            for k in n.kids.iter().filter(|k| k.kind == Kind::File && k.size >= 250 * MB && !k.odd) {
                big.push((join(p, &k.name), k));
            }
            n.size >= 250 * MB
        });
        for (p, n) in big {
            if self.claims.has(&p) || guard::never(mac, &p) || guard::in_history(&p) {
                continue;
            }
            let is = sniff::look(&mac.io(&p), &n.name);
            let own = self.w.drive.is_some() || in_or_at(&p, "/Users/Shared") || own_place(mac, &p);
            // In the Library or a hidden folder a big file belongs to its folder, unless it is a machine's disk.
            if !own && is != Is::VmDisk && is != Is::MacImage && is != Is::Memory {
                continue;
            }
            let disk = matches!(is, Is::VmDisk | Is::Memory);
            let o = if own { Owner { name: "You".into(), id: String::new(), here: Here::Yes } } else { app_for(self.w, &p) };
            let title = if disk { format!("A virtual disk: “{}”", n.name) } else { format!("“{}”", n.name) };
            let cat = match is {
                Is::VmDisk | Is::Memory => Cat::Machines,
                Is::Video | Is::Sound | Is::Picture => Cat::Media,
                Is::Model => Cat::Ai,
                _ => Cat::Files,
            };
            let mut i = item(format!("file|{p}"), title, "", (&o.id, &o.name), cat, Class::Ask);
            i.what = format!("This is {}, in {}.", is.words(), mac.short(up(&p)));
            i.takes(&p, n, n.size, n.frees, n.name.clone());
            i.why.push(if is == Is::Unknown { "I went by its size only".into() } else { "I looked at how the file begins, not at its name".into() });
            i.why.push(format!("Last changed {}", self.when(n.changed)));
            i.sure = if is == Is::Unknown { Sure::Low } else { Sure::Fair };
            if disk && !own {
                i.hint = match o.here {
                    Here::Yes => format!("It belongs to {}. Clear it there if you can: throwing the file away loses all that is in the machine.", o.name),
                    _ => "I can't tell for certain which app made it.".into(),
                };
            }
            let gone = if disk { "Everything inside that machine is lost.".to_string() } else { "It is in the Trash until you empty it.".into() };
            i.ways.push(Way { name: TO_TRASH.into(), gone, frees: n.frees, back: Back::Never, jobs: vec![Job::Trash { path: p.clone(), ino: n.ino }] });
            self.claims.add(&p, n);
            self.add(i);
        }
    }

    /// Apps nobody opened for months, with the button that takes them away together with their files.
    fn idle_apps(&mut self, apps: &[crate::roster::Card]) {
        for a in apps {
            let Some(used) = a.used.filter(|u| days(*u, self.w.now) >= 120) else { continue };
            let Some(n) = node(self.top(), &a.path) else { continue };
            if a.total() < 100 * MB || self.claims.has(&a.path) {
                continue;
            }
            let mut i = item(format!("app|{}", a.path), a.name.clone(), "An app you have not opened for months.", (&a.id, &a.name), Cat::Apps, Class::Ask);
            i.takes(&a.path, n, n.size, n.frees, "The app itself".into());
            i.changed = used;
            i.why.push(format!("macOS says you last opened it {}", self.when(used)));
            match &a.stuck {
                Some(why) => i.hint = why.clone(),
                None => {
                    // Its files belong to this line now, unless another line has them already.
                    let mut jobs = vec![Job::App { path: a.path.clone(), ino: n.ino, id: a.id.clone() }];
                    for x in a.parts.iter().filter(|x| x.goes) {
                        let Some(k) = node(self.top(), &x.path).filter(|_| !self.claims.has(&x.path)) else { continue };
                        let (ts, tf) = self.claims.within(&x.path);
                        if ts > 0 {
                            continue;
                        }
                        i.takes(&x.path, k, k.size - ts, k.frees.saturating_sub(tf), x.name.clone());
                        jobs.push(Job::Trash { path: x.path.clone(), ino: k.ino });
                        self.claims.add(&x.path, k);
                    }
                    i.changed = used;
                    i.ways.push(Way { name: "Remove the app".into(), gone: format!("{} and its files go to the Trash. Command Z brings them back if you change your mind.", a.name), frees: i.frees, back: Back::Never, jobs });
                }
            }
            self.claims.add(&a.path, n);
            self.add(i);
        }
    }

    // ---- places with a name ------------------------------------------------------------------------------------------------------------

    /// Large places that are left alone but known, so that they are called by their name.
    fn known(&mut self) {
        let mac = self.w.mac;
        for k in crate::known::KNOWN {
            let each = k.title.contains("{}");
            let mut all: Option<Item> = None;
            for a in k.at {
                for (p, n) in matches(self.top(), &mac.full(a)) {
                    let left = self.claims.left(&p, n);
                    if n.kind != Kind::Dir || n.odd || self.claims.has(&p) || left < 60 * MB {
                        continue;
                    }
                    let name = last(&p).to_string();
                    let mut i = all.take().filter(|_| !each).unwrap_or_else(|| {
                        let mut i = item(format!("known|{p}"), k.title.replace("{}", &name), k.what, k.who, k.cat, Class::Keep);
                        i.hint = k.hint.replace("{}", &name);
                        if k.who.1 == "npm" && self.w.bins.npm.is_some() && crate::tools::npm_name(&name) && !["npm", "corepack"].contains(&name.as_str()) {
                            i.class = Class::Ask;
                            i.hint.clear();
                            i.ways.push(Way { name: "Uninstall".into(), gone: format!("The command goes. npm install -g {name} brings it back, without anything it kept inside its own folder."), frees: left, back: Back::Never, jobs: vec![Job::Tool(Do::Npm(name.clone(), p.clone()))] });
                        }
                        i.why.push("I know this place and what is kept there".into());
                        i
                    });
                    i.size += left;
                    i.listed += left;
                    i.changed = i.changed.max(n.changed);
                    if i.place.is_empty() {
                        i.place = p.clone();
                    }
                    // What is in it, by name, the largest first.
                    let mut inner = n;
                    let mut at = p.clone();
                    while inner.kids.len() == 1 && inner.kids[0].kind == Kind::Dir && inner.kids[0].size * 10 > inner.size * 9 {
                        at = join(&at, &inner.kids[0].name);
                        inner = &inner.kids[0];
                    }
                    i.parts.extend(inner.kids.iter().filter(|x| !self.claims.has(&join(&at, &x.name))).take(12).map(|x| Part { name: nice(&x.name), path: join(&at, &x.name), size: self.claims.left(&join(&at, &x.name), x), note: String::new() }));
                    self.claims.add(&p, n);
                    if let Some(c) = self.claims.0.get_mut(&p) {
                        c.0 = c.0.max(left);
                    }
                    if each {
                        self.add(i);
                    } else {
                        all = Some(i);
                    }
                }
            }
            if let Some(i) = all {
                self.add(i);
            }
        }
    }

    // ---- all that is left ------------------------------------------------------------------------------------------------------------

    /// Explains the remaining large folders as well as it can. Nothing here can be cleared with a button.
    fn the_rest(&mut self) {
        let top = self.top();
        self.explain(&top.name.clone(), top, 0);
    }

    fn explain(&mut self, p: &str, n: &'a Node, deep: u32) {
        const WORTH: u64 = 300 * MB;
        if n.kind != Kind::Dir || self.claims.left(p, n) < WORTH || deep > 14 {
            return;
        }
        let mac = self.w.mac;
        let lib = |x: &str| up(p) == mac.full(x);
        let owned = lib("~/Library/Application Support") || lib("~/Library/Containers") || lib("~/Library/Group Containers") || lib("/Library/Application Support") || (up(p) == mac.home && last(p).starts_with('.') && ![".cache", ".local", ".config"].contains(&last(p))) || lib("~/.local/share") || lib("~/.local") || lib("~/.config") || lib("~/.cache");
        let bundle = last(p).rsplit_once('.').is_some_and(|x| ["app", "photoslibrary", "fcpbundle", "sparsebundle", "framework", "bundle"].contains(&x.1));
        // The Library's folders and those at the top are too wide to say anything about; so look inside.
        let wide = !owned && !bundle && (self.w.drive.is_none() && (p.matches('/').count() <= 2 || in_or_at(p, &mac.full("~/Library"))) || ["/private/var", "/opt/homebrew", "/usr/local"].contains(&p) || p == top_name(self.top()));
        let kids: Vec<(String, &Node, u64)> = n.kids.iter().map(|k| (join(p, &k.name), k)).map(|(kp, k)| (kp.clone(), k, self.claims.left(&kp, k))).collect();
        let left = self.claims.left(p, n);
        if !owned && !bundle {
            let main = kids.iter().filter(|k| k.1.kind == Kind::Dir).max_by_key(|k| k.2).map_or(0, |k| k.2);
            if wide || main * 10 >= left * 6 {
                for (kp, k, _) in kids {
                    self.explain(&kp, k, deep + 1);
                }
                if !wide {
                    return;
                }
                if !(p.matches('/').count() >= 2 && self.claims.left(p, n) >= GB) {
                    return;
                }
            }
        }
        let left = self.claims.left(p, n);
        if left < WORTH {
            return;
        }
        let own = self.w.drive.is_some() || in_or_at(p, "/Users/Shared") || own_place(mac, p);
        let mut i;
        if own {
            let kinds = n.work();
            i = item(format!("folder|{p}"), format!("Your folder “{}”", last(p)), "", ("", "You"), if kinds.media > kinds.documents + kinds.designs { Cat::Media } else { Cat::Files }, Class::Keep);
            i.what = format!("{} in {}.", count(n.files, "file"), mac.short(p));
            i.sure = Sure::Low;
            i.hint = "These look like your own files, so I only show where they are.".into();
        } else if in_or_at(p, "/Applications") {
            i = item(format!("folder|{p}"), last(p).trim_end_matches(".app").to_string(), "An app.", ("", "Apps"), Cat::Apps, Class::Keep);
            if let Some(a) = self.w.apps.around(p) {
                i.app = a.id.clone();
                i.owner = a.name.clone();
            }
            i.hint = "To remove it, drag it to the Trash in Finder.".into();
        } else {
            let o = app_for(self.w, p);
            let system = !in_or_at(p, &mac.home) && o.id.is_empty();
            let cat = if o.name == "macOS" || system && !p.starts_with("/opt") && !p.starts_with("/usr/local") { Cat::MacOs } else if p.starts_with("/opt") || p.starts_with("/usr/local") || last(p).starts_with('.') { Cat::Developer } else { Cat::AppData };
            i = item(format!("folder|{p}"), if owned { format!("{}'s files", o.name) } else { format!("Folder “{}”", last(p)) }, "", (&o.id, &o.name), cat, Class::Keep);
            i.sure = Sure::Fair;
            match &o.here {
                Here::Yes if owned => i.what = format!("Data {} needs, or that you made with it.", o.name),
                Here::Unsure(why) => {
                    i.what = format!("Probably data of {}, but I am not certain: {why}.", o.name);
                    i.sure = Sure::Low;
                }
                _ => i.what = "I don't know this folder well enough to say what it is for.".into(),
            }
            if !owned {
                i.sure = Sure::Low;
            }
            i.hint = if o.here == Here::Yes && owned { format!("I don't touch it, because it can hold things you made. Look in {}'s own settings for a way to clear it.", o.name) } else { "I don't touch it. Look inside in Finder, or ask me about it.".into() };
        }
        i.size = left;
        i.frees = 0;
        i.listed = n.listed;
        i.changed = n.changed;
        i.place = p.into();
        i.why.push(format!("{}, last changed {}", count(n.files, "file"), self.when(n.changed)));
        i.parts = n.kids.iter().filter(|k| !self.claims.has(&join(p, &k.name))).take(8).map(|k| Part { name: k.name.clone(), path: join(p, &k.name), size: k.size, note: String::new() }).collect();
        // What it says about listed sizes would mix in what other items hold.
        i.listed = i.listed.min(if self.claims.within(p).0 > 0 { left } else { u64::MAX });
        self.claims.add(p, n);
        // Inside it other items may lie; they were counted already.
        if let Some(c) = self.claims.0.get_mut(p) {
            c.0 = c.0.max(left);
        }
        self.add(i);
    }

    // ---- the whole ---------------------------------------------------------------------------------------------------------------------

    fn finish(mut self, apps: Vec<crate::roster::Card>) -> Found {
        let mac = self.w.mac;
        let top = self.top();
        let mut kinds: HashMap<Cat, u64> = HashMap::new();
        for i in self.items.iter().filter(|i| i.id != "snapshots" && i.id != "brew" && !i.id.starts_with("runtime|")) {
            *kinds.entry(i.cat).or_default() += i.size;
        }
        // What no item speaks of, by where it is.
        let taken: u64 = kinds.values().sum();
        let mut rest = top.size.saturating_sub(taken);
        let mut area = |p: &str, c: Cat, less: u64| -> u64 {
            let Some(n) = node(top, &mac.full(p)) else { return 0 };
            let sum: u64 = self.items.iter().filter(|i| !i.place.is_empty() && inside(&i.place, &mac.full(p)) || i.place == mac.full(p)).map(|i| i.size).sum();
            let l = n.size.saturating_sub(sum).saturating_sub(less).min(rest);
            rest -= l;
            *kinds.entry(c).or_default() += l;
            l
        };
        if self.w.drive.is_none() {
            area("/Applications", Cat::Apps, 0);
            let lib = area("~/Library", Cat::AppData, 0);
            area("~", Cat::Files, lib);
            area("/opt", Cat::Developer, 0);
            area("/usr/local", Cat::Developer, 0);
            *kinds.entry(Cat::MacOs).or_default() += rest;
            for (_, s) in &self.w.volume.others {
                *kinds.entry(Cat::MacOs).or_default() += s;
            }
        } else {
            *kinds.entry(Cat::Files).or_default() += rest;
        }
        let unseen = self.unseen();
        *kinds.entry(Cat::Unseen).or_default() += unseen;
        let mut kinds: Vec<(Cat, u64)> = kinds.into_iter().filter(|k| k.1 >= MB).collect();
        kinds.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        self.items.sort_by(|a, b| a.class.cmp(&b.class).then_with(|| gain(b).cmp(&gain(a))).then_with(|| a.id.cmp(&b.id)));
        let buckets = if self.w.drive.is_none() { buckets(self.w, &self.items, unseen) } else { vec![] };
        Found { items: self.items, kinds, buckets, apps, notes: self.notes, seen: top.size, unseen, closed: self.w.scan.closed.len() }
    }
}

/// What an item is sorted by: the room it could give back, or the room it takes when nothing can be done.
pub fn gain(i: &Item) -> u64 {
    i.ways.iter().map(|w| w.frees).max().unwrap_or(i.size)
}

fn top_name(n: &Node) -> &str {
    &n.name
}

fn look_for<'a>(n: &'a Node, p: &str, f: &mut dyn FnMut(&str, &'a Node) -> bool) {
    if n.kind == Kind::Dir && f(p, n) {
        for k in &n.kids {
            look_for(k, &join(p, &k.name), f);
        }
    }
}

fn matches_from<'a>(p: &str, n: &'a Node, pat: &str) -> Vec<(String, &'a Node)> {
    let mut v = vec![(p.to_string(), n)];
    for c in pat.split('/') {
        v = v.into_iter().flat_map(|(p, n)| n.kids.iter().filter(|k| fits(c, &k.name)).map(move |k| (join(&p, &k.name), k)).collect::<Vec<_>>()).collect();
    }
    v
}

/// The largest pieces of a folder that hold nothing known.
fn around<'a>(claims: &Claims, p: &str, n: &'a Node, out: &mut Vec<(String, &'a Node)>) {
    for k in &n.kids {
        let kp = join(p, &k.name);
        if claims.has(&kp) || k.odd {
            continue;
        }
        if claims.within(&kp).0 == 0 {
            out.push((kp, k));
        } else {
            around(claims, &kp, k, out);
        }
    }
}

/// Places where people keep their own things: the home folder without the Library and hidden folders.
fn own_place(mac: &Mac, p: &str) -> bool {
    inside(p, &mac.home) && !p[mac.home.len()..].split('/').any(|c| c.starts_with('.')) && !in_or_at(p, &mac.full("~/Library"))
}

/// Software that was installed looks like a project too: it is told by where it lies.
fn own_project(mac: &Mac, p: &str) -> bool {
    let rel = if inside(p, &mac.home) { &p[mac.home.len()..] } else if p.starts_with("/Volumes/") || in_or_at(p, "/Users/Shared") { p } else { return false };
    let parts: Vec<&str> = rel.split('/').filter(|c| !c.is_empty()).collect();
    if parts.iter().any(|c| c.starts_with('.') || ["node_modules", "Library", "Applications", "site-packages", "Trash"].contains(c) || c.ends_with(".app")) || ["go", "miniconda3", "anaconda3", "miniforge3", "Homebrew"].contains(&parts.first().copied().unwrap_or("")) {
        return false;
    }
    // Flutter's own code is made of hundreds of projects.
    let mut at = p.to_string();
    while at.len() > mac.home.len().min(9) && at != mac.home {
        if mac.exists(&join(&at, "bin/flutter")) || mac.exists(&join(&at, "bin/internal/engine.version")) {
            return false;
        }
        at = up(&at).into();
    }
    true
}

/// "com.apple.CoreSimulator.SimRuntime.iOS-26-1.23B86" reads "iOS 26.1".
fn nice(n: &str) -> String {
    if let Some(r) = n.strip_prefix("com.apple.CoreSimulator.SimRuntime.") {
        let r = r.split('.').next().unwrap_or(r);
        return match r.split_once('-') {
            Some((a, b)) => format!("{a} {}", b.replace('-', ".")),
            None => r.into(),
        };
    }
    n.into()
}

fn avd_file(n: &str) -> String {
    match n {
        "userdata-qemu.img.qcow2" | "userdata-qemu.img" => "Apps and data on the phone",
        "sdcard.img" | "sdcard.img.qcow2" => "Memory card",
        "cache.img" | "cache.img.qcow2" => "Cache",
        "system.img" | "system.img.qcow2" => "Changes to the system",
        "encryptionkey.img" | "encryptionkey.img.qcow2" => "Keys",
        n => return n.into(),
    }
    .into()
}

/// "system-images/android-34/google_apis_playstore/arm64-v8a" as words.
fn android_name(rel: &str) -> String {
    let v: Vec<&str> = rel.trim_matches('/').split('/').collect();
    let api = v.iter().find_map(|c| c.strip_prefix("android-")).unwrap_or("?");
    let api = api.split('.').next().unwrap_or(api);
    let name = match api.parse::<u32>() {
        Ok(37) => "Android 17".to_string(),
        Ok(36) => "Android 16".to_string(),
        Ok(35) => "Android 15".to_string(),
        Ok(34) => "Android 14".to_string(),
        Ok(33) => "Android 13".to_string(),
        Ok(31 | 32) => "Android 12".to_string(),
        Ok(30) => "Android 11".to_string(),
        Ok(29) => "Android 10".to_string(),
        Ok(28) => "Android 9".to_string(),
        _ => format!("Android version {api}"),
    };
    match v.get(2) {
        Some(k) if k.contains("playstore") => format!("{name} with Play Store"),
        Some(k) if k.contains("google") => format!("{name} with Google's services"),
        _ => name,
    }
}

fn title_of(r: &Rule, p: &str, w: &World) -> String {
    let n = last(p);
    match r.id {
        "huggingface" => n.trim_start_matches("models--").trim_start_matches("datasets--").trim_start_matches("spaces--").replace("--", "/"),
        "nvm" => {
            let before = up(p);
            let lang = if before.contains("node") { "Node.js " } else if before.contains("pyenv") { "Python " } else { "" };
            format!("{lang}{n}")
        }
        "colima" => if n == ".lima" { "Lima".into() } else { "Colima".into() },
        "parallels" | "vmware" | "utm" | "fcprender" => n.rsplit_once('.').map_or(n, |x| x.0).into(),
        "cloudstorage" => pretty(n.split('-').next().unwrap_or(n)).replace("GoogleDrive", "Google Drive"),
        "gpt4all" => w.mac.short(p),
        "dotcache" | "hf-other" | "nox" => pretty(n),
        "trash" => "The Trash".into(),
        _ => n.into(),
    }
}

/// The app a folder in the Library belongs to.
pub fn app_for(w: &World, p: &str) -> Owner {
    if let Some(a) = w.apps.around(p) {
        return Owner { name: a.name.clone(), id: a.id.clone(), here: Here::Yes };
    }
    let mac = w.mac;
    let known = |id: &str, name: &str| Owner { name: name.into(), id: id.into(), here: if w.apps.by_id(id).is_some() { Here::Yes } else { Here::No } };
    for d in ["~/Library/Application Support", "~/Library/Caches", "~/Library/Containers", "~/Library/Group Containers", "~/Library/Logs", "/Library/Application Support", "~/.local/share", "~/.config", "~/.cache"] {
        let d = mac.full(d);
        if !inside(p, &d) {
            continue;
        }
        let v: Vec<&str> = p[d.len() + 1..].split('/').collect();
        if let ("Google", Some(b)) = (v[0], v.get(1)) {
            if b.starts_with("AndroidStudio") {
                return known("com.google.android.studio", "Android Studio");
            }
            if b.starts_with("Chrome") {
                return known("com.google.Chrome", "Google Chrome");
            }
            return Owner { name: format!("Google {}", pretty(b)), id: String::new(), here: Here::Yes };
        }
        if let ("JetBrains", Some(b)) = (v[0], v.get(1)) {
            return Owner { name: pretty(b), id: String::new(), here: Here::Yes };
        }
        if let ("Caches", Some(b)) = (v[0], v.get(1)) {
            return w.apps.owner(b);
        }
        return w.apps.owner(v[0]);
    }
    // Hidden folders in the home folder are mostly a tool's.
    if inside(p, &mac.home) {
        let n = p[mac.home.len() + 1..].split('/').next().unwrap_or("");
        if let Some(t) = n.strip_prefix('.') {
            let name = match t {
                "claude" => "Claude Code".into(),
                "codex" => "Codex".into(),
                "vscode" => "Visual Studio Code".into(),
                "android" => "Android tools".into(),
                "npm" => "npm".into(),
                t => pretty(t),
            };
            return Owner { name, id: String::new(), here: Here::Unsure("it is a hidden folder, which tools and apps make for themselves".into()) };
        }
    }
    if let Some(i) = p.find("/var/folders/") {
        let n = p[i..].split('/').nth(6).unwrap_or("");
        let n = n.strip_suffix(".code_sign_clone").unwrap_or(n);
        if !n.is_empty() {
            return w.apps.owner(n);
        }
    }
    Owner { name: if in_or_at(p, &mac.home) { pretty(last(p)) } else { "macOS".into() }, id: String::new(), here: Here::Unsure("its place says nothing about it".into()) }
}

// ---- the way System Settings counts ---------------------------------------------------------------------------------------

fn buckets(w: &World, items: &[Item], unseen: u64) -> Vec<Bucket> {
    let mac = w.mac;
    let top = &w.scan.top;
    let get = |p: &str| node(top, &mac.full(p));
    // What Egret calls a folder: the largest thing it knows in there.
    let label = |p: &str, n: &Node| -> String {
        let best = items.iter().filter(|i| in_or_at(&i.place, p) || i.parts.iter().any(|x| !x.path.is_empty() && in_or_at(&x.path, p))).max_by_key(|i| i.size);
        match best {
            Some(i) if i.size * 10 >= n.size * 6 => i.title.clone(),
            Some(i) => format!("{} and more", i.title),
            None if n.kind == Kind::File => "a file".into(),
            None => format!("{}, last changed {}", count(n.files, "file"), ago(n.changed, w.now)),
        }
    };
    let part = |p: String, n: &Node| Part { name: mac.short(&p), size: n.size, note: label(&p, n), path: p };
    let mut out = vec![];
    let done = |name: &str, mut parts: Vec<Part>| {
        parts.retain(|p| p.size >= 5 * MB);
        parts.sort_by(|a, b| b.size.cmp(&a.size));
        Bucket { name: name.into(), size: parts.iter().map(|p| p.size).sum(), parts }
    };
    let own = ["Library", ".Trash", "Applications"];
    let mut docs: Vec<Part> = vec![];
    if let Some(h) = get("~") {
        for k in h.kids.iter().filter(|k| !own.contains(&k.name.as_str())) {
            let p = join(&mac.home, &k.name);
            // One folder with everything in it says little: go one deeper.
            if k.size > 2 * GB && k.kids.len() > 1 && k.name.starts_with('.') {
                docs.extend(k.kids.iter().filter(|x| x.size > 200 * MB).map(|x| part(join(&p, &x.name), x)));
                let rest = k.size - k.kids.iter().filter(|x| x.size > 200 * MB).map(|x| x.size).sum::<u64>();
                docs.push(Part { name: mac.short(&p), size: rest, note: "smaller things in it".into(), path: p });
            } else {
                docs.push(part(p, k));
            }
        }
    }
    out.push(done("Documents", docs));
    let dev: Vec<Part> = ["~/Library/Developer", "/Library/Developer"].iter().filter_map(|p| get(p).map(|n| part(mac.full(p), n))).collect();
    out.push(done("Developer", dev));
    let mut apps: Vec<Part> = vec![];
    for p in ["/Applications", "~/Applications"] {
        if let Some(n) = get(p) {
            apps.extend(n.kids.iter().map(|k| Part { name: k.name.trim_end_matches(".app").into(), path: join(&mac.full(p), &k.name), size: k.size, note: String::new() }));
        }
    }
    out.push(done("Applications", apps));
    let mut sys: Vec<Part> = vec![];
    if let Some(l) = get("~/Library") {
        let lp = mac.full("~/Library");
        for k in l.kids.iter().filter(|k| k.name != "Developer" && k.name != "Mail" && k.name != "Messages") {
            let p = join(&lp, &k.name);
            if ["Application Support", "Containers", "Group Containers", "Caches"].contains(&k.name.as_str()) {
                let big: Vec<&Node> = k.kids.iter().filter(|x| x.size > 200 * MB).collect();
                sys.push(Part { name: mac.short(&p), size: k.size - big.iter().map(|x| x.size).sum::<u64>(), note: "smaller things in it".into(), path: p.clone() });
                sys.extend(big.into_iter().map(|x| part(join(&p, &x.name), x)));
            } else {
                sys.push(part(p, k));
            }
        }
    }
    for k in top.kids.iter().filter(|k| !["Users", "Applications", "Library"].contains(&k.name.as_str())) {
        sys.push(part(join(&top.name, &k.name), k));
    }
    if let Some(l) = get("/Library") {
        sys.extend(l.kids.iter().filter(|k| k.name != "Developer").map(|k| part(join("/Library", &k.name), k)));
    }
    if unseen > 0 {
        sys.push(Part { name: "In no folder".into(), path: String::new(), size: unseen, note: if w.snapshots.is_empty() { "places macOS keeps closed, and its own bookkeeping".into() } else { "snapshots, and places macOS keeps closed".into() } });
    }
    out.push(done("System Data", sys));
    out
}

/// Whether an update among these came so lately that it may still wait to be installed, as most do until the app quits.
/// The files inside are as old as the day they were built, so the folder they came in is what tells.
fn waiting(n: &Node, now: i64, deep: u32) -> bool {
    const NEW: i64 = 3;
    n.kids.iter().any(|k| match k.kind {
        Kind::Dir => days(k.born, now) < NEW || deep < 3 && waiting(k, now, deep + 1),
        _ => k.size >= MB && days(k.changed, now) < NEW,
    })
}
