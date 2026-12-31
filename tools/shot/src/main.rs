//! Draws Egret's pages without a Mac, with the font Inter in place of Apple's, to look at them before they are used.
//! shot <folder>
use egret_core::apps::{App, Apps};
use egret_core::clean::{Done, Moved, Outcome};
use egret_core::desk::{Busy, Desk, Pic};
use egret_core::disk::Kind;
use egret_core::draw::size_of;
use egret_core::facts::Facts;
use egret_core::find::Volume;
use egret_core::place::Mac;
use egret_core::remove::Tally;
use egret_core::ring::Seg;
use egret_core::scan::{Node, Scan};
use egret_core::scene::*;
use egret_core::talks::{Bit, Maker, Talk};
use egret_core::tools::Bins;
use egret_core::tree::Hue;
use resvg::{tiny_skia, usvg};
use std::fmt::Write;
use std::path::PathBuf;
use std::sync::Arc;

const NOW: i64 = 1_798_640_000;
const DAY: i64 = 86_400;
/// Where Inter lies (Inter-Regular.otf, InterDisplay-Bold.otf and so on). Another place: INTER=/some/folder
fn dir() -> String {
    std::env::var("INTER").unwrap_or("/usr/share/fonts/opentype/inter".into())
}

struct Type {
    faces: Vec<(u16, bool, &'static ttf_parser::Face<'static>)>,
}
impl Type {
    fn new() -> Type {
        let mut faces = vec![];
        for (w, n) in [(400, "Regular"), (500, "Medium"), (600, "SemiBold"), (700, "Bold")] {
            for (d, k) in [(false, "Inter"), (true, "InterDisplay")] {
                let b: &'static [u8] = Box::leak(std::fs::read(format!("{}/{k}-{n}.otf", dir())).unwrap().into_boxed_slice());
                faces.push((w, d, &*Box::leak(Box::new(ttf_parser::Face::parse(b, 0).unwrap()))));
            }
        }
        Type { faces }
    }
    fn width(&self, t: &str, f: Font) -> f64 {
        let (z, w, _) = f.spec();
        let face = self.faces.iter().find(|x| x.0 == w && x.1 == (z >= 20.0)).unwrap().2;
        let k = z / face.units_per_em() as f64;
        t.chars().map(|c| face.glyph_index(c).and_then(|g| face.glyph_hor_advance(g)).unwrap_or(1200) as f64 * k).sum::<f64>() * if z >= 20.0 { 0.985 } else { 1.0 }
    }
    fn wrap(&self, t: &str, f: Font, w: f64) -> Vec<String> {
        let mut v = vec![];
        for l in t.split('\n') {
            let mut now = String::new();
            for word in l.split(' ') {
                let new = if now.is_empty() { word.to_string() } else { format!("{now} {word}") };
                if self.width(&new, f) > w && !now.is_empty() {
                    v.push(std::mem::replace(&mut now, word.to_string()));
                } else {
                    now = new;
                }
            }
            v.push(now);
        }
        v
    }
}
fn high(f: Font) -> f64 {
    (f.spec().0 * 1.21).ceil()
}
impl Measure for Type {
    fn size(&self, t: &str, f: Font, within: Option<f64>) -> (f64, f64) {
        match within {
            None => (self.width(t, f).ceil(), high(f)),
            Some(w) => {
                let l = self.wrap(t, f, w);
                (w, l.len() as f64 * high(f))
            }
        }
    }
}

