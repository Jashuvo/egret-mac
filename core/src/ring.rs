//! The ring's shape: which piece goes where, the outline of each with its round corners, and which piece lies
//! under the pointer. Angles begin at the top and go round the way a clock does; y points down.
use crate::tree::{Hue, Key, Twig};
use std::f64::consts::TAU;

#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub from: f64,
    pub to: f64,
    /// 0 for the inner ring.
    pub level: usize,
    pub way: Vec<usize>,
    pub hue: Hue,
    /// How strong its colour is.
    pub tone: f64,
    /// Stands for all that is too small to show.
    pub rest: bool,
}

/// Inner and outer edge of each ring, in points.
pub type Rings = Vec<(f64, f64)>;

/// Space between two pieces, in points.
pub const GAP: f64 = 2.2;

/// Rings that fill a circle of this radius, for so many levels. The innermost is the widest.
pub fn rings(radius: f64, levels: usize) -> Rings {
    let hole = if levels > 2 { 0.40 } else { 0.62 };
    let wide: f64 = (0..levels).map(|l| 1.0 - 0.10 * l as f64).sum();
    let room = radius * (1.0 - hole) - 4.0 * (levels as f64 - 1.0);
    let mut v = vec![];
    let mut at = radius * hole;
    for l in 0..levels {
        let w = room * (1.0 - 0.10 * l as f64) / wide;
        v.push((at, at + w));
        at += w + 4.0;
    }
    v
}

/// Lays out what is below `top`. The whole circle stands for `whole` bytes.
pub fn pieces(top: &Twig, whole: u64, rings: &Rings) -> Vec<Piece> {
    let mut v = vec![];
    let turn = TAU / whole.max(top.size).max(1) as f64;
    fill(top, &mut vec![], 0.0, turn, 0, rings, &mut v);
    v
}

fn fill(t: &Twig, way: &mut Vec<usize>, from: f64, turn: f64, level: usize, rings: &Rings, out: &mut Vec<Piece>) {
    let Some(&(inner, _)) = rings.get(level) else { return };
    let end = from + t.size as f64 * turn;
    let mut at = from;
    // Too thin to be seen or hit: its room joins the rest.
    let least = (GAP + 2.0) / inner;
    for (i, k) in t.kids.iter().enumerate() {
        let w = k.size as f64 * turn;
        if w < least || at + w > end + 1e-9 {
            continue;
        }
        way.push(i);
        let rest = k.key == Key::Rest && level > 0;
        let tone = match level {
            0 => 1.0,
            _ if rest => 0.26,
            1 => 0.60,
            _ => 0.42,
        };
        out.push(Piece { from: at, to: at + w, level, way: way.clone(), hue: k.hue, tone, rest });
        fill(k, way, at, turn, level + 1, rings, out);
        way.pop();
        at += w;
    }
    if level > 0 && !t.kids.is_empty() && end - at >= least {
        out.push(Piece { from: at, to: end, level, way: way.clone(), hue: t.hue, tone: 0.20, rest: true });
    }
}

