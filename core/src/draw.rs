//! What stands around the lists: the head of each page, the panel beside it, the bar that floats at the bottom, and
//! what covers the window until there is something to show.
use crate::clean::{self, Step};
use crate::desk::{cap, first, went, Busy, Desk, Line};
use crate::disk::Kind;
use crate::find::{gain, Item, Sure};
use crate::fmt::{ago, count, day, grouped, size, GB, MB};
use crate::ring::{self, outline, pieces};
use crate::roster::Card;
use crate::rules::Class;
use crate::scene::*;
use crate::talks::Talk;
use crate::tree::{self, Hue, Twig};
use std::f64::consts::TAU;

/// Sizes that the lists and the pictures of them share.
pub mod size_of {
    use crate::scene::Page;
    pub const SIDEBAR: f64 = 216.0;
    pub const PANEL: f64 = 300.0;
    pub const BAR: f64 = 60.0;
    /// Space left and right of the lists.
    pub const EDGE: f64 = 20.0;
    pub fn row(p: Page) -> f64 {
        match p {
            Page::Files => 32.0,
            Page::Free => 50.0,
            _ => 46.0,
        }
    }
    pub fn icon(p: Page) -> f64 {
        if p == Page::Files { 20.0 } else { 30.0 }
    }
    pub const HEAD: f64 = 52.0;
}

/// Writes one thing under the other.
struct Pen<'a> {
    s: Scene,
    m: &'a dyn Measure,
    x: f64,
    w: f64,
    y: f64,
}

impl<'a> Pen<'a> {
    fn new(m: &'a dyn Measure, wide: f64, edge: f64) -> Pen<'a> {
        Pen { s: Scene { wide, ..Scene::default() }, m, x: edge, w: wide - 2.0 * edge, y: 0.0 }
    }
    fn text(&mut self, t: &str, f: Font, p: Paint) {
        if !t.is_empty() {
            self.y += self.s.prose(self.m, self.x, self.y, self.w, t, f, p, Align::Left);
        }
    }
    fn gap(&mut self, h: f64) {
        self.y += h;
    }
    /// A small heading over a part of the panel.
    fn label(&mut self, t: &str) {
        self.gap(18.0);
        self.text(t, Font::Tiny, Paint::Second);
        self.gap(5.0);
    }
    /// A name, and at the end of the line how much. Can be pressed when it leads somewhere.
    fn pair(&mut self, name: &str, right: &str, act: Option<Act>, over: &Option<Act>) {
        let h = self.m.line(Font::Small);
        if let Some(a) = act {
            let r = rect(self.x - 6.0, self.y - 3.0, self.w + 12.0, h + 6.0);
            if over.as_ref() == Some(&a) {
                self.s.fill(r, 6.0, Paint::Card);
            }
            self.s.spot(r, a, format!("{name}, {right}"), Role::Link, true);
        }
        let rw = if right.is_empty() { 0.0 } else { self.s.line_to(self.m, self.x + self.w, self.y, right, Font::SmallFigure, Paint::Second) };
        self.s.line(self.m, self.x, self.y, self.w - rw - 10.0, name, Font::Small, Paint::First);
        self.y += h + 7.0;
    }
    fn wide(&self, t: &str) -> f64 {
        (self.m.wide(t, Font::Medium) + 32.0).ceil()
    }
    /// Buttons side by side, and below each other where they don't fit.
    fn buttons(&mut self, all: &[(String, Act, Look)]) {
        let mut x = self.x;
        for (t, act, look) in all {
            let w = self.wide(t).min(self.w);
            if x > self.x && x + w > self.x + self.w {
                x = self.x;
                self.y += 36.0;
            }
            self.s.draws.push(Draw::Button { r: rect(x, self.y, w, 28.0), text: t.clone(), act: act.clone(), look: *look, on: true });
            x += w + 8.0;
        }
        if !all.is_empty() {
            self.y += 28.0;
        }
    }
    fn end(mut self, edge: f64) -> Scene {
        self.s.high = self.y + edge;
        self.s
    }
}

fn plain(t: &str, a: Act) -> (String, Act, Look) {
    (t.into(), a, Look::Plain)
}

impl Desk {
    // ---- over the list ------------------------------------------------------------------------------------------------------

    pub fn head(&self, m: &dyn Measure, wide: f64) -> Scene {
        let mut p = Pen::new(m, wide, size_of::EDGE + 8.0);
        match self.page {
            Page::Free => self.disk(&mut p),
            Page::Files => self.path(&mut p),
            Page::Talks => {
                let n = self.talks().len();
                let text = if n == 0 { "No conversations with Claude Code, Codex or Antigravity on this Mac.".to_string() } else { crate::talks::sum(self.talks()) };
                let save = self.item("squeeze").and_then(|i| i.ways.first()).map(|w| format!("Shrink All, Save {}", size(w.frees)));
                let mut b: Vec<(&str, Act)> = vec![];
                if let Some(t) = &save {
                    b.push((t, Act::SqueezeAll));
                }
                if n > 0 {
                    b.push(("Select Older Than a Month", Act::Older(30)));
                }
                self.line(&mut p, &text, &b);
            }
            Page::Apps => {
                let all = &self.found.apps;
                let text = if all.is_empty() { "No apps on this disk.".into() } else { format!("{} take {}, with everything they keep. Remove one, and its files go with it.", count(all.len() as u64, "app"), size(all.iter().map(|a| a.total()).sum())) };
                self.line(&mut p, &text, &[]);
            }
            Page::Past => {
                let all: u64 = self.past.iter().map(went).sum();
                let kept: Vec<_> = self.kept.iter().flatten().collect();
                let k: u64 = kept.iter().map(|m| m.size).sum();
                let text = match (self.past.is_empty(), kept.len()) {
                    (true, _) => "What you remove is listed here, and can come back from here.".to_string(),
                    (_, 0) => format!("{} removed so far.", size(all)),
                    (_, n) => format!("{} removed so far. {} still {} in the Trash and can come back.", size(all), count(n as u64, "thing"), if n == 1 { "lies" } else { "lie" }),
                };
                let t = format!("Erase {}…", size(k));
                let b: Vec<(&str, Act)> = if kept.is_empty() { vec![] } else { vec![(&t, Act::Erase(None))] };
                self.line(&mut p, &text, &b);
            }
        }
        p.end(0.0)
    }

