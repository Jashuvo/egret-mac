//! Draws a scene with macOS's own type, symbols and app icons, and tells what is pressed on it. It also speaks:
//! every word and every button on it can be heard with VoiceOver.
use crate::kit::*;
use crate::util::guard;
use egret_core::ring::Seg;
use egret_core::scene::{rgba, Act, Align, Draw, Font, Look, Measure, Paint, Rect, Role, Scene};
use egret_core::tree::Hue;
use objc2::rc::{Retained, Weak};
use objc2::runtime::{AnyObject, NSObjectProtocol};
use objc2::{define_class, msg_send, AllocAnyThread, DefinedClass, MainThreadOnly, Message};
use objc2_app_kit::*;
use objc2_foundation::*;
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;

// ---- type ---------------------------------------------------------------------------------------------------------

/// Text to be drawn: its words, how they look, the colour and where the lines begin.
type Inked = (String, Font, [u8; 4], u8, bool);

thread_local! {
    static SIZES: RefCell<HashMap<(String, Font, i32), (f64, f64)>> = RefCell::default();
    static FONTS: RefCell<HashMap<Font, Retained<NSFont>>> = RefCell::default();
    static TEXTS: RefCell<HashMap<Inked, Retained<NSAttributedString>>> = RefCell::default();
    static SIGNS: RefCell<HashMap<(String, i32, [u8; 4]), Retained<NSImage>>> = RefCell::default();
}

fn type_of(f: Font) -> Retained<NSFont> {
    FONTS.with(|c| {
        c.borrow_mut()
            .entry(f)
            .or_insert_with(|| {
                let (z, w, digits) = f.spec();
                let w = unsafe {
                    match w {
                        700 => NSFontWeightBold,
                        600 => NSFontWeightSemibold,
                        500 => NSFontWeightMedium,
                        _ => NSFontWeightRegular,
                    }
                };
                if digits { NSFont::monospacedDigitSystemFontOfSize_weight(z, w) } else { NSFont::systemFontOfSize_weight(z, w) }
            })
            .clone()
    })
}

/// Words with their font, colour and paragraph. The names of the three are plain texts that never changed.
fn words(t: &str, f: Font, c: Option<[u8; 4]>, align: Align, one: bool) -> Retained<NSAttributedString> {
    let p = NSMutableParagraphStyle::new();
    p.setAlignment(match align {
        Align::Left => NSTextAlignment::Left,
        Align::Middle => NSTextAlignment::Center,
        Align::Right => NSTextAlignment::Right,
    });
    p.setLineBreakMode(if one { NSLineBreakMode::ByTruncatingTail } else { NSLineBreakMode::ByWordWrapping });
    let font = type_of(f);
    let color = c.map(colour_of);
    let mut keys = vec![s("NSFont"), s("NSParagraphStyle")];
    let mut vals: Vec<&AnyObject> = vec![&font, &p];
    if let Some(c) = &color {
        keys.push(s("NSColor"));
        vals.push(c);
    }
    let keys: Vec<&NSString> = keys.iter().map(|k| &**k).collect();
    let d = NSDictionary::from_slices(&keys, &vals);
    unsafe { NSAttributedString::initWithString_attributes(NSAttributedString::alloc(), &s(t), Some(&d)) }
}

/// Measures with macOS's own type.
pub struct Apple;

impl Measure for Apple {
    fn size(&self, t: &str, f: Font, within: Option<f64>) -> (f64, f64) {
        let key = (t.to_string(), f, within.map_or(-1, |w| (w * 2.0) as i32));
        if let Some(z) = SIZES.with(|c| c.borrow().get(&key).copied()) {
            return z;
        }
        let a = words(t, f, None, Align::Left, false);
        let r = a.boundingRectWithSize_options_context(size(within.unwrap_or(100_000.0), 100_000.0), NSStringDrawingOptions::UsesLineFragmentOrigin, None);
        // A hair wider, so that a rounded number never cuts the last letter off.
        let z = (r.size.width.ceil() + 1.0, r.size.height.ceil());
        SIZES.with(|c| {
            let mut c = c.borrow_mut();
            if c.len() > 4000 {
                c.clear();
            }
            c.insert(key, z);
        });
        z
    }
}