fn css(p: Paint, dark: bool) -> (String, f64) {
    let c = rgba(p, dark);
    (format!("rgb({},{},{})", (c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8), c[3])
}
fn esc(t: &str) -> String {
    t.replace('&', "&amp;").replace('<', "&lt;")
}

fn svg(s: &Scene, m: &Type, dark: bool, dx: f64, dy: f64, out: &mut String) {
    let mut faint = 1.0;
    write!(out, "<g transform='translate({dx} {dy})'>").unwrap();
    for d in &s.draws {
        match d {
            Draw::Faint(a) => faint = *a,
            Draw::Fill { r, round, paint } => {
                let (c, a) = css(*paint, dark);
                write!(out, "<rect x='{}' y='{}' width='{}' height='{}' rx='{round}' fill='{c}' fill-opacity='{}'/>", r.x, r.y, r.w.max(0.0), r.h.max(0.0), a * faint).unwrap();
            }
            Draw::Edge { r, round, paint, wide } => {
                let (c, a) = css(*paint, dark);
                let i = wide / 2.0;
                write!(out, "<rect x='{}' y='{}' width='{}' height='{}' rx='{}' fill='none' stroke-width='{wide}' stroke='{c}' stroke-opacity='{}'/>", r.x + i, r.y + i, r.w - wide, r.h - wide, round - i, a * faint).unwrap();
            }
            Draw::Shape { at, segs, paint } => {
                let (c, a) = css(*paint, dark);
                let mut p = String::new();
                for s in segs {
                    match s {
                        Seg::Move(x, y) => write!(p, "M{:.2} {:.2}", x + at.0, y + at.1),
                        Seg::Line(x, y) => write!(p, "L{:.2} {:.2}", x + at.0, y + at.1),
                        Seg::Curve(c) => write!(p, "C{:.2} {:.2} {:.2} {:.2} {:.2} {:.2}", c[0] + at.0, c[1] + at.1, c[2] + at.0, c[3] + at.1, c[4] + at.0, c[5] + at.1),
                        Seg::Close => write!(p, "Z"),
                    }
                    .unwrap();
                }
                write!(out, "<path d='{p}' fill='{c}' fill-opacity='{}'/>", a * faint).unwrap();
            }
            Draw::Text { r, text, font, paint, align, lines } => {
                let (z, w, _) = font.spec();
                let (c, a) = css(*paint, dark);
                let mut ls = if *lines == 1 { vec![text.clone()] } else { m.wrap(text, *font, r.w) };
                if *lines == 1 && m.width(text, *font) > r.w + 1.0 {
                    let mut t = text.clone();
                    while !t.is_empty() && m.width(&format!("{t}…"), *font) > r.w {
                        t.pop();
                    }
                    ls = vec![format!("{}…", t.trim_end())];
                }
                for (i, l) in ls.iter().enumerate() {
                    let (x, an) = match align {
                        Align::Left => (r.x, "start"),
                        Align::Middle => (r.x + r.w / 2.0, "middle"),
                        Align::Right => (r.right(), "end"),
                    };
                    let y = r.y + (i as f64 + 1.0) * high(*font) - z * 0.27;
                    write!(out, "<text x='{x}' y='{y}' font-family='{}' font-weight='{w}' font-size='{z}' text-anchor='{an}' letter-spacing='{}' fill='{c}' fill-opacity='{}'>{}</text>", if z >= 20.0 { "Inter Display" } else { "Inter" }, if z >= 20.0 { -z * 0.008 } else { 0.0 }, a * faint, esc(l)).unwrap();
                }
            }
            Draw::Icon { r, app, sign, hue } => {
                let name = app.rsplit(['.', '/']).next().unwrap_or("");
                let folder = app.starts_with('/');
                let h: u32 = app.bytes().fold(7, |a, b| a.wrapping_mul(31) + b as u32);
                let c = if folder { "#5aa9e6".into() } else if app.is_empty() { css(Paint::Hue(*hue, 1.0), dark).0 } else { format!("hsl({},58%,50%)", h % 360) };
                write!(out, "<rect x='{}' y='{}' width='{}' height='{}' rx='{}' fill='{c}' fill-opacity='{faint}'/>", r.x, r.y, r.w, r.h, r.w * 0.225).unwrap();
                if app.is_empty() {
                    symbol(out, sign, r.mid(), r.w * 0.5, "#fff", faint);
                } else {
                    write!(out, "<text x='{}' y='{}' font-family='Inter' font-weight='700' font-size='{}' text-anchor='middle' fill='#fff' fill-opacity='{faint}'>{}</text>", r.mid().0, r.mid().1 + r.w * 0.17, r.w * 0.46, esc(&name.chars().next().unwrap_or(' ').to_uppercase().to_string())).unwrap();
                }
            }
            Draw::Sign { r, name, paint, points } => {
                let (c, a) = css(*paint, dark);
                symbol(out, name, r.mid(), *points, &c, a * faint);
            }
            Draw::Button { r, text, look, on, .. } => {
                if let Look::Box(t) = look {
                    let c = if *t { css(Paint::Accent, dark).0 } else { css(Paint::Second, dark).0 };
                    write!(out, "<rect x='{}' y='{}' width='15' height='15' rx='4' fill='{c}' fill-opacity='{}' stroke='{c}'/>", r.x, r.y + 2.0, if *t { 1.0 } else { 0.05 }).unwrap();
                    if *t {
                        symbol(out, "checkmark", (r.x + 7.5, r.y + 9.5), 8.0, "#fff", 1.0);
                    }
                    let c = css(Paint::First, dark).0;
                    write!(out, "<text x='{}' y='{}' font-family='Inter' font-size='13' fill='{c}'>{}</text>", r.x + 21.0, r.y + 14.5, esc(text)).unwrap();
                } else {
                    let (c, a) = if *look == Look::Main { css(Paint::Accent, dark) } else if dark { ("#fff".into(), 0.13) } else { ("#000".into(), 0.07) };
                    let t = match look { Look::Main => "#fff".to_string(), Look::Danger => css(Paint::Red, dark).0, _ => css(Paint::First, dark).0 };
                    write!(out, "<rect x='{}' y='{}' width='{}' height='{}' rx='{}' fill='{c}' fill-opacity='{}'/><text x='{}' y='{}' font-family='Inter' font-weight='500' font-size='13' text-anchor='middle' fill='{t}'>{}</text>", r.x, r.y, r.w, r.h, r.h / 2.0, if *on { a } else { a / 2.0 }, r.mid().0, r.mid().1 + 4.6, esc(text)).unwrap();
                }
            }
            Draw::Choice { r, all, on } => {
                let c = if dark { "#fff" } else { "#000" };
                write!(out, "<rect x='{}' y='{}' width='{}' height='{}' rx='13' fill='{c}' fill-opacity='.08'/>", r.x, r.y, r.w, r.h).unwrap();
                let ws: Vec<f64> = all.iter().map(|x| m.width(&x.0, Font::Medium) + 22.0).collect();
                let k = r.w / ws.iter().sum::<f64>();
                let mut x = r.x;
                for (i, (t, w)) in all.iter().zip(ws).enumerate() {
                    let w = w * k;
                    if i == *on {
                        write!(out, "<rect x='{}' y='{}' width='{}' height='{}' rx='11' fill='{c}' fill-opacity='.16'/>", x + 2.0, r.y + 2.0, w - 4.0, r.h - 4.0).unwrap();
                    }
                    write!(out, "<text x='{}' y='{}' font-family='Inter' font-weight='500' font-size='13' text-anchor='middle' fill='{}'>{}</text>", x + w / 2.0, r.mid().1 + 4.6, css(Paint::First, dark).0, esc(&t.0)).unwrap();
                    x += w;
                }
            }
        }
    }
    out.push_str("</g>");
}

/// A stand-in for Apple's symbols.
fn symbol(out: &mut String, name: &str, (x, y): (f64, f64), z: f64, c: &str, a: f64) {
    let h = z / 2.0;
    let p = match name {
        "checkmark" => format!("M{} {} L{} {} L{} {}", x - h * 0.8, y + h * 0.05, x - h * 0.2, y + h * 0.65, x + h * 0.8, y - h * 0.6),
        "chevron.right" => format!("M{} {} L{} {} L{} {}", x - h * 0.35, y - h * 0.75, x + h * 0.35, y, x - h * 0.35, y + h * 0.75),
        "ellipsis" => format!("M{0} {y} h.1 M{x} {y} h.1 M{1} {y} h.1", x - h * 0.7, x + h * 0.7),
        _ => format!("M{0} {y} a{h} {h} 0 1 0 {z} 0 a{h} {h} 0 1 0 -{z} 0 M{x} {1} v{h}", x - h, y - h * 0.5),
    };
    write!(out, "<path d='{p}' fill='none' stroke='{c}' stroke-opacity='{a}' stroke-width='{}' stroke-linecap='round' stroke-linejoin='round'/>", (z * 0.13).max(1.3)).unwrap();
}

/// The window with macOS's own parts drawn roughly, in the places the Mac side gives them.
fn window(d: &Desk, wide: f64, high: f64, m: &Type, dark: bool, hello: bool) -> String {
    let (side, panel) = (size_of::SIDEBAR, if wide > 1000.0 { size_of::PANEL } else { 0.0 });
    let (top, w) = (52.0, wide - side - panel);
    let mut o = format!("<svg xmlns='http://www.w3.org/2000/svg' width='{wide}' height='{high}' viewBox='0 0 {wide} {high}'>");
    write!(o, "<rect width='{wide}' height='{high}' fill='{}'/>", if dark { "#1e1e1e" } else { "#ffffff" }).unwrap();
    let ink = if dark { "#fff" } else { "#000" };
    let mut a = Scene::default();
    a.fill(rect(8.0, 8.0, side - 8.0, high - 16.0), 18.0, Paint::Card);
    let (_, title, _) = PAGES.iter().find(|p| p.0 == d.page).unwrap();
    a.line(m, side + 20.0, 11.0, 300.0, title, Font::Head, Paint::First);
    a.line(m, side + 20.0, 29.0, 300.0, &d.status(), Font::Small, Paint::Second);
    for (n, (p, t, _)) in PAGES.iter().enumerate() {
        let y = 60.0 + n as f64 * 32.0;
        if *p == d.page {
            a.fill(rect(18.0, y, side - 28.0, 30.0), 8.0, Paint::Card2);
        }
        a.sign(rect(26.0, y, 18.0, 30.0), "x", Paint::Accent, 13.0);
        a.line(m, 52.0, y + 7.0, 130.0, t, Font::Body, Paint::First);
    }
    svg(&a, m, dark, 0.0, 0.0, &mut o);
    write!(o, "<rect x='{}' y='13' width='190' height='28' rx='14' fill='{ink}' fill-opacity='.08'/><text x='{}' y='32' font-family='Inter' font-size='13' fill='{ink}' fill-opacity='.5'>Search</text>", side + w - 206.0, side + w - 180.0).unwrap();
    if panel > 0.0 {
        write!(o, "<rect x='{}' y='0' width='1' height='{high}' fill='{ink}' fill-opacity='.1'/>", wide - panel).unwrap();
        svg(&d.panel(&d.lines(), m, panel), m, dark, wide - panel, top, &mut o);
    }
    if let Some(c) = d.cover(m, w, high - top, hello) {
        svg(&c, m, dark, side, top, &mut o);
        o.push_str("</svg>");
        return o;
    }
    let head = d.head(m, w);
    svg(&head, m, dark, side, top, &mut o);
    let mut y = top + head.high;
    let e = size_of::EDGE;
    let columns = d.page != Page::Free && d.page != Page::Past;
    if columns {
        let mut h = Scene::default();
        h.line(m, e + 8.0, 5.0, 200.0, "Name", Font::Tiny, Paint::Second);
        h.line_to(m, w - e - 130.0, 5.0, "Size", Font::Tiny, Paint::Second);
        h.line(m, w - e - 112.0, 5.0, 110.0, match d.page { Page::Files => "Changed", Page::Apps => "Last Opened", _ => "Last Used" }, Font::Tiny, Paint::Second);
        h.fill(rect(0.0, 25.0, w, 1.0), 0.0, Paint::Line);
        svg(&h, m, dark, side, y, &mut o);
        y += 27.0;
    }
    write!(o, "<clipPath id='c'><rect x='{side}' y='{y}' width='{w}' height='{}'/></clipPath><g clip-path='url(#c)'>", high - y).unwrap();
    for l in d.lines() {
        if y > high {
            break;
        }
        let mut r = Scene::default();
        let two = d.page != Page::Files;
        let h = if l.head { size_of::HEAD } else { size_of::row(d.page) };
        let on = d.picked().contains(&l.id);
        if l.head {
            r.line(m, e + 8.0, 14.0, w, &l.name, Font::Head, Paint::First);
            r.line(m, e + 8.0, 33.0, w - 2.0 * e, &l.note, Font::Small, Paint::Second);
        } else {
            if on {
                r.fill(rect(10.0, 0.0, w - 20.0, h), 8.0, Paint::Accent);
            }
            let (first, second) = if on { (Paint::White(1.0), Paint::White(0.8)) } else { (Paint::First, Paint::Second) };
            let mut x = e + 8.0;
            if d.page == Page::Free {
                if let Some(t) = l.tick {
                    r.draws.push(Draw::Button { r: rect(x, h / 2.0 - 9.5, 16.0, 18.0), text: String::new(), act: Act::Fine, look: Look::Box(t), on: true });
                }
                x += 26.0;
            }
            if l.faint {
                r.draws.push(Draw::Faint(0.55));
            }
            let z = size_of::icon(d.page);
            match &l.pic {
                Pic::App(a, s, hue) => r.draws.push(Draw::Icon { r: rect(x, (h - z) / 2.0, z, z), app: a.clone(), sign: s, hue: *hue }),
                Pic::File(p) => r.draws.push(Draw::Icon { r: rect(x, (h - z) / 2.0, z, z), app: p.clone(), sign: "doc.fill", hue: Hue::Files }),
                Pic::Sign(s, hue) => r.draws.push(Draw::Icon { r: rect(x, (h - z) / 2.0, z, z), app: String::new(), sign: s, hue: *hue }),
                Pic::None => {}
            }
            x += z + 10.0;
            let right = if columns { w - e - 130.0 } else { w - e - 8.0 };
            if columns {
                r.line(m, w - e - 112.0, (h - 16.0) / 2.0, 108.0, &l.when, Font::Small, second);
            }
            let sw = r.line_to(m, right, (h - 16.0) / 2.0, &l.size, Font::SmallFigure, first);
            let mut end = right - sw.max(58.0) - 14.0;
            if columns {
                let bw = 90.0;
                r.fill(rect(right - 66.0 - bw, h / 2.0 - 2.5, bw, 5.0), 2.5, Paint::Track);
                r.fill(rect(right - 66.0 - bw, h / 2.0 - 2.5, (bw * l.part).max(2.0), 5.0), 2.5, Paint::Hue(l.hue, 1.0));
                end = right - 66.0 - bw - 14.0;
            }
            if let Some((t, _)) = l.button.as_ref() {
                let bw = m.width(t, Font::Small) + 22.0;
                end = right - 76.0 - bw - 12.0;
                r.draws.push(Draw::Button { r: rect(right - 76.0 - bw, (h - 22.0) / 2.0, bw, 22.0), text: t.clone(), act: Act::Fine, look: Look::Plain, on: true });
            }
            if two && !l.note.is_empty() {
                r.line(m, x, h / 2.0 - 16.5, end - x, &l.name, Font::Medium, first);
                r.line(m, x, h / 2.0 + 0.5, end - x, &l.note, Font::Small, second);
            } else {
                let nw = r.line(m, x, (h - 16.0) / 2.0, end - x, &l.name, Font::Body, first);
                if !l.note.is_empty() && x + nw + 40.0 < end {
                    r.line(m, x + nw + 8.0, (h - 15.0) / 2.0, end - x - nw - 8.0, &l.note, Font::Small, second);
                }
            }
        }
        svg(&r, m, dark, side, y, &mut o);
        y += h;
    }
    o.push_str("</g>");
    let bw = (w - 48.0).min(720.0);
    if let Some(b) = d.bar(&d.lines(), m, bw) {
        let (x, y) = (side + (w - bw) / 2.0, high - size_of::BAR - 18.0);
        write!(o, "<rect x='{x}' y='{y}' width='{bw}' height='{}' rx='{}' fill='{}' fill-opacity='.97' stroke='#888' stroke-opacity='.35'/>", size_of::BAR, size_of::BAR / 2.0, if dark { "#2f3032" } else { "#ffffff" }).unwrap();
        svg(&b, m, dark, x, y, &mut o);
    }
    o.push_str("</svg>");
    o
}

// ---- a made-up Mac, as large as the real one ----------------------------------------------------------------

fn put(top: &mut Node, p: &str, mb: u64, days: i64) {
    let file = p.ends_with('!');
    let p = p.trim_end_matches('!');
    let mut n = top;
    let (size, t) = (mb * 1_000_000, NOW - days * DAY);
    let all: Vec<&str> = p.split('/').filter(|c| !c.is_empty()).collect();
    n.size += size;
    for (i, c) in all.iter().enumerate() {
        let at = match n.kids.iter().position(|k| k.name == **c) {
            Some(i) => i,
            None => {
                n.kids.push(Node { name: c.to_string(), kind: Kind::Dir, ino: 1, ..Node::default() });
                n.kids.len() - 1
            }
        };
        n = &mut n.kids[at];
        n.size += size;
        n.frees += size;
        n.listed += size;
        n.files += if file { 1 } else { 40 + mb / 3 };
        n.changed = n.changed.max(t);
        n.born = t;
        n.ino = 1;
        if file && i + 1 == all.len() {
            n.kind = Kind::File;
        }
    }
}
fn sort(n: &mut Node) {
    n.kids.sort_by(|a, b| b.size.cmp(&a.size));
    n.kids.iter_mut().for_each(sort);
}

fn disk() -> Node {
    let mut t = Node { kind: Kind::Dir, ..Node::default() };
    for l in LIST.lines().filter(|l| !l.trim().is_empty()) {
        let mut c = l.split('|');
        let (p, mb, d) = (c.next().unwrap().trim(), c.next().unwrap().trim(), c.next().map_or("20", |x| x.trim()));
        put(&mut t, &p.replace('~', "/Users/sam"), mb.parse().unwrap(), d.parse().unwrap());
    }
    sort(&mut t);
    t
}

const LIST: &str = "
/System/Library/AssetsV2/com_apple_MobileAsset_UAF_FM_GenerativeModels | 21000 | 12
/System/Library/AssetsV2/com_apple_MobileAsset_UAF_FM_Overrides | 7600 | 12
/System/Library/AssetsV2/com_apple_MobileAsset_MacVoice | 3300 | 90
/private/var/db/uuidtext | 1100 | 1
/private/var/db/diagnostics | 900 | 1
/private/var/folders/ab/xyz/C/com.apple.metal | 420 | 1
/private/var/folders/ab/xyz/T/x | 300 | 1
/private/var/vm/sleepimage! | 2100 | 1
/Library/Developer/CoreSimulator/Caches/dyld/26A434/com.apple.CoreSimulator.SimRuntime.iOS-26-0.23A343 | 4100 | 80
/Library/Developer/CoreSimulator/Caches/dyld/26A434/com.apple.CoreSimulator.SimRuntime.iOS-26-1.23B86 | 4100 | 60
/Library/Developer/CoreSimulator/Caches/dyld/26A434/com.apple.CoreSimulator.SimRuntime.iOS-18-5.22F77 | 3900 | 200
/Library/Developer/CommandLineTools | 1900 | 40
/Library/Java/JavaVirtualMachines/jdk-17 | 310 | 200
/Library/Updates/142-28105/CLTools_Executables.pkg! | 380 | 30
/opt/homebrew/share/flutter/bin/cache/artifacts | 2900 | 60
/opt/homebrew/share/flutter/.git/objects | 1200 | 60
/opt/homebrew/Cellar/openjdk/24 | 390 | 90
/opt/homebrew/Cellar/go/1.24 | 280 | 90
/opt/homebrew/Cellar/node/25 | 260 | 30
/opt/homebrew/lib/node_modules/sometool/node_modules | 2280 | 120
/opt/homebrew/lib/node_modules/typescript | 210 | 60
/opt/homebrew/lib/python3.13 | 340 | 60
/Applications/Xcode.app/Contents | 4200 | 30
/Applications/Brave Browser.app/Contents | 780 | 6
/Applications/Figma.app/Contents | 370 | 240
/Applications/Reader.app/Contents | 826 | 120
/Applications/Claude.app/Contents | 640 | 2
/Applications/Visual Studio Code.app/Contents | 720 | 8
/Applications/Blender.app/Contents | 1100 | 50
/Applications/zoom.us.app/Contents | 480 | 20
/Applications/Stremio.app/Contents | 330 | 70
/Applications/Antigravity.app/Contents | 910 | 10
/Applications/Magpie.app/Contents | 3 | 1
/Applications/Google Chrome.app/Contents | 690 | 5
~/Library/Application Support/Claude/vm_bundles/claudevm.bundle | 7800 | 1
~/Library/Application Support/Claude/Partitions | 900 | 1
~/Library/Application Support/BraveSoftware/Brave-Browser/Default | 1300 | 0
~/Library/Application Support/Google/Chrome/Default | 640 | 2
~/Library/Application Support/Code/User | 520 | 3
~/Library/Application Support/Notes | 1560 | 300
~/Library/Application Support/Figma | 140 | 240
~/Library/Application Support/Blender | 60 | 50
~/Library/Application Support/OldTool | 170 | 260
~/Library/Application Support/Old Player | 140 | 200
~/Library/Containers/com.tinyspeck.slackmacgap/Data/Library | 600 | 220
~/Library/Containers/com.example.oldblocker/Data | 70 | 320
~/Library/Caches/BraveSoftware/Brave-Browser | 2010 | 0
~/Library/Caches/com.anthropic.claudefordesktop.ShipIt | 306 | 1
~/Library/Caches/Homebrew/downloads | 430 | 14
~/Library/Caches/Google/Chrome | 380 | 2
~/Library/Caches/com.microsoft.VSCode.ShipIt | 160 | 8
~/Library/Caches/stremio | 120 | 40
~/Library/Logs/zoom.us | 34 | 20
~/Library/Developer/Xcode/DerivedData/Shop-abc | 940 | 50
~/.claude/projects/shop | 6400 | 1
~/.claude/projects/website | 4500 | 6
~/.gemini/antigravity-cli/brain/one | 4900 | 5
~/.gemini/antigravity-cli/brain/two | 3600 | 90
~/.gemini/antigravity-cli/conversations/three | 2300 | 100
~/.gemini/tasks | 750 | 40
~/.cache/huggingface/hub/models--example--small-model/blobs | 480 | 20
~/.cache/huggingface/xet/chunk-cache | 704 | 20
~/.cache/typescript | 60 | 20
~/.local/share/claude/versions | 870 | 3
~/.npm/_cacache | 310 | 9
~/code/shop/node_modules | 860 | 70
~/code/shop/package.json! | 1 | 70
~/code/shop/src | 40 | 70
~/Downloads/Blender-4.dmg! | 390 | 50
~/Downloads/holiday film final.mov! | 1700 | 130
~/Downloads/other | 580 | 30
~/Documents | 21 | 40
~/Movies/Myna | 210 | 2
";

fn apps() -> Apps {
    let a = |id: &str, n: &str, d: i64| App { id: id.into(), name: n.into(), path: format!("/Applications/{n}.app"), used: Some(NOW - d * DAY), ..App::default() };
    Apps { all: vec![a("com.apple.dt.Xcode", "Xcode", 12), a("com.brave.Browser", "Brave Browser", 0), a("com.figma.Desktop", "Figma", 240), a("com.example.reader", "Reader", 120), a("com.anthropic.claudefordesktop", "Claude", 0), a("com.microsoft.VSCode", "Visual Studio Code", 3), a("org.blenderfoundation.blender", "Blender", 50), a("us.zoom.xos", "zoom.us", 1), a("com.stremio.stremio-shell-macos", "Stremio", 9), a("com.google.antigravity", "Antigravity", 5), a("com.google.Chrome", "Google Chrome", 2), a("app.magpie.personal", "Magpie", 0)], running: vec!["com.brave.Browser".into(), "com.anthropic.claudefordesktop".into()], commands: vec![], sure: true }
}

fn talks() -> Vec<Talk> {
    let t = |n: u32, maker: Maker, title: &str, project: &str, mb: u64, d: i64, save: u64| {
        let id = format!("{n:08x}-0000-4000-8000-0123456789ab");
        let p = match maker {
            Maker::Claude => format!("/Users/sam/.claude/projects/-Users-sam-{}/{id}.jsonl", project.replace('/', "-")),
            _ => format!("/Users/sam/.gemini/antigravity-cli/brain/{id}"),
        };
        let b = Bit { path: p, ino: 1, size: mb * 1_000_000 };
        Talk { id: format!("{n}"), maker, title: title.into(), said: format!("{title}. Keep it simple, and tell me what you changed."), project: if project.is_empty() { String::new() } else { format!("/Users/sam/{project}") }, born: NOW - (d + 3) * DAY, used: NOW - d * DAY, size: mb * 1_000_000, files: 16, bits: vec![b.clone()], logs: vec![b], save: save * 1_000_000, made: 0 }
    };
    let mut v = vec![
        t(1, Maker::Claude, "Website: new front page", "code/website", 1840, 6, 1500),
        t(2, Maker::Claude, "Recipe app: first version", "code/recipes", 1310, 12, 1060),
        t(3, Maker::Gravity, "Weather widget", "widget", 980, 90, 30),
        t(4, Maker::Claude, "Fix the crash in the Android player", "code/shop", 870, 0, 0),
        t(5, Maker::Gravity, "Render the title film", "renders", 640, 3, 12),
        t(6, Maker::Codex, "Shop checkout tests", "code/shop", 210, 40, 160),
        t(7, Maker::Gravity, "Untitled, from 2 October 2026", "", 122, 88, 5),
        t(8, Maker::Claude, "Why is my Mac full?", "", 48, 21, 40),
    ];
    for n in 0..14 {
        v.push(t(20 + n, if n % 3 == 0 { Maker::Gravity } else { Maker::Claude }, ["Plan the summer trip", "Make icons for the launcher", "Explain this stack trace", "Plan the next release", "Clean up the parser"][n as usize % 5], "code/website", 40 - n as u64 * 2, 10 + n as i64 * 7, 20));
    }
    v
}

fn main() {
    let out = PathBuf::from(std::env::args().nth(1).unwrap_or("/tmp/shots".into()));
    let _ = std::fs::create_dir_all(&out);
    let only = std::env::args().nth(2).unwrap_or_default();
    let m = Type::new();
    let mut db = usvg::fontdb::Database::new();
    db.load_fonts_dir(dir());
    let db = Arc::new(db);
    let mac = Mac { root: "/nowhere".into(), home: "/Users/sam".into(), uid: 501 };
    let top = disk();
    let volume = Volume { total: 245_100_000_000, free: 73_500_000_000, easy: 78_000_000_000, used: top.size + 7_150_000_000, others: vec![("Macintosh HD".into(), 12_800_000_000), ("Preboot".into(), 9_100_000_000), ("Recovery".into(), 1_300_000_000)] };
    let scan = Scan { top, closed: vec![], projects: vec![], secs: 4.5, stopped: false };
    let bins = Bins { npm: Some("npm".into()), conda: Some("conda".into()), ..Bins::default() };
    let facts = Arc::new(Facts { scan, apps: apps(), when: NOW, drive: None, volume, docker: None, bins, sims: vec![], runtimes: vec![], snapshots: vec![], brew: 43_000_000, phones: vec![], talks: talks() });
    let past = vec![
        Outcome { when: NOW - DAY, before: 35_600_000_000, after: 69_500_000_000, done: vec![Done { title: "Blender's cache".into(), erased: Tally { files: 9, bytes: 14_000_000_000, ..Tally::default() }, ..Done::default() }, Done { title: "Stremio's cache".into(), erased: Tally { files: 9, bytes: 9_000_000_000, ..Tally::default() }, ..Done::default() }, Done { title: "Homebrew's downloads".into(), erased: Tally { files: 9, bytes: 2_000_000_000, ..Tally::default() }, ..Done::default() }, Done { title: "Go's downloads".into(), erased: Tally { files: 9, bytes: 1_000_000_000, ..Tally::default() }, ..Done::default() }], stopped: false },
        Outcome { when: NOW - 7200, before: 69_500_000_000, after: 73_500_000_000, done: vec![Done { title: "Notes's leftovers".into(), moved: vec![Moved { from: "/a/b".into(), to: "/c".into(), ino: 1, size: 1_560_000_000 }], ..Done::default() }, Done { title: "Antigravity's cache".into(), left: vec![("/x/Blobs".into(), "Antigravity is using it".into())], ..Done::default() }], stopped: false },
        Outcome { when: NOW - 600, before: 1, after: 1, done: vec![Done { title: "“renders”".into(), moved: vec![Moved { from: "/Users/sam/renders".into(), to: "/Users/sam/.Trash/renders".into(), ino: 1, size: 5_560_000_000 }], ..Done::default() }], stopped: false },
    ];
    let desk = || {
        let mut d = Desk::new(mac.clone(), NOW);
        d.running = vec!["com.brave.Browser".into(), "com.anthropic.claudefordesktop".into()];
        d.past = past.clone();
        d.kept = past.iter().map(|o| o.done.iter().flat_map(|x| x.moved.clone()).collect()).collect();
        let f = facts.found(&mac, d.running.clone());
        d.learn(facts.clone(), f, None);
        d
    };
    let shot = |name: &str, wide: f64, change: &dyn Fn(&mut Desk)| {
        if !name.contains(&only) {
            return;
        }
        let mut d = desk();
        change(&mut d);
        let t = window(&d, wide, 760.0, &m, !name.contains("light"), name.contains("hello"));
        let opt = usvg::Options { fontdb: db.clone(), ..Default::default() };
        let tr = usvg::Tree::from_str(&t, &opt).unwrap();
        let k = 1.5;
        let mut pix = tiny_skia::Pixmap::new((tr.size().width() * k) as u32, (tr.size().height() * k) as u32).unwrap();
        resvg::render(&tr, tiny_skia::Transform::from_scale(k, k), &mut pix.as_mut());
        pix.save_png(out.join(format!("{name}.png"))).unwrap();
    };
    let go = |d: &mut Desk, a: Act| {
        d.press(a);
    };
    shot("free", 1180.0, &|_| {});
    shot("free-light", 1180.0, &|d| d.pick(vec!["squeeze".into()]));
    shot("free-assets", 1180.0, &|d| d.pick(vec!["assets".into()]));
    shot("free-narrow-light", 960.0, &|_| {});
    shot("files-narrow", 1000.0, &|d| {
        go(d, Act::Page(Page::Files));
        let id = d.lines().iter().find(|l| l.name == "Your home folder" || l.name == "Users").map(|l| l.id.clone());
        if let Some(i) = id {
            go(d, Act::Dive(i));
        }
    });
    shot("free-small", 1180.0, &|d| d.pick(vec!["small".into()]));
    shot("talks", 1180.0, &|d| {
        go(d, Act::Page(Page::Talks));
        d.pick(vec!["1".into()]);
    });
    shot("talks-many-light", 1180.0, &|d| go(d, Act::Older(30)));
    shot("files", 1180.0, &|d| go(d, Act::Files("/Users/sam".into())));
    shot("files-deep-light", 1180.0, &|d| {
        go(d, Act::Files("/Users/sam/.gemini/antigravity-cli/brain".into()));
        let l: Vec<String> = d.lines().iter().take(3).map(|l| l.id.clone()).collect();
        d.pick(l);
    });
    shot("files-one", 1180.0, &|d| {
        go(d, Act::Files("/Users/sam".into()));
        d.pick(vec!["/Users/sam/.claude".into()]);
    });
    shot("files-largest", 1180.0, &|d| {
        go(d, Act::Page(Page::Files));
        go(d, Act::View(View::Largest));
        let l = d.lines()[1].id.clone();
        d.pick(vec![l]);
    });
    shot("files-macos-light", 1180.0, &|d| {
        go(d, Act::Page(Page::Files));
        go(d, Act::View(View::MacOs));
    });
    shot("files-search", 1180.0, &|d| {
        go(d, Act::Page(Page::Files));
        d.seek("claude");
    });
    shot("apps", 1180.0, &|d| {
        go(d, Act::Page(Page::Apps));
        d.pick(vec!["card|/Applications/Figma.app".into()]);
    });
    shot("past-light", 1180.0, &|d| {
        go(d, Act::Page(Page::Past));
        d.pick(vec!["past|1".into()]);
    });
    shot("toast", 1180.0, &|d| {
        go(d, Act::Files("/Users/sam".into()));
        d.told(2, &[]);
    });
    shot("working", 1180.0, &|d| d.busy = Some(Busy::Working(0.4, 3_400_000_000, "Shrink your AI conversations".into())));
    shot("looking", 1180.0, &|d| {
        d.facts = None;
        d.busy = Some(Busy::Looking(0.37, 63_400_000_000, 301_233));
    });
    shot("hello-light", 1180.0, &|d| d.facts = None);
}