    fn line(&self, p: &mut Pen, text: &str, buttons: &[(&str, Act)]) {
        let h = 48.0;
        let mut right = p.x + p.w;
        for (t, a) in buttons {
            let w = p.wide(t);
            right -= w;
            p.s.draws.push(Draw::Button { r: rect(right, (h - 28.0) / 2.0, w, 28.0), text: t.to_string(), act: a.clone(), look: Look::Plain, on: true });
            right -= 12.0;
        }
        let l = p.m.line(Font::Body);
        p.s.line(p.m, p.x, (h - l) / 2.0, right - p.x, text, Font::Body, Paint::Second);
        p.y = h;
    }

    /// The disk as one bar: what is free, and what the rest is.
    fn disk(&self, p: &mut Pen) {
        let Some(f) = &self.facts else { return };
        let v = &f.volume;
        p.y = 12.0;
        let big = p.m.line(Font::Big);
        let free = size(v.free);
        let w = p.s.line(p.m, p.x, p.y, p.w, &free, Font::Big, Paint::First);
        let sub = p.m.line(Font::Head);
        let mut rest = format!("free of {}", size(v.total));
        let more = format!("{rest}. macOS can clear {} more by itself", size(v.easy.saturating_sub(v.free)));
        if v.easy > v.free + 2 * GB && p.m.wide(&more, Font::Head) < p.w - w - 12.0 {
            rest = more;
        }
        p.s.line(p.m, p.x + w + 9.0, p.y + big * 0.80 - sub * 0.80, p.w - w - 9.0, &rest, Font::Head, Paint::Second);
        p.y += big + 10.0;

        let h = 18.0;
        let whole = v.total.max(1) as f64;
        let r = rect(p.x, p.y, p.w, h);
        p.s.fill(r, 6.0, Paint::Track);
        let mut of: Vec<&Twig> = self.kinds.kids.iter().filter(|k| k.size > 0).collect();
        of.sort_by(|a, b| b.size.cmp(&a.size));
        let used = v.total.saturating_sub(v.free) as f64;
        let sum: f64 = of.iter().map(|k| k.size as f64).sum::<f64>().max(1.0);
        // Never more than what is in use, however parts were counted.
        let k = (used / sum).min(1.0) / whole * p.w;
        let mut x = p.x;
        for t in &of {
            let w = t.size as f64 * k;
            if w < 1.5 {
                continue;
            }
            let act = Act::Kind(t.hue);
            let hot = self.over.as_ref() == Some(&act);
            let c = rect(x, p.y, (w - 1.5).max(1.0), h);
            p.s.fill(c, if w > 14.0 { 4.0 } else { 1.5 }, Paint::Hue(t.hue, if hot || self.over.is_none() || !matches!(self.over, Some(Act::Kind(_))) { 1.0 } else { 0.45 }));
            p.s.spot(rect(x, p.y - 2.0, w, h + 4.0), act, format!("{}, {}", t.name, size(t.size)), Role::Link, true);
            x += w;
        }
        p.y += h + 9.0;

        // What the colours mean, the largest first, as many as there is room for.
        let l = p.m.line(Font::Small);
        let mut x = p.x;
        for t in of {
            let s = size(t.size);
            let (a, b) = (p.m.wide(&t.name, Font::Small), p.m.wide(&s, Font::SmallFigure));
            let w = 14.0 + a + 6.0 + b;
            if x + w > p.x + p.w {
                continue;
            }
            let act = Act::Kind(t.hue);
            let r = rect(x - 6.0, p.y - 3.0, w + 12.0, l + 6.0);
            if self.over.as_ref() == Some(&act) {
                p.s.fill(r, 6.0, Paint::Card);
            }
            p.s.fill(rect(x, p.y + l / 2.0 - 4.0, 8.0, 8.0), 4.0, Paint::Hue(t.hue, 1.0));
            p.s.line(p.m, x + 14.0, p.y, a + 1.0, &t.name, Font::Small, Paint::First);
            p.s.line(p.m, x + 20.0 + a, p.y, b + 1.0, &s, Font::SmallFigure, Paint::Second);
            p.s.spot(r, act, format!("{}, {s}", t.name), Role::Link, true);
            x += w + 18.0;
        }
        p.y += l + 12.0;
    }

