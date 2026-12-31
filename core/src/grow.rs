//! Remembers how large things were at each look, to tell what has grown.
use crate::find::Found;
use crate::fmt::{ago, size, MB};
use crate::json::{self, J};

#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub when: i64,
    pub free: u64,
    /// Name, title, size.
    pub sizes: Vec<(String, String, u64)>,
}

impl Look {
    pub fn of(f: &Found, when: i64, free: u64) -> Look {
        let mut sizes: Vec<_> = f.items.iter().filter(|i| i.size >= 50 * MB).map(|i| (i.id.clone(), i.title.clone(), i.size)).collect();
        sizes.truncate(300);
        Look { when, free, sizes }
    }
}

/// Keeps one look a day for a month.
pub fn keep(all: &mut Vec<Look>, new: Look) {
    if all.last().is_some_and(|l| new.when - l.when < 20 * 3600) && all.len() > 1 {
        all.pop();
    }
    all.push(new);
    let n = all.len();
    if n > 30 {
        all.drain(..n - 30);
    }
}

/// What grew most since the look before, largest first, with the time of that look.
pub fn grown(all: &[Look]) -> Option<(i64, Vec<(String, String, u64)>)> {
    let (new, old) = (all.last()?, all.iter().rev().nth(1)?);
    let mut v: Vec<_> = new.sizes.iter().filter_map(|(id, t, s)| {
        let before = old.sizes.iter().find(|o| o.0 == *id).map_or(0, |o| o.2);
        // Something not seen before may only have a new name.
        (before > 0 && *s >= before + 300 * MB).then(|| (id.clone(), t.clone(), s - before))
    }).collect();
    v.sort_by(|a, b| b.2.cmp(&a.2));
    Some((old.when, v))
}

/// The one thing that grew most, and by how much.
pub fn most(all: &[Look]) -> Option<(String, u64)> {
    grown(all)?.1.first().map(|x| (x.1.clone(), x.2))
}

pub fn words(all: &[Look], now: i64) -> Option<String> {
    let (when, v) = grown(all)?;
    let (_, t, s) = v.first()?;
    let more = if v.len() > 1 { format!(", and {} more grew", v.len() - 1) } else { String::new() };
    Some(format!("Since I looked {}, {t} grew by {}{more}.", ago(when, now), size(*s)))
}

pub fn write(all: &[Look]) -> String {
    J::List(all.iter().map(|l| J::Map(vec![("when".into(), json::n(l.when.max(0) as u64)), ("free".into(), json::n(l.free)), ("sizes".into(), J::List(l.sizes.iter().map(|s| J::List(vec![json::s(&s.0), json::s(&s.1), json::n(s.2)])).collect()))])).collect()).write()
}
pub fn read(t: &str) -> Vec<Look> {
    json::read(t).map(|j| j.list().iter().map(|l| Look { when: l.get("when").big() as i64, free: l.get("free").big(), sizes: l.get("sizes").list().iter().filter_map(|s| Some((s.list().first()?.str().into(), s.list().get(1)?.str().into(), s.list().get(2)?.big()))).collect() }).collect()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tells_what_grew() {
        let l = |when, d| Look { when, free: 5, sizes: vec![("docker".into(), "Docker's disk".into(), d), ("x".into(), "X".into(), 900 * MB)] };
        let day = 86_400;
        let mut all = vec![];
        keep(&mut all, l(0, 10_000 * MB));
        keep(&mut all, l(3 * day, 18_100 * MB));
        assert_eq!(words(&all, 3 * day).unwrap(), "Since I looked 3 days ago, Docker's disk grew by 8.1 GB.");
        // A second look on the same day takes the place of the first.
        keep(&mut all, l(3 * day + 600, 18_200 * MB));
        assert_eq!(all.len(), 2);
        assert_eq!(read(&write(&all)), all);
        assert!(words(&all[..1], 0).is_none());
    }
}
