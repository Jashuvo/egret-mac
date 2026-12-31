//! Each app with everything that belongs to it, and how to take all of it away at once.
use crate::apps::{App, Here};
use crate::disk::Kind;
use crate::find::{app_for, matches, node, Job, World};
use crate::fmt::MB;
use crate::guard;
use crate::place::{join, last, up, Mac};
use crate::rules::NOT_A_CACHE;

#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub name: String,
    pub path: String,
    pub size: u64,
    pub ino: u64,
    /// Spare copies, which come back.
    pub spare: bool,
    /// Goes to the Trash together with the app. What other apps may need, stays.
    pub goes: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Card {
    pub id: String,
    pub name: String,
    pub path: String,
    pub ino: u64,
    /// The app itself.
    pub app: u64,
    pub used: Option<i64>,
    pub parts: Vec<Piece>,
    /// Why Egret can't remove it, when it can't.
    pub stuck: Option<String>,
}

impl Card {
    pub fn total(&self) -> u64 {
        self.app + self.parts.iter().map(|p| p.size).sum::<u64>()
    }
    pub fn data(&self) -> u64 {
        self.parts.iter().filter(|p| !p.spare).map(|p| p.size).sum()
    }
    pub fn spare(&self) -> u64 {
        self.parts.iter().filter(|p| p.spare).map(|p| p.size).sum()
    }
    /// All that goes when the app is removed.
    pub fn jobs(&self) -> Vec<Job> {
        let mut v = vec![Job::App { path: self.path.clone(), ino: self.ino, id: self.id.clone() }];
        v.extend(self.parts.iter().filter(|p| p.goes).map(|p| Job::Trash { path: p.path.clone(), ino: p.ino }));
        v
    }
    pub fn frees(&self) -> u64 {
        self.app + self.parts.iter().filter(|p| p.goes).map(|p| p.size).sum::<u64>()
    }
}

/// Folders of the Library in which each app has one of its own, and what is in them.
const HOMES: &[(&str, &str, bool)] = &[
    ("~/Library/Application Support", "Its data", false),
    ("~/Library/Containers", "Its data", false),
    ("~/Library/Group Containers", "Data it shares with its helpers", false),
    ("~/Library/Caches", "Spare copies", true),
    ("~/Library/Logs", "Records", true),
    ("~/Library/WebKit", "Website data", false),
    ("~/Library/HTTPStorages", "Website data", false),
    ("~/Library/Saved Application State", "Open windows", true),
];

pub fn roster(w: &World) -> Vec<Card> {
    let top = &w.scan.top;
    let mut v: Vec<Card> = vec![];
    for a in &w.apps.all {
        if a.path.starts_with("/System/") || a.id == "app.egret.personal" || v.iter().any(|c| c.path == a.path) {
            continue;
        }
        let Some(n) = node(top, &a.path).filter(|n| n.kind == Kind::Dir) else { continue };
        // An app inside another one is that one's part.
        if up(&a.path).contains(".app/") || up(&a.path).ends_with(".app") {
            continue;
        }
        v.push(Card { id: a.id.clone(), name: shown(a), path: a.path.clone(), ino: n.ino, app: n.size, used: a.used, parts: vec![], stuck: stuck(w.mac, a) });
    }
    if w.drive.is_none() {
        for (home, what, spare) in HOMES {
            let mut list = vec![];
            for (p, n) in matches(top, &w.mac.full(&format!("{home}/*"))) {
                // Makers with several apps have one folder for all of them.
                if ["google", "jetbrains", "caches", "microsoft"].contains(&n.name.to_lowercase().as_str()) {
                    list.extend(n.kids.iter().map(|k| (join(&p, &k.name), k)));
                } else {
                    list.push((p, n));
                }
            }
            for (p, n) in list {
                if n.size < MB || n.odd {
                    continue;
                }
                let o = app_for(w, &p);
                if o.here != Here::Yes || o.id.is_empty() {
                    continue;
                }
                let copies = w.apps.all.iter().filter(|a| a.id.eq_ignore_ascii_case(&o.id)).count();
                let shared = p.contains("/Group Containers/") && w.apps.all.iter().any(|a| !a.id.eq_ignore_ascii_case(&o.id) && !a.team.is_empty() && last(&p).starts_with(&a.team));
                let Some(c) = v.iter_mut().find(|c| c.id.eq_ignore_ascii_case(&o.id)) else { continue };
                let own = !guard::never(w.mac, &p) && !NOT_A_CACHE.iter().any(|x| crate::place::fits(x, last(&p)));
                c.parts.push(Piece { name: what.to_string(), path: p, size: n.size, ino: n.ino, spare: *spare, goes: n.kind == Kind::Dir && own && copies == 1 && !shared });
            }
        }
    }
    for c in &mut v {
        c.parts.sort_by(|a, b| b.size.cmp(&a.size));
    }
    v.sort_by(|a, b| b.total().cmp(&a.total()).then_with(|| a.name.cmp(&b.name)));
    v
}

fn shown(a: &App) -> String {
    match a.id.as_str() {
        "us.zoom.xos" => "Zoom".into(),
        "com.logi.optionsplus" => "Logi Options+".into(),
        _ => a.name.clone(),
    }
}

/// Reasons to leave the removing to someone else.
fn stuck(mac: &Mac, a: &App) -> Option<String> {
    use std::os::unix::fs::MetadataExt;
    if a.id.starts_with("com.apple.") {
        return Some("It is Apple's. If macOS lets you, drag it to the Trash in Finder.".into());
    }
    if !guard::app_place(mac, &a.path) {
        return Some("It isn't in the Applications folder, so I leave it to you. You can drag it to the Trash in Finder.".into());
    }
    let own = mac.io(&a.path).symlink_metadata().is_ok_and(|m| m.uid() == mac.uid);
    if !own {
        return Some("It was installed for everyone on this Mac. Drag it to the Trash in Finder, which asks for your password. Then look again, and I show what it left behind.".into());
    }
    None
}