    /// The folders around the one that is shown, and the ways to go through the files.
    fn path(&self, p: &mut Pen) {
        let h = 48.0;
        let all: Vec<(String, Act)> = VIEWS.iter().map(|(v, t)| (t.to_string(), Act::View(*v))).collect();
        let w: f64 = VIEWS.iter().map(|v| p.m.wide(v.1, Font::Medium) + 22.0).sum::<f64>().ceil();
        let on = VIEWS.iter().position(|v| v.0 == self.spot.view).unwrap_or(0);
        let right = p.x + p.w;
        // In a narrow window the way down gets a line of its own.
        let two = p.w - w < 230.0;
        p.s.draws.push(Draw::Choice { r: rect(if two { p.x } else { right - w }, (h - 26.0) / 2.0, w.min(p.w), 26.0), all, on });
        let end = if two { right } else { right - w - 14.0 };
        let mid = if two { h + 11.0 } else { h / 2.0 };
        p.y = if two { h + 30.0 } else { h };
        let ty = mid - p.m.line(Font::Medium) / 2.0;
        let mut x = p.x;
        if !self.search().is_empty() {
            p.s.line(p.m, x, ty, end - x, &format!("Everything called “{}”", self.search()), Font::Strong, Paint::First);
            return;
        }
        let trail = self.trail();
        let need = |v: &[String]| v.iter().map(|n| p.m.wide(n, Font::Medium).min(170.0) + 30.0).sum::<f64>();
        // The last steps count most when there is little room.
        let mut from = 0;
        while from + 1 < trail.len() && x + need(&trail[from..]) + if from > 0 { 34.0 } else { 0.0 } > end {
            from += 1;
        }
        let steps = matches!(self.spot.view, View::Folders | View::Kinds | View::MacOs);
        let spot = |p: &mut Pen, r: Rect, n: usize, says: &str| {
            let act = Act::Up(n);
            if self.over.as_ref() == Some(&act) {
                p.s.fill(r, 7.0, Paint::Card2);
            }
            p.s.spot(r, act, says, Role::Button, true);
        };
        if from > 0 {
            let r = rect(x - 8.0, mid - 13.0, 26.0, 26.0);
            spot(p, r, from - 1, "Up");
            p.s.sign(r, "ellipsis", Paint::Second, 12.0);
            x = r.right() + 2.0;
            p.s.sign(rect(x, mid - 8.0, 10.0, 16.0), "chevron.right", Paint::Third, 9.0);
            x += 20.0;
        }
        for (n, name) in trail.iter().enumerate().skip(from) {
            let here = n + 1 == trail.len();
            let w = p.m.wide(name, if here { Font::Strong } else { Font::Medium }).min(if steps { 170.0 } else { 600.0 }).min((end - x).max(20.0));
            if !here && steps {
                spot(p, rect(x - 8.0, mid - 13.0, w + 16.0, 26.0), n, name);
            }
            p.s.line(p.m, x, ty, w + 1.0, name, if here { Font::Strong } else { Font::Medium }, if here { Paint::First } else { Paint::Second });
            x += w;
            if !here {
                p.s.sign(rect(x + 9.0, mid - 8.0, 10.0, 16.0), "chevron.right", Paint::Third, 9.0);
                x += 30.0;
            }
        }
    }

    // ---- beside the list ------------------------------------------------------------------------------------------------------

    pub fn panel(&self, lines: &[Line], m: &dyn Measure, wide: f64) -> Scene {
        let mut p = Pen::new(m, wide, 18.0);
        p.y = 16.0;
        if self.facts.is_none() {
            return p.end(16.0);
        }
        let ids = self.picked();
        match (self.page, ids) {
            (Page::Files, _) if ids.len() < 2 => self.place(lines, &mut p),
            (_, []) => self.hints(&mut p),
            (_, [_, _, ..]) => self.several(lines, &mut p),
            (Page::Free, [id]) => {
                if let Some(i) = self.item(id) {
                    self.thing(&mut p, i);
                } else if id == crate::desk::SMALL {
                    let of = self.small();
                    let icon = self.icon(&p, "", "sparkles", Hue::Spare);
                    self.title(&mut p, Some(icon), &format!("{} smaller things", of.len()), &size(of.iter().map(|i| gain(i)).sum()));
                    p.text("Spare copies and leftovers, each too small for a line of its own. Choose among them here.", Font::Small, Paint::Second);
                    p.gap(12.0);
                    for i in of {
                        let on = self.chosen.contains(&(i.id.clone(), 0));
                        p.s.draws.push(Draw::Button { r: rect(p.x, p.y, p.w - 62.0, 20.0), text: i.title.clone(), act: Act::Way(i.id.clone(), 0), look: Look::Box(on), on: true });
                        let l = p.m.line(Font::Small);
                        p.s.line_to(p.m, p.x + p.w, p.y + (20.0 - l) / 2.0, &size(gain(i)), Font::SmallFigure, Paint::Second);
                        p.gap(25.0);
                    }
                }
            }
            (Page::Talks, [id]) => {
                if let Some(t) = self.talks().iter().find(|t| t.id == *id) {
                    self.chat(&mut p, t);
                }
            }
            (Page::Apps, [id]) => {
                if let Some(c) = self.found.apps.iter().find(|c| id.strip_prefix("card|") == Some(&c.path)) {
                    self.app(&mut p, c);
                }
            }
            (Page::Past, [id]) => self.record(&mut p, id),
            _ => {}
        }
        p.end(24.0)
    }

