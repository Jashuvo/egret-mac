//! What is on the desk: the page one is on, its list, what is picked, and what a press leads to. The Mac side shows
//! the lines in macOS's own tables and does what `press` asks for.
use crate::clean::{self, Moved, Outcome, Step};
use crate::disk::Kind;
use crate::facts::Facts;
use crate::find::{gain, node, Found, Item, Job, Way};
use crate::fmt::{ago, count, day, days, list, size, GB, MB};
use crate::guard;
use crate::live;
use crate::notice::{Go, Notice};
use crate::place::{in_or_at, inside, last, up, Mac};
use crate::roster::Card;
use crate::rules::{Back, Cat, Class};
use crate::scan::Node;
use crate::scene::{Act, Page, View};
use crate::talks::{self, Talk};
use crate::tree::{self, Hue, Key, Twig};
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

/// The picture in front of a line.
#[derive(Clone, Debug, PartialEq)]
pub enum Pic {
    None,
    /// An app by its bundle id. Should the Mac not have it: this symbol.
    App(String, &'static str, Hue),
    /// What Finder shows for this place.
    File(String),
    Sign(&'static str, Hue),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub id: String,
    /// A heading: it can't be picked.
    pub head: bool,
    pub pic: Pic,
    pub name: String,
    pub note: String,
    pub size: String,
    /// How much of the largest line this one is, for the small bar.
    pub part: f64,
    pub hue: Hue,
    pub when: String,
    /// The box in front, ticked or not.
    pub tick: Option<bool>,
    /// The button at its end.
    pub button: Option<(String, Act)>,
    /// It can be gone into.
    pub deeper: bool,
    /// Where it lies, for Quick Look and Finder.
    pub place: String,
    pub faint: bool,
}

impl Line {
    fn new(id: impl Into<String>, pic: Pic, name: impl Into<String>) -> Line {
        Line { id: id.into(), head: false, pic, name: name.into(), note: String::new(), size: String::new(), part: 0.0, hue: Hue::Mac, when: String::new(), tick: None, button: None, deeper: false, place: String::new(), faint: false }
    }
    fn head(name: &str, note: String) -> Line {
        Line { head: true, note, ..Line::new(format!("head|{name}"), Pic::None, name) }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Column {
    Name,
    #[default]
    Size,
    When,
}

/// Where one is among the files.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Spot {
    pub view: View,
    /// The folder, or with kinds what the steps down go by.
    pub path: String,
    pub way: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Busy {
    /// Share of the disk, bytes, files.
    Looking(f64, u64, u64),
    /// Share done, bytes, what it is at.
    Working(f64, u64, String),
}

/// A few words about what was just done.
#[derive(Clone, Debug, PartialEq)]
pub struct Toast {
    pub text: String,
    pub more: String,
    /// The clean-up that can be undone, and the one whose things can be erased for good.
    pub undo: Option<usize>,
    pub erase: Option<usize>,
}

/// What the Mac side has to do after a press.
#[derive(Clone, Debug, PartialEq)]
pub enum Want {
    Nothing,
    /// The lists changed.
    Show,
    Run(Vec<Step>),
    /// Question, more about it, the word on the button, and whether nothing brings it back.
    Ask { head: String, text: String, yes: String, steps: Vec<Step> },
    /// The app has to be closed first.
    QuitFirst { name: String, id: String, steps: Vec<Step> },
    PutBack(usize),
    Erase { head: String, moved: Vec<Moved> },
    Say(String, String),
    Finder(Vec<String>),
    Quick,
    Quit(String),
    Open(String),
    Settings(&'static str),
    Stop,
    Again,
    Access,
    Partly,
}

pub struct Desk {
    pub mac: Mac,
    pub now: i64,
    pub facts: Option<Arc<Facts>>,
    pub found: Found,
    pub kinds: Twig,
    pub macos: Twig,
    pub notices: Vec<Notice>,
    /// Bundle ids of the apps that are open.
    pub running: Vec<String>,
    pub page: Page,
    pub chosen: BTreeSet<(String, usize)>,
    picked: [Vec<String>; 5],
    search: [String; 5],
    sort: [(Column, bool); 5],
    pub spot: Spot,
    back: Vec<Spot>,
    fore: Vec<Spot>,
    pub past: Vec<Outcome>,
    /// What still lies in the Trash of each clean-up.
    pub kept: Vec<Vec<Moved>>,
    pub toast: Option<Toast>,
    pub busy: Option<Busy>,
    /// Shown from the notes, while a new look goes on.
    pub stale: bool,
    pub over: Option<Act>,
}

/// The line that stands for all the small safe things.
pub const SMALL: &str = "small";

fn at(p: Page) -> usize {
    p as usize
}
/// Nobody scrolls further than this.
const MOST: usize = 500;

impl Desk {
    pub fn new(mac: Mac, now: i64) -> Desk {
        Desk { mac, now, facts: None, found: Found::default(), kinds: Twig::default(), macos: Twig::default(), notices: vec![], running: vec![], page: Page::Free, chosen: BTreeSet::new(), picked: Default::default(), search: Default::default(), sort: [(Column::Size, true); 5], spot: Spot { path: "/".into(), ..Spot::default() }, back: vec![], fore: vec![], past: vec![], kept: vec![], toast: None, busy: None, stale: false, over: None }
    }
    fn top(&self) -> Option<&Node> {
        self.facts.as_ref().map(|f| &f.scan.top)
    }
    pub fn node(&self, p: &str) -> Option<&Node> {
        node(self.top()?, p)
    }
    /// The top of the disk that was looked through.
    pub fn root(&self) -> String {
        self.facts.as_ref().and_then(|f| f.drive.clone()).unwrap_or_else(|| "/".into())
    }
    pub fn talks(&self) -> &[Talk] {
        self.facts.as_ref().map_or(&[], |f| &f.talks)
    }

    /// Takes in what a look or a clean-up brought. Safe things that were not there before are ticked.
    pub fn learn(&mut self, facts: Arc<Facts>, found: Found, grown: Option<(String, u64)>) {
        let old: BTreeSet<String> = self.found.items.iter().filter(|i| i.open.is_none()).map(|i| i.id.clone()).collect();
        self.chosen.retain(|c| found.items.iter().any(|i| i.id == c.0 && c.1 < i.ways.len() && i.open.is_none()));
        for i in found.items.iter().filter(|i| i.ticked) {
            // What the person took the tick away from stays without it.
            if !old.contains(&i.id) {
                self.chosen.insert((i.id.clone(), 0));
            }
        }
        self.kinds = tree::kinds(&found, &facts.volume);
        self.macos = tree::as_macos(&found);
        self.notices = crate::notice::notices(&found, &facts.volume, &self.mac, grown);
        self.found = found;
        self.facts = Some(facts);
        let root = self.root();
        let here = |d: &Desk, s: &Spot| s.view != View::Folders || d.node(&s.path).is_some_and(|n| n.kind == Kind::Dir);
        while !in_or_at(&self.spot.path, &root) || !here(self, &self.spot) {
            if self.spot.path == root || self.spot.path.len() <= 1 || !in_or_at(&self.spot.path, &root) {
                self.spot = Spot { view: self.spot.view, path: root.clone(), way: vec![] };
                break;
            }
            self.spot.path = up(&self.spot.path).to_string();
        }
        while !self.spot.way.is_empty() && self.twig().is_none() {
            self.spot.way.pop();
        }
        for p in [Page::Free, Page::Talks, Page::Files, Page::Apps, Page::Past] {
            let l: BTreeSet<String> = self.lines_of(p).into_iter().map(|l| l.id).collect();
            self.picked[at(p)].retain(|x| l.contains(x));
        }
    }

    /// Looks up what lies in the Trash still, of each clean-up.
    pub fn count(&mut self) {
        let there = |m: &&Moved| guard::seen(&self.mac, &m.to).is_some_and(|s| s.ino == m.ino);
        // Records of an earlier version did not know what a folder weighs.
        let heavy = |m: &Moved| Moved { size: m.size.max(self.node(&m.to).map_or(0, |n| if n.kind == Kind::Dir { n.size } else { 0 })), ..m.clone() };
        self.kept = self.past.iter().map(|o| o.done.iter().flat_map(|x| &x.moved).filter(there).map(heavy).collect()).collect();
    }

    // ---- what is picked and how it is sorted -------------------------------------------------------------------------

    pub fn picked(&self) -> &[String] {
        &self.picked[at(self.page)]
    }
    pub fn pick(&mut self, ids: Vec<String>) {
        if !ids.is_empty() && ids != self.picked[at(self.page)] {
            self.toast = None;
        }
        self.picked[at(self.page)] = ids;
    }
    pub fn search(&self) -> &str {
        &self.search[at(self.page)]
    }
    pub fn seek(&mut self, t: &str) {
        self.search[at(self.page)] = t.trim().to_lowercase();
        self.picked[at(self.page)].clear();
    }
    pub fn sort(&self) -> (Column, bool) {
        self.sort[at(self.page)]
    }
    pub fn sort_by(&mut self, c: Column) {
        let s = &mut self.sort[at(self.page)];
        *s = if s.0 == c { (c, !s.1) } else { (c, c != Column::Name) };
    }

    // ---- the lists ------------------------------------------------------------------------------------------------------

    pub fn lines(&self) -> Vec<Line> {
        self.lines_of(self.page)
    }
    fn lines_of(&self, p: Page) -> Vec<Line> {
        if self.facts.is_none() && p != Page::Past {
            return vec![];
        }
        let find = &self.search[at(p)];
        let hit = |t: &[&str]| find.is_empty() || t.iter().any(|t| t.to_lowercase().contains(find.as_str()));
        match p {
            Page::Free => self.free(&hit),
            Page::Talks => self.chats(&hit),
            Page::Files => self.files(find),
            Page::Apps => self.apps(&hit),
            Page::Past => self.removed(&hit),
        }
    }

    fn free(&self, hit: &dyn Fn(&[&str]) -> bool) -> Vec<Line> {
        let mut v = vec![];
        for (g, items) in self.groups() {
            let items: Vec<&Item> = items.into_iter().filter(|i| hit(&[&i.title, &i.owner, &i.what])).collect();
            if items.is_empty() {
                continue;
            }
            let note = match g {
                Class::Safe => "Spare copies that apps and tools make again when they need them.",
                Class::Ask => "Large, and maybe still of use to you. Nothing here is ticked for you.",
                Class::Keep => "They belong to macOS or to an app, which is where you make them smaller.",
            };
            let name = match g {
                Class::Safe => "Safe to clean",
                Class::Ask => "You decide",
                Class::Keep => "Large things of others",
            };
            v.push(Line::head(name, note.into()));
            let most = items.iter().map(|i| gain(i)).max().unwrap_or(1).max(1);
            // Many small things at the end of the safe ones make one line, so that the large decisions stay in sight.
            let small = if g == Class::Safe { self.small() } else { vec![] };
            for i in items.into_iter().filter(|i| !small.iter().any(|x| x.id == i.id)) {
                let can = !i.ways.is_empty() && i.open.is_none();
                let mut l = Line::new(&i.id, pic(i), &i.title);
                l.note = short(i, self.now);
                l.size = size(gain(i));
                l.part = gain(i) as f64 / most as f64;
                l.hue = Hue::of(i.cat);
                l.tick = can.then(|| self.chosen.iter().any(|c| c.0 == i.id));
                l.button = if can { None } else { self.door(i) };
                l.place = i.place.clone();
                v.push(l);
            }
            if !small.is_empty() {
                let sum: u64 = small.iter().map(|i| gain(i)).sum();
                let on = small.iter().filter(|i| self.chosen.iter().any(|c| c.0 == i.id)).count();
                let mut l = Line::new(SMALL, Pic::Sign("sparkles", Hue::Spare), format!("{} smaller things", small.len()));
                l.note = format!("Such as {}", list(&small.iter().take(3).map(|i| i.title.clone()).collect::<Vec<_>>()));
                l.size = size(sum);
                l.part = (sum as f64 / most as f64).min(1.0);
                l.hue = Hue::Spare;
                l.tick = Some(on * 2 >= small.len());
                v.push(l);
            }
        }
        v
    }
    /// The safe things that are too small for a line each.
    pub fn small(&self) -> Vec<&Item> {
        if !self.search[at(Page::Free)].is_empty() {
            return vec![];
        }
        let v: Vec<&Item> = self.found.items.iter().filter(|i| i.class == Class::Safe && gain(i) >= 5 * MB && gain(i) < 150 * MB && i.open.is_none() && !i.ways.is_empty()).collect();
        if v.len() > 2 { v } else { vec![] }
    }
    /// The items of the first page in their groups, those that give back most first.
    pub fn groups(&self) -> Vec<(Class, Vec<&Item>)> {
        [Class::Safe, Class::Ask, Class::Keep]
            .into_iter()
            .map(|c| {
                let v: Vec<&Item> = self.found.items.iter().filter(|i| if c == Class::Keep { i.class == c && i.size >= GB && !i.upto } else { i.class == c && gain(i) >= 5 * MB }).take(if c == Class::Keep { 14 } else { 200 }).collect();
                (c, v)
            })
            .collect()
    }
    /// The way to where something can be done about it, when that is not here.
    pub fn door(&self, i: &Item) -> Option<(String, Act)> {
        if let Some(o) = &i.open {
            let one = !i.app.is_empty() && !o.contains(" and ");
            return one.then(|| (format!("Quit {o}"), Act::Quit(i.app.clone())));
        }
        let has = |id: &str| self.facts.as_ref().is_some_and(|f| f.apps.by_id(id).is_some());
        if i.id == "assets" {
            return Some(("Open Settings".into(), Act::Settings("x-apple.systempreferences:com.apple.Siri-Settings.extension")));
        }
        if i.place.contains("/CoreSimulator/") && has("com.apple.dt.Xcode") {
            return Some(("Open Xcode".into(), Act::Open("com.apple.dt.Xcode".into())));
        }
        if i.id == "claude-vm" && has(&i.app) {
            return Some(("Open Claude".into(), Act::Open(i.app.clone())));
        }
        if self.talks().iter().flat_map(|t| &t.bits).any(|b| inside(&b.path, &i.place)) && !i.place.is_empty() && i.cat == Cat::Ai {
            return Some(("See Chats".into(), Act::Page(Page::Talks)));
        }
        if self.found.apps.iter().any(|a| a.path == i.place) {
            return Some(("See App".into(), Act::Item(format!("card|{}", i.place))));
        }
        (!i.place.is_empty() && self.node(&i.place).is_some()).then(|| ("See Files".into(), Act::Files(i.place.clone())))
    }

    fn chats(&self, hit: &dyn Fn(&[&str]) -> bool) -> Vec<Line> {
        let mut of: Vec<&Talk> = self.talks().iter().filter(|t| hit(&[&t.title, &t.said, &t.project, t.maker.name()])).collect();
        let (c, down) = self.sort[at(Page::Talks)];
        of.sort_by(|a, b| order(c, down, (&a.title, a.size, a.used), (&b.title, b.size, b.used)));
        let most = of.iter().map(|t| t.size).max().unwrap_or(1).max(1);
        of.into_iter()
            .take(4 * MOST)
            .map(|t| {
                let mut l = Line::new(&t.id, Pic::App(t.maker.app().into(), "bubble.left.fill", Hue::Ai), &t.title);
                let about = t.about(&self.mac);
                l.note = if about.is_empty() { t.maker.name().into() } else { format!("{} in {about}", t.maker.name()) };
                l.when = if t.warm(self.now) { "In use".into() } else { cap(&ago(t.used, self.now)) };
                l.size = size(t.size);
                l.part = t.size as f64 / most as f64;
                l.hue = Hue::Ai;
                l.place = t.bits.first().map(|b| b.path.clone()).unwrap_or_default();
                l
            })
            .collect()
    }

    fn apps(&self, hit: &dyn Fn(&[&str]) -> bool) -> Vec<Line> {
        let mut of: Vec<&Card> = self.found.apps.iter().filter(|a| hit(&[&a.name, &a.id])).collect();
        let (c, down) = self.sort[at(Page::Apps)];
        // Never opened counts as opened longest ago.
        of.sort_by(|a, b| order(c, down, (&a.name, a.total(), a.used.unwrap_or(0)), (&b.name, b.total(), b.used.unwrap_or(0))));
        let most = of.iter().map(|a| a.total()).max().unwrap_or(1).max(1);
        of.into_iter()
            .map(|a| {
                let mut l = Line::new(format!("card|{}", a.path), Pic::App(if a.id.is_empty() { a.path.clone() } else { a.id.clone() }, "app.fill", Hue::Apps), &a.name);
                let rest = a.total() - a.app;
                l.note = if rest >= MB { format!("{} and {} of its own files", size(a.app), size(rest)) } else { size(a.app) };
                l.when = if self.runs(&a.id) { "Open now".into() } else { a.used.map_or("Not known".into(), |u| cap(&ago(u, self.now))) };
                l.size = size(a.total());
                l.part = a.total() as f64 / most as f64;
                l.hue = Hue::Apps;
                l.place = a.path.clone();
                l
            })
            .collect()
    }
    pub fn runs(&self, id: &str) -> bool {
        !id.is_empty() && self.running.iter().any(|r| r.eq_ignore_ascii_case(id))
    }

    fn removed(&self, hit: &dyn Fn(&[&str]) -> bool) -> Vec<Line> {
        self.past
            .iter()
            .enumerate()
            .rev()
            .filter(|(_, o)| o.done.iter().any(|d| !d.nothing()))
            .map(|(n, o)| {
                let names: Vec<String> = o.done.iter().filter(|d| !d.nothing()).map(|d| d.title.trim_matches(['“', '”']).to_string()).collect();
                let many = names.len();
                let kept = self.kept.get(n).map_or(&[][..], |k| k);
                let moved: usize = o.done.iter().map(|d| d.moved.len()).sum();
                let one = o.done.iter().find(|d| !d.nothing()).and_then(|d| d.moved.first());
                let pic = match kept.first().filter(|_| many == 1) {
                    Some(m) if !m.from.ends_with(".app") => Pic::File(m.to.clone()),
                    _ if one.is_some_and(|m| m.from.ends_with(".app")) => Pic::Sign("app.fill", Hue::Apps),
                    _ if moved > 0 => Pic::Sign("trash.fill", Hue::Mac),
                    _ => Pic::Sign("sparkles", Hue::Apps),
                };
                let mut l = Line::new(format!("past|{n}"), pic, if many > 3 { format!("{} and {} more", names[..2].join(", "), many - 2) } else { list(&names) });
                let state = if !kept.is_empty() {
                    if kept.len() == moved { "In the Trash".to_string() } else { format!("{} of {moved} in the Trash", kept.len()) }
                } else if moved > 0 && o.done.iter().all(|d| d.erased.files == 0) {
                    "No longer in the Trash".into()
                } else if o.done.iter().all(|d| d.squeezed.0 > 0 || d.nothing()) {
                    "Kept in less room".into()
                } else {
                    "Erased".into()
                };
                l.note = format!("{}. {state}", cap(&ago(o.when, self.now)));
                l.size = size(went(o));
                l.button = (!kept.is_empty()).then(|| ("Put Back".to_string(), Act::PutBack(n)));
                l.faint = kept.is_empty();
                l
            })
            .filter(|l| hit(&[&l.name]))
            .collect()
    }

    /// The group or folder one is in, with kinds.
    fn twig(&self) -> Option<&Twig> {
        let base = if self.spot.view == View::MacOs { &self.macos } else { &self.kinds };
        self.spot.way.iter().try_fold(base, |t, n| t.kids.iter().find(|k| tid(k) == *n))
    }

    fn files(&self, find: &str) -> Vec<Line> {
        let Some(top) = self.top() else { return vec![] };
        let (c, down) = self.sort[at(Page::Files)];
        let names = self.names();
        let line = |p: &str, n: &Node, most: u64, away: bool| {
            let mut l = Line::new(p, Pic::File(p.into()), last(p).trim_end_matches(".app"));
            if p == self.mac.home {
                l.name = "Your home folder".into();
            }
            let known = names.get(p);
            l.note = match known {
                _ if away => self.mac.short(up(p)),
                Some(x) => x.0.clone(),
                None => String::new(),
            };
            l.size = size(n.size);
            l.part = n.size as f64 / most.max(1) as f64;
            l.hue = known.map_or(Hue::Mac, |x| x.1);
            l.when = if n.changed > 0 { cap(&ago(n.changed, self.now)) } else { String::new() };
            l.deeper = n.kind == Kind::Dir && !n.kids.is_empty();
            l.place = p.into();
            l
        };
        let view = self.spot.view;
        if !find.is_empty() || matches!(view, View::Largest | View::Old) {
            let mut of: Vec<(String, &Node)> = vec![];
            live::each(top, &self.root(), &mut |p, n| {
                let low = n.name.to_lowercase();
                let fits = if !find.is_empty() {
                    low.contains(find)
                } else {
                    // A library that looks like one file counts as one.
                    let whole = n.kind == Kind::File || guard::LIBRARIES.iter().any(|x| low.ends_with(x));
                    let old = view == View::Old;
                    whole && n.size >= if old { 10 * MB } else { 20 * MB } && (!old || days(n.changed, self.now) >= 180 && (in_or_at(p, &self.mac.home) || self.root() != "/") && !in_or_at(p, &self.mac.full("~/Library")))
                };
                if fits {
                    of.push((p.to_string(), n));
                }
                // The largest files are those that could go, not those that went.
                if find.is_empty() && guard::in_trash(&self.mac, p) {
                    of.retain(|x| x.0 != p);
                    return false;
                }
                // What was found is not looked into any further, and an app is one thing.
                !(fits && !find.is_empty()) && !low.ends_with(".app") && !guard::LIBRARIES.iter().any(|x| low.ends_with(x))
            });
            of.sort_by(|a, b| order(c, down, (last(&a.0), a.1.size, a.1.changed), (last(&b.0), b.1.size, b.1.changed)));
            of.truncate(MOST);
            let most = of.iter().map(|x| x.1.size).max().unwrap_or(1);
            return of.into_iter().map(|(p, n)| line(&p, n, most, true)).collect();
        }
        if view == View::Folders {
            let Some(n) = self.node(&self.spot.path) else { return vec![] };
            let mut of: Vec<&Node> = n.kids.iter().filter(|k| k.size > 0).collect();
            let rest = n.size.saturating_sub(of.iter().map(|k| k.size).sum());
            of.sort_by(|a, b| order(c, down, (&a.name, a.size, a.changed), (&b.name, b.size, b.changed)));
            of.truncate(4 * MOST);
            let most = n.kids.iter().map(|k| k.size).max().unwrap_or(1);
            // The same colours as in the ring beside it: by rank.
            let mut rank: Vec<&Node> = n.kids.iter().collect();
            rank.sort_by(|a, b| b.size.cmp(&a.size));
            let hue = |k: &Node| rank.iter().take(7).position(|r| r.name == k.name).map_or(Hue::Mac, |i| tree::HUES[i]);
            let mut v: Vec<Line> = of.into_iter().map(|k| Line { hue: hue(k), ..line(&crate::place::join(&self.spot.path, &k.name), k, most, false) }).collect();
            if rest > 0 {
                let mut l = Line::new("rest", Pic::Sign("ellipsis", Hue::Hidden), "Smaller things");
                l.note = "Files under 2 MB and folders under 1 MB".into();
                l.size = size(rest);
                l.part = rest as f64 / most.max(rest) as f64;
                l.faint = true;
                v.push(l);
            }
            return v;
        }
        let Some(t) = self.twig() else { return vec![] };
        let mut of: Vec<&Twig> = t.kids.iter().collect();
        if c == Column::Name || !down {
            of.sort_by(|a, b| order(c, down, (&a.name, a.size, 0), (&b.name, b.size, 0)));
        }
        let most = of.iter().map(|k| k.size).max().unwrap_or(1).max(1);
        of.into_iter()
            .map(|k| {
                let place = match &k.key {
                    Key::Place(p) => p.clone(),
                    Key::Item(id) => self.item(id).map(|i| i.place.clone()).unwrap_or_default(),
                    _ => String::new(),
                };
                let pic = match (&k.key, self.spot.way.len()) {
                    (Key::Place(p), _) => Pic::File(p.clone()),
                    (Key::Item(id), _) => self.item(id).map_or(Pic::Sign(sign_of(k.hue), k.hue), pic),
                    _ => Pic::Sign(sign_of(k.hue), k.hue),
                };
                let mut l = Line::new(tid(k), pic, &k.name);
                l.note = if k.note.is_empty() && k.name.starts_with('“') && place.starts_with('/') { self.mac.short(up(&place)) } else { k.note.clone() };
                l.size = size(k.size);
                l.part = k.size as f64 / most as f64;
                l.hue = k.hue;
                l.when = self.node(&place).filter(|n| n.changed > 0).map(|n| cap(&ago(n.changed, self.now))).unwrap_or_default();
                l.deeper = !k.kids.is_empty() || matches!(&k.key, Key::Place(p) if self.node(p).is_some_and(|n| n.kind == Kind::Dir));
                l.place = place;
                l
            })
            .collect()
    }

    pub fn item(&self, id: &str) -> Option<&Item> {
        self.found.items.iter().find(|i| i.id == id)
    }
    /// Places that have a name of their own, for the lists of files.
    fn names(&self) -> HashMap<String, (String, Hue)> {
        let mut v = HashMap::new();
        for i in self.found.items.iter().filter(|i| !i.place.is_empty() && !i.id.starts_with("folder|") && !["squeeze", "oldtalks"].contains(&i.id.as_str())) {
            if i.id.starts_with("known|") || i.parts.is_empty() {
                v.insert(i.place.clone(), (i.title.clone(), Hue::of(i.cat)));
            } else if !i.id.starts_with("file|") && i.id != "installers" {
                v.extend(i.parts.iter().filter(|p| !p.path.is_empty()).map(|p| (p.path.clone(), (i.title.clone(), Hue::of(i.cat)))));
            }
        }
        for t in self.talks() {
            v.extend(t.bits.iter().map(|b| (b.path.clone(), (t.title.clone(), Hue::Ai))));
        }
        v
    }
    /// What is known about a place: the item it belongs to, or the conversation.
    pub fn about(&self, p: &str) -> Option<(String, String)> {
        if let Some(t) = self.talks().iter().find(|t| t.bits.iter().any(|b| in_or_at(p, &b.path))) {
            return Some((t.title.clone(), format!("Part of a conversation with {}, last used {}.", t.maker.name(), ago(t.used, self.now))));
        }
        let near = |x: &str| !x.is_empty() && in_or_at(p, x);
        self.found
            .items
            .iter()
            .filter(|i| i.id != "squeeze" && !i.id.starts_with("folder|") && !i.id.starts_with("file|") && i.id != "installers")
            .filter_map(|i| {
                let l = i.parts.iter().map(|x| x.path.as_str()).chain([i.place.as_str()]).filter(|x| near(x)).map(str::len).max()?;
                Some((l, i))
            })
            .max_by_key(|x| x.0)
            .map(|(_, i)| (i.title.clone(), format!("{} {}", i.what, i.hint).trim().to_string()))
    }

    // ---- where one is among the files -------------------------------------------------------------------------------------

    fn go(&mut self, s: Spot) {
        if s != self.spot {
            self.back.push(std::mem::replace(&mut self.spot, s));
            self.fore.clear();
        }
        self.picked[at(Page::Files)].clear();
        self.search[at(Page::Files)].clear();
    }
    pub fn can(&self, a: &Act) -> bool {
        match a {
            Act::Back => self.page == Page::Files && !self.back.is_empty(),
            Act::Forward => self.page == Page::Files && !self.fore.is_empty(),
            Act::Undo => self.last_undo().is_some() && self.busy_with_work().is_none(),
            Act::Trash => self.busy_with_work().is_none() && !self.trash_steps().0.is_empty(),
            Act::Clean => self.busy_with_work().is_none() && !self.clean_steps().is_empty(),
            Act::Quick | Act::Finder(_) => self.places().iter().any(|p| !p.is_empty()),
            _ => true,
        }
    }
    pub fn busy_with_work(&self) -> Option<&Busy> {
        self.busy.as_ref().filter(|b| matches!(b, Busy::Working(..)))
    }
    /// Steps down to where one is, each with its name.
    pub fn trail(&self) -> Vec<String> {
        match self.spot.view {
            View::Folders => {
                let root = self.root();
                let mut v = vec![if root == "/" { "This disk".to_string() } else { last(&root).into() }];
                v.extend(self.spot.path[root.trim_end_matches('/').len()..].split('/').filter(|c| !c.is_empty()).map(|c| c.trim_end_matches(".app").to_string()));
                v
            }
            View::Kinds | View::MacOs => {
                let mut v = vec!["This disk".to_string()];
                let mut at = if self.spot.view == View::MacOs { &self.macos } else { &self.kinds };
                for n in &self.spot.way {
                    let Some(k) = at.kids.iter().find(|k| tid(k) == *n) else { break };
                    v.push(k.name.clone());
                    at = k;
                }
                v
            }
            View::Largest => vec!["The largest files on this disk".into()],
            View::Old => vec!["Your files that nothing changed for half a year".into()],
        }
    }
    /// The folder shown, or the one that is picked.
    pub fn folder(&self) -> Option<(String, &Node)> {
        if self.page != Page::Files || !self.search().is_empty() {
            return None;
        }
        let p = match self.picked() {
            [] if self.spot.view == View::Folders => self.spot.path.clone(),
            [one] => one.clone(),
            _ => return None,
        };
        self.node(&p).filter(|n| n.kind == Kind::Dir && !n.kids.is_empty()).map(|n| (p, n))
    }

    // ---- what a press leads to ----------------------------------------------------------------------------------------------

    pub fn press(&mut self, a: Act) -> Want {
        if self.busy_with_work().is_some() && !matches!(a, Act::Stop | Act::Page(_) | Act::Back | Act::Forward | Act::Up(_) | Act::Dive(_) | Act::View(_) | Act::Piece(_) | Act::Finder(_) | Act::Quick) {
            return Want::Nothing;
        }
        match a {
            Act::Page(p) => {
                self.page = p;
                self.over = None;
                Want::Show
            }
            Act::Way(id, n) => {
                let on = !self.chosen.contains(&(id.clone(), n));
                self.choose(&id, n, on);
                self.toast = None;
                Want::Show
            }
            Act::Item(id) => {
                self.show(&id);
                Want::Show
            }
            Act::Notice(n) => {
                let Some(go) = self.notices.get(n).map(|x| x.go.clone()) else { return Want::Nothing };
                match go {
                    Go::Item(id) => self.show(&id),
                    Go::Apps => self.page = Page::Apps,
                    Go::MacWay => {
                        self.page = Page::Files;
                        self.go(Spot { view: View::MacOs, path: self.root(), way: vec![] });
                    }
                    Go::Clean | Go::Look => self.page = Page::Free,
                }
                Want::Show
            }
            Act::ChooseNone => {
                self.chosen.clear();
                Want::Show
            }
            Act::Clean => {
                let s = self.clean_steps();
                if s.is_empty() {
                    return Want::Say("Nothing is ticked".into(), "Tick what should go in the list first.".into());
                }
                // Only what nothing brings back needs a second word.
                if s.iter().any(Step::for_good) {
                    let (head, text) = clean::ask(&s);
                    return Want::Ask { head, text, yes: "Clean".into(), steps: s };
                }
                Want::Run(s)
            }
            Act::Trash => {
                let (s, kept) = self.trash_steps();
                if s.is_empty() {
                    let why = kept.first().map_or("Pick something in the list first.".into(), |k| k.1.clone());
                    return Want::Say(kept.first().map_or("Nothing is picked".into(), |k| format!("“{}” stays where it is", k.0)), why);
                }
                if let Some(c) = s.iter().find(|x| self.runs(&x.app) && x.way.jobs.iter().any(|j| matches!(j, Job::App { .. }))) {
                    return Want::QuitFirst { name: c.title.clone(), id: c.app.clone(), steps: s };
                }
                Want::Run(s)
            }
            Act::Squeeze | Act::SqueezeAll => {
                let s = if a == Act::Squeeze { self.squeeze_steps() } else { self.item("squeeze").and_then(|i| Step::of(i, 0)).into_iter().collect() };
                if s.is_empty() { Want::Nothing } else { Want::Run(s) }
            }
            Act::Older(d) => {
                self.page = Page::Talks;
                self.search[at(Page::Talks)].clear();
                self.toast = None;
                self.picked[at(Page::Talks)] = self.talks().iter().filter(|t| days(t.used, self.now) >= d && t.holds().is_none()).map(|t| t.id.clone()).collect();
                Want::Show
            }
            Act::Undo => self.last_undo().map_or(Want::Nothing, Want::PutBack),
            Act::PutBack(n) => Want::PutBack(n),
            Act::Erase(n) => {
                let moved: Vec<Moved> = match n {
                    Some(n) => self.kept.get(n).cloned().unwrap_or_default(),
                    None => self.kept.iter().flatten().cloned().collect(),
                };
                if moved.is_empty() {
                    return Want::Nothing;
                }
                Want::Erase { head: format!("Erase {} for good?", if moved.len() == 1 { format!("“{}”", last(&moved[0].from)) } else { count(moved.len() as u64, "thing") }), moved }
            }
            Act::Fine => {
                self.toast = None;
                Want::Show
            }
            Act::Quit(id) => Want::Quit(id),
            Act::Open(id) => Want::Open(id),
            Act::Settings(u) => Want::Settings(u),
            Act::Finder(p) => {
                let v = if p.is_empty() { self.places() } else { vec![p] };
                if v.is_empty() { Want::Nothing } else { Want::Finder(v) }
            }
            Act::Quick => {
                if self.places().is_empty() { Want::Nothing } else { Want::Quick }
            }
            Act::Files(p) => {
                self.page = Page::Files;
                self.visit(&p);
                Want::Show
            }
            Act::View(v) => {
                let s = Spot { view: v, path: self.root(), way: vec![] };
                self.go(s);
                Want::Show
            }
            Act::Kind(h) => {
                self.page = Page::Files;
                self.go(Spot { view: View::Kinds, path: self.root(), way: vec![format!("kind|{}", h.name())] });
                Want::Show
            }
            Act::Up(n) => {
                let mut s = self.spot.clone();
                let was = s.clone();
                if s.view == View::Folders {
                    let root = self.root();
                    let rest: Vec<String> = s.path[root.trim_end_matches('/').len()..].split('/').filter(|c| !c.is_empty()).take(n).map(String::from).collect();
                    s.path = rest.iter().fold(root, |a, c| crate::place::join(&a, c));
                } else {
                    s.way.truncate(n);
                }
                self.go(s);
                // The folder one came out of is picked, so that the way back is one key.
                if was.view == View::Folders {
                    if let Some(p) = self.lines().iter().find(|l| in_or_at(&was.path, &l.id)).map(|l| l.id.clone()) {
                        self.picked[at(Page::Files)] = vec![p];
                    }
                }
                Want::Show
            }
            Act::Back | Act::Forward => {
                let (from, to) = if a == Act::Back { (&mut self.back, &mut self.fore) } else { (&mut self.fore, &mut self.back) };
                let Some(s) = from.pop() else { return Want::Nothing };
                let was = std::mem::replace(&mut self.spot, s);
                let gone = was.path.clone();
                to.push(was);
                self.picked[at(Page::Files)].clear();
                self.search[at(Page::Files)].clear();
                if self.spot.view == View::Folders && inside(&gone, &self.spot.path) {
                    if let Some(p) = self.lines_of(Page::Files).iter().find(|l| in_or_at(&gone, &l.id)).map(|l| l.id.clone()) {
                        self.picked[at(Page::Files)] = vec![p];
                    }
                }
                Want::Show
            }
            Act::Dive(id) => self.dive(&id),
            Act::Piece(w) => {
                let Some((p, n)) = self.folder() else { return Want::Nothing };
                let t = tree::folder(n, &p, &self.mac, self.now, 3);
                let Some(Key::Place(to)) = t.at(&w).map(|t| t.key.clone()) else { return Want::Nothing };
                self.visit(&to);
                Want::Show
            }
            Act::Stop => Want::Stop,
            Act::Again => Want::Again,
            Act::Access => Want::Access,
            Act::Partly => Want::Partly,
        }
    }

    /// Into a folder, or to a file in its folder.
    fn visit(&mut self, p: &str) {
        let mut p = p.to_string();
        while self.node(&p).is_none() && p.len() > 1 {
            p = up(&p).to_string();
        }
        let dir = self.node(&p).is_some_and(|n| n.kind == Kind::Dir && !n.kids.is_empty());
        let s = Spot { view: View::Folders, path: if dir { p.clone() } else { up(&p).to_string() }, way: vec![] };
        self.go(s);
        if !dir {
            self.picked[at(Page::Files)] = vec![p];
        }
    }
    fn dive(&mut self, id: &str) -> Want {
        match self.page {
            Page::Files => {
                let Some(l) = self.lines().into_iter().find(|l| l.id == id) else { return Want::Nothing };
                if !l.deeper {
                    return if l.place.is_empty() { Want::Nothing } else { Want::Quick };
                }
                if self.search().is_empty() && matches!(self.spot.view, View::Kinds | View::MacOs) {
                    let deep = self.twig().and_then(|t| t.kids.iter().find(|k| tid(k) == l.id)).is_some_and(|k| !k.kids.is_empty());
                    if deep {
                        let mut s = self.spot.clone();
                        s.way.push(l.id);
                        self.go(s);
                        return Want::Show;
                    }
                }
                let p = if l.place.is_empty() { id.to_string() } else { l.place };
                self.go(Spot { view: View::Folders, path: p, way: vec![] });
                Want::Show
            }
            Page::Free => {
                let i = self.item(id).cloned();
                match i.and_then(|i| self.door(&i).filter(|d| !matches!(d.1, Act::Quit(_) | Act::Open(_) | Act::Settings(_))).map(|d| d.1).or((!i.place.is_empty()).then_some(Act::Files(i.place)))) {
                    Some(a) => self.press(a),
                    None => Want::Nothing,
                }
            }
            Page::Apps => match id.strip_prefix("card|") {
                Some(p) => {
                    let p = p.to_string();
                    self.press(Act::Files(p))
                }
                None => Want::Nothing,
            },
            Page::Talks => self.press(Act::Finder(String::new())),
            Page::Past => Want::Nothing,
        }
    }
    fn show(&mut self, id: &str) {
        self.page = if id.starts_with("card|") { Page::Apps } else { Page::Free };
        self.search[at(self.page)].clear();
        // One of the many small ones is found under their common line, and what has no line at all can't be picked.
        let id = if self.page == Page::Free && self.small().iter().any(|i| i.id == id) { SMALL } else { id };
        let there = self.lines().iter().any(|l| l.id == id);
        self.picked[at(self.page)] = if there { vec![id.to_string()] } else { vec![] };
    }

    /// Where the picked things lie.
    pub fn places(&self) -> Vec<String> {
        let ids = self.picked();
        if ids.is_empty() {
            return if self.page == Page::Files && self.spot.view == View::Folders && self.spot.path != "/" { vec![self.spot.path.clone()] } else { vec![] };
        }
        self.lines().into_iter().filter(|l| ids.contains(&l.id) && !l.place.is_empty()).map(|l| l.place).collect()
    }

    pub fn choose(&mut self, id: &str, way: usize, on: bool) {
        let Some(i) = self.item(id).cloned() else { return };
        if !on {
            self.chosen.remove(&(id.to_string(), way));
            return;
        }
        // Two ways for the same place, such as resetting an emulator and removing it, don't go together.
        let of = |w: usize| i.ways.get(w).map(|w| w.jobs.iter().filter_map(|j| j.path().map(String::from)).collect::<Vec<_>>()).unwrap_or_default();
        let mine = of(way);
        for o in (0..i.ways.len()).filter(|o| *o != way) {
            if of(o).iter().any(|a| mine.iter().any(|b| in_or_at(a, b) || in_or_at(b, a))) {
                self.chosen.remove(&(id.to_string(), o));
            }
        }
        self.chosen.insert((id.to_string(), way));
    }
    /// The boxes of these lines, all on or all off.
    pub fn tick(&mut self, ids: &[String]) {
        let small: Vec<String> = if ids.iter().any(|i| i == SMALL) { self.small().iter().map(|i| i.id.clone()).collect() } else { vec![] };
        let can: Vec<String> = ids.iter().chain(&small).filter(|id| self.item(id).is_some_and(|i| !i.ways.is_empty() && i.open.is_none())).cloned().collect();
        let on = can.iter().any(|id| !self.chosen.iter().any(|c| c.0 == *id));
        for id in can {
            if !on {
                self.chosen.retain(|c| c.0 != id);
            } else if !self.chosen.iter().any(|c| c.0 == id) {
                self.choose(&id, 0, true);
            }
        }
        self.toast = None;
    }

    pub fn clean_steps(&self) -> Vec<Step> {
        self.found.items.iter().filter(|i| i.open.is_none()).flat_map(|i| self.chosen.iter().filter(|c| c.0 == i.id).filter_map(|c| Step::of(i, c.1)).collect::<Vec<_>>()).collect()
    }
    fn picked_talks(&self) -> Vec<&Talk> {
        if self.page != Page::Talks {
            return vec![];
        }
        let ids: BTreeSet<&String> = self.picked().iter().collect();
        self.talks().iter().filter(|t| ids.contains(&t.id)).collect()
    }
    pub fn squeeze_steps(&self) -> Vec<Step> {
        let of: Vec<&Talk> = self.picked_talks().into_iter().filter(|t| t.save > 0 && !t.warm(self.now)).collect();
        if of.is_empty() {
            return vec![];
        }
        let jobs = of.iter().flat_map(|t| &t.logs).map(|l| Job::Squeeze { path: l.path.clone(), ino: l.ino }).collect();
        vec![Step { title: if of.len() == 1 { of[0].title.clone() } else { count(of.len() as u64, "conversation") }, app: String::new(), way: Way { name: "Shrink".into(), gone: String::new(), frees: of.iter().map(|t| t.save).sum(), back: Back::Never, jobs } }]
    }
    /// What the picked things come to when they go to the Trash, and what has to stay, with the reason.
    pub fn trash_steps(&self) -> (Vec<Step>, Vec<(String, String)>) {
        let (mut v, mut kept) = (vec![], vec![]);
        let step = |title: String, app: &str, frees: u64, jobs: Vec<Job>| Step { title, app: app.into(), way: Way { name: "Move to Trash".into(), gone: String::new(), frees, back: Back::Never, jobs } };
        match self.page {
            Page::Talks => {
                let all = self.picked_talks();
                for t in &all {
                    // By itself it was surely meant. Among many it may have been overlooked.
                    if let Some(why) = t.holds().filter(|_| all.len() > 1) {
                        kept.push((t.title.clone(), why));
                    } else if t.warm(self.now) {
                        kept.push((t.title.clone(), "Something wrote to it in the last hour, so it may still be going on.".into()));
                    } else {
                        v.push(step(t.title.clone(), "", t.size, t.bits.iter().map(|b| Job::Talk { path: b.path.clone(), ino: b.ino }).collect()));
                    }
                }
            }
            Page::Apps => {
                for id in self.picked() {
                    let Some(c) = self.found.apps.iter().find(|c| id.strip_prefix("card|") == Some(&c.path)) else { continue };
                    match &c.stuck {
                        Some(why) => kept.push((c.name.clone(), why.clone())),
                        None => v.push(step(c.name.clone(), &c.id, c.frees(), c.jobs())),
                    }
                }
            }
            Page::Files => {
                let all: Vec<&String> = self.picked().iter().filter(|p| p.starts_with('/')).collect();
                // What lies in another picked folder goes with that one.
                for p in all.iter().filter(|p| !all.iter().any(|o| inside(p, o))) {
                    let Some(n) = self.node(p) else { continue };
                    let title = format!("“{}”", last(p).trim_end_matches(".app"));
                    let app = self.found.apps.iter().find(|c| c.path == ***p);
                    if guard::in_trash(&self.mac, p) {
                        kept.push((last(p).into(), "It is in the Trash already. Its room comes free when the Trash is emptied.".into()));
                        continue;
                    }
                    if let Some(c) = app {
                        match &c.stuck {
                            Some(why) => kept.push((c.name.clone(), why.clone())),
                            None => v.push(step(title, &c.id, n.size, vec![Job::App { path: p.to_string(), ino: n.ino, id: c.id.clone() }])),
                        }
                    } else if talks::is_bit(&self.mac, p) {
                        v.push(step(title, "", n.size, vec![Job::Talk { path: p.to_string(), ino: n.ino }]));
                    } else {
                        match guard::check(&self.mac, p, None, &guard::Now::default(), "") {
                            Ok(_) if !guard::in_history(p) => v.push(step(title, "", n.size, vec![Job::Trash { path: p.to_string(), ino: n.ino }])),
                            Ok(_) => kept.push((last(p).into(), cap(&format!("{}.", guard::No::InGit.words())))),
                            Err(guard::No::Protected) => kept.push((last(p).into(), "Too much depends on this place. What lies in it can go, one by one.".into())),
                            Err(e) => kept.push((last(p).into(), cap(&format!("{}.", e.words())))),
                        }
                    }
                }
            }
            Page::Free | Page::Past => {}
        }
        (v, kept)
    }
    /// How much the picked things take together.
    pub fn weight(&self) -> u64 {
        match self.page {
            Page::Talks => self.picked_talks().iter().map(|t| t.size).sum(),
            Page::Files => {
                let all: Vec<&String> = self.picked().iter().collect();
                all.iter().filter(|p| !all.iter().any(|o| inside(p, o))).filter_map(|p| self.node(p)).map(|n| n.size).sum()
            }
            Page::Apps => self.found.apps.iter().filter(|c| self.picked().iter().any(|p| p.strip_prefix("card|") == Some(&c.path))).map(|c| c.frees()).sum(),
            _ => 0,
        }
    }

    /// The menu of what is picked. An empty name stands for a line between.
    pub fn offers(&self) -> Vec<(String, Act)> {
        let ids = self.picked();
        if ids.is_empty() {
            return vec![];
        }
        let lines = self.lines();
        let of: Vec<&Line> = lines.iter().filter(|l| ids.contains(&l.id)).collect();
        let one = (of.len() == 1).then(|| of[0]);
        let mut v: Vec<(String, Act)> = vec![];
        let free = self.busy_with_work().is_none();
        let placed = of.iter().any(|l| !l.place.is_empty());
        let rule = |v: &mut Vec<(String, Act)>| {
            if v.last().is_some_and(|x| !x.0.is_empty()) {
                v.push((String::new(), Act::Fine));
            }
        };
        match self.page {
            Page::Free => {
                if let Some(i) = one.and_then(|l| self.item(&l.id)).filter(|i| free && i.open.is_none()) {
                    for (n, w) in i.ways.iter().enumerate() {
                        let on = self.chosen.contains(&(i.id.clone(), n));
                        v.push((format!("{} “{}”", if on { "Deselect" } else { "Select" }, w.name), Act::Way(i.id.clone(), n)));
                    }
                    rule(&mut v);
                }
                if let Some((t, a)) = one.and_then(|l| self.item(&l.id)).and_then(|i| self.door(i)) {
                    v.push((t, a));
                }
            }
            Page::Past => {
                if let Some(n) = one.and_then(|l| l.id.strip_prefix("past|")).and_then(|n| n.parse::<usize>().ok()).filter(|n| free && self.kept.get(*n).is_some_and(|k| !k.is_empty())) {
                    v.push(("Put Back".into(), Act::PutBack(n)));
                    v.push(("Erase for Good…".into(), Act::Erase(Some(n))));
                }
                return v;
            }
            Page::Files | Page::Apps | Page::Talks => {
                if let Some(l) = one.filter(|l| l.deeper || self.page == Page::Apps) {
                    v.push((if self.page == Page::Apps { "See Its Files" } else { "Open Folder" }.into(), Act::Dive(l.id.clone())));
                }
                if self.page == Page::Files && placed {
                    v.push(("Quick Look".into(), Act::Quick));
                }
            }
        }
        if placed {
            v.push(("Show in Finder".into(), Act::Finder(String::new())));
        }
        if free {
            let sq: u64 = self.squeeze_steps().iter().map(|s| s.way.frees).sum();
            rule(&mut v);
            if sq > 0 {
                v.push((format!("Shrink, Save {}", size(sq)), Act::Squeeze));
            }
            if !self.trash_steps().0.is_empty() {
                v.push((if self.page == Page::Apps { "Remove" } else { "Move to Trash" }.into(), Act::Trash));
            }
        }
        if v.last().is_some_and(|x| x.0.is_empty()) {
            v.pop();
        }
        v
    }
    /// What each page is about, in bytes, for the sidebar.
    pub fn sums(&self) -> [u64; 5] {
        let Some(f) = &self.facts else { return [0, 0, 0, 0, self.lying()] };
        [
            self.found.items.iter().filter(|i| i.class == Class::Safe && i.open.is_none() && !i.ways.is_empty()).map(gain).sum(),
            self.talks().iter().map(|t| t.size).sum(),
            f.volume.used,
            self.found.apps.iter().map(|a| a.total()).sum(),
            self.lying(),
        ]
    }
    /// What Egret put in the Trash and is there still.
    fn lying(&self) -> u64 {
        self.kept.iter().flatten().map(|m| m.size).sum()
    }

    // ---- after something was done --------------------------------------------------------------------------------------------

    fn last_undo(&self) -> Option<usize> {
        self.toast.as_ref().and_then(|t| t.undo).filter(|n| self.kept.get(*n).is_some_and(|k| !k.is_empty())).or_else(|| self.kept.iter().rposition(|k| !k.is_empty()))
    }
    /// Says what a clean-up did. `n` is its number in the record.
    pub fn told(&mut self, n: usize, kept: &[(String, String)]) {
        let Some(o) = self.past.get(n) else { return };
        let moved: Vec<&Moved> = o.done.iter().flat_map(|d| &d.moved).collect();
        let what = |t: &str| t.trim_matches(['“', '”']).to_string();
        let done: Vec<_> = o.done.iter().filter(|d| !d.nothing()).collect();
        let (files, saved) = o.done.iter().fold((0, 0), |a, d| (a.0 + d.squeezed.0, a.1 + d.squeezed.1));
        let erased: u64 = o.done.iter().map(|d| d.erased.bytes).sum();
        let ran = o.done.iter().any(|d| !d.ran.is_empty());
        let real = o.after.saturating_sub(o.before);
        let put: u64 = moved.iter().map(|m| m.size).sum();
        let mut more = vec![];
        let text = if done.is_empty() {
            if files == 0 && o.done.iter().all(|d| d.left.is_empty()) { "There was nothing to do".to_string() } else { "Nothing was removed".into() }
        } else if files > 0 && moved.is_empty() && erased == 0 {
            more.push("Every conversation opens as before.".into());
            format!("{} came free, and nothing was removed", size(saved))
        } else if !moved.is_empty() && erased == 0 && !ran {
            more.push("The room comes free when you erase it.".into());
            if done.len() == 1 { format!("{} is in the Trash, {}", if done[0].title.starts_with('“') { done[0].title.clone() } else { format!("“{}”", what(&done[0].title)) }, size(put)) } else { format!("{} are in the Trash, {}", count(done.len() as u64, "thing"), size(put)) }
        } else {
            if !moved.is_empty() {
                more.push(format!("{} more is in the Trash.", size(put)));
            }
            if erased > real + real / 3 + 500 * MB {
                more.push("macOS hands part of it back only later: a snapshot still holds it.".into());
            } else if ran {
                more.push("Docker and Xcode can take a few minutes to hand their room back.".into());
            }
            format!("{} came free", size(if ran { real.max(erased) } else { erased.max(saved) }))
        };
        let failed: Option<String> = o.done.iter().find(|d| !d.left.is_empty()).map(|d| format!("{} “{}” stayed: {}.", if d.nothing() { "" } else { "Part of" }, what(&d.title), d.left[0].1).trim().to_string());
        if let Some(f) = failed {
            more.insert(0, f);
        }
        if let Some((n, why)) = kept.first() {
            more.insert(0, if kept.len() == 1 { format!("“{n}” stayed. {why}") } else { format!("{} stayed, such as “{n}”. {why}", count(kept.len() as u64, "thing")) });
        }
        if o.stopped {
            more.insert(0, "You stopped it before the end.".into());
        }
        more.truncate(2);
        let has = !moved.is_empty();
        self.toast = Some(Toast { text, more: more.join(" "), undo: has.then_some(n), erase: has.then_some(n) });
    }
}

/// What a group among the kinds goes by. Two things in it may well have the same name.
fn tid(k: &Twig) -> String {
    match &k.key {
        Key::Place(p) => p.clone(),
        Key::Item(id) => format!("item|{id}"),
        _ => format!("kind|{}", k.name),
    }
}

/// How much one clean-up took away.
pub fn went(o: &Outcome) -> u64 {
    o.done.iter().map(|d| d.erased.bytes + d.squeezed.1 + d.moved.iter().map(|m| m.size).sum::<u64>()).sum::<u64>().max(if o.done.iter().any(|d| !d.ran.is_empty()) { o.after.saturating_sub(o.before) } else { 0 })
}

fn order(c: Column, down: bool, a: (&str, u64, i64), b: (&str, u64, i64)) -> std::cmp::Ordering {
    let name = || a.0.to_lowercase().cmp(&b.0.to_lowercase());
    let o = match c {
        Column::Name => name(),
        Column::Size => a.1.cmp(&b.1),
        Column::When => a.2.cmp(&b.2),
    };
    (if down { o.reverse() } else { o }).then_with(|| b.1.cmp(&a.1)).then_with(name)
}

pub fn cap(t: &str) -> String {
    let mut c = t.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}
pub fn first(t: &str) -> String {
    match t.find(". ") {
        Some(i) => t[..i].to_string(),
        None => t.trim_end_matches('.').to_string(),
    }
}

/// One line on what it is or why it is in the list.
pub fn short(i: &Item, now: i64) -> String {
    let id = i.id.split('|').next().unwrap_or("");
    let when = (i.changed > 0).then(|| format!("last changed {}", ago(i.changed, now)));
    match (i.class, id) {
        (_, "squeeze") => "Nothing is removed: macOS keeps the same text in less room".into(),
        (Class::Safe | Class::Keep, _) => first(&i.what),
        (_, "left") => format!("The app is no longer on this Mac{}", when.map_or(String::new(), |w| format!(", {w}"))),
        (_, "app") => i.why.first().map(|w| w.trim_end_matches('.').to_string()).unwrap_or_else(|| first(&i.what)),
        _ if !i.what.is_empty() && i.what.len() < 90 => first(&i.what),
        _ => {
            let who = (!i.owner.is_empty() && i.owner != "You" && !i.title.contains(&i.owner)).then(|| i.owner.clone());
            let v: Vec<String> = who.into_iter().chain(when).collect();
            if v.is_empty() { first(&i.what) } else { cap(&v.join(", ")) }
        }
    }
}

pub fn pic(i: &Item) -> Pic {
    let sign = match i.id.split('|').next().unwrap_or("") {
        "assets" => "apple.intelligence",
        "squeeze" => "arrow.down.right.and.arrow.up.left",
        _ => sign_for(i.cat),
    };
    if i.cat == Cat::Trash || i.id == "squeeze" || i.app.is_empty() { Pic::Sign(sign, Hue::of(i.cat)) } else { Pic::App(i.app.clone(), sign, Hue::of(i.cat)) }
}
fn sign_for(c: Cat) -> &'static str {
    match c {
        Cat::Machines => "shippingbox.fill",
        Cat::Developer => "hammer.fill",
        Cat::Ai => "brain",
        Cat::Caches => "clock.arrow.circlepath",
        Cat::AppData => "tray.full.fill",
        Cat::Apps => "app.fill",
        Cat::Media => "film",
        Cat::Files => "doc.fill",
        Cat::Chats => "bubble.left.fill",
        Cat::Backups => "externaldrive.fill",
        Cat::Trash => "trash.fill",
        Cat::MacOs => "apple.logo",
        Cat::Unseen => "eye.slash.fill",
    }
}
pub fn sign_of(h: Hue) -> &'static str {
    match h {
        Hue::Apps => "app.fill",
        Hue::Developer => "hammer.fill",
        Hue::Ai => "brain",
        Hue::Spare => "clock.arrow.circlepath",
        Hue::Data => "tray.full.fill",
        Hue::Machines => "shippingbox.fill",
        Hue::Files => "doc.fill",
        Hue::Mac => "apple.logo",
        Hue::Hidden => "eye.slash.fill",
    }
}

/// Every symbol a page can show, for the check on a Mac.
pub const SIGNS: &[&str] = &["sparkles", "bubble.left.and.bubble.right", "bubble.left.fill", "folder", "square.grid.2x2", "clock.arrow.circlepath", "arrow.clockwise", "chevron.left", "chevron.right", "sidebar.right", "internaldrive", "externaldrive", "shippingbox.fill", "hammer.fill", "brain", "tray.full.fill", "app.fill", "film", "doc.fill", "externaldrive.fill", "trash.fill", "apple.logo", "eye.slash.fill", "lightbulb.fill", "exclamationmark.triangle.fill", "doc.questionmark.fill", "apple.intelligence", "iphone", "desktopcomputer", "candybarphone", "app.dashed", "moon.zzz.fill", "hourglass", "chart.line.uptrend.xyaxis", "leaf.fill", "ellipsis", "arrow.down.right.and.arrow.up.left", "checkmark.circle.fill"];

/// "Since 14 December 2026", for the oldest thing in the record.
pub fn since(past: &[Outcome]) -> Option<String> {
    past.first().map(|o| day(o.when))
}
