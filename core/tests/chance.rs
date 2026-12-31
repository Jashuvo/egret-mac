//! Thousands of disks made by chance out of names that mean something, with the person's own files strewn in
//! between. Then every single button is pressed. Nothing of the person's may be gone, and all that went to the
//! Trash has to come back exactly as it was.
mod common;
use common::*;
use egret_core::clean::{self, Moved, Step};
use egret_core::desk::{Busy, Column, Desk, Line, Want};
use egret_core::facts::Facts;
use egret_core::find::{node, Job, Volume};
use egret_core::place::{in_or_at, join};
use egret_core::remove::Going;
use egret_core::scan::Node;
use egret_core::scene::{Act, Draw, Font, Measure, Page, Rect, Scene, PAGES};
use egret_core::talks;
use std::collections::BTreeSet;
use std::sync::Arc;

struct R(u64);
impl R {
    fn n(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
    fn of<'a>(&mut self, l: &[&'a str]) -> &'a str {
        l[self.n(l.len())]
    }
}

const PLACES: &[&str] = &["~", "~/Documents", "~/Downloads", "~/Desktop", "~/Movies", "~/code", "~/code/app", "~/Library/Caches", "~/Library/Application Support", "~/Library/Containers", "~/Library/Group Containers", "~/Library/Logs", "~/.cache", "~/.gradle", "~/.gradle/caches", "~/.android/avd", "~/.npm", "~/.cargo/registry", "~/Library/Developer/Xcode", "~/Library/Developer", "~/Library/Android/sdk", "~/Parallels", "~/VirtualBox VMs", "/private/var/folders/ab/cd", "/Users/Shared", "/Library/Caches", "/opt/homebrew", "~/.Trash"];
const NAMES: &[&str] = &["node_modules", "build", "target", "Library", "Caches", "Cache", "Code Cache", "DerivedData", "Archives", "default_boot", "snapshots", "Pixel.avd", "com.foo.bar", "com.apple.Notes", "com.docker.docker", "Figma", "Claude", "vm_bundles", "Data", "tmp", "T", "C", "X", "modules-2", "_cacache", "src", ".git", "Pods", ".venv", "intermediates", "outputs", "system-images", "ndk", "platform-tools", "Photos Library.photoslibrary", "Google", "Chrome", "Default", "8.9", "8.10", "versions", "logs", "a b", "ছবি", "x.pvm", "models", "hub", "models--x--y", "Win.vmwarevm", "Service Worker", "CacheStorage", "GPUCache", "Backup", "MobileSync"];
const FILES: &[&str] = &["package.json", "build.gradle", "settings.gradle", "Cargo.toml", "pubspec.yaml", "Podfile", "config.ini", "index", "HEAD", "Docker.raw", "disk.vmdk", "movie.mov", "app.dmg", "CACHEDIR.TAG", "Manifest.lock", "pyvenv.cfg", "data_0", "x.log", "junk.bin", "blob"];
/// The person's own, by name; Egret leaves such files wherever they lie.
const OWN: &[&str] = &["letter.docx", "logo.psd", "release.jks", "deck.pptx", "scene.blend"];