    fn title(&self, p: &mut Pen, icon: Option<Draw>, name: &str, sub: &str) {
        if let Some(i) = icon {
            p.s.draws.push(i);
            p.gap(56.0);
        }
        p.text(name, Font::Head, Paint::First);
        p.gap(2.0);
        p.text(sub, Font::Small, Paint::Second);
        p.gap(12.0);
    }
    fn icon(&self, p: &Pen, app: &str, sign: &'static str, hue: Hue) -> Draw {
        Draw::Icon { r: rect(p.x, p.y, 44.0, 44.0), app: app.into(), sign, hue }
    }

    /// What is worth knowing, while nothing is picked.
    fn hints(&self, p: &mut Pen) {
        match self.page {
            Page::Free => {
                if self.notices.is_empty() {
                    p.text("Pick something in the list, and here you read what it is and what happens when it goes.", Font::Small, Paint::Second);
                    return;
                }
                p.text("Worth knowing", Font::Head, Paint::First);
                p.gap(6.0);
                for (n, x) in self.notices.iter().take(5).enumerate() {
                    let tw = p.w - 34.0;
                    let (_, a) = p.m.size(&x.title, Font::Strong, Some(tw));
                    let (_, b) = p.m.size(&x.text, Font::Small, Some(tw));
                    let h = a + b + 18.0;
                    let act = Act::Notice(n);
                    let r = rect(p.x - 8.0, p.y, p.w + 16.0, h);
                    if self.over.as_ref() == Some(&act) {
                        p.s.fill(r, 9.0, Paint::Card);
                    }
                    p.s.draws.push(Draw::Icon { r: rect(p.x, p.y + 10.0, 24.0, 24.0), app: x.app.clone(), sign: x.sign.0, hue: x.sign.1 });
                    p.s.prose(p.m, p.x + 34.0, p.y + 8.0, tw, &x.title, Font::Strong, Paint::First, Align::Left);
                    p.s.prose(p.m, p.x + 34.0, p.y + 9.0 + a, tw, &x.text, Font::Small, Paint::Second, Align::Left);
                    p.s.spot(r, act, format!("{}. {}", x.title, x.text), Role::Button, true);
                    p.y += h + 2.0;
                }
            }
            Page::Talks => {
                p.text("Your talks with AI agents", Font::Head, Paint::First);
                p.gap(6.0);
                p.text("Each one is kept whole, with every file the agent read and made, and that adds up. Most of them you will never open again.", Font::Small, Paint::Second);
                p.gap(10.0);
                p.text("Shrink keeps a conversation in far less room. It opens and goes on as before.", Font::Small, Paint::Second);
                p.gap(10.0);
                p.text("Move to Trash takes it away. You can put it back until you erase it.", Font::Small, Paint::Second);
            }
            Page::Apps => {
                p.text("Pick an app to see what belongs to it. Pick several with Command or Shift, and press Delete to remove them together.", Font::Small, Paint::Second);
            }
            Page::Past => {
                p.text("Nothing you move to the Trash with Egret is gone until you erase it. Command Z brings the last thing back.", Font::Small, Paint::Second);
            }
            Page::Files => {}
        }
    }

    fn thing(&self, p: &mut Pen, i: &Item) {
        let icon = match crate::desk::pic(i) {
            crate::desk::Pic::App(a, s, h) => self.icon(p, &a, s, h),
            crate::desk::Pic::Sign(s, h) => self.icon(p, "", s, h),
            _ => self.icon(p, "", "doc.fill", Hue::Files),
        };
        let mut sub = size(gain(i));
        if i.changed > 0 {
            sub += &format!(", last changed {}", ago(i.changed, self.now));
        }
        self.title(p, Some(icon), &i.title, &sub);
        p.text(&i.what, Font::Body, Paint::First);
        if let Some(o) = &i.open {
            p.gap(8.0);
            p.text(&format!("{o} is open and may be using it. Quit it, and this can go."), Font::Body, Paint::Second);
        }
        match &i.ways[..] {
            [] => {}
            [w] => {
                if !w.gone.is_empty() {
                    let trash = w.jobs.iter().any(|j| j.trashes());
                    p.label(if i.id == "squeeze" { "What it does" } else if trash { "If it goes to the Trash" } else { "If you clean it" });
                    p.text(&w.gone, Font::Small, Paint::First);
                }
            }
            all => {
                p.label("What to do");
                for (n, w) in all.iter().enumerate() {
                    let on = self.chosen.contains(&(i.id.clone(), n));
                    let t = format!("{}, {}", w.name, size(w.frees));
                    p.s.draws.push(Draw::Button { r: rect(p.x, p.y, p.w, 20.0), text: t, act: Act::Way(i.id.clone(), n), look: Look::Box(on), on: i.open.is_none() });
                    p.gap(22.0);
                    p.x += 20.0;
                    p.w -= 20.0;
                    p.text(&w.gone, Font::Small, Paint::Second);
                    p.x -= 20.0;
                    p.w += 20.0;
                    p.gap(8.0);
                }
            }
        }
        if !i.hint.is_empty() {
            p.label(if i.class == Class::Keep || i.ways.is_empty() { "What you can do" } else { "Good to know" });
            p.text(&i.hint, Font::Small, Paint::First);
        }
        let parts: Vec<_> = i.parts.iter().filter(|x| x.size > 0).collect();
        if parts.len() > 1 {
            p.label("What is in it");
            for x in parts.iter().take(8) {
                let act = (!x.path.is_empty() && self.node(&x.path).is_some()).then(|| Act::Files(x.path.clone()));
                p.pair(&x.name, &size(x.size), act, &self.over);
            }
            if parts.len() > 8 {
                p.pair(&format!("{} more", parts.len() - 8), &size(parts[8..].iter().map(|x| x.size).sum()), None, &None);
            }
            p.gap(-4.0);
        }
        let sure = i.why.iter().map(|w| if w.ends_with('.') { w.clone() } else { format!("{w}.") }).collect::<Vec<_>>().join(" ");
        if !sure.is_empty() && (i.sure != Sure::High || i.id == "squeeze") {
            p.label(if i.sure == Sure::High { "How I know" } else { "How sure I am" });
            p.text(&sure, Font::Small, Paint::Second);
        }
        p.gap(16.0);
        let mut b = vec![];
        if let Some((t, a)) = self.door(i) {
            b.push((t, a, Look::Plain));
        }
        if !i.place.is_empty() {
            b.push(plain("Show in Finder", Act::Finder(i.place.clone())));
        }
        p.buttons(&b);
    }

