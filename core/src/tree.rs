//! The disk as branches of branches, for the ring and the list beside it: by what things are, by folder, or the
//! way System Settings counts.
use crate::disk::Kind;
use crate::find::{Found, Item, Volume};
use crate::fmt::{ago, count, size, MB};
use crate::place::{join, last, Mac};
use crate::rules::Cat;
use crate::scan::Node;

/// What a colour stands for. In the order in which they follow each other around the ring, which keeps
/// neighbours apart for people who see fewer colours.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Hue {
    Apps,
    Developer,
    Ai,
    Spare,
    Data,
    Machines,
    Files,
    Mac,
    #[default]
    Hidden,
}

pub const HUES: [Hue; 9] = [Hue::Apps, Hue::Developer, Hue::Ai, Hue::Spare, Hue::Data, Hue::Machines, Hue::Files, Hue::Mac, Hue::Hidden];

impl Hue {
    pub fn of(c: Cat) -> Hue {
        match c {
            Cat::Apps => Hue::Apps,
            Cat::Developer => Hue::Developer,
            Cat::Ai => Hue::Ai,
            Cat::Caches => Hue::Spare,
            Cat::AppData => Hue::Data,
            Cat::Machines => Hue::Machines,
            Cat::Files | Cat::Media | Cat::Chats | Cat::Backups | Cat::Trash => Hue::Files,
            Cat::MacOs => Hue::Mac,
            Cat::Unseen => Hue::Hidden,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Hue::Apps => "Apps",
            Hue::Developer => "Developer tools",
            Hue::Ai => "AI tools",
            Hue::Spare => "Spare copies",
            Hue::Data => "App data",
            Hue::Machines => "Virtual machines",
            Hue::Files => "Your files",
            Hue::Mac => "macOS",
            Hue::Hidden => "Hidden",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Key {
    #[default]
    Rest,
    Group(Hue),
    Item(String),
    Place(String),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Twig {
    pub name: String,
    pub note: String,
    pub size: u64,
    pub hue: Hue,
    pub key: Key,
    /// Largest first.
    pub kids: Vec<Twig>,
}

impl Twig {
    pub fn at(&self, way: &[usize]) -> Option<&Twig> {
        way.iter().try_fold(self, |t, i| t.kids.get(*i))
    }
}

/// The whole disk by what things are.
pub fn kinds(f: &Found, v: &Volume) -> Twig {
    let mut kids = vec![];
    for h in HUES {
        let sum: u64 = f.kinds.iter().filter(|k| Hue::of(k.0) == h).map(|k| k.1).sum();
        if sum < 10 * MB {
            continue;
        }
        let mut of: Vec<&Item> = f.items.iter().filter(|i| Hue::of(i.cat) == h && !i.upto && i.size > 0).collect();
        of.sort_by(|a, b| b.size.cmp(&a.size));
        let known: u64 = of.iter().map(|i| i.size).sum();
        let mut list: Vec<Twig> = of
            .into_iter()
            .map(|i| Twig { name: i.title.clone(), note: String::new(), size: i.size, hue: h, key: Key::Item(i.id.clone()), kids: i.parts.iter().filter(|p| p.size > 0).map(|p| Twig { name: p.name.clone(), note: p.note.clone(), size: p.size, hue: h, key: if p.path.is_empty() { Key::Rest } else { Key::Place(p.path.clone()) }, kids: vec![] }).collect() })
            .collect();
        let rest = sum.saturating_sub(known);
        if rest >= 50 * MB && !list.is_empty() {
            let (name, note) = match h {
                Hue::Mac => ("The system itself", "macOS, and small things in its folders"),
                Hue::Hidden => ("In no folder", "Snapshots, and places macOS keeps closed"),
                _ => ("Everything else", "Many smaller things"),
            };
            list.push(Twig { name: name.into(), note: note.into(), size: rest, hue: h, key: Key::Rest, kids: vec![] });
            list.sort_by(|a, b| b.size.cmp(&a.size));
        }
        kids.push(Twig { name: h.name().into(), note: String::new(), size: sum, hue: h, key: Key::Group(h), kids: list });
    }
    let used = v.total.saturating_sub(v.free);
    Twig { name: "This disk".into(), note: String::new(), size: used.max(kids.iter().map(|k| k.size).sum()), hue: Hue::Hidden, key: Key::Rest, kids }
}

/// A folder with what is in it, `deep` levels down. What is small beside the folder is left to the rest.
pub fn folder(n: &Node, p: &str, mac: &Mac, now: i64, deep: u32) -> Twig {
    grow(n, p, mac, now, deep, n.size / 250, None)
}

fn grow(n: &Node, p: &str, mac: &Mac, now: i64, deep: u32, least: u64, hue: Option<Hue>) -> Twig {
    let mut t = Twig { name: name_of(p, mac), note: if n.kind == Kind::Dir { format!("{}, last changed {}", count(n.files, "file"), ago(n.changed, now)) } else { format!("Last changed {}", ago(n.changed, now)) }, size: n.size, hue: hue.unwrap_or_default(), key: Key::Place(p.into()), kids: vec![] };
    if deep == 0 {
        return t;
    }
    // Colours by rank: the seven largest get one each, all others stay grey.
    let mut kids: Vec<&Node> = n.kids.iter().filter(|k| k.size > 0 && k.size >= least).collect();
    kids.sort_by(|a, b| b.size.cmp(&a.size));
    t.kids = kids.into_iter().take(60).enumerate().map(|(i, k)| grow(k, &join(p, &k.name), mac, now, deep - 1, least, Some(hue.unwrap_or(if i < 7 { HUES[i] } else { Hue::Mac })))).collect();
    let rest = n.size.saturating_sub(t.kids.iter().map(|k| k.size).sum());
    if rest > 0 && !t.kids.is_empty() && hue.is_none() {
        t.kids.push(Twig { name: "Smaller things".into(), note: "Many small files and folders".into(), size: rest, hue: Hue::Hidden, key: Key::Rest, kids: vec![] });
    }
    t
}

fn name_of(p: &str, mac: &Mac) -> String {
    match p {
        "/" => "This disk".into(),
        "/Users" => "Users".into(),
        p if p == mac.home => "Your home folder".into(),
        p => last(p).trim_end_matches(".app").to_string(),
    }
}

/// The way System Settings counts.
pub fn as_macos(f: &Found) -> Twig {
    let hues = [Hue::Files, Hue::Developer, Hue::Apps, Hue::Mac];
    let mut kids: Vec<Twig> = f
        .buckets
        .iter()
        .zip(hues)
        .filter(|(b, _)| b.size > 0)
        .map(|(b, h)| Twig {
            name: b.name.clone(),
            note: match b.name.as_str() {
                "Documents" => "All of your home folder outside the Library, hidden folders too",
                "System Data" => "All that fits nowhere else: app data, spare copies, snapshots",
                "Developer" => "What Xcode and Apple's developer tools keep",
                _ => "",
            }
            .into(),
            size: b.size,
            hue: h,
            key: Key::Rest,
            kids: b.parts.iter().map(|p| Twig { name: if p.note.is_empty() || p.note.starts_with("smaller") || p.note.contains("last changed") { p.name.clone() } else { p.note.clone() }, note: if p.note.is_empty() || p.note.starts_with("smaller") || p.note.contains("last changed") { p.note.clone() } else { p.name.clone() }, size: p.size, hue: h, key: if p.path.is_empty() { Key::Rest } else { Key::Place(p.path.clone()) }, kids: vec![] }).collect(),
        })
        .collect();
    kids.sort_by(|a, b| b.size.cmp(&a.size));
    Twig { name: "This disk".into(), note: String::new(), size: kids.iter().map(|k| k.size).sum(), hue: Hue::Hidden, key: Key::Rest, kids }
}

/// "12.1 GB, 5% of the disk"
pub fn share(part: u64, whole: u64) -> String {
    let p = part as f64 * 100.0 / whole.max(1) as f64;
    if p >= 1.0 { format!("{}, {p:.0}%", size(part)) } else { size(part) }
}