/// The piece at this place, seen from the middle of the ring.
pub fn hit(all: &[Piece], rings: &Rings, x: f64, y: f64) -> Option<usize> {
    let r = (x * x + y * y).sqrt();
    let level = rings.iter().position(|(a, b)| r >= *a - 2.0 && r <= *b + 2.0)?;
    let a = x.atan2(-y).rem_euclid(TAU);
    all.iter().position(|p| p.level == level && a >= p.from && a < p.to)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seg {
    Move(f64, f64),
    Line(f64, f64),
    Curve([f64; 6]),
    Close,
}

/// The outline of a piece of a ring around (0, 0), with round corners and half a gap left free at each end.
pub fn outline(r0: f64, r1: f64, from: f64, to: f64, corner: f64) -> Vec<Seg> {
    let whole = to - from >= TAU - 1e-6;
    // The gap is as wide outside as inside.
    let (g0, g1) = if whole { (0.0, 0.0) } else { (GAP / 2.0 / r0, GAP / 2.0 / r1) };
    let (a0, a1, b0, b1) = (from + g1, to - g1, from + g0, to - g0);
    let mut v = vec![];
    if a1 <= a0 || b1 <= b0 {
        return v;
    }
    let at = |r: f64, a: f64| (r * a.sin(), -r * a.cos());
    let c = if whole { 0.0 } else { corner.min((r1 - r0) / 2.0).min((b1 - b0) * r0 / 2.0).max(0.0) };
    let (co, ci) = (c / r1, c / r0);
    let p = at(r1, a0 + co);
    v.push(Seg::Move(p.0, p.1));
    arc(&mut v, r1, a0 + co, a1 - co);
    if whole {
        v.push(Seg::Close);
        let p = at(r0, b1);
        v.push(Seg::Move(p.0, p.1));
        arc(&mut v, r0, b1, b0);
        v.push(Seg::Close);
        return v;
    }
    bend(&mut v, at(r1, a1 - co), at(r1, a1), at(r1 - c, a1));
    let p = at(r0 + c, b1);
    v.push(Seg::Line(p.0, p.1));
    bend(&mut v, at(r0 + c, b1), at(r0, b1), at(r0, b1 - ci));
    arc(&mut v, r0, b1 - ci, b0 + ci);
    bend(&mut v, at(r0, b0 + ci), at(r0, b0), at(r0 + c, b0));
    let p = at(r1 - c, a0);
    v.push(Seg::Line(p.0, p.1));
    bend(&mut v, at(r1 - c, a0), at(r1, a0), at(r1, a0 + co));
    v.push(Seg::Close);
    v
}

/// A round corner from `a` to `b`, with `m` where the edges would meet.
fn bend(v: &mut Vec<Seg>, a: (f64, f64), m: (f64, f64), b: (f64, f64)) {
    const K: f64 = 0.62;
    v.push(Seg::Curve([a.0 + (m.0 - a.0) * K, a.1 + (m.1 - a.1) * K, b.0 + (m.0 - b.0) * K, b.1 + (m.1 - b.1) * K, b.0, b.1]));
}

/// Part of a circle, in pieces of at most a sixth of it.
fn arc(v: &mut Vec<Seg>, r: f64, from: f64, to: f64) {
    let n = ((to - from).abs() / (TAU / 6.0)).ceil().max(1.0) as usize;
    let step = (to - from) / n as f64;
    let k = 4.0 / 3.0 * (step / 4.0).tan() * r;
    for i in 0..n {
        let (a, b) = (from + step * i as f64, from + step * (i + 1) as f64);
        let (s0, c0, s1, c1) = (a.sin(), a.cos(), b.sin(), b.cos());
        v.push(Seg::Curve([r * s0 + k * c0, -r * c0 + k * s0, r * s1 - k * c1, -r * c1 - k * s1, r * s1, -r * c1]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn twig(size: u64, kids: Vec<Twig>) -> Twig {
        Twig { name: "x".into(), size, key: Key::Place("/x".into()), kids, ..Twig::default() }
    }
    #[test]
    fn pieces_lie_in_order_and_inside_their_parent() {
        let t = twig(70, vec![twig(40, vec![twig(25, vec![]), twig(10, vec![])]), twig(30, vec![])]);
        let r = rings(200.0, 2);
        let v = pieces(&t, 100, &r);
        assert_eq!(v.iter().filter(|p| p.level == 0).count(), 2);
        // 25, 10 and the 5 that nobody spoke of.
        assert_eq!(v.iter().filter(|p| p.level == 1).count(), 3);
        for p in &v {
            assert!(p.to > p.from && p.to <= TAU * 0.7 + 1e-9);
            if p.level == 1 {
                let up = v.iter().find(|q| q.level == 0 && q.way == p.way[..1]).unwrap();
                assert!(p.from >= up.from - 1e-9 && p.to <= up.to + 1e-9);
            }
            // The middle of a piece is that piece.
            let (a, m) = ((p.from + p.to) / 2.0, (r[p.level].0 + r[p.level].1) / 2.0);
            let i = hit(&v, &r, m * a.sin(), -m * a.cos()).unwrap();
            assert_eq!(&v[i], p);
        }
        assert_eq!(hit(&v, &r, 0.0, 0.0), None);
        // The free part is no piece.
        let a: f64 = TAU * 0.9;
        assert_eq!(hit(&v, &r, 140.0 * a.sin(), -140.0 * a.cos()), None);
    }
    #[test]
    fn outlines_stay_in_their_ring() {
        for (a, b) in [(0.0, 0.05), (0.1, 3.0), (1.0, 6.2), (0.0, TAU)] {
            let v = outline(100.0, 140.0, a, b, 6.0);
            assert!(matches!(v[0], Seg::Move(..)) && *v.last().unwrap() == Seg::Close);
            for s in &v {
                let (x, y) = match s {
                    Seg::Move(x, y) | Seg::Line(x, y) => (*x, *y),
                    Seg::Curve(c) => (c[4], c[5]),
                    Seg::Close => continue,
                };
                let r = (x * x + y * y).sqrt();
                assert!((99.9..140.1).contains(&r), "{r}");
            }
        }
        // Too thin for anything.
        assert!(outline(100.0, 140.0, 0.0, 0.01, 6.0).is_empty());
    }
}
