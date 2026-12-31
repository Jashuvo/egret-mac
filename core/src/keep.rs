//! Writes what was learned about the disk into one small file and reads it back, so that Egret can show the last
//! look at once when it is opened.
use crate::apps::App;
use crate::disk::Kind;
use crate::find::{Phone, Volume};
use crate::projects::{Sort, Spot};
use crate::scan::{Node, Scan, Work};
use crate::tools::{Bins, Docker, Runtime, Sim, Store};

/// Raised whenever what is written changes its shape: a file of another number is left unread.
const SHAPE: u32 = 4;
const HEAD: &[u8; 8] = b"EgretMem";

pub trait Keep: Sized {
    fn put(&self, o: &mut Vec<u8>);
    fn take(r: &mut &[u8]) -> Option<Self>;
}

fn cut<'a>(r: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
    if r.len() < n {
        return None;
    }
    let (a, b) = r.split_at(n);
    *r = b;
    Some(a)
}

impl Keep for u64 {
    /// Seven bits at a time: most numbers are small.
    fn put(&self, o: &mut Vec<u8>) {
        let mut n = *self;
        while n >= 0x80 {
            o.push(n as u8 | 0x80);
            n >>= 7;
        }
        o.push(n as u8);
    }
    fn take(r: &mut &[u8]) -> Option<u64> {
        let mut n = 0u64;
        for i in 0..10 {
            let b = cut(r, 1)?[0];
            n |= ((b & 0x7f) as u64).checked_shl(7 * i)?;
            if b & 0x80 == 0 {
                return Some(n);
            }
        }
        None
    }
}
impl Keep for u32 {
    fn put(&self, o: &mut Vec<u8>) {
        (*self as u64).put(o)
    }
    fn take(r: &mut &[u8]) -> Option<u32> {
        u64::take(r)?.try_into().ok()
    }
}
impl Keep for i64 {
    fn put(&self, o: &mut Vec<u8>) {
        (((*self << 1) ^ (*self >> 63)) as u64).put(o)
    }
    fn take(r: &mut &[u8]) -> Option<i64> {
        let n = u64::take(r)?;
        Some((n >> 1) as i64 ^ -((n & 1) as i64))
    }
}
impl Keep for bool {
    fn put(&self, o: &mut Vec<u8>) {
        o.push(*self as u8)
    }
    fn take(r: &mut &[u8]) -> Option<bool> {
        match cut(r, 1)?[0] {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        }
    }
}
impl Keep for f64 {
    fn put(&self, o: &mut Vec<u8>) {
        o.extend(self.to_le_bytes())
    }
    fn take(r: &mut &[u8]) -> Option<f64> {
        Some(f64::from_le_bytes(cut(r, 8)?.try_into().ok()?))
    }
}
impl Keep for String {
    fn put(&self, o: &mut Vec<u8>) {
        (self.len() as u64).put(o);
        o.extend(self.as_bytes());
    }
    fn take(r: &mut &[u8]) -> Option<String> {
        let n = u64::take(r)?;
        String::from_utf8(cut(r, usize::try_from(n).ok()?)?.to_vec()).ok()
    }
}
impl<T: Keep> Keep for Vec<T> {
    fn put(&self, o: &mut Vec<u8>) {
        (self.len() as u64).put(o);
        self.iter().for_each(|x| x.put(o));
    }
    fn take(r: &mut &[u8]) -> Option<Vec<T>> {
        let n = u64::take(r)?;
        // A broken file must not ask for more than it has.
        if n > r.len() as u64 {
            return None;
        }
        (0..n).map(|_| T::take(r)).collect()
    }
}
impl<T: Keep> Keep for Option<T> {
    fn put(&self, o: &mut Vec<u8>) {
        self.is_some().put(o);
        if let Some(x) = self {
            x.put(o)
        }
    }
    fn take(r: &mut &[u8]) -> Option<Option<T>> {
        Some(if bool::take(r)? { Some(T::take(r)?) } else { None })
    }
}
impl<T: Keep> Keep for Box<T> {
    fn put(&self, o: &mut Vec<u8>) {
        (**self).put(o)
    }
    fn take(r: &mut &[u8]) -> Option<Box<T>> {
        T::take(r).map(Box::new)
    }
}
impl<A: Keep, B: Keep> Keep for (A, B) {
    fn put(&self, o: &mut Vec<u8>) {
        self.0.put(o);
        self.1.put(o);
    }
    fn take(r: &mut &[u8]) -> Option<(A, B)> {
        Some((A::take(r)?, B::take(r)?))
    }
}

/// The parts of a thing, one after the other.
macro_rules! kept {
    ($t:ty { $($f:ident),* $(,)? }) => {
        impl Keep for $t {
            fn put(&self, o: &mut Vec<u8>) {
                $(self.$f.put(o);)*
            }
            fn take(r: &mut &[u8]) -> Option<Self> {
                Some(Self { $($f: Keep::take(r)?),* })
            }
        }
    };
}