    fn chat(&self, p: &mut Pen, t: &Talk) {
        let icon = self.icon(p, t.maker.app(), "bubble.left.fill", Hue::Ai);
        self.title(p, Some(icon), &t.title, &format!("{}, {}", t.maker.name(), size(t.size)));
        if !t.said.is_empty() && !t.said.starts_with(t.title.trim_end_matches('…')) || t.said.len() > t.title.len() + 20 {
            p.text(&format!("“{}”", t.said), Font::Small, Paint::Second);
            p.gap(12.0);
        }
        if !t.project.is_empty() {
            p.pair("Project", &self.mac.short(&t.project), None, &None);
        }
        p.pair("Began", &day(t.born), None, &None);
        p.pair("Last used", &ago(t.used, self.now), None, &None);
        p.pair("Files", &grouped(t.files), None, &None);
        if t.save > MB {
            p.pair("Could shrink by", &format!("about {}", size(t.save)), None, &None);
        }
        p.gap(6.0);
        if let Some(why) = t.holds() {
            p.text(&why, Font::Small, Paint::Second);
            p.gap(12.0);
        }
        if t.warm(self.now) {
            p.text("Something wrote to it in the last hour, so I leave it alone for now.", Font::Small, Paint::Second);
            p.gap(12.0);
        }
        p.buttons(&[plain("Show in Finder", Act::Finder(t.bits.first().map(|b| b.path.clone()).unwrap_or_default()))]);
    }

    fn app(&self, p: &mut Pen, c: &Card) {
        let icon = self.icon(p, if c.id.is_empty() { &c.path } else { &c.id }, "app.fill", Hue::Apps);
        let used = if self.runs(&c.id) { "open now".to_string() } else { c.used.map_or("not known when it was last opened".into(), |u| format!("last opened {}", ago(u, self.now))) };
        self.title(p, Some(icon), &c.name, &format!("{}, {used}", size(c.total())));
        p.pair("The app", &size(c.app), Some(Act::Files(c.path.clone())), &self.over);
        for q in c.parts.iter().take(9) {
            p.pair(&if q.goes { q.name.clone() } else { format!("{} (stays)", q.name) }, &size(q.size), Some(Act::Files(q.path.clone())), &self.over);
        }
        if c.parts.len() > 9 {
            p.pair(&format!("{} more", c.parts.len() - 9), &size(c.parts[9..].iter().map(|q| q.size).sum()), None, &None);
        }
        p.gap(6.0);
        if let Some(s) = &c.stuck {
            p.text(s, Font::Small, Paint::Second);
            p.gap(12.0);
        } else if c.parts.iter().any(|q| !q.goes) {
            p.text("Another app, or a second copy of this one, may need what stays.", Font::Small, Paint::Second);
            p.gap(12.0);
        }
        p.buttons(&[plain("Show in Finder", Act::Finder(c.path.clone()))]);
    }

    fn record(&self, p: &mut Pen, id: &str) {
        let Some(n) = id.strip_prefix("past|").and_then(|n| n.parse::<usize>().ok()) else { return };
        let Some(o) = self.past.get(n) else { return };
        self.title(p, None, &size(went(o)), &format!("{}, {}", day(o.when), ago(o.when, self.now)));
        let kept = self.kept.get(n).map_or(&[][..], |k| k);
        for d in o.done.iter().filter(|d| !d.nothing()).take(20) {
            let s = d.erased.bytes + d.squeezed.1 + d.moved.iter().map(|m| m.size).sum::<u64>();
            p.pair(d.title.trim_matches(['“', '”']), &if s > 0 { size(s) } else { "done".into() }, None, &None);
        }
        let left: Vec<String> = clean::told(o).2;
        if !left.is_empty() {
            p.label("What stayed");
            for l in left.iter().take(4) {
                p.text(l, Font::Small, Paint::Second);
                p.gap(5.0);
            }
        }
        p.gap(12.0);
        if !kept.is_empty() {
            p.text("It takes room as long as it lies in the Trash.", Font::Small, Paint::Second);
            p.gap(12.0);
            p.buttons(&[plain("Put Back", Act::PutBack(n)), ("Erase for Good…".into(), Act::Erase(Some(n)), Look::Danger)]);
        }
    }

