//! What the window says.
use crate::find::{gain, Found, Item, Sure, Volume};
use crate::fmt::{ago, count, list, size};
use crate::place::Mac;
use crate::rules::Class;

#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    /// A heading, the sum beside it, and a sentence under it.
    Head(Class, String, String, String),
    /// The place of an item in `Found::items`.
    Item(usize),
}

pub fn lines(f: &Found) -> Vec<Line> {
    let mut v = vec![];
    for c in [Class::Safe, Class::Ask, Class::Keep] {
        let of: Vec<usize> = f.items.iter().enumerate().filter(|(_, i)| i.class == c).map(|x| x.0).collect();
        if of.is_empty() {
            continue;
        }
        let sum: u64 = of.iter().map(|i| if c == Class::Keep { f.items[*i].size } else { gain(&f.items[*i]) }).sum();
        let (a, b) = match c {
            Class::Safe => ("Safe to clear", "Made by apps and tools, and it comes back when needed."),
            Class::Ask => ("Yours to decide", "Large, and it may still matter to you. Nothing here is chosen for you."),
            Class::Keep => ("Good to know", "What else takes room, and why I leave it alone."),
        };
        v.push(Line::Head(c, a.into(), if c == Class::Ask { String::new() } else { size(sum) }, b.into()));
        v.extend(of.into_iter().map(Line::Item));
    }
    v
}

/// The large words at the top and the smaller ones under them.
pub fn headline(f: &Found, v: &Volume, chosen: u64, n: usize) -> (String, String) {
    let free = if v.easy > v.free + 1_000_000_000 { format!("{} free. Finder says {}, because macOS can clear the rest by itself.", size(v.free), size(v.easy)) } else { format!("{} free of {}.", size(v.free), size(v.total)) };
    let safe: u64 = f.items.iter().filter(|i| i.class == Class::Safe).map(gain).sum();
    if n > 0 {
        return (format!("{} can go now", size(chosen)), format!("{} chosen. {free}", count(n as u64, "thing")));
    }
    if safe > 0 {
        return (format!("{} is safe to clear", size(safe)), format!("Nothing is chosen yet. {free}"));
    }
    ("Nothing needs clearing".into(), free)
}

pub fn row(i: &Item, now: i64) -> (String, String) {
    let size = if i.upto { format!("up to {}", size(i.size)) } else if i.ways.is_empty() { size(i.size) } else { size(gain(i)) };
    let mut s = vec![];
    if let Some(o) = &i.open {
        s.push(format!("Close {o} first"));
    } else if !i.owner.is_empty() && !i.title.contains(&i.owner) && i.owner != "You" && i.owner != "Several apps" {
        s.push(i.owner.clone());
    }
    if i.class != Class::Safe && i.changed > 0 {
        s.push(format!("last changed {}", ago(i.changed, now)));
    } else if i.class == Class::Safe && i.open.is_none() {
        s.push(i.what.clone());
    }
    if i.sure == Sure::Low && i.class == Class::Ask {
        s.push("not certain".into());
    }
    let mut t = s.join(", ");
    if let Some(c) = t.chars().next() {
        t = c.to_uppercase().chain(t.chars().skip(1)).collect();
    }
    (t, size)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub title: String,
    pub size: String,
    /// A heading and what is under it.
    pub parts: Vec<(String, String)>,
}

pub fn page(i: &Item, mac: &Mac, now: i64) -> Page {
    let mut p = vec![("What it is".to_string(), i.what.clone())];
    if let Some(o) = &i.open {
        p.push(("Not now".into(), format!("{o} is open and may be using it. Close it, then this can go.")));
    }
    if i.ways.len() == 1 {
        p.push(("If it goes".into(), i.ways[0].gone.clone()));
    }
    if !i.hint.is_empty() {
        p.push((if i.ways.is_empty() { "What you can do" } else { "Good to know" }.into(), i.hint.clone()));
    }
    let sure = match i.sure {
        Sure::High => "Certain.",
        Sure::Fair => "Fairly certain.",
        Sure::Low => "Not certain.",
    };
    p.push(("How sure I am".into(), format!("{sure} {}", i.why.iter().map(|w| if w.ends_with('.') { w.clone() } else { format!("{w}.") }).collect::<Vec<_>>().join(" ")).trim().into()));
    if !i.place.is_empty() {
        p.push(("Where".into(), mac.short(&i.place)));
    }
    if i.changed > 0 && !i.why.iter().any(|w| w.contains("ago") || w.contains("today") || w.contains("yesterday")) {
        p.push(("Last changed".into(), ago(i.changed, now)));
    }
    Page { title: i.title.clone(), size: row(i, now).1, parts: p }
}

/// The first line of a report, and everything found, as plain text. No names of the person's files.
pub fn report(f: &Found, v: &Volume, secs: f64, files: u64) -> String {
    let mut t = format!("Looked through {files} files in {secs:.1} s. Seen {}, in no folder {}, {} closed.\nDisk {} in all, {} empty, {} with what macOS can clear.\n", size(f.seen), size(f.unseen), count(f.closed as u64, "folder"), size(v.total), size(v.free), size(v.easy));
    for (c, s) in &f.kinds {
        t.push_str(&format!("{:>9}  {}\n", size(*s), c.name()));
    }
    for i in &f.items {
        let own = i.id.starts_with("file|") || i.id.starts_with("folder|") || i.id.starts_with("project|");
        t.push_str(&format!("{:?} {:>9} frees {:>9} {:?}{}{}  {}\n", i.class, size(i.size), size(gain(i)), i.sure, if i.ticked { " chosen" } else { "" }, if i.open.is_some() { " open" } else { "" }, if own { i.id.split('|').next().unwrap_or("").to_string() } else { i.title.clone() }));
    }
    for n in &f.notes {
        t.push_str(&format!("{n}\n"));
    }
    t
}

pub fn quit_first(names: &[String]) -> String {
    format!("{} {} open, so what belongs to {} is left out.", list(names), if names.len() == 1 { "is" } else { "are" }, if names.len() == 1 { "it" } else { "them" })
}
