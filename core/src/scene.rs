//! What a page shows, as plain shapes and words in places. The Mac side draws it with macOS's own type and
//! colours; the tests draw the same thing without a Mac, so that every page can be looked at before it is used.
use crate::ring::{hit, Piece, Rings, Seg};
use crate::tree::Hue;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

pub fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect { x, y, w, h }
}

impl Rect {
    pub fn has(&self, x: f64, y: f64) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
    pub fn right(&self) -> f64 {
        self.x + self.w
    }
    pub fn end(&self) -> f64 {
        self.y + self.h
    }
    pub fn mid(&self) -> (f64, f64) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
    pub fn meets(&self, o: &Rect) -> bool {
        self.x < o.right() && o.x < self.right() && self.y < o.end() && o.y < self.end()
    }
}

/// The few sizes of type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Font {
    Hero,
    Big,
    Mid,
    Head,
    Strong,
    Medium,
    Body,
    Small,
    SmallMedium,
    Tiny,
    /// Figures of the same width each.
    Figure,
    SmallFigure,
}

impl Font {
    /// Size, weight from 400 to 700, figures of one width.
    pub fn spec(self) -> (f64, u16, bool) {
        match self {
            Font::Hero => (46.0, 700, false),
            Font::Big => (34.0, 700, false),
            Font::Mid => (22.0, 700, false),
            Font::Head => (15.0, 600, false),
            Font::Strong => (13.0, 600, false),
            Font::Medium => (13.0, 500, false),
            Font::Body => (13.0, 400, false),
            Font::Small => (12.0, 400, false),
            Font::SmallMedium => (12.0, 500, false),
            Font::Tiny => (11.0, 600, false),
            Font::Figure => (15.0, 600, true),
            Font::SmallFigure => (12.0, 500, true),
        }
    }
}