    fn several(&self, lines: &[Line], p: &mut Pen) {
        let ids = self.picked();
        let of: Vec<_> = lines.iter().filter(|l| ids.contains(&l.id)).collect();
        let sum = match self.page {
            Page::Free => of.iter().filter_map(|l| self.item(&l.id)).map(gain).sum::<u64>() + if of.iter().any(|l| l.id == crate::desk::SMALL) { self.small().iter().map(|i| gain(i)).sum() } else { 0 },
            Page::Past => of.iter().filter_map(|l| l.id.strip_prefix("past|")?.parse::<usize>().ok()).filter_map(|n| self.past.get(n)).map(went).sum(),
            _ => self.weight(),
        };
        self.title(p, None, &count(of.len() as u64, "thing"), &format!("{} together", size(sum)));
        for l in of.iter().take(16) {
            p.pair(&l.name, &l.size, None, &None);
        }
        if of.len() > 16 {
            p.pair(&format!("{} more", of.len() - 16), "", None, &None);
        }
        let kept = self.trash_steps().1;
        if !kept.is_empty() {
            p.label("What would stay");
            p.text(&if kept.len() == 1 { format!("“{}”. {}", kept[0].0, kept[0].1) } else { format!("{}, such as “{}”. {}", count(kept.len() as u64, "thing"), kept[0].0, kept[0].1) }, Font::Small, Paint::Second);
        }
    }

    /// A folder as a ring, or a file, with what is known about it.
    fn place(&self, lines: &[Line], p: &mut Pen) {
        let folder = self.folder();
        let mut at = String::new();
        if let Some((q, n)) = &folder {
            let t = tree::folder(n, q, &self.mac, self.now, 3);
            let r = p.w / 2.0;
            self.ring(p, &t, r);
            p.gap(2.0 * r + 14.0);
            at = q.clone();
        }
        let picked = self.picked().first().cloned();
        if folder.is_none() {
            let line = picked.as_ref().and_then(|id| lines.iter().find(|l| l.id == *id));
            match (line, self.spot.view) {
                (Some(l), _) if l.id != "rest" => {
                    let icon = match &l.pic {
                        crate::desk::Pic::File(f) => self.icon(p, f, "doc.fill", l.hue),
                        crate::desk::Pic::App(a, s, h) => self.icon(p, a, s, *h),
                        crate::desk::Pic::Sign(s, h) => self.icon(p, "", s, *h),
                        crate::desk::Pic::None => self.icon(p, "", "doc.fill", l.hue),
                    };
                    self.title(p, Some(icon), &l.name, &if l.when.is_empty() { l.size.clone() } else { format!("{}, last changed {}", l.size, l.when.to_lowercase()) });
                    at = l.place.clone();
                }
                (Some(_), _) => p.text("Everything in this folder that is too small to list. Egret adds it up and leaves it alone.", Font::Small, Paint::Second),
                (None, View::MacOs) => {
                    p.text("As System Settings counts", Font::Head, Paint::First);
                    p.gap(6.0);
                    p.text("What macOS calls Documents is everything in your home folder outside the Library, hidden folders of tools too. That is why emulators, AI chats and downloads show up there.", Font::Small, Paint::Second);
                    p.gap(10.0);
                    p.text("macOS doesn't say exactly how it sorts. This is my best reading of it.", Font::Small, Paint::Third);
                }
                (None, View::Kinds) => {
                    p.text("By what it is", Font::Head, Paint::First);
                    p.gap(6.0);
                    p.text("The whole disk sorted by what things are for, wherever they lie. Open a kind to see what is in it.", Font::Small, Paint::Second);
                }
                _ => p.text("Pick a file to see more about it. The space bar shows what is in it, Delete moves it to the Trash.", Font::Small, Paint::Second),
            }
        } else if let Some(n) = self.node(&at) {
            let name = if at == "/" { "This disk".to_string() } else { crate::place::last(&at).trim_end_matches(".app").into() };
            p.text(&name, Font::Head, Paint::First);
            p.gap(2.0);
            p.text(&format!("{}, last changed {}", count(n.files, "file"), ago(n.changed, self.now)), Font::Small, Paint::Second);
            p.gap(12.0);
        }
        if at.is_empty() || at == "/" {
            return;
        }
        if let Some((t, what)) = self.about(&at) {
            p.text(&t, Font::Strong, Paint::First);
            p.gap(2.0);
            p.text(&what, Font::Small, Paint::Second);
            p.gap(12.0);
        } else if let Some(w) = self.node(&at).filter(|n| n.kind == Kind::Dir).map(|n| n.work()).filter(|w| w.any() > 0) {
            p.text(&if w.such_as.is_empty() { "Projects with a history of their own lie in it.".into() } else { format!("It holds files that look like your own work, such as {}.", w.such_as) }, Font::Small, Paint::Second);
            p.gap(12.0);
        }
        p.text(&if at == self.mac.home { at.clone() } else { self.mac.short(&at) }, Font::Small, Paint::Third);
        p.gap(14.0);
        p.buttons(&[plain("Show in Finder", Act::Finder(at))]);
    }