fn bytes(p: Paint, dark: bool, k: f64) -> [u8; 4] {
    let mut c = rgba(p, dark);
    // For people who asked macOS for stronger colours.
    if strong() {
        match p {
            Paint::Second => c[3] = 0.85,
            Paint::Third | Paint::Line => c[3] = 0.6,
            Paint::Card | Paint::Card2 | Paint::Track => c[3] = (c[3] * 2.0).min(0.3),
            _ => {}
        }
    }
    c[3] *= k;
    c.map(|x| (x * 255.0).round() as u8)
}
fn colour_of(c: [u8; 4]) -> Retained<NSColor> {
    let c = c.map(|x| x as f64 / 255.0);
    NSColor::colorWithSRGBRed_green_blue_alpha(c[0], c[1], c[2], c[3])
}
fn strong() -> bool {
    NSWorkspace::sharedWorkspace().accessibilityDisplayShouldIncreaseContrast()
}
/// Whether this view is shown in the dark look.
pub fn dark(v: &NSView) -> bool {
    v.effectiveAppearance().name().to_string().contains("Dark")
}

fn sign(name: &str, points: f64, c: [u8; 4]) -> Retained<NSImage> {
    let key = (name.to_string(), (points * 4.0) as i32, c);
    if let Some(i) = SIGNS.with(|m| m.borrow().get(&key).cloned()) {
        return i;
    }
    let heavy = matches!(name, "checkmark" | "chevron.right" | "ellipsis");
    let size = NSImageSymbolConfiguration::configurationWithPointSize_weight(points, unsafe { if heavy { NSFontWeightBold } else { NSFontWeightSemibold } });
    let tint = NSImageSymbolConfiguration::configurationWithPaletteColors(&NSArray::from_retained_slice(&[colour_of(c)]));
    let i = symbol(name, "");
    let i = i.imageWithSymbolConfiguration(&size.configurationByApplyingConfiguration(&tint)).unwrap_or(i);
    SIGNS.with(|m| {
        let mut m = m.borrow_mut();
        if m.len() > 300 {
            m.clear();
        }
        m.insert(key, i.clone());
    });
    i
}

// ---- drawing ------------------------------------------------------------------------------------------------------

fn ns(r: &Rect) -> NSRect {
    NSRect::new(NSPoint::new(r.x, r.y), size(r.w.max(0.0), r.h.max(0.0)))
}
fn round(r: &Rect, by: f64) -> Retained<NSBezierPath> {
    let by = by.min(r.w / 2.0).min(r.h / 2.0).max(0.0);
    NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(ns(r), by, by)
}
fn put_image(i: &NSImage, r: NSRect, k: f64) {
    unsafe { i.drawInRect_fromRect_operation_fraction_respectFlipped_hints(r, NSRect::ZERO, NSCompositingOperation::SourceOver, k, true, None) };
}
fn put_sign(name: &str, points: f64, c: [u8; 4], mid: (f64, f64)) {
    let i = sign(name, points, c);
    let z = i.size();
    put_image(&i, NSRect::new(NSPoint::new((mid.0 - z.width / 2.0).round(), (mid.1 - z.height / 2.0).round()), z), 1.0);
}