pub trait Measure {
    /// Width and height of a text. `within`: how wide it may get before it goes on in the next line.
    fn size(&self, t: &str, f: Font, within: Option<f64>) -> (f64, f64);
    fn wide(&self, t: &str, f: Font) -> f64 {
        self.size(t, f, None).0
    }
    fn line(&self, f: Font) -> f64 {
        self.size("Xg", f, None).1
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Paint {
    First,
    Second,
    Third,
    /// White, this strong.
    White(f64),
    Accent,
    Red,
    Card,
    Card2,
    /// Behind what the pointer is over.
    Hover,
    Track,
    Line,
    /// The window's own ground.
    Page,
    Hue(Hue, f64),
}

/// Red, green, blue and strength, for what is Egret's own colour. The words' colours are macOS's.
pub fn rgba(p: Paint, dark: bool) -> [f64; 4] {
    let hex = |h: u32, a: f64| [(h >> 16 & 255) as f64 / 255.0, (h >> 8 & 255) as f64 / 255.0, (h & 255) as f64 / 255.0, a];
    let ink = |d: f64, l: f64| if dark { [1.0, 1.0, 1.0, d] } else { [0.0, 0.0, 0.0, l] };
    match p {
        Paint::First => ink(0.92, 0.86),
        Paint::Second => ink(0.60, 0.56),
        Paint::Third => ink(0.38, 0.36),
        Paint::White(a) => [1.0, 1.0, 1.0, a],
        Paint::Accent => hex(if dark { 0x14a5b0 } else { 0x0a8f9c }, 1.0),
        Paint::Red => hex(if dark { 0xff5c50 } else { 0xd9352a }, 1.0),
        Paint::Card => ink(0.055, 0.035),
        Paint::Card2 => ink(0.10, 0.065),
        Paint::Hover => ink(0.035, 0.022),
        Paint::Track => ink(0.075, 0.06),
        Paint::Line => ink(0.09, 0.085),
        Paint::Page => hex(if dark { 0x1b1c1e } else { 0xfbfbfc }, 1.0),
        Paint::Hue(h, a) => {
            let (d, l) = match h {
                Hue::Apps => (0x14a5b0, 0x0a8f9c),
                Hue::Developer => (0xe76624, 0xf47230),
                Hue::Ai => (0x9887ef, 0x6a4ce2),
                Hue::Spare => (0xd28e05, 0xf2a600),
                Hue::Data => (0x338ced, 0x257de0),
                Hue::Machines => (0xe24d8b, 0xee7fac),
                Hue::Files => (0x0aac23, 0x008a17),
                Hue::Mac => (0x7d858e, 0x98a1aa),
                Hue::Hidden => (0x4d5359, 0xc3c9cf),
            };
            hex(if dark { d } else { l }, a)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Middle,
    Right,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Draw {
    Fill { r: Rect, round: f64, paint: Paint },
    /// An outline of this width, inside the edge.
    Edge { r: Rect, round: f64, paint: Paint, wide: f64 },
    Shape { at: (f64, f64), segs: Vec<Seg>, paint: Paint },
    /// Only so many lines; what is more ends in “…”.
    Text { r: Rect, text: String, font: Font, paint: Paint, align: Align, lines: usize },
    /// An app's own icon, or else a tile with a symbol.
    Icon { r: Rect, app: String, sign: &'static str, hue: Hue },
    Sign { r: Rect, name: &'static str, paint: Paint, points: f64 },
    /// Everything after it is this strong, until the next.
    Faint(f64),
    Button { r: Rect, text: String, act: Act, look: Look, on: bool },
    /// A row of choices of which one is on.
    Choice { r: Rect, all: Vec<(String, Act)>, on: usize },
}

/// Everything that can be pressed.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Page(Page),
    /// Chooses an item for cleaning, or not. The number is the way.
    Way(String, usize),
    /// Shows this item in the list.
    Item(String),
    Notice(usize),
    /// Cleans what is chosen.
    Clean,
    ChooseNone,
    /// Moves what is picked to the Trash.
    Trash,
    /// Keeps the picked conversations in less room.
    Squeeze,
    SqueezeAll,
    /// Picks the conversations older than so many days.
    Older(i64),
    /// Takes the last step back.
    Undo,
    PutBack(usize),
    /// Erases for good what one clean-up put in the Trash, or all of them.
    Erase(Option<usize>),
    /// A step is undone or erased no more: the words about it go.
    Fine,
    Quit(String),
    Open(String),
    Settings(&'static str),
    Finder(String),
    /// Shows a place on the Files page.
    Files(String),
    Quick,
    View(View),
    /// To one of the folders around this one.
    Up(usize),
    Back,
    Forward,
    /// Into a line of the list.
    Dive(String),
    /// Into a piece of the ring.
    Piece(Vec<usize>),
    Kind(Hue),
    Stop,
    Again,
    Access,
    Partly,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Page {
    #[default]
    Free,
    Talks,
    Files,
    Apps,
    Past,
}

pub const PAGES: [(Page, &str, &str); 5] = [(Page::Free, "Free Up Space", "sparkles"), (Page::Talks, "AI Chats", "bubble.left.and.bubble.right"), (Page::Files, "Files", "folder"), (Page::Apps, "Apps", "square.grid.2x2"), (Page::Past, "Removed", "clock.arrow.circlepath")];

/// The ways to go through the files.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View {
    #[default]
    Folders,
    Largest,
    Old,
    Kinds,
    MacOs,
}
pub const VIEWS: [(View, &str); 5] = [(View::Folders, "Folders"), (View::Largest, "Largest"), (View::Old, "Untouched"), (View::Kinds, "Kinds"), (View::MacOs, "As macOS Counts")];

/// How a button looks. The Mac side puts macOS's own button there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Plain,
    /// The one thing to do here.
    Main,
    Danger,
    /// A box to tick.
    Box(bool),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Button,
    Link,
    Row,
    Check(bool),
}

/// A place that can be pressed, and how it is called for people who hear the screen.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub r: Rect,
    pub act: Act,
    pub says: String,
    pub role: Role,
    pub on: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Scene {
    pub wide: f64,
    pub high: f64,
    pub draws: Vec<Draw>,
    pub spots: Vec<Spot>,
    pub ring: Option<(f64, f64, Rings, Vec<Piece>)>,
    /// What a line that was asked for lies at, to bring it into view.
    pub mark: Option<Rect>,
}

impl Scene {
    pub fn fill(&mut self, r: Rect, round: f64, paint: Paint) {
        self.draws.push(Draw::Fill { r, round, paint });
    }
    pub fn edge(&mut self, r: Rect, round: f64, paint: Paint, wide: f64) {
        self.draws.push(Draw::Edge { r, round, paint, wide });
    }
    pub fn sign(&mut self, r: Rect, name: &'static str, paint: Paint, points: f64) {
        self.draws.push(Draw::Sign { r, name, paint, points });
    }
    /// One line of text, cut to `w`. Tells how wide it is.
    pub fn line(&mut self, m: &dyn Measure, x: f64, y: f64, w: f64, t: &str, font: Font, paint: Paint) -> f64 {
        let (tw, th) = m.size(t, font, None);
        self.draws.push(Draw::Text { r: rect(x, y, w, th), text: t.into(), font, paint, align: Align::Left, lines: 1 });
        tw.min(w)
    }
    /// One line that ends at `x`. Tells how wide it is.
    pub fn line_to(&mut self, m: &dyn Measure, x: f64, y: f64, t: &str, font: Font, paint: Paint) -> f64 {
        let (tw, th) = m.size(t, font, None);
        self.draws.push(Draw::Text { r: rect(x - tw, y, tw, th), text: t.into(), font, paint, align: Align::Right, lines: 1 });
        tw
    }
    pub fn line_mid(&mut self, m: &dyn Measure, x: f64, y: f64, w: f64, t: &str, font: Font, paint: Paint) {
        let th = m.line(font);
        self.draws.push(Draw::Text { r: rect(x - w / 2.0, y, w, th), text: t.into(), font, paint, align: Align::Middle, lines: 1 });
    }
    /// Text over as many lines as it needs. Tells how high it is.
    #[allow(clippy::too_many_arguments)]
    pub fn prose(&mut self, m: &dyn Measure, x: f64, y: f64, w: f64, t: &str, font: Font, paint: Paint, align: Align) -> f64 {
        let (_, h) = m.size(t, font, Some(w));
        self.draws.push(Draw::Text { r: rect(x, y, w, h), text: t.into(), font, paint, align, lines: 0 });
        h
    }
    pub fn spot(&mut self, r: Rect, act: Act, says: impl Into<String>, role: Role, on: bool) {
        self.spots.push(Spot { r, act, says: says.into(), role, on });
    }
    /// What lies under the pointer. What was put there last is on top.
    pub fn under(&self, x: f64, y: f64) -> Option<Act> {
        if let Some(s) = self.spots.iter().rev().find(|s| s.r.has(x, y)) {
            return s.on.then(|| s.act.clone());
        }
        let (cx, cy, rings, pieces) = self.ring.as_ref()?;
        let p = &pieces[hit(pieces, rings, x - cx, y - cy)?];
        (!p.way.is_empty()).then(|| Act::Piece(p.way.clone()))
    }
    /// Puts another scene into this one.
    pub fn add(&mut self, o: Scene, dx: f64, dy: f64) {
        let mv = |r: Rect| rect(r.x + dx, r.y + dy, r.w, r.h);
        for d in o.draws {
            self.draws.push(match d {
                Draw::Fill { r, round, paint } => Draw::Fill { r: mv(r), round, paint },
                Draw::Edge { r, round, paint, wide } => Draw::Edge { r: mv(r), round, paint, wide },
                Draw::Shape { at, segs, paint } => Draw::Shape { at: (at.0 + dx, at.1 + dy), segs, paint },
                Draw::Text { r, text, font, paint, align, lines } => Draw::Text { r: mv(r), text, font, paint, align, lines },
                Draw::Icon { r, app, sign, hue } => Draw::Icon { r: mv(r), app, sign, hue },
                Draw::Sign { r, name, paint, points } => Draw::Sign { r: mv(r), name, paint, points },
                Draw::Faint(a) => Draw::Faint(a),
                Draw::Button { r, text, act, look, on } => Draw::Button { r: mv(r), text, act, look, on },
                Draw::Choice { r, all, on } => Draw::Choice { r: mv(r), all, on },
            });
        }
        self.spots.extend(o.spots.into_iter().map(|s| Spot { r: mv(s.r), ..s }));
        if let Some((x, y, r, p)) = o.ring {
            self.ring = Some((x + dx, y + dy, r, p));
        }
        if let Some(r) = o.mark {
            self.mark = Some(mv(r));
        }
    }
}