    fn ring(&self, p: &mut Pen, t: &Twig, r: f64) {
        let rings = ring::rings(r, 3);
        let all = pieces(t, t.size.max(1), &rings);
        let (cx, cy) = (p.x + r, p.y + r);
        let over = match &self.over {
            Some(Act::Piece(w)) => Some(w.clone()),
            _ => None,
        };
        for q in &all {
            let (a, b) = rings[q.level];
            let hot = over.as_ref().is_none_or(|w| q.way.starts_with(w) && !q.rest);
            p.s.draws.push(Draw::Shape { at: (cx, cy), segs: outline(a, b, q.from, q.to.min(TAU), 3.5), paint: Paint::Hue(q.hue, q.tone * if hot { 1.0 } else { 0.4 }) });
        }
        // In the middle: what the pointer is over, or the whole.
        let (big, small) = match over.as_ref().and_then(|w| t.at(w)) {
            Some(x) => (size(x.size), x.name.clone()),
            None => (size(t.size), String::new()),
        };
        let hole = rings[0].0 * 2.0 - 14.0;
        let (a, b) = (p.m.line(Font::Mid), p.m.line(Font::Small));
        let y = cy - if small.is_empty() { a } else { a + b } / 2.0;
        p.s.line_mid(p.m, cx, y, hole, &big, Font::Mid, Paint::First);
        if !small.is_empty() {
            p.s.line_mid(p.m, cx, y + a, hole, &small, Font::Small, Paint::Second);
        }
        p.s.ring = Some((cx, cy, rings, all));
    }

    // ---- the bar at the bottom ----------------------------------------------------------------------------------------------------

    /// What the bar says and offers. None: there is no bar.
    pub fn bar(&self, lines: &[Line], m: &dyn Measure, wide: f64) -> Option<Scene> {
        let mut b: Vec<(String, Act, Look)> = vec![];
        let (text, more, share);
        if let Some(Busy::Working(part, bytes, what)) = &self.busy {
            text = if what.is_empty() { "Working".into() } else { what.trim_matches(['“', '”']).to_string() };
            more = if *bytes > 0 { format!("{} so far", size(*bytes)) } else { String::new() };
            share = Some(*part);
            b.push(plain("Stop", Act::Stop));
        } else if let Some(t) = &self.toast {
            text = t.text.clone();
            more = t.more.clone();
            share = None;
            if t.undo.is_some() {
                b.push(("Undo".into(), Act::Undo, Look::Plain));
            }
            match t.erase {
                Some(n) => b.push(("Erase Now…".into(), Act::Erase(Some(n)), Look::Plain)),
                None => b.push(plain("Done", Act::Fine)),
            }
        } else if self.page == Page::Free {
            let s = self.clean_steps();
            if s.is_empty() {
                return None;
            }
            let sum: u64 = s.iter().map(|s| s.way.frees).sum();
            let trash: u64 = s.iter().filter(|s| s.trashes()).map(|s| s.way.frees).sum();
            text = format!("{} selected", count(s.len() as u64, "thing"));
            more = if trash == sum { "Goes to the Trash, so it can come back".into() } else if trash > 0 { format!("{} of it goes to the Trash", size(trash)) } else { said(&s) };
            share = None;
            b.push(plain("Deselect All", Act::ChooseNone));
            b.push((format!("{} {}", if s.iter().all(|s| s.way.name == "Shrink") { "Shrink, save" } else { "Clean" }, size(sum)), Act::Clean, Look::Main));
        } else {
            let n = self.picked().iter().filter(|p| *p != "rest" && (self.page != Page::Files || p.starts_with('/'))).count();
            if n == 0 || self.page == Page::Past {
                return None;
            }
            let (s, kept) = self.trash_steps();
            text = if n == 1 { lines.iter().find(|l| self.picked().contains(&l.id)).map(|l| l.name.clone()).unwrap_or_default() } else { format!("{} selected", count(n as u64, if self.page == Page::Talks { "conversation" } else if self.page == Page::Apps { "app" } else { "thing" })) };
            more = if s.is_empty() { kept.first().map_or(String::new(), |k| first(&k.1)) } else if self.page == Page::Apps { format!("{}, with their files", size(self.weight())).replace("their", if n == 1 { "its" } else { "their" }) } else { size(self.weight()) };
            share = None;
            if self.page == Page::Files {
                b.push(plain("Quick Look", Act::Quick));
            }
            let sq: u64 = self.squeeze_steps().iter().map(|s| s.way.frees).sum();
            if sq > 5 * MB {
                b.push((format!("Shrink, save {}", size(sq)), Act::Squeeze, Look::Plain));
            }
            if !s.is_empty() {
                b.push((if self.page == Page::Apps { "Remove" } else { "Move to Trash" }.into(), Act::Trash, Look::Main));
            }
            if b.is_empty() {
                return None;
            }
        }
        let h = size_of::BAR;
        let mut p = Pen::new(m, wide, 22.0);
        let mut right = p.x + p.w + 6.0;
        for (t, act, look) in b.iter().rev() {
            let w = p.wide(t) + if *look == Look::Main { 6.0 } else { 0.0 };
            right -= w;
            p.s.draws.push(Draw::Button { r: rect(right, (h - 32.0) / 2.0, w, 32.0), text: t.clone(), act: act.clone(), look: *look, on: true });
            right -= 8.0;
        }
        let room = right - p.x - 12.0;
        let (a, c) = (p.m.line(Font::Strong), p.m.line(Font::Small));
        let two = !more.is_empty() || share.is_some();
        let y = (h - if two { a + c + 1.0 } else { a }) / 2.0;
        p.s.line(p.m, p.x, y, room, &text, Font::Strong, Paint::First);
        if let Some(k) = share {
            let (y, w) = (y + a + 6.0, (room - 110.0).clamp(60.0, 260.0));
            p.s.fill(rect(p.x, y, w, 5.0), 2.5, Paint::Track);
            p.s.fill(rect(p.x, y, (w * k.clamp(0.0, 1.0)).max(5.0), 5.0), 2.5, Paint::Accent);
            p.s.line(p.m, p.x + w + 10.0, y - 5.5, 110.0, &more, Font::SmallFigure, Paint::Second);
        } else if two {
            p.s.line(p.m, p.x, y + a + 1.0, room, &more, Font::Small, Paint::Second);
        }
        p.s.high = h;
        Some(p.s)
    }