fn dice(seed: u64) -> R {
    R(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
}
fn disk(r: &mut R) -> Fake {
    let mut f = Fake::new();
    if r.n(2) == 0 {
        f.has("com.foo.bar", "Foo").has("com.anthropic.claudefordesktop", "Claude");
    }
    // Apps, some of them forgotten, each with its data in the usual places.
    for (id, name) in [("com.foo.bar", "Foo"), ("com.figma.Desktop", "Figma"), ("com.google.Chrome", "Google Chrome")] {
        if r.n(2) == 0 {
            f.text(&format!("/Applications/{name}.app/Contents/Info.plist"), "x").file(&format!("/Applications/{name}.app/Contents/MacOS/{name}"), 60 * MB);
            if !f.apps.all.iter().any(|a| a.id == id) {
                f.has(id, name);
            }
            let used = f.now - r.n(500) as i64 * DAY;
            f.apps.all.iter_mut().filter(|a| a.id == id).for_each(|a| a.used = Some(used));
        }
    }
    for _ in 0..60 + r.n(120) {
        let mut p = r.of(PLACES).to_string();
        for _ in 0..r.n(5) {
            p.push('/');
            p.push_str(r.of(NAMES));
        }
        if r.n(25) == 0 {
            // A link to somewhere precious.
            let to = f.io(r.of(&["~/Documents", "~/code", "~", "~/Library"]));
            let l = f.io(&format!("{p}/link{}", r.n(5)));
            if std::fs::create_dir_all(l.parent().unwrap()).is_ok() {
                let _ = std::os::unix::fs::symlink(to, l);
            }
            continue;
        }
        let mine = r.n(3) == 0;
        let name = if mine { r.of(OWN) } else { r.of(FILES) };
        let io = f.io(&format!("{p}/{name}"));
        if std::fs::create_dir_all(io.parent().unwrap()).is_err() || io.exists() {
            continue;
        }
        let size = if mine { 1 } else { [1, 3, 30, 200, 320][r.n(5)] * MB };
        f.file(&format!("{p}/{name}"), size);
        if r.n(3) == 0 {
            f.old(&format!("{p}/{name}"), r.n(400) as i64);
        }
    }
    f
}

fn one(seed: u64) -> (usize, usize, usize) {
    let mut r = dice(seed);
    let f = disk(&mut r);
    let before = f.all();
    // Places where erasing for good is right even with such names in them: packages, downloads, made folders.
    let scan = f.scan();
    let found = f.find_in(&scan);
    let (mut pressed, mut erased, mut moved) = (0, vec![], vec![]);
    // Removing apps, and folders picked on the map, before or after everything else.
    let extra = |pressed: &mut usize, moved: &mut Vec<clean::Moved>, r: &mut R| {
        let way = |jobs| egret_core::find::Way { name: String::new(), gone: String::new(), frees: 0, back: egret_core::rules::Back::Never, jobs };
        let mut steps: Vec<Step> = found.apps.iter().map(|c| Step { title: c.name.clone(), app: c.id.clone(), way: way(c.jobs()) }).collect();
        let mut at = vec![("/".to_string(), &scan.top)];
        while let Some((p, n)) = at.pop() {
            for k in &n.kids {
                let q = egret_core::place::join(&p, &k.name);
                if r.n(6) == 0 && egret_core::guard::may_go(&f.mac, &q) {
                    steps.push(Step { title: q.clone(), app: String::new(), way: way(vec![Job::Trash { path: q.clone(), ino: k.ino }]) });
                }
                at.push((q, k));
            }
        }
        for s in steps {
            let o = clean::run(&f.mac, &[s], &f, &Going::default(), &|_, _| {});
            *pressed += 1;
            moved.extend(o.done.into_iter().flat_map(|d| { assert_eq!(d.erased.files, 0, "seed {seed}"); d.moved }));
        }
    };
    let early = r.n(2) == 0;
    if early {
        extra(&mut pressed, &mut moved, &mut r);
    }
    for i in &found.items {
        for w in 0..i.ways.len() {
            let s = Step::of(i, w).unwrap();
            for j in &s.way.jobs {
                if let Job::Erase { rule, path, .. } = j {
                    let trusted = ["project", "avd-state", "oldversion"].contains(&rule.as_str()) || egret_core::rules::by_id(rule).unwrap().has(egret_core::rules::TRUST);
                    erased.push((path.clone(), trusted, rule.clone()));
                    // Never in the folders that are only the person's.
                    for d in ["/Users/j/Documents", "/Users/j/Desktop", "/Users/j/Downloads", "/Users/j/Movies"] {
                        assert!(!path.starts_with(d) || rule == "project" || ["resolve", "capcut"].contains(&rule.as_str()), "seed {seed}: {rule} {path}");
                    }
                }
            }
            let o = clean::run(&f.mac, &[s], &f, &Going::default(), &|_, _| {});
            pressed += 1;
            moved.extend(o.done.into_iter().flat_map(|d| d.moved));
        }
    }
    if !early {
        extra(&mut pressed, &mut moved, &mut r);
    }
    for m in moved.iter().rev() {
        // What was in the Trash is only gone when the Trash was emptied, which is one of the buttons.
        if let Err(e) = clean::put_back(&f.mac, m) {
            assert!(erased.iter().any(|e| e.2 == "trash"), "seed {seed}: {m:?} {e}");
        }
    }
    let after = f.all();
    let emptied = erased.iter().any(|e| e.2 == "trash");
    let mut gone = 0;
    for b in before.iter().filter(|b| !after.contains(b)) {
        gone += 1;
        let p = b.rsplit_once(' ').unwrap().0;
        let by = erased.iter().find(|e| p.starts_with(&format!("{}/", e.0)) || p == e.0);
        let through_trash = emptied && moved.iter().any(|m| p.starts_with(&m.from));
        assert!(by.is_some() || through_trash, "seed {seed}: {p} went without a reason");
        if OWN.iter().any(|o| p.ends_with(o)) && !through_trash {
            assert!(by.unwrap().1, "seed {seed}: {p} was somebody's work, erased by {by:?}");
        }
        assert!(!p.starts_with("/Applications") || through_trash, "seed {seed}: {p}");
        assert!(!p.contains(".photoslibrary") || by.is_some_and(|e| e.2 == "trash") || through_trash, "seed {seed}: {p}");
    }
    for a in &after {
        assert!(before.contains(a), "seed {seed}: {a} is new");
    }
    (pressed, erased.len(), gone)
}

// ---- the same as a person would do it ---------------------------------------------------------------------------------

/// Conversations with agents, a few of them still going on.
fn chats(f: &Fake, r: &mut R) {
    for i in 0..r.n(7) {
        let id = format!("{:08x}-0000-4000-8000-0123456789ab", r.n(1 << 30));
        let body = format!("{{\"type\":\"user\",\"message\":{{\"role\":\"user\",\"content\":\"question {i}\"}},\"cwd\":\"/Users/j/code\"}}\n{}", "\0".repeat(r.n(6) * 1_000_000));
        let p = match r.n(4) {
            0 => format!("~/.codex/sessions/2026/12/0{}/rollout-2026-12-01T10-00-00-{id}.jsonl", 1 + r.n(9)),
            1 => format!("~/.gemini/antigravity-cli/brain/{id}/.system_generated/logs/transcript.jsonl"),
            _ => format!("~/.claude/projects/-Users-j-code/{id}.jsonl"),
        };
        f.text(&p, body);
        if r.n(2) == 0 {
            f.file(&format!("~/.claude/projects/-Users-j-code/{id}/subagents/agent-1.jsonl"), (1 + r.n(4) as u64) * MB);
        }
        if r.n(5) > 0 {
            for d in ["~/.claude", "~/.codex", "~/.gemini"].iter().filter(|d| f.there(d)) {
                f.old(d, r.n(90) as i64);
            }
        }
    }
    f.text("~/.claude/projects/-Users-j-code/memory/MEMORY.md", "keep");
}

/// Letters of one width, a little wider than the real ones.
struct Wide;
impl Measure for Wide {
    fn size(&self, t: &str, f: Font, within: Option<f64>) -> (f64, f64) {
        let (z, ..) = f.spec();
        let w = |t: &str| t.chars().count() as f64 * z * 0.56;
        match within {
            None => (w(t), z * 1.2),
            Some(r) => (r, t.split('\n').map(|l| (w(l) / r).ceil().max(1.0)).sum::<f64>() * z * 1.2),
        }
    }
}

/// Everything lies inside, nothing on top of something else, and each has its words. Gives back what can be pressed.
fn sound(sc: &Scene, what: &str) -> Vec<Act> {
    let inside = |r: &Rect| r.x >= -0.5 && r.right() <= sc.wide + 0.5 && r.y >= -0.5 && r.end() <= sc.high + 0.5 && r.w > 0.0 && r.h > 0.0;
    let mut own: Vec<(Rect, &str)> = vec![];
    let mut acts = vec![];
    for q in &sc.spots {
        // A piece of the bar that shows the disk is as thin as what it stands for is small.
        let least = if matches!(q.act, Act::Kind(_)) { 1.0 } else { 14.0 };
        assert!(inside(&q.r) && q.r.w >= least && q.r.h >= 14.0 && !q.says.is_empty(), "{what}: {q:?} of {} by {}", sc.wide, sc.high);
        let (x, y) = q.r.mid();
        assert_eq!(sc.under(x, y), q.on.then(|| q.act.clone()), "{what}: {q:?} is covered");
        acts.extend(q.on.then(|| q.act.clone()));
    }
    for d in &sc.draws {
        match d {
            Draw::Button { r, text, act, on, .. } => {
                assert!(!text.is_empty(), "{what}: a button without words");
                own.push((*r, text));
                acts.extend(on.then(|| act.clone()));
            }
            Draw::Choice { r, all, on } => {
                assert!(*on < all.len(), "{what}: {all:?}");
                own.push((*r, "choice"));
                acts.extend(all.iter().map(|a| a.1.clone()));
            }
            Draw::Text { r, text, .. } => assert!(inside(r), "{what} {} wide: “{text}” at {r:?} of {}", sc.wide, sc.high),
            _ => {}
        }
    }
    for (i, (a, t)) in own.iter().enumerate() {
        assert!(inside(a), "{what} {} wide: “{t}” at {a:?} of {}", sc.wide, sc.high);
        for (b, u) in &own[i + 1..] {
            assert!(!a.meets(b), "{what} {} wide: “{t}” lies on “{u}”", sc.wide);
        }
        for d in &sc.draws {
            if let Draw::Text { r, text, .. } = d {
                assert!(!a.meets(r), "{what} {} wide: “{t}” {a:?} lies on “{text}” {r:?}", sc.wide);
            }
        }
    }
    acts
}

struct Person {
    f: Fake,
    d: Desk,
    before: Vec<String>,
    erased: Vec<(String, String)>,
    /// From where the things came that were erased out of the Trash.
    emptied: Vec<String>,
    seen: BTreeSet<String>,
    told: Vec<String>,
}

impl Person {
    fn new(f: Fake) -> Person {
        let before = f.all();
        let mut d = Desk::new(f.mac.clone(), f.now);
        let v = Volume { total: 245_000 * MB, free: 29_000 * MB, easy: 29_000 * MB, used: 216_000 * MB, others: vec![] };
        let x = Facts { scan: f.scan(), apps: f.apps.clone(), when: f.now, drive: None, volume: v, docker: None, bins: Default::default(), sims: vec![], runtimes: vec![], snapshots: vec![], brew: 0, phones: vec![], talks: talks::talks(&f.mac, f.now, &[]) };
        let found = x.found(&f.mac, vec![]);
        d.learn(Arc::new(x), found, None);
        Person { f, d, before, erased: vec![], emptied: vec![], seen: BTreeSet::new(), told: vec![] }
    }
    fn learn(&mut self, edit: impl FnOnce(&mut Facts, &Fake)) {
        let mut x = (**self.d.facts.as_ref().unwrap()).clone();
        edit(&mut x, &self.f);
        if std::env::var("EGRET_CLOSE").is_ok() {
            let y = self.f.scan();
            self.told.push(format!("   now {} {}, should be {} {}", x.scan.top.size, node(&x.scan.top, "/Users/j").unwrap().size, y.top.size, node(&y.top, "/Users/j").unwrap().size));
        }
        let found = x.found(&self.f.mac, vec![]);
        self.d.count();
        self.d.learn(Arc::new(x), found, None);
    }
    fn run(&mut self, steps: Vec<Step>) {
        let kept = if self.d.page == Page::Free { vec![] } else { self.d.trash_steps().1 };
        for j in steps.iter().flat_map(|s| &s.way.jobs) {
            if let Job::Erase { rule, path, .. } = j {
                self.erased.push((path.clone(), rule.clone()));
            }
        }
        let mut o = clean::run(&self.f.mac, &steps, &self.f, &Going::default(), &|_, _| {});
        self.told.push(format!("{:?} {:?}", steps.iter().map(|s| &s.way.jobs).collect::<Vec<_>>(), o.done.iter().map(|d| (&d.moved, d.erased.files, &d.left)).collect::<Vec<_>>()));
        self.learn(|x, f| {
            x.done(&f.mac, &steps, &mut o, f.now);
        });
        self.d.past.push(o);
        self.d.count();
        let n = self.d.past.len() - 1;
        self.d.told(n, &kept);
        assert!(self.d.toast.is_some());
    }
    fn back(&mut self, n: usize) {
        let all = self.d.kept[n].clone();
        let good: Vec<Moved> = all.into_iter().filter(|m| clean::put_back(&self.f.mac, m).is_ok()).collect();
        self.told.push(format!("back {good:?}"));
        self.learn(|x, f| x.returned(&f.mac, &good, f.now));
    }
    fn press(&mut self, a: Act, r: &mut R) {
        self.seen.insert(format!("{a:?}").split(['(', ' ']).next().unwrap().to_string());
        match self.d.press(a) {
            Want::Run(s) => self.run(s),
            Want::Ask { steps, head, text, yes } => {
                assert!(!head.is_empty() && !text.is_empty() && !yes.is_empty() && steps.iter().any(Step::for_good));
                if r.n(2) == 0 {
                    self.run(steps);
                }
            }
            Want::QuitFirst { steps, .. } => self.run(steps),
            Want::PutBack(n) => self.back(n),
            Want::Erase { moved, .. } => {
                if r.n(3) == 0 {
                    self.emptied.extend(moved.iter().map(|m| m.from.clone()));
                    clean::empty_ours(&self.f.mac, &moved, &Going::default());
                    self.learn(|x, f| x.emptied(&f.mac, &moved));
                }
            }
            Want::Say(a, b) => assert!(!a.is_empty() && !b.is_empty()),
            _ => {}
        }
    }
    /// Draws all that is to be seen, at the widths a window can have.
    fn look(&self, r: &mut R, lines: &[Line]) -> Vec<Act> {
        let d = &self.d;
        let at = format!("{:?} {:?}", d.page, d.spot);
        let mut acts = vec![];
        for w in [500.0, [560.0, 610.0, 720.0, 900.0, 1500.0][r.n(5)]] {
            acts.extend(sound(&d.head(&Wide, w), &format!("head of {at}")));
            if let Some(b) = d.bar(lines, &Wide, (w - 48.0f64).clamp(240.0, 720.0)) {
                acts.extend(sound(&b, &format!("bar of {at}")));
            }
        }
        for w in [270.0, 300.0, 380.0] {
            acts.extend(sound(&d.panel(lines, &Wide, w), &format!("panel of {at}, {:?}", d.picked())));
        }
        let _ = (d.status(), d.sums(), d.trail());
        acts
    }
}

/// How large everything is that both pictures must have.
fn lay(n: &Node, p: &str, v: &mut Vec<(String, u64)>) {
    for k in n.kids.iter().filter(|k| k.size >= 3 * MB) {
        let q = join(p, &k.name);
        v.push((q.clone(), k.size));
        lay(k, &q, v);
    }
    v.sort();
}

fn used(seed: u64) -> (usize, BTreeSet<String>) {
    let mut r = dice(seed ^ 0xE6_4E7);
    let f = disk(&mut r);
    chats(&f, &mut r);
    let mut p = Person::new(f);
    let mut pressed = 0;
    for _ in 0..24 {
        let lines = p.d.lines();
        let ids: BTreeSet<&String> = lines.iter().map(|l| &l.id).collect();
        assert_eq!(ids.len(), lines.len(), "seed {seed}: two lines are called alike on {:?} {:?}: {:?}", p.d.page, p.d.spot, lines.iter().filter(|l| lines.iter().filter(|o| o.id == l.id).count() > 1).collect::<Vec<_>>());
        for l in lines.iter().filter(|l| !l.head) {
            assert!(!l.name.is_empty() && !l.size.is_empty() && (0.0..=1.0).contains(&l.part), "seed {seed}: {l:?}");
        }
        assert!(p.d.picked().iter().all(|x| ids.contains(x)), "seed {seed}: something is picked that is not there");
        // Some lines are picked, sometimes one, sometimes several or all of them.
        let can: Vec<&Line> = lines.iter().filter(|l| !l.head).collect();
        if !can.is_empty() && r.n(4) > 0 {
            let n = if r.n(6) == 0 { can.len() } else { 1 + r.n(3) };
            let all: Vec<String> = (0..n).map(|i| if n == can.len() { i } else { r.n(can.len()) }).map(|i| can[i].id.clone()).collect::<BTreeSet<_>>().into_iter().collect();
            p.d.pick(all);
        }
        let mut acts = p.look(&mut r, &lines);
        acts.extend(p.d.offers().into_iter().filter(|o| !o.0.is_empty()).map(|o| o.1));
        acts.extend(lines.iter().filter_map(|l| l.button.clone()).map(|b| b.1));
        acts.extend(can.iter().take(3).map(|l| Act::Dive(l.id.clone())));
        acts.extend([Act::Trash, Act::Trash, Act::Undo, Act::Back, Act::Forward, Act::Clean]);
        acts.extend([Act::Piece(vec![r.n(3)]), Act::Piece(vec![r.n(3), 0]), Act::SqueezeAll]);
        let k = p.d.found.items.len().max(1);
        acts.extend(p.d.found.items.get(r.n(k)).map(|i| Act::Item(i.id.clone())));
        acts.extend(p.d.found.apps.first().map(|c| Act::Item(format!("card|{}", c.path))));
        acts.extend(PAGES.iter().map(|x| Act::Page(x.0)));
        match r.n(12) {
            0 => p.d.seek(["co", "x", "nothing like it", "foo"][r.n(4)]),
            1 => p.d.sort_by([Column::Name, Column::Size, Column::When][r.n(3)]),
            2 => {
                let t: Vec<String> = p.d.picked().to_vec();
                p.d.tick(&t);
            }
            _ => {
                let a = acts[r.n(acts.len())].clone();
                p.press(a, &mut r);
                pressed += 1;
            }
        }
    }
    // The picture that was kept by hand agrees with a new look.
    let (mut x, mut y) = (vec![], vec![]);
    lay(&p.d.facts.as_ref().unwrap().scan.top, "/", &mut x);
    lay(&p.f.scan().top, "/", &mut y);
    let odd: Vec<_> = x.iter().filter(|a| !y.contains(a)).map(|a| (a, y.iter().find(|b| b.0 == a.0))).chain(y.iter().filter(|b| !x.iter().any(|a| a.0 == b.0)).map(|b| (b, None))).collect();
    assert!(odd.is_empty(), "seed {seed}: {odd:#?} after {:#?}", p.told);
    // All that lies in the Trash comes back. Then only that may be missing which was erased for good on purpose.
    for n in (0..p.d.kept.len()).rev() {
        p.back(n);
    }
    let after = p.f.all();
    let trash = p.erased.iter().any(|e| e.1 == "trash");
    for b in p.before.iter().filter(|b| !after.contains(b)) {
        let q = b.rsplit_once(' ').unwrap().0;
        let away = p.emptied.iter().any(|m| in_or_at(q, m)) || trash && (in_or_at(q, "/Users/j/.Trash") || p.d.past.iter().flat_map(|o| &o.done).flat_map(|d| &d.moved).any(|m| in_or_at(q, &m.from)));
        let by = p.erased.iter().find(|e| in_or_at(q, &e.0));
        assert!(away || by.is_some(), "seed {seed}: {q} went without a reason; emptied {:?}, {:#?}", p.emptied, p.told);
        if !away && OWN.iter().any(|o| q.ends_with(o)) {
            let rule = &by.unwrap().1;
            assert!(["project", "avd-state", "oldversion"].contains(&rule.as_str()) || egret_core::rules::by_id(rule).unwrap().has(egret_core::rules::TRUST), "seed {seed}: {q} was somebody's work, erased by {rule}");
        }
        assert!(away || !q.contains("/.claude/projects/") && !q.contains("/.codex/sessions/"), "seed {seed}: {q} was a conversation");
    }
    for a in &after {
        assert!(p.before.contains(a), "seed {seed}: {a} is new");
    }
    (pressed, p.seen)
}

/// So many made-up disks at a time. Each can take 15 GB of real room while it exists.
fn at_once() -> u64 {
    std::env::var("EGRET_AT_ONCE").ok().and_then(|x| x.parse().ok()).unwrap_or(1).max(1)
}

fn rounds(usual: u64) -> (u64, u64) {
    let of = |n: &str| std::env::var(n).ok().and_then(|x| x.parse().ok());
    (of("EGRET_ROUNDS").unwrap_or(usual), of("EGRET_SEED").unwrap_or(1))
}

#[test]
#[ignore = "needs about 15 GB of free room; see docs/BUILDING.md"]
fn used_as_a_person_would() {
    let (n, from) = rounds(300);
    let sums = std::sync::Mutex::new((0, BTreeSet::new()));
    std::thread::scope(|s| {
        for t in 0..at_once() {
            let sums = &sums;
            s.spawn(move || {
                for i in (from..from + n).filter(|i| i % at_once() == t) {
                    let (a, b) = used(i);
                    let mut s = sums.lock().unwrap();
                    s.0 += a;
                    s.1.extend(b);
                }
            });
        }
    });
    let (pressed, seen) = sums.into_inner().unwrap();
    println!("{n} disks, {pressed} presses of {} kinds: {seen:?}", seen.len());
    if n >= 200 {
        for a in ["Page", "Way", "Item", "Clean", "ChooseNone", "Trash", "Squeeze", "Older", "Undo", "PutBack", "Erase", "Finder", "Files", "Quick", "View", "Up", "Back", "Forward", "Dive", "Piece", "Kind"] {
            assert!(seen.contains(a), "never pressed: {a}");
        }
    }
}

#[test]
#[ignore = "needs about 15 GB of free room; see docs/BUILDING.md"]
fn every_button_on_many_disks() {
    let (n, from) = rounds(400);
    let sums = std::sync::Mutex::new((0, 0, 0));
    std::thread::scope(|s| {
        for t in 0..at_once() {
            let sums = &sums;
            s.spawn(move || {
                for i in (from..from + n).filter(|i| i % at_once() == t) {
                    let (a, b, c) = one(i);
                    let mut s = sums.lock().unwrap();
                    *s = (s.0 + a, s.1 + b, s.2 + c);
                }
            });
        }
    });
    let s = sums.into_inner().unwrap();
    println!("{n} disks, {} buttons, {} places erased, {} files gone", s.0, s.1, s.2);
    assert!(s.0 > n as usize && s.2 > n as usize / 4, "too little happened to prove anything: {s:?}");
}

#[test]
fn before_the_first_look() {
    let mut d = Desk::new(Fake::new().mac.clone(), 1_790_000_000);
    for busy in [None, Some(Busy::Looking(0.0, 0, 0)), Some(Busy::Looking(0.98, 200_000 * MB, 812_345))] {
        d.busy = busy;
        for (page, ..) in PAGES {
            d.page = page;
            assert!(d.lines().is_empty() && d.places().is_empty() && d.offers().is_empty());
            for (w, h) in [(500.0, 420.0), (680.0, 760.0), (1500.0, 1000.0)] {
                for hello in [true, false] {
                    let c = d.cover(&Wide, w, h, hello);
                    assert_eq!(c.is_some(), hello || page != Page::Past);
                    let acts = c.map_or(vec![], |c| sound(&c, &format!("cover of {page:?}")));
                    assert_eq!(acts.len(), if hello { 2 } else if page != Page::Past && d.busy.is_none() { 1 } else { 0 });
                }
                sound(&d.head(&Wide, w), "head");
                sound(&d.panel(&[], &Wide, 300.0), "panel");
                assert!(d.bar(&[], &Wide, 452.0).is_none());
            }
        }
    }
}