pub fn paint(s: &Scene, dirty: &Rect, dark: bool) {
    let mut k = 1.0;
    for d in &s.draws {
        match d {
            Draw::Faint(a) => k = *a,
            Draw::Fill { r, round: by, paint } if r.meets(dirty) => {
                colour_of(bytes(*paint, dark, k)).set();
                round(r, *by).fill();
            }
            Draw::Edge { r, round: by, paint, wide } if r.meets(dirty) => {
                colour_of(bytes(*paint, dark, k)).set();
                let i = wide / 2.0;
                let p = round(&Rect { x: r.x + i, y: r.y + i, w: r.w - wide, h: r.h - wide }, by - i);
                p.setLineWidth(*wide);
                p.stroke();
            }
            Draw::Shape { at, segs, paint } => {
                let p = NSBezierPath::bezierPath();
                let pt = |x: f64, y: f64| NSPoint::new(x + at.0, y + at.1);
                for q in segs {
                    match q {
                        Seg::Move(x, y) => p.moveToPoint(pt(*x, *y)),
                        Seg::Line(x, y) => p.lineToPoint(pt(*x, *y)),
                        Seg::Curve(c) => p.curveToPoint_controlPoint1_controlPoint2(pt(c[4], c[5]), pt(c[0], c[1]), pt(c[2], c[3])),
                        Seg::Close => p.closePath(),
                    }
                }
                colour_of(bytes(*paint, dark, k)).set();
                p.fill();
            }
            Draw::Text { r, text, font, paint, align, lines } if r.meets(dirty) => {
                let one = *lines == 1;
                let c = bytes(*paint, dark, k);
                let key = (text.clone(), *font, c, *align as u8, one);
                let a = TEXTS.with(|m| {
                    let mut m = m.borrow_mut();
                    if m.len() > 1500 {
                        m.clear();
                    }
                    m.entry(key).or_insert_with(|| words(text, *font, Some(c), *align, one)).clone()
                });
                let mut to = ns(r);
                to.size.height += 2.0;
                a.drawWithRect_options_context(to, NSStringDrawingOptions::UsesLineFragmentOrigin | NSStringDrawingOptions::TruncatesLastVisibleLine, None);
            }
            Draw::Icon { r, app, sign, hue } if r.meets(dirty) => match picture(app, r.w) {
                Some(i) => {
                    // Apple's icons leave a margin around themselves.
                    let m = r.w * 0.11;
                    put_image(&i, ns(&Rect { x: r.x - m, y: r.y - m, w: r.w + 2.0 * m, h: r.h + 2.0 * m }), k);
                }
                None => tile(r, sign, *hue, dark, k),
            },
            Draw::Sign { r, name, paint, points } if r.meets(dirty) => put_sign(name, *points, bytes(*paint, dark, k), r.mid()),
            _ => {}
        }
    }
}

/// The same tile as a picture, for the lists.
pub fn tile_image(name: &'static str, hue: Hue, side: f64) -> Retained<NSImage> {
    kept_image(format!("t{side}{name}{hue:?}"), || {
        let draw = block2::RcBlock::new(move |r: NSRect| {
            guard("a tile", || {
                let dark = NSAppearance::currentDrawingAppearance().name().to_string().contains("Dark");
                tile(&Rect { x: r.origin.x, y: r.origin.y, w: r.size.width, h: r.size.height }, name, hue, dark, 1.0);
            });
            objc2::runtime::Bool::YES
        });
        Some(NSImage::imageWithSize_flipped_drawingHandler(size(side, side), true, &draw))
    })
    .unwrap_or_else(|| symbol(name, ""))
}

/// A coloured tile with a symbol, for what has no icon of its own.
fn tile(r: &Rect, name: &str, hue: Hue, dark: bool, k: f64) {
    let c = rgba(Paint::Hue(hue, 1.0), dark);
    let to = |f: f64| [c[0] * f, c[1] * f, c[2] * f, k].map(|x| (x.min(1.0) * 255.0) as u8);
    if let Some(g) = NSGradient::initWithStartingColor_endingColor(NSGradient::alloc(), &colour_of(to(1.12)), &colour_of(to(0.84))) {
        g.drawInBezierPath_angle(&round(r, r.w * 0.235), 90.0);
    }
    put_sign(name, r.w * 0.44, [255, 255, 255, (k * 255.0) as u8], r.mid());
}

/// An app's icon by its bundle id, or a file's by its place.
fn picture(app: &str, side: f64) -> Option<Retained<NSImage>> {
    if app.is_empty() { None } else if app.starts_with('/') { file_icon(app, side) } else { app_icon(app, side) }
}

// ---- the view -----------------------------------------------------------------------------------------------------

pub struct Does {
    pub act: fn(Act),
    /// The pointer came over something else.
    pub hover: fn(Option<Act>),
}

pub struct Bits {
    scene: RefCell<Scene>,
    does: Option<Does>,
    over: RefCell<Option<Act>>,
    held: RefCell<Option<Act>>,
    area: RefCell<Option<Retained<NSTrackingArea>>>,
    heard: RefCell<Option<Vec<Retained<Said>>>>,
    me: OnceCell<Weak<Canvas>>,
    says: RefCell<String>,
    tracked: Cell<bool>,
    /// macOS's own controls on it, with what they were made from.
    controls: RefCell<Vec<(Draw, Retained<NSView>)>>,
}