    /// Words under the window's title.
    pub fn status(&self) -> String {
        match (&self.busy, &self.facts) {
            (Some(Busy::Looking(..)), Some(f)) => format!("{} free, looking again", size(f.volume.free)),
            (_, Some(f)) => format!("{} free", size(f.volume.free)),
            _ => String::new(),
        }
    }

    // ---- before there is anything to show ----------------------------------------------------------------------------------------------

    /// Fills the window. `hello`: macOS keeps most folders closed, and the person has not said that this is fine.
    pub fn cover(&self, m: &dyn Measure, wide: f64, high: f64, hello: bool) -> Option<Scene> {
        if self.facts.is_some() || self.page == Page::Past && !hello {
            return None;
        }
        let mut p = Pen::new(m, wide, 40.0);
        let cx = wide / 2.0;
        let w = p.w.min(440.0);
        let mid = |p: &mut Pen, t: &str, f: Font, c: Paint| {
            p.y += p.s.prose(p.m, cx - w / 2.0, p.y, w, t, f, c, Align::Middle);
        };
        p.s.high = high;
        let icon = |p: &mut Pen| {
            p.s.draws.push(Draw::Icon { r: rect(cx - 44.0, p.y, 88.0, 88.0), app: "app.egret.personal".into(), sign: "leaf.fill", hue: Hue::Apps });
            p.y += 104.0;
        };
        if hello {
            p.y = ((high - 340.0) / 2.0).max(16.0);
            icon(&mut p);
            mid(&mut p, "Let Egret see the whole disk", Font::Mid, Paint::First);
            p.gap(8.0);
            mid(&mut p, "macOS hides most folders from apps, and that is where the room goes. Turn on Egret under Full Disk Access, and let macOS reopen it. It sends nothing anywhere.", Font::Body, Paint::Second);
            p.gap(24.0);
            let (a, b) = ("Open System Settings", "Go On Without");
            let (wa, wb) = (p.wide(a) + 10.0, p.wide(b));
            let x = cx - (wa + wb + 10.0) / 2.0;
            p.s.draws.push(Draw::Button { r: rect(x, p.y, wb, 32.0), text: b.into(), act: Act::Partly, look: Look::Plain, on: true });
            p.s.draws.push(Draw::Button { r: rect(x + wb + 10.0, p.y, wa, 32.0), text: a.into(), act: Act::Access, look: Look::Main, on: true });
            return Some(p.s);
        }
        let (part, bytes, files) = match &self.busy {
            Some(Busy::Looking(a, b, c)) => (*a, *b, *c),
            _ => {
                p.y = ((high - 240.0) / 2.0).max(16.0);
                icon(&mut p);
                mid(&mut p, "I haven't looked at this disk yet", Font::Mid, Paint::First);
                p.gap(20.0);
                let w = p.wide("Look Now") + 10.0;
                p.s.draws.push(Draw::Button { r: rect(cx - w / 2.0, p.y, w, 32.0), text: "Look Now".into(), act: Act::Again, look: Look::Main, on: true });
                return Some(p.s);
            }
        };
        p.y = ((high - 220.0) / 2.0).max(16.0);
        icon(&mut p);
        mid(&mut p, "Looking through your disk", Font::Mid, Paint::First);
        p.gap(18.0);
        let bw = w.min(320.0);
        p.s.fill(rect(cx - bw / 2.0, p.y, bw, 6.0), 3.0, Paint::Track);
        p.s.fill(rect(cx - bw / 2.0, p.y, (bw * part.clamp(0.0, 1.0)).max(6.0), 6.0), 3.0, Paint::Accent);
        p.gap(16.0);
        mid(&mut p, &if files > 0 { format!("{} in {} files", size(bytes), grouped(files)) } else { "A few seconds the first time. Later it opens at once.".into() }, Font::Small, Paint::Second);
        Some(p.s)
    }
}

/// What nothing brings back is said, and otherwise that it comes back.
fn said(s: &[Step]) -> String {
    if s.iter().all(|s| s.way.name == "Shrink") {
        "Nothing is removed".into()
    } else if s.iter().any(Step::for_good) {
        "Part of it can't be undone".into()
    } else {
        cap("it comes back by itself when it's needed")
    }
}