impl Keep for Kind {
    fn put(&self, o: &mut Vec<u8>) {
        o.push(match self {
            Kind::File => 0,
            Kind::Dir => 1,
            Kind::Link => 2,
            Kind::Other => 3,
        })
    }
    fn take(r: &mut &[u8]) -> Option<Kind> {
        Some([Kind::File, Kind::Dir, Kind::Link, Kind::Other][*cut(r, 1)?.first().filter(|b| **b < 4)? as usize])
    }
}
impl Keep for Sort {
    fn put(&self, o: &mut Vec<u8>) {
        o.push(Sort::ALL.iter().position(|s| s == self).unwrap_or(0) as u8)
    }
    fn take(r: &mut &[u8]) -> Option<Sort> {
        Sort::ALL.get(cut(r, 1)?[0] as usize).copied()
    }
}
impl Keep for Spot {
    fn put(&self, o: &mut Vec<u8>) {
        self.path.put(o);
        self.kind.put(o);
        self.made.iter().map(|m| m.to_string()).collect::<Vec<_>>().put(o);
    }
    fn take(r: &mut &[u8]) -> Option<Spot> {
        let (path, kind, made) = (String::take(r)?, Sort::take(r)?, Vec::<String>::take(r)?);
        Some(Spot { path, kind, made: made.iter().filter_map(|m| crate::projects::MADE.iter().find(|x| *x == m).copied()).collect() })
    }
}

impl Keep for crate::talks::Maker {
    fn put(&self, o: &mut Vec<u8>) {
        o.push(*self as u8)
    }
    fn take(r: &mut &[u8]) -> Option<Self> {
        use crate::talks::Maker::*;
        [Claude, Codex, Gravity, GravityApp].get(cut(r, 1)?[0] as usize).copied()
    }
}

kept!(crate::talks::Bit { path, ino, size });
kept!(crate::talks::Talk { id, maker, title, said, project, born, used, size, files, bits, logs, save, made });
kept!(Work { documents, designs, media, keys, repos, such_as });
kept!(Node { name, kind, size, frees, listed, files, changed, born, cloud, closed, ino, odd, work, kids });
kept!(Scan { top, closed, projects, secs, stopped });
kept!(App { id, name, path, parts, also, used, team });
kept!(crate::apps::Apps { all, running, commands, sure });
kept!(Volume { total, free, easy, used, others });
kept!(Store { count, in_use, size, loose });
kept!(Docker { images, containers, volumes, cache });
kept!(Bins { docker, brew, npm, conda });
kept!(Sim { id, name, system, there, on });
kept!(Runtime { id, name, size, used, can_go });
kept!(Phone { path, name, date });
kept!(crate::facts::Facts { scan, apps, when, drive, volume, docker, bins, sims, runtimes, snapshots, brew, phones, talks });

pub fn write<T: Keep>(x: &T) -> Vec<u8> {
    let mut o = HEAD.to_vec();
    SHAPE.put(&mut o);
    x.put(&mut o);
    // Its own length at the end tells a whole file from one that was cut off.
    let n = o.len() as u64;
    o.extend(n.to_le_bytes());
    o
}

pub fn read<T: Keep>(b: &[u8]) -> Option<T> {
    let (body, end) = b.split_at_checked(b.len().checked_sub(8)?)?;
    if u64::from_le_bytes(end.try_into().ok()?) != body.len() as u64 {
        return None;
    }
    let mut r = body.strip_prefix(HEAD)?;
    if u32::take(&mut r)? != SHAPE {
        return None;
    }
    let x = T::take(&mut r)?;
    r.is_empty().then_some(x)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn numbers_come_back() {
        for n in [0u64, 1, 127, 128, 300, 1 << 40, u64::MAX] {
            let mut o = vec![];
            n.put(&mut o);
            assert_eq!(u64::take(&mut &o[..]), Some(n));
        }
        for n in [0i64, -1, 1, i64::MIN, i64::MAX, -86_400] {
            let mut o = vec![];
            n.put(&mut o);
            assert_eq!(i64::take(&mut &o[..]), Some(n));
        }
    }
    #[test]
    fn a_broken_file_is_no_file() {
        let v: Vec<String> = vec!["a".into(), "ছবি".into()];
        let b = write(&v);
        assert_eq!(read::<Vec<String>>(&b), Some(v));
        for n in 0..b.len() {
            assert_eq!(read::<Vec<String>>(&b[..n]), None);
        }
        let mut c = b.clone();
        c[9] = 0xff;
        assert_eq!(read::<Vec<String>>(&c), None);
    }
}