define_class!(
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "EgretCanvas"]
    #[ivars = Bits]
    pub struct Canvas;

    unsafe impl NSObjectProtocol for Canvas {}

    impl Canvas {
        /// Text begins at the top.
        #[unsafe(method(isFlipped))]
        fn flipped(&self) -> bool {
            true
        }
        /// What is only looked at lets every press through.
        #[unsafe(method_id(hitTest:))]
        fn hit_test(&self, p: NSPoint) -> Option<Retained<NSView>> {
            let v: Option<Retained<NSView>> = unsafe { msg_send![super(self), hitTest: p] };
            v.filter(|_| self.ivars().does.is_some())
        }
        #[unsafe(method(drawRect:))]
        fn draw(&self, r: NSRect) {
            guard("drawing", || paint(&self.ivars().scene.borrow(), &Rect { x: r.origin.x, y: r.origin.y, w: r.size.width, h: r.size.height }, dark(self)));
        }
        #[unsafe(method(viewDidChangeEffectiveAppearance))]
        fn looks_changed(&self) {
            self.setNeedsDisplay(true);
        }
        #[unsafe(method(updateTrackingAreas))]
        fn areas(&self) {
            let _: () = unsafe { msg_send![super(self), updateTrackingAreas] };
            if self.ivars().does.is_none() || self.ivars().tracked.replace(true) {
                return;
            }
            guard("following the pointer", || {
                let o = NSTrackingAreaOptions::MouseEnteredAndExited | NSTrackingAreaOptions::MouseMoved | NSTrackingAreaOptions::ActiveInActiveApp | NSTrackingAreaOptions::InVisibleRect;
                let t = unsafe { NSTrackingArea::initWithRect_options_owner_userInfo(NSTrackingArea::alloc(), NSRect::ZERO, o, Some(self), None) };
                self.addTrackingArea(&t);
                *self.ivars().area.borrow_mut() = Some(t);
            });
        }
        #[unsafe(method(mouseMoved:))]
        fn moved(&self, e: &NSEvent) {
            guard("the pointer", || self.over(self.at(e)));
        }
        #[unsafe(method(mouseEntered:))]
        fn entered(&self, e: &NSEvent) {
            guard("the pointer", || self.over(self.at(e)));
        }
        #[unsafe(method(mouseExited:))]
        fn left(&self, _e: &NSEvent) {
            guard("the pointer", || self.over(None));
        }
        #[unsafe(method(acceptsFirstMouse:))]
        fn first_mouse(&self, _e: Option<&NSEvent>) -> bool {
            false
        }
        #[unsafe(method(mouseDown:))]
        fn down(&self, e: &NSEvent) {
            guard("a press", || {
                *self.ivars().held.borrow_mut() = self.at(e);
            });
        }
        #[unsafe(method(mouseUp:))]
        fn up(&self, e: &NSEvent) {
            guard("a press", || {
                let held = self.ivars().held.take();
                let Some(d) = &self.ivars().does else { return };
                if let Some(a) = held.filter(|h| self.at(e).as_ref() == Some(h)) {
                    (d.act)(a);
                }
            });
        }
        // For people who hear the screen.
        #[unsafe(method(isAccessibilityElement))]
        fn is_heard(&self) -> bool {
            true
        }
        #[unsafe(method_id(accessibilityRole))]
        fn role(&self) -> Option<Retained<NSString>> {
            Some(s("AXGroup"))
        }
        #[unsafe(method_id(accessibilityLabel))]
        fn label(&self) -> Option<Retained<NSString>> {
            Some(s(&self.ivars().says.borrow()))
        }
        #[unsafe(method_id(accessibilityChildren))]
        fn children(&self) -> Option<Retained<NSArray>> {
            guard("what is heard", || {
                let v = self.heard();
                let mut v: Vec<Retained<AnyObject>> = v.into_iter().map(|e| Retained::into_super(Retained::into_super(Retained::into_super(e)))).collect();
                v.extend(self.subviews().iter().map(|c| Retained::into_super(Retained::into_super(Retained::into_super(c)))));
                NSArray::from_retained_slice(&v)
            })
        }
        #[unsafe(method_id(accessibilityHitTest:))]
        fn heard_at(&self, p: NSPoint) -> Option<Retained<AnyObject>> {
            guard("what is heard", || {
                let w = self.window()?;
                let p = self.convertPoint_fromView(w.convertPointFromScreen(p), None);
                let v = self.heard();
                let e = v.into_iter().rev().find(|e| e.ivars().r.has(p.x, p.y))?;
                Some(Retained::into_super(Retained::into_super(Retained::into_super(e))))
            })
            .flatten()
        }
    }
);

