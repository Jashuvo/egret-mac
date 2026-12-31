//! The few things worth knowing about a disk, each in two short sentences: what a careful friend would point at
//! first.
use crate::find::{gain, Found, Item, Volume};
use crate::fmt::{count, list, size, GB, MB};
use crate::place::{inside, Mac};
use crate::rules::Class;
use crate::tree::Hue;

#[derive(Clone, Debug, PartialEq)]
pub enum Go {
    /// Shows this item where it is listed.
    Item(String),
    Clean,
    Look,
    Apps,
    /// The disk the way macOS counts it.
    MacWay,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
    pub id: &'static str,
    /// Bundle id for the picture, or else the symbol and its colour.
    pub app: String,
    pub sign: (&'static str, Hue),
    pub title: String,
    pub text: String,
    pub size: u64,
    pub go: Go,
}

pub fn notices(f: &Found, v: &Volume, mac: &Mac, grown: Option<(String, u64)>) -> Vec<Notice> {
    let mut out = vec![];
    let sum = |v: &[&Item]| v.iter().map(|i| i.size).sum::<u64>();
    let names = |v: &[&Item], strip: &str| {
        let n = v.len();
        let mut l: Vec<String> = v.iter().take(if n > 4 { 3 } else { 4 }).map(|i| i.title.replace(strip, "")).collect();
        if n > 4 {
            l.push(format!("{} more", n - 3));
        }
        list(&l)
    };

    if v.total > 0 && v.easy < v.total / 12 {
        let safe: u64 = f.items.iter().filter(|i| i.class == Class::Safe).map(gain).sum();
        out.push(Notice { id: "full", app: String::new(), sign: ("exclamationmark.triangle.fill", Hue::Developer), title: "Your Mac is nearly full".into(), text: format!("Only {} are left. macOS slows down and can't update itself without some room.{}", size(v.easy), if safe > GB { format!(" {} can go right away.", size(safe)) } else { String::new() }), size: u64::MAX, go: Go::Clean });
    }

    // What macOS calls documents and what a person calls documents are two things.
    if let Some(b) = f.buckets.iter().find(|b| b.name == "Documents" && b.size > 3 * GB) {
        let hidden: Vec<_> = b.parts.iter().filter(|p| inside(&p.path, &mac.home) && p.path[mac.home.len() + 1..].starts_with('.')).collect();
        let h: u64 = hidden.iter().map(|p| p.size).sum();
        if h * 2 > b.size {
            // The largest two by the name of what is in them.
            let mut by: Vec<(String, u64)> = vec![];
            for p in &hidden {
                // Whose it is: by the largest thing I know in there, or around it.
                let near = |x: &str| !x.is_empty() && (crate::place::in_or_at(x, &p.path) || crate::place::in_or_at(&p.path, x));
                let n = f.items.iter().filter(|i| !i.upto && (near(&i.place) || i.parts.iter().any(|x| near(&x.path)))).max_by_key(|i| i.size).map_or_else(|| p.name.clone(), |i| if i.owner.is_empty() { i.title.clone() } else { i.owner.clone() });
                match by.iter_mut().find(|x| x.0 == n) {
                    Some(x) => x.1 += p.size,
                    None => by.push((n, p.size)),
                }
            }
            by.sort_by(|a, b| b.1.cmp(&a.1));
            let most = match &by[..] {
                [a, b, ..] if b.1 * 4 > a.1 => format!("{} takes {} and {} {}", a.0, size(a.1), b.0, size(b.1)),
                [a, ..] => format!("{} takes {}", a.0, size(a.1)),
                [] => String::new(),
            };
            out.push(Notice { id: "documents", app: String::new(), sign: ("doc.questionmark.fill", Hue::Files), title: "Most of your “Documents” aren't documents".into(), text: format!("macOS counts {}, but {} of it lies in hidden folders. {most}.", size(b.size), size(h)), size: b.size, go: Go::MacWay });
        }
    }

    let item = |id: &str| f.items.iter().find(|i| i.id == id);
    let largest = f.items.iter().filter(|i| !i.upto).map(|i| i.size).max().unwrap_or(0);
    if let Some(i) = item("assets").filter(|i| i.size > 8 * GB) {
        out.push(Notice { id: "assets", app: String::new(), sign: ("apple.intelligence", Hue::Machines), title: format!("Apple Intelligence takes {}", size(i.size)), text: if i.size == largest { "The largest thing on this disk. You can switch it off." } else { "You can switch it off in System Settings." }.into(), size: i.size, go: Go::Item(i.id.clone()) });
    }
    if let Some(i) = f.items.iter().find(|i| i.id.ends_with("/CoreSimulator/Caches/dyld") && i.size > 2 * GB) {
        let n = i.parts.len() as u64;
        out.push(Notice { id: "simulators", app: "com.apple.dt.Xcode".into(), sign: ("iphone", Hue::Developer), title: format!("iOS simulators hold {} out of sight", size(i.size)), text: if n > 1 { format!("{}. Remove those you don't test on.", list(&i.parts.iter().take(4).map(|p| p.name.clone()).collect::<Vec<_>>())) } else { "Remove versions you don't test on.".into() }, size: i.size, go: Go::Item(i.id.clone()) });
    }
    if let Some(i) = item("claude-vm").filter(|i| i.size > 4 * GB) {
        out.push(Notice { id: "claude-vm", app: i.app.clone(), sign: ("desktopcomputer", Hue::Ai), title: format!("Claude keeps a computer of its own, {}", size(i.size)), text: "Remove finished tasks in Claude, Settings, Storage.".into(), size: i.size, go: Go::Item(i.id.clone()) });
    }
    if let Some(i) = item("docker").filter(|i| i.size > 4 * GB) {
        out.push(Notice { id: "docker", app: i.app.clone(), sign: ("shippingbox.fill", Hue::Machines), title: format!("Docker takes {}", size(i.size)), text: if i.listed > i.size + 5 * GB { format!("Lists show {}, because its disk pretends to be larger than it is.", size(i.listed)) } else { "Images nothing uses can go without losing your data.".into() }, size: i.size, go: Go::Item(i.id.clone()) });
    }
    let phones: Vec<&Item> = f.items.iter().filter(|i| i.id.starts_with("avd|")).collect();
    if sum(&phones) > 4 * GB {
        out.push(Notice { id: "emulators", app: "com.google.android.studio".into(), sign: ("candybarphone", Hue::Machines), title: format!("{} take {}", count(phones.len() as u64, "Android emulator"), size(sum(&phones))), text: "Their disks only ever grow. Reset one to get the room back.".into(), size: sum(&phones), go: Go::Look });
    }
    let left: Vec<&Item> = f.items.iter().filter(|i| i.id.starts_with("left|")).collect();
    if sum(&left) > 200 * MB {
        out.push(Notice { id: "left", app: String::new(), sign: ("app.dashed", Hue::Data), title: if left.len() == 1 { format!("{} is gone, but {} of it stayed", left[0].title.replace("'s leftovers", ""), size(sum(&left))) } else { format!("{} are gone, but {} of theirs stayed", count(left.len() as u64, "app"), size(sum(&left))) }, text: format!("{}.", names(&left, "'s leftovers")), size: sum(&left), go: Go::Look });
    }
    let idle: Vec<&Item> = f.items.iter().filter(|i| i.id.starts_with("app|")).collect();
    if sum(&idle) > 300 * MB {
        out.push(Notice { id: "idle", app: if idle.len() == 1 { idle[0].app.clone() } else { String::new() }, sign: ("moon.zzz.fill", Hue::Apps), title: if idle.len() == 1 { format!("You haven't opened {} for months", idle[0].title) } else { format!("You haven't opened {} for months", count(idle.len() as u64, "app")) }, text: if idle.len() == 1 { format!("It takes {}.", size(sum(&idle))) } else { format!("{}. Together they take {}.", names(&idle, "\0"), size(sum(&idle))) }, size: sum(&idle), go: Go::Look });
    }
    let waits: Vec<&Item> = f.items.iter().filter(|i| i.class == Class::Safe && i.open.is_some() && gain(i) > 100 * MB).collect();
    let w: u64 = waits.iter().map(|i| gain(i)).sum();
    if w > 500 * MB {
        let mut who: Vec<String> = waits.iter().filter_map(|i| i.open.clone()).collect();
        who.dedup();
        out.push(Notice { id: "waits", app: waits[0].app.clone(), sign: ("hourglass", Hue::Spare), title: format!("{} more once you quit {}", size(w), if who.len() > 2 { format!("{} apps", who.len()) } else { list(&who) }), text: if who.len() > 1 { "Their spare copies are in use while they are open." } else { "Its spare copies are in use while it is open." }.into(), size: w, go: Go::Clean });
    }
    // That spare copies grow again is what they are for.
    let grew = |t: &str| f.items.iter().find(|i| i.title == t);
    if let Some((what, by)) = grown.filter(|g| g.1 > 500 * MB && grew(&g.0).is_none_or(|i| i.class != Class::Safe)) {
        out.push(Notice { id: "grown", app: String::new(), sign: ("chart.line.uptrend.xyaxis", Hue::Developer), title: format!("{what} grew by {}", size(by)), text: "Since I looked the time before.".into(), size: by * 3, go: grew(&what).map_or(Go::Look, |i| Go::Item(i.id.clone())) });
    }
    out.sort_by(|a, b| b.size.cmp(&a.size));
    out
}