impl Canvas {
    pub fn new(says: &str, does: Option<Does>) -> Retained<Canvas> {
        let bits = Bits { scene: RefCell::default(), does, over: RefCell::default(), held: RefCell::default(), area: RefCell::default(), heard: RefCell::default(), me: OnceCell::new(), says: RefCell::new(says.into()), tracked: Cell::new(false), controls: RefCell::default() };
        let v = Canvas::alloc(mtm()).set_ivars(bits);
        let v: Retained<Canvas> = unsafe { msg_send![super(v), initWithFrame: area(100.0, 100.0)] };
        let _ = v.ivars().me.set(Weak::from_retained(&v));
        v
    }
    fn at(&self, e: &NSEvent) -> Option<Act> {
        let p = self.convertPoint_fromView(e.locationInWindow(), None);
        self.ivars().scene.borrow().under(p.x, p.y)
    }
    fn over(&self, a: Option<Act>) {
        let was = self.ivars().over.replace(a.clone());
        if was != a {
            if let Some(d) = &self.ivars().does {
                (d.hover)(a);
            }
        }
    }
    /// Shows this from now on. Only the parts that changed are drawn again.
    pub fn show(&self, s: Scene, says: &str) {
        let b = self.ivars();
        let (part, moved) = {
            let old = b.scene.borrow();
            (difference(&old, &s), old.spots != s.spots)
        };
        let own: Vec<Draw> = s.draws.iter().filter(|d| matches!(d, Draw::Button { .. } | Draw::Choice { .. })).cloned().collect();
        *b.scene.borrow_mut() = s;
        self.place(own);
        if moved || *b.says.borrow() != says {
            b.heard.take();
            *b.says.borrow_mut() = says.into();
        }
        match part {
            None => {}
            Some(Some(r)) => self.setNeedsDisplayInRect(ns(&r)),
            Some(None) => self.setNeedsDisplay(true),
        }
    }
    /// Puts macOS's own controls where the scene wants them. One that only moved or changed its words is kept, so that
    /// it can finish what it is doing.
    fn place(&self, want: Vec<Draw>) {
        let Some(does) = &self.ivars().does else { return };
        let mut old = self.ivars().controls.take();
        let mut new = vec![];
        for (n, d) in want.into_iter().enumerate() {
            let alike = |o: &Draw| match (o, &d) {
                (Draw::Button { look: a, .. }, Draw::Button { look: b, .. }) => a == b || matches!((a, b), (Look::Box(_), Look::Box(_))),
                (Draw::Choice { all: a, .. }, Draw::Choice { all: b, .. }) => a == b,
                _ => false,
            };
            let at = old.iter().position(|o| o.0 == d).or_else(|| old.iter().enumerate().position(|(i, o)| i + new.len() >= n && alike(&o.0)));
            let (was, v) = match at {
                Some(i) => {
                    let (w, v) = old.remove(i);
                    (Some(w), v)
                }
                None => (None, control(&d)),
            };
            if was.as_ref() != Some(&d) {
                set_control(&v, &d, was.as_ref(), does.act);
            }
            if was.is_none() {
                self.addSubview(&v);
            }
            new.push((d, v));
        }
        for (_, v) in old {
            v.removeFromSuperview();
        }
        *self.ivars().controls.borrow_mut() = new;
    }
    /// The things on the page as macOS's voice and other helpers see them. Made when somebody asks.
    fn heard(&self) -> Vec<Retained<Said>> {
        let b = self.ivars();
        if let Some(v) = &*b.heard.borrow() {
            return v.clone();
        }
        let me = b.me.get().cloned().unwrap_or_default();
        let sc = b.scene.borrow();
        let mut v = vec![];
        for d in &sc.draws {
            if let Draw::Text { r, text, .. } = d {
                // Words on a button are said with the button.
                let (x, y) = r.mid();
                if !text.is_empty() && !sc.spots.iter().any(|q| q.role != Role::Row && q.r.has(x, y)) {
                    v.push(Said::new(What { r: *r, says: text.clone(), role: None, on: true, act: None, of: me.clone() }));
                }
            }
        }
        for q in &sc.spots {
            v.push(Said::new(What { r: q.r, says: q.says.clone(), role: Some(q.role), on: q.on, act: Some(q.act.clone()), of: me.clone() }));
        }
        *b.heard.borrow_mut() = Some(v.clone());
        v
    }
}

fn control(d: &Draw) -> Retained<NSView> {
    let m = mtm();
    match d {
        Draw::Choice { .. } => {
            let c = NSSegmentedControl::initWithFrame(NSSegmentedControl::alloc(m), area(100.0, 26.0));
            c.setTrackingMode(NSSegmentSwitchTracking::SelectOne);
            Retained::into_super(Retained::into_super(c))
        }
        Draw::Button { look, .. } => {
            let b = NSButton::initWithFrame(NSButton::alloc(m), area(100.0, 28.0));
            if matches!(look, Look::Box(_)) {
                b.setButtonType(NSButtonType::Switch);
                b.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
            } else {
                b.setButtonType(NSButtonType::MomentaryPushIn);
                b.setBezelStyle(NSBezelStyle::Push);
                b.setControlSize(NSControlSize::Large);
                match look {
                    Look::Main => b.setBezelColor(Some(&NSColor::controlAccentColor())),
                    Look::Danger => b.setHasDestructiveAction(true),
                    _ => {}
                }
            }
            Retained::into_super(Retained::into_super(b))
        }
        _ => NSView::initWithFrame(NSView::alloc(m), area(1.0, 1.0)),
    }
}

fn set_control(v: &NSView, d: &Draw, was: Option<&Draw>, does: fn(Act)) {
    let fit = |v: &NSView, r: &Rect| {
        // As high as macOS wants it, in the middle of its place.
        let h = v.intrinsicContentSize().height;
        let h = if h > 4.0 && h < 60.0 { h } else { r.h };
        v.setFrame(NSRect::new(NSPoint::new(r.x, (r.y + (r.h - h) / 2.0).round()), size(r.w, h)));
    };
    match d {
        Draw::Button { r, text, act, look, on: able } => {
            let Some(b) = v.downcast_ref::<NSButton>() else { return };
            if !matches!(was, Some(Draw::Button { text: t, .. }) if t == text) {
                b.setTitle(&s(text));
            }
            if let Look::Box(t) = look {
                b.setState(if *t { NSControlStateValueOn } else { NSControlStateValueOff });
            }
            b.setEnabled(*able);
            if !matches!(was, Some(Draw::Button { act: a, .. }) if a == act) {
                let act = act.clone();
                on(b, move |_| does(act.clone()));
            }
            fit(b, r);
        }
        Draw::Choice { r, all, on: n } => {
            let Some(c) = v.downcast_ref::<NSSegmentedControl>() else { return };
            if !matches!(was, Some(Draw::Choice { all: a, .. }) if a == all) {
                c.setSegmentCount(all.len() as isize);
                for (i, (t, _)) in all.iter().enumerate() {
                    c.setLabel_forSegment(&s(t), i as isize);
                }
                let acts: Vec<Act> = all.iter().map(|a| a.1.clone()).collect();
                on(c, move |o| {
                    if let Some(a) = o.downcast_ref::<NSSegmentedControl>().and_then(|c| acts.get(c.selectedSegment().max(0) as usize)) {
                        does(a.clone());
                    }
                });
            }
            if c.selectedSegment() != *n as isize {
                c.setSelectedSegment(*n as isize);
            }
            fit(c, r);
        }
        _ => {}
    }
}

/// Where two scenes differ: nowhere, in one place, or in too much to tell.
fn difference(a: &Scene, b: &Scene) -> Option<Option<Rect>> {
    if a.draws.len() != b.draws.len() || a.wide != b.wide || a.high != b.high {
        return Some(None);
    }
    let mut all: Option<Rect> = None;
    for (x, y) in a.draws.iter().zip(&b.draws) {
        if x == y {
            continue;
        }
        for d in [x, y] {
            let r = match d {
                Draw::Fill { r, .. } | Draw::Edge { r, .. } | Draw::Text { r, .. } | Draw::Icon { r, .. } | Draw::Sign { r, .. } | Draw::Button { r, .. } | Draw::Choice { r, .. } => *r,
                Draw::Shape { at, segs, .. } => {
                    let far = segs.iter().map(|s| match s {
                        Seg::Move(x, y) | Seg::Line(x, y) => x.abs().max(y.abs()),
                        Seg::Curve(c) => c.iter().fold(0.0f64, |m, v| m.max(v.abs())),
                        Seg::Close => 0.0,
                    }).fold(0.0, f64::max);
                    Rect { x: at.0 - far, y: at.1 - far, w: 2.0 * far, h: 2.0 * far }
                }
                Draw::Faint(_) => return Some(None),
            };
            all = Some(match all {
                None => r,
                Some(o) => {
                    let (x, y) = (o.x.min(r.x), o.y.min(r.y));
                    Rect { x, y, w: o.right().max(r.right()) - x, h: o.end().max(r.end()) - y }
                }
            });
        }
    }
    all.map(|r| Some(Rect { x: r.x - 8.0, y: r.y - 8.0, w: r.w + 16.0, h: r.h + 16.0 }))
}

// ---- one thing that is heard ----------------------------------------------------------------------------------------

pub struct What {
    r: Rect,
    says: String,
    /// None for words that can only be read.
    role: Option<Role>,
    on: bool,
    act: Option<Act>,
    of: Weak<Canvas>,
}

define_class!(
    #[unsafe(super(NSAccessibilityElement, NSObject))]
    #[name = "EgretSaid"]
    #[ivars = What]
    pub struct Said;

    unsafe impl NSObjectProtocol for Said {}

    impl Said {
        #[unsafe(method(isAccessibilityElement))]
        fn is_heard(&self) -> bool {
            true
        }
        #[unsafe(method(accessibilityFrame))]
        fn frame(&self) -> NSRect {
            guard("what is heard", || {
                let v = self.ivars().of.load()?;
                let w = v.window()?;
                Some(w.convertRectToScreen(v.convertRect_toView(ns(&self.ivars().r), None)))
            })
            .flatten()
            .unwrap_or(NSRect::ZERO)
        }
        #[unsafe(method_id(accessibilityParent))]
        fn parent(&self) -> Option<Retained<AnyObject>> {
            self.ivars().of.load().map(|v| Retained::into_super(Retained::into_super(Retained::into_super(Retained::into_super(v)))))
        }
        #[unsafe(method_id(accessibilityRole))]
        fn role(&self) -> Option<Retained<NSString>> {
            Some(s(match self.ivars().role {
                None => "AXStaticText",
                Some(Role::Check(_)) => "AXCheckBox",
                Some(_) => "AXButton",
            }))
        }
        #[unsafe(method_id(accessibilityLabel))]
        fn label(&self) -> Option<Retained<NSString>> {
            self.ivars().role.map(|_| s(&self.ivars().says))
        }
        #[unsafe(method_id(accessibilityValue))]
        fn value(&self) -> Option<Retained<AnyObject>> {
            match self.ivars().role {
                None => Some(Retained::into_super(Retained::into_super(s(&self.ivars().says)))),
                Some(Role::Check(on)) => Some(Retained::into_super(Retained::into_super(Retained::into_super(NSNumber::new_i32(on as i32))))),
                Some(_) => None,
            }
        }
        #[unsafe(method(isAccessibilityEnabled))]
        fn enabled(&self) -> bool {
            self.ivars().on
        }
        #[unsafe(method(accessibilityPerformPress))]
        fn press(&self) -> bool {
            guard("a press", || {
                let i = self.ivars();
                let (Some(v), Some(a), true) = (i.of.load(), i.act.clone(), i.on) else { return false };
                let _me = self.retain();
                if let Some(d) = &v.ivars().does {
                    (d.act)(a);
                }
                true
            })
            .unwrap_or(false)
        }
    }
);

impl Said {
    fn new(w: What) -> Retained<Said> {
        let v = Said::alloc().set_ivars(w);
        unsafe { msg_send![super(v), init] }
    }
}
