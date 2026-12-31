//! The one window, out of macOS's own parts: a sidebar, a list for each page, a panel that explains what is picked,
//! and a glass bar for what can be done with it.
use crate::app;
use crate::canvas::{tile_image, Apple, Canvas, Does};
use crate::kit::{self, *};
use crate::look;
use crate::util::{guard, on_main};
use egret_core::desk::{Column, Line, Pic};
use egret_core::draw::size_of;
use egret_core::fmt::size as words_for;
use egret_core::scene::{rect, rgba, Act, Page, Paint, Scene, PAGES};
use egret_core::tree::Hue;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObjectProtocol, ProtocolObject};
use objc2::{define_class, msg_send, sel, DefinedClass, MainThreadOnly};
use objc2_app_kit::*;
use objc2_foundation::*;
use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;

/// A row of the sidebar.
#[derive(Clone, Debug, PartialEq)]
enum Node {
    Page(usize, String),
    Head(&'static str),
    /// Name, place, room, empty room, whether it is the one looked at.
    Disk(String, String, u64, u64, bool),
}

/// The list of one page.
struct Pane {
    page: Page,
    list: List,
    lines: RefCell<Rc<Vec<Line>>>,
}

struct Win {
    win: Retained<NSWindow>,
    side: List,
    nodes: RefCell<Vec<Node>>,
    stage: Retained<Stage>,
    /// Always as large as the part of the stage that the toolbar leaves free.
    safe: Retained<NSView>,
    head: Retained<Canvas>,
    rule: Retained<NSBox>,
    panes: Vec<Pane>,
    shown: Cell<Option<Page>>,
    cover: Retained<Canvas>,
    bar: Retained<Canvas>,
    glass: Retained<NSView>,
    panel: Retained<Canvas>,
    panel_scroll: Retained<NSScrollView>,
    panel_item: Retained<NSSplitViewItem>,
    quiet: Cell<bool>,
    _bar: Retained<NSToolbar>,
}

/// Parts of the toolbar that change.
#[derive(Default)]
struct Tools {
    again: Option<Retained<NSToolbarItem>>,
    back: Option<Retained<NSToolbarItem>>,
    fore: Option<Retained<NSToolbarItem>>,
    search: Option<Retained<NSSearchField>>,
    search_item: Option<Retained<NSSearchToolbarItem>>,
}

thread_local! {
    static WIN: OnceCell<Win> = const { OnceCell::new() };
    static TOOLS: RefCell<Tools> = RefCell::default();
}

fn win<R>(f: impl FnOnce(&Win) -> R) -> Option<R> {
    WIN.with(|w| w.get().map(f))
}
pub fn ready() -> bool {
    win(|_| ()).is_some()
}

// ---- where everything stands ---------------------------------------------------------------------------------------

define_class!(
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "EgretStage"]
    #[ivars = fn()]
    struct Stage;

    unsafe impl NSObjectProtocol for Stage {}

    impl Stage {
        #[unsafe(method(isFlipped))]
        fn flipped(&self) -> bool {
            true
        }
        /// Every place in here is worked out, none is left to rules between views.
        #[unsafe(method(layout))]
        fn lay(&self) {
            let _: () = unsafe { msg_send![super(self), layout] };
            guard("laying out", || (self.ivars())());
        }
        #[unsafe(method(setFrameSize:))]
        fn sized(&self, z: NSSize) {
            let _: () = unsafe { msg_send![super(self), setFrameSize: z] };
            self.setNeedsLayout(true);
        }
    }
);

fn stage(lay: fn(), w: f64, h: f64) -> Retained<Stage> {
    let v = Stage::alloc(mtm()).set_ivars(lay);
    unsafe { msg_send![super(v), initWithFrame: area(w, h)] }
}

fn at(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), size(w.max(1.0), h.max(1.0)))
}

/// The middle of the window: the head, the list under it, and the bar over the list.
fn arrange() {
    let known = app::desk(|d| d.facts.is_some());
    win(|w| {
        let b = w.stage.bounds().size;
        let top = w.safe.frame().origin.y.max(0.0);
        let covered = !known && w.shown.get() != Some(Page::Past);
        let scene = app::desk(|d| d.head(&Apple, b.width));
        let h = if covered { 0.0 } else { scene.high.ceil() };
        w.head.setFrame(at(0.0, top, b.width, h));
        w.head.show(scene, "What this page shows");
        w.rule.setFrame(at(0.0, top + h, b.width, 1.0));
        for p in &w.panes {
            p.list.scroll.setFrame(at(0.0, top + h + 1.0, b.width, b.height - top - h - 1.0));
            p.list.table.refit();
        }
        w.cover.setFrame(at(0.0, top, b.width, b.height - top));
        let bw = (b.width - 48.0).clamp(240.0, 720.0);
        w.glass.setFrame(at(((b.width - bw) / 2.0).round(), b.height - size_of::BAR - 18.0, bw, size_of::BAR));
    });
    draw();
}

/// The panel at the right, as wide as macOS lets it be.
fn arrange_panel() {
    win(|w| w.panel_scroll.setFrame(w.panel_scroll.superview_bounds()));
    draw_panel();
}

trait Around {
    fn superview_bounds(&self) -> NSRect;
}
impl Around for NSView {
    fn superview_bounds(&self) -> NSRect {
        unsafe { self.superview() }.map_or(NSRect::ZERO, |v| v.bounds())
    }
}

// ---- showing how things stand --------------------------------------------------------------------------------------

fn lines_now() -> Rc<Vec<Line>> {
    win(|w| w.shown.get().and_then(|p| w.panes.iter().find(|x| x.page == p)).map(|p| p.lines.borrow().clone())).flatten().unwrap_or_default()
}

/// Head, panel and bar as things stand now. The list is left alone.
pub fn draw() {
    let lines = lines_now();
    let Some((bw, cw, ch)) = win(|w| (w.glass.frame().size.width, w.cover.frame().size.width, w.cover.frame().size.height)) else { return };
    let hello = app::hello();
    let (bar, cover, head) = app::desk(|d| (d.bar(&lines, &Apple, bw), d.cover(&Apple, cw, ch, hello), win(|w| d.head(&Apple, w.head.frame().size.width))));
    win(|w| {
        let covered = cover.is_some();
        if let Some(c) = cover {
            w.cover.show(c, "Before Egret can show something");
        }
        w.cover.setHidden(!covered);
        w.head.setHidden(covered);
        w.rule.setHidden(covered || w.shown.get() == Some(Page::Free));
        for p in &w.panes {
            let on = !covered && w.shown.get() == Some(p.page);
            if p.list.scroll.isHidden() == on {
                p.list.scroll.setHidden(!on);
            }
        }
        if let Some(h) = head {
            w.head.show(h, "What this page shows");
        }
        let on = bar.is_some() && !covered;
        if let Some(b) = bar {
            w.bar.show(b, "What can be done");
        }
        if w.glass.isHidden() == on {
            w.glass.setHidden(!on);
        }
    });
    draw_panel();
}

/// How far something is, many times a second: only what tells it is drawn anew.
pub fn tick() {
    let busy = app::desk(|d| d.busy_with_work().is_some());
    let covered = win(|w| !w.cover.isHidden()).unwrap_or(false);
    // The bar comes, or the page under the cover: then all of it.
    if covered || busy && win(|w| w.glass.isHidden()).unwrap_or(false) {
        draw();
    } else if busy {
        let lines = lines_now();
        let Some(wide) = win(|w| w.glass.frame().size.width) else { return };
        if let Some(b) = app::desk(|d| d.bar(&lines, &Apple, wide)) {
            win(|w| w.bar.show(b, "What can be done"));
        }
    }
    title();
}

fn draw_panel() {
    let lines = lines_now();
    let Some(wide) = win(|w| w.panel_scroll.contentSize().width).filter(|w| *w > 80.0) else { return };
    let scene = app::desk(|d| d.panel(&lines, &Apple, wide));
    win(|w| {
        let z = size(wide, scene.high.max(20.0));
        if w.panel.frame().size != z {
            w.panel.setFrameSize(z);
        }
        w.panel.show(scene, "About what is picked");
    });
}

/// The window's title, and the words under it.
pub fn title() {
    let (page, status, busy, back, fore) = app::desk(|d| (d.page, d.status(), d.busy.is_some(), d.can(&Act::Back), d.can(&Act::Forward)));
    win(|w| {
        w.win.setTitle(&s(PAGES.iter().find(|x| x.0 == page).map_or("Egret", |x| x.1)));
        if w.win.subtitle().to_string() != status {
            w.win.setSubtitle(&s(&status));
        }
    });
    TOOLS.with(|t| {
        let t = t.borrow();
        if let Some(i) = &t.again {
            i.setEnabled(!busy);
        }
        for (i, on) in [(&t.back, back), (&t.fore, fore)] {
            if let Some(i) = i {
                i.setEnabled(on);
                if can(i, sel!(setHidden:)) {
                    let _: () = unsafe { msg_send![&**i, setHidden: page != Page::Files] };
                }
            }
        }
    });
}

/// Everything anew: the list, what is picked in it, and all around it.
pub fn show() {
    let (page, lines, picked, sort, search) = app::desk(|d| (d.page, Rc::new(d.lines()), d.picked().to_vec(), d.sort(), d.search().to_string()));
    let moved = win(|w| {
        let turned = w.shown.replace(Some(page)) != Some(page);
        let Some(p) = w.panes.iter().find(|p| p.page == page) else { return false };
        w.quiet.set(true);
        let new: Vec<String> = lines.iter().map(|l| l.id.clone()).collect();
        let old: Vec<String> = p.lines.replace(lines.clone()).iter().map(|l| l.id.clone()).collect();
        let still = NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion();
        p.list.change(&old, &new, !turned && !still);
        if ![Page::Free, Page::Past].contains(&page) {
            p.list.arrow(match sort.0 { Column::Name => "name", Column::Size => "size", Column::When => "when" }, sort.1);
        }
        let rows: Vec<usize> = lines.iter().enumerate().filter(|(_, l)| picked.contains(&l.id)).map(|x| x.0).collect();
        let other = old != new;
        p.list.pick(&rows, turned || other && rows.len() == 1);
        if rows.is_empty() && other && old.first() != new.first() && !new.iter().any(|n| old.contains(n)) {
            // Another folder or another search: from its beginning.
            p.list.table.scrollRowToVisible(0);
        }
        w.quiet.set(false);
        turned
    })
    .unwrap_or(false);
    let field = TOOLS.with(|t| t.borrow().search.clone());
    // One went on to another place, where nothing is searched for yet.
    if let Some(f) = field.as_ref().filter(|f| f.stringValue().to_string().trim().to_lowercase() != search) {
        f.setStringValue(&s(&search));
    }
    if moved {
        if let Some(f) = &field {
            f.setPlaceholderString(Some(&s(match page { Page::Files => "Search the Disk", Page::Talks => "Search Chats", Page::Apps => "Search Apps", _ => "Search" })));
        }
        // Whoever goes through the pages with the arrow keys stays in the sidebar.
        let keys = NSApplication::sharedApplication(mtm()).currentEvent().is_some_and(|e| e.r#type() == NSEventType::KeyDown && !e.modifierFlags().contains(NSEventModifierFlags::Command));
        win(|w| {
            let there = w.win.firstResponder().is_some_and(|r| std::ptr::eq(Retained::as_ptr(&r).cast::<u8>(), Retained::as_ptr(&w.side.table).cast::<u8>()));
            if let Some(p) = w.panes.iter().find(|p| p.page == page && !(keys && there)) {
                w.win.makeFirstResponder(Some(&p.list.table));
            }
        });
    }
    arrange();
    title();
    side();
}

/// The search field gets the keyboard.
pub fn find() {
    if let Some(i) = TOOLS.with(|t| t.borrow().search_item.clone()) {
        i.beginSearchInteraction();
    }
}
/// The panel at the right comes or goes.
pub fn toggle_panel() {
    win(|w| {
        let i: Retained<NSSplitViewItem> = unsafe { msg_send![&*w.panel_item, animator] };
        i.setCollapsed(!w.panel_item.isCollapsed());
    });
}
/// An arrow pressed in Quick Look goes to the list.
pub fn pass_key(e: &NSEvent) -> bool {
    win(|w| {
        let Some(p) = w.panes.iter().find(|p| Some(p.page) == w.shown.get()) else { return false };
        p.list.table.keyDown(e);
        true
    })
    .unwrap_or(false)
}

fn picked_now() {
    let ids = win(|w| {
        if w.quiet.get() {
            return None;
        }
        let p = w.panes.iter().find(|p| Some(p.page) == w.shown.get())?;
        let lines = p.lines.borrow().clone();
        Some(p.list.picked().into_iter().filter_map(|r| lines.get(r)).filter(|l| !l.head).map(|l| l.id.clone()).collect::<Vec<_>>())
    })
    .flatten();
    if let Some(ids) = ids {
        app::pick(ids);
    }
}

// ---- the cells ------------------------------------------------------------------------------------------------------------

/// How full: a small bar that turns white on a picked row.
#[derive(Default)]
struct Full {
    part: Cell<f64>,
    hue: Cell<Hue>,
}

define_class!(
    #[unsafe(super(NSTableCellView, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "EgretFull"]
    #[ivars = Full]
    struct FullCell;

    unsafe impl NSObjectProtocol for FullCell {}

    impl FullCell {
        #[unsafe(method(drawRect:))]
        fn draw(&self, _r: NSRect) {
            guard("a bar", || {
                let b = self.bounds().size;
                let dark = crate::canvas::dark(self);
                let on = self.backgroundStyle() == NSBackgroundStyle::Emphasized;
                let h = 5.0;
                let fill = |w: f64, c: [f64; 4]| {
                    NSColor::colorWithSRGBRed_green_blue_alpha(c[0], c[1], c[2], c[3]).set();
                    NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(at(4.0, ((b.height - h) / 2.0).round(), w, h), h / 2.0, h / 2.0).fill();
                };
                let w = b.width - 8.0;
                fill(w, if on { [1.0, 1.0, 1.0, 0.28] } else { rgba(Paint::Track, dark) });
                fill((w * self.ivars().part.get().clamp(0.0, 1.0)).max(3.0), if on { [1.0, 1.0, 1.0, 0.95] } else { rgba(Paint::Hue(self.ivars().hue.get(), 1.0), dark) });
            });
        }
        #[unsafe(method(setBackgroundStyle:))]
        fn set_style(&self, to: NSBackgroundStyle) {
            let _: () = unsafe { msg_send![super(self), setBackgroundStyle: to] };
            self.setNeedsDisplay(true);
        }
    }
);

fn type_of(points: f64, medium: bool, digits: bool) -> Retained<NSFont> {
    let w = unsafe { if medium { NSFontWeightMedium } else { NSFontWeightRegular } };
    if digits { NSFont::monospacedDigitSystemFontOfSize_weight(points, w) } else { NSFont::systemFontOfSize_weight(points, w) }
}
fn words(points: f64, medium: bool, digits: bool, k: Ink) -> Retained<NSTextField> {
    let l = label("", Style::Body, k);
    l.setFont(Some(&type_of(points, medium, digits)));
    l
}

fn picture(p: &Pic, side: f64) -> Option<Retained<NSImage>> {
    match p {
        Pic::None => None,
        Pic::App(id, sign, hue) => (if id.starts_with('/') { file_icon(id, side) } else { app_icon(id, side) }).or_else(|| Some(tile_image(sign, *hue, side))),
        Pic::File(p) => file_icon(&look::mac().io(p).to_string_lossy(), side).or_else(|| Some(tile_image("doc.fill", Hue::Files, side))),
        Pic::Sign(sign, hue) => Some(tile_image(sign, *hue, side)),
    }
}

fn plain_cell() -> Retained<NSTableCellView> {
    NSTableCellView::initWithFrame(NSTableCellView::alloc(mtm()), area(100.0, 30.0))
}

/// The line of the list a control in it belongs to.
fn line_of(o: &AnyObject) -> Option<Line> {
    let v = o.downcast_ref::<NSView>()?;
    win(|w| {
        let p = w.panes.iter().find(|p| Some(p.page) == w.shown.get())?;
        let r = p.list.table.rowForView(v);
        p.lines.borrow().get(usize::try_from(r).ok()?).cloned()
    })
    .flatten()
}

fn cell(page: Page, t: &NSTableView, row: usize, col: &str) -> Option<Retained<NSView>> {
    let l = win(|w| w.panes.iter().find(|p| p.page == page).and_then(|p| p.lines.borrow().get(row).cloned()))??;
    if l.head {
        if col != "name" {
            return None;
        }
        let v = reuse(t, "head", || {
            let v = plain_cell();
            let (a, b) = (words(15.0, true, false, Ink::First), words(12.0, false, false, Ink::Second));
            a.setFont(Some(&NSFont::systemFontOfSize_weight(15.0, unsafe { NSFontWeightSemibold })));
            left(&a, &v, 6.0);
            left(&b, &v, 6.0);
            bottom(&a, &v, 20.0);
            bottom(&b, &v, 4.0);
            right(&a, &v, 0.0);
            right(&b, &v, 0.0);
            v
        });
        for (n, t) in [&l.name, &l.note].iter().enumerate() {
            if let Some(f) = v.subviews().iter().nth(n).and_then(|x| x.downcast::<NSTextField>().ok()) {
                set_text(&f, t);
            }
        }
        return Some(Retained::into_super(v));
    }
    let faint = if l.faint { 0.55 } else { 1.0 };
    let v: Retained<NSView> = match col {
        "name" => {
            let two = page != Page::Files;
            let ticks = page == Page::Free;
            let side = size_of::icon(page);
            let v = reuse(t, if ticks { "tick name" } else if two { "name" } else { "file" }, || {
                let v = plain_cell();
                let (i, a, b) = (image_view(None), words(13.0, two, false, Ink::First), words(12.0, false, false, Ink::Second));
                wide(&i, side);
                tall(&i, side);
                left(&i, &v, if ticks { 32.0 } else { 6.0 });
                middle(&i, &v);
                v.addSubview(&a);
                v.addSubview(&b);
                a.setTranslatesAutoresizingMaskIntoConstraints(false);
                b.setTranslatesAutoresizingMaskIntoConstraints(false);
                after(&a, &i, if two { 10.0 } else { 8.0 });
                if two {
                    after(&b, &i, 10.0);
                    a.bottomAnchor().constraintEqualToAnchor_constant(&v.centerYAnchor(), 1.0).setActive(true);
                    b.topAnchor().constraintEqualToAnchor_constant(&v.centerYAnchor(), 1.0).setActive(true);
                    a.trailingAnchor().constraintLessThanOrEqualToAnchor_constant(&v.trailingAnchor(), -8.0).setActive(true);
                } else {
                    middle(&a, &v);
                    after(&b, &a, 8.0);
                    b.lastBaselineAnchor().constraintEqualToAnchor(&a.lastBaselineAnchor()).setActive(true);
                    // The name is cut only when what is said about it has gone already.
                    a.setContentCompressionResistancePriority_forOrientation(260.0, NSLayoutConstraintOrientation::Horizontal);
                    b.setContentCompressionResistancePriority_forOrientation(100.0, NSLayoutConstraintOrientation::Horizontal);
                }
                b.trailingAnchor().constraintLessThanOrEqualToAnchor_constant(&v.trailingAnchor(), -8.0).setActive(true);
                if ticks {
                    let c = NSButton::initWithFrame(NSButton::alloc(mtm()), area(18.0, 18.0));
                    c.setButtonType(NSButtonType::Switch);
                    c.setTitle(&s(""));
                    left(&c, &v, 6.0);
                    middle(&c, &v);
                    wide(&c, 18.0);
                    on(&c, |o| {
                        if let Some(l) = line_of(o) {
                            app::tick(&l.id);
                        }
                    });
                }
                unsafe {
                    v.setTextField(Some(&a));
                    v.setImageView(Some(&i));
                }
                v
            });
            if let Some(a) = unsafe { v.textField() } {
                set_text(&a, &l.name);
            }
            if let Some(i) = unsafe { v.imageView() } {
                i.setImage(picture(&l.pic, side).as_deref());
                i.setAlphaValue(faint);
            }
            for x in v.subviews().iter() {
                if let Some(b) = x.downcast_ref::<NSButton>() {
                    b.setHidden(l.tick.is_none());
                    b.setState(if l.tick == Some(true) { NSControlStateValueOn } else { NSControlStateValueOff });
                    b.setAccessibilityLabel(Some(&s(&l.name)));
                } else if let Some(f) = x.downcast_ref::<NSTextField>() {
                    if !unsafe { v.textField() }.is_some_and(|a| std::ptr::eq(&*a, f)) {
                        set_text(f, &l.note);
                    }
                }
            }
            v.setToolTip(Some(&s(&if l.note.is_empty() { l.name.clone() } else { format!("{}\n{}", l.name, l.note) })));
            Retained::into_super(v)
        }
        "bar" => {
            let v = reuse(t, "bar", || {
                let v = FullCell::alloc(mtm()).set_ivars(Full::default());
                let v: Retained<FullCell> = unsafe { msg_send![super(v), initWithFrame: area(96.0, 30.0)] };
                v
            });
            v.ivars().part.set(l.part);
            v.ivars().hue.set(l.hue);
            v.setNeedsDisplay(true);
            Retained::into_super(Retained::into_super(v))
        }
        "size" | "when" => {
            let v = reuse(t, col, || {
                let v = plain_cell();
                let f = words(12.0, col == "size", true, if col == "size" { Ink::First } else { Ink::Second });
                if col == "size" {
                    f.setAlignment(NSTextAlignment::Right);
                    right(&f, &v, 8.0);
                    left(&f, &v, 0.0);
                } else {
                    left(&f, &v, 10.0);
                    right(&f, &v, 0.0);
                }
                middle(&f, &v);
                unsafe { v.setTextField(Some(&f)) };
                v
            });
            if let Some(f) = unsafe { v.textField() } {
                set_text(&f, if col == "size" { &l.size } else { &l.when });
            }
            v.setAlphaValue(faint);
            Retained::into_super(v)
        }
        "do" => {
            let (text, _) = l.button.as_ref()?;
            let v = reuse(t, "do", || {
                let v = plain_cell();
                let b = NSButton::initWithFrame(NSButton::alloc(mtm()), area(100.0, 24.0));
                b.setButtonType(NSButtonType::MomentaryPushIn);
                b.setBezelStyle(NSBezelStyle::Push);
                b.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
                right(&b, &v, 4.0);
                middle(&b, &v);
                b.leadingAnchor().constraintGreaterThanOrEqualToAnchor(&v.leadingAnchor()).setActive(true);
                on(&b, |o| {
                    if let Some((_, a)) = line_of(o).and_then(|l| l.button) {
                        app::perform(a);
                    }
                });
                v
            });
            if let Some(b) = v.subviews().firstObject().and_then(|b| b.downcast::<NSButton>().ok()) {
                if b.title().to_string() != *text {
                    b.setTitle(&s(text));
                }
            }
            Retained::into_super(v)
        }
        "go" => {
            if !l.deeper {
                return None;
            }
            let v = reuse(t, "go", || {
                let v = plain_cell();
                let b = NSButton::initWithFrame(NSButton::alloc(mtm()), area(20.0, 20.0));
                b.setBordered(false);
                b.setImage(Some(&symbol("chevron.right", "Open")));
                b.setImagePosition(NSCellImagePosition::ImageOnly);
                b.setContentTintColor(Some(&NSColor::tertiaryLabelColor()));
                right(&b, &v, 4.0);
                middle(&b, &v);
                wide(&b, 18.0);
                on(&b, |o| {
                    if let Some(l) = line_of(o) {
                        app::perform(Act::Dive(l.id));
                    }
                });
                v
            });
            Retained::into_super(v)
        }
        _ => return None,
    };
    Some(v)
}

const NAME: Col = Col { id: "name", title: "Name", wide: 300.0, right: false };
const BAR: Col = Col { id: "bar", title: "", wide: 100.0, right: false };
const SIZE: Col = Col { id: "size", title: "Size", wide: 82.0, right: true };

fn pane(page: Page) -> Pane {
    let when = |t| Col { id: "when", title: t, wide: 118.0, right: false };
    let go = Col { id: "go", title: "", wide: 24.0, right: false };
    let act = |w| Col { id: "do", title: "", wide: w, right: false };
    let (cols, heads) = match page {
        Page::Free => (vec![NAME, act(168.0), SIZE], false),
        Page::Talks => (vec![NAME, BAR, SIZE, when("Last Used")], true),
        Page::Files => (vec![NAME, BAR, SIZE, when("Changed"), go], true),
        Page::Apps => (vec![NAME, BAR, SIZE, when("Last Opened")], true),
        Page::Past => (vec![NAME, act(110.0), SIZE], false),
    };
    let of = move |n: usize| win(|w| w.panes.iter().find(|p| p.page == page).and_then(|p| p.lines.borrow().get(n).cloned())).flatten();
    let mut rows = Rows::new(move || win(|w| w.panes.iter().find(|p| p.page == page).map_or(0, |p| p.lines.borrow().len())).unwrap_or(0), move |t, n, c| cell(page, t, n, c));
    rows.height = Some(Box::new(move |n| if of(n).is_some_and(|l| l.head) { size_of::HEAD } else { size_of::row(page) }));
    rows.head = Some(Box::new(move |n| of(n).is_some_and(|l| l.head)));
    rows.says = Some(Box::new(move |n| of(n).map_or(String::new(), |l| l.name)));
    rows.picked = Some(Box::new(picked_now));
    if heads {
        rows.sorted = Some(Box::new(|c| app::sort(match c { "name" => Column::Name, "when" => Column::When, _ => Column::Size })));
    }
    let ways = Ways { key: Some(Box::new(app::key)), menu: Some(Box::new(menu_now)), fitting: Cell::new(false) };
    let l = kit::list(NSTableViewStyle::Inset, &cols, heads, ways, rows);
    l.table.setAllowsMultipleSelection(true);
    l.table.setAccessibilityLabel(PAGES.iter().find(|p| p.0 == page).map(|p| s(p.1)).as_deref());
    on_double(&l.table, || {
        let l = lines_now();
        let id = win(|w| w.panes.iter().find(|p| Some(p.page) == w.shown.get()).and_then(|p| usize::try_from(p.list.table.clickedRow()).ok())).flatten().and_then(|n| l.get(n)).filter(|l| !l.head).map(|l| l.id.clone());
        if let Some(id) = id {
            app::perform(Act::Dive(id));
        }
    });
    // The last rows can be scrolled out from under the bar.
    l.scroll.setAutomaticallyAdjustsContentInsets(false);
    l.scroll.setContentInsets(NSEdgeInsets { top: 0.0, left: 0.0, bottom: size_of::BAR + 30.0, right: 0.0 });
    l.scroll.setTranslatesAutoresizingMaskIntoConstraints(true);
    l.scroll.setHidden(true);
    Pane { page, list: l, lines: RefCell::default() }
}

/// What a press with the other mouse button offers.
fn menu_now() -> Option<Retained<NSMenu>> {
    let all = app::offers();
    if all.is_empty() {
        return None;
    }
    let m = NSMenu::initWithTitle(NSMenu::alloc(mtm()), &s(""));
    m.setAutoenablesItems(false);
    for (t, act) in all {
        if t.is_empty() {
            m.addItem(&NSMenuItem::separatorItem(mtm()));
            continue;
        }
        let i = unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(NSMenuItem::alloc(mtm()), &s(&t), None, &s("")) };
        on(&i, move |_| app::perform(act.clone()));
        m.addItem(&i);
    }
    Some(m)
}

// ---- the sidebar ------------------------------------------------------------------------------------------------------

fn nodes() -> Vec<Node> {
    let sums = app::sums();
    let mut v: Vec<Node> = PAGES.iter().enumerate().map(|(i, _)| Node::Page(i, if sums[i] >= 1_000_000 { words_for(sums[i]) } else { String::new() })).collect();
    let all = app::disks();
    let now = app::drive();
    v.push(Node::Head(if all.len() > 1 { "Disks" } else { "Disk" }));
    for (n, p, total, free) in all {
        let on = now.as_deref().unwrap_or("/") == p;
        v.push(Node::Disk(n, p, total, free, on));
    }
    v
}

fn field(second: bool) -> Retained<NSTextField> {
    let l = label("", if second { Style::Small } else { Style::Body }, if second { Ink::Second } else { Ink::First });
    if second {
        l.setContentCompressionResistancePriority_forOrientation(900.0, NSLayoutConstraintOrientation::Horizontal);
        l.setContentHuggingPriority_forOrientation(900.0, NSLayoutConstraintOrientation::Horizontal);
    }
    l
}

fn side_row(t: &NSTableView, n: usize, _c: &str) -> Option<Retained<NSView>> {
    let node = win(|w| w.nodes.borrow().get(n).cloned())??;
    let cell = |name: &str, make: &dyn Fn(&NSTableCellView)| -> Retained<NSTableCellView> {
        reuse(t, name, || {
            let v = NSTableCellView::initWithFrame(NSTableCellView::alloc(mtm()), area(200.0, 30.0));
            make(&v);
            v
        })
    };
    let v = match &node {
        Node::Head(h) => {
            let v = cell("head", &|v| {
                // macOS gives headings in a sidebar their size and colour through this field.
                let l = NSTextField::labelWithString(&s(""), mtm());
                left(&l, v, 14.0);
                right(&l, v, 10.0);
                middle(&l, v);
                unsafe { v.setTextField(Some(&l)) };
            });
            if let Some(l) = unsafe { v.textField() } {
                set_text(&l, h);
            }
            v
        }
        Node::Page(i, side) => {
            let v = cell("page", &|v| {
                let (i, l, c) = (image_view(None), NSTextField::labelWithString(&s(""), mtm()), field(true));
                l.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
                l.setContentCompressionResistancePriority_forOrientation(240.0, NSLayoutConstraintOrientation::Horizontal);
                wide(&i, 22.0);
                left(&i, v, 2.0);
                middle(&i, v);
                v.addSubview(&l);
                l.setTranslatesAutoresizingMaskIntoConstraints(false);
                after(&l, &i, 7.0);
                middle(&l, v);
                right(&c, v, 4.0);
                middle(&c, v);
                clear_of(&c, &l, 6.0);
                unsafe {
                    v.setTextField(Some(&l));
                    v.setImageView(Some(&i));
                }
            });
            let (_, name, sign) = PAGES[*i];
            if let Some(l) = unsafe { v.textField() } {
                set_text(&l, name);
            }
            if let Some(p) = unsafe { v.imageView() } {
                p.setImage(Some(&symbol(sign, "")));
            }
            if let Some(c) = v.subviews().lastObject().and_then(|c| c.downcast::<NSTextField>().ok()) {
                set_text(&c, side);
            }
            v.setAccessibilityLabel(Some(&s(&if side.is_empty() { name.to_string() } else { format!("{name}, {side}") })));
            v
        }
        Node::Disk(name, _, total, free, on) => {
            let v = cell("disk", &|v| {
                let (l, c, b) = (field(false), field(true), Canvas::new("", None));
                left(&l, v, 4.0);
                top(&l, v, 7.0);
                right(&c, v, 4.0);
                c.lastBaselineAnchor().constraintEqualToAnchor(&l.lastBaselineAnchor()).setActive(true);
                clear_of(&c, &l, 6.0);
                left(&b, v, 4.0);
                right(&b, v, 4.0);
                bottom(&b, v, 8.0);
                tall(&b, 5.0);
            });
            let subs = v.subviews();
            let at = |i: usize| subs.iter().nth(i);
            if let Some(l) = at(0).and_then(|x| x.downcast::<NSTextField>().ok()) {
                set_text(&l, name);
                l.setFont(Some(&font(if *on { Style::Headline } else { Style::Body })));
            }
            if let Some(l) = at(1).and_then(|x| x.downcast::<NSTextField>().ok()) {
                set_text(&l, &format!("{} free", words_for(*free)));
            }
            if let Some(b) = at(2).and_then(|x| x.downcast::<Canvas>().ok()) {
                // As wide as the row lets it be: the cell runs 8 points short of the column.
                let w = (t.frame().size.width - 44.0).max(60.0);
                let mut sc = Scene { wide: w, high: 5.0, ..Scene::default() };
                sc.fill(rect(0.0, 0.0, w, 5.0), 2.5, Paint::Card2);
                let used = total.saturating_sub(*free) as f64 / (*total).max(1) as f64;
                sc.fill(rect(0.0, 0.0, (w * used).max(5.0), 5.0), 2.5, if used > 0.92 { Paint::Red } else if *on { Paint::Accent } else { Paint::Third });
                b.show(sc, "");
            }
            v.setAccessibilityLabel(Some(&s(&format!("{name}, {} free of {}", words_for(*free), words_for(*total)))));
            v
        }
    };
    Some(Retained::into_super(v))
}

/// Makes the sidebar agree with what is known.
pub fn side() {
    let new = nodes();
    let page = app::desk(|d| d.page);
    win(|w| {
        let was = w.quiet.replace(true);
        if *w.nodes.borrow() != new {
            *w.nodes.borrow_mut() = new;
            w.side.table.reloadData();
        }
        w.side.pick(&PAGES.iter().position(|x| x.0 == page).into_iter().collect::<Vec<_>>(), false);
        w.quiet.set(was);
    });
}

fn side_picked() {
    let page = win(|w| {
        if w.quiet.get() {
            return None;
        }
        match w.nodes.borrow().get(w.side.table.selectedRow().max(0) as usize) {
            Some(Node::Page(i, _)) => Some(PAGES[*i].0),
            _ => None,
        }
    })
    .flatten();
    if let Some(p) = page {
        app::perform(Act::Page(p));
    }
}
/// A press on a row that can't be chosen: a disk.
fn side_pressed() {
    let d = win(|w| match w.nodes.borrow().get(w.side.table.clickedRow().max(0) as usize) {
        Some(Node::Disk(_, p, ..)) => Some(p.clone()),
        _ => None,
    })
    .flatten();
    if let Some(p) = d {
        app::set_drive(if p == "/" { None } else { Some(p) });
    }
}

// ---- the toolbar -------------------------------------------------------------------------------------------------------

pub fn tools() -> Retained<NSArray<NSToolbarItemIdentifier>> {
    let own: Vec<_> = ["back", "forward", "again", "search", "panel"].iter().map(|t| s(t)).collect();
    unsafe { NSArray::from_slice(&[NSToolbarToggleSidebarItemIdentifier, NSToolbarSidebarTrackingSeparatorItemIdentifier, &*own[0], &*own[1], NSToolbarFlexibleSpaceItemIdentifier, &*own[2], &*own[3], &*own[4]]) }
}

pub fn tool(id: &str) -> Option<Retained<NSToolbarItem>> {
    let make = |sign: &str, name: &str, tip: &str, act: fn()| {
        let i = NSToolbarItem::initWithItemIdentifier(NSToolbarItem::alloc(mtm()), &s(id));
        i.setImage(Some(&symbol(sign, name)));
        i.setLabel(&s(name));
        i.setToolTip(Some(&s(tip)));
        i.setBordered(true);
        i.setAutovalidates(false);
        on(&i, move |_| act());
        i
    };
    Some(match id {
        "back" => {
            let i = make("chevron.left", "Back", "Back", || app::perform(Act::Back));
            i.setNavigational(true);
            TOOLS.with(|t| t.borrow_mut().back = Some(i.clone()));
            i
        }
        "forward" => {
            let i = make("chevron.right", "Forward", "Forward", || app::perform(Act::Forward));
            i.setNavigational(true);
            TOOLS.with(|t| t.borrow_mut().fore = Some(i.clone()));
            i
        }
        "again" => {
            let i = make("arrow.clockwise", "Look Again", "Look through the disk again", || app::perform(Act::Again));
            TOOLS.with(|t| t.borrow_mut().again = Some(i.clone()));
            i
        }
        "panel" => make("sidebar.right", "Details", "Show or hide the details", toggle_panel),
        "search" => {
            let i = NSSearchToolbarItem::initWithItemIdentifier(NSSearchToolbarItem::alloc(mtm()), &s(id));
            let f = i.searchField();
            f.setSendsSearchStringImmediately(true);
            f.setPlaceholderString(Some(&s("Search")));
            i.setPreferredWidthForSearchField(190.0);
            on(&f, |o| {
                if let Some(f) = o.downcast_ref::<NSSearchField>() {
                    app::seek(&f.stringValue().to_string());
                }
            });
            TOOLS.with(|t| {
                let mut t = t.borrow_mut();
                t.search = Some(f);
                t.search_item = Some(i.clone());
            });
            Retained::into_super(i)
        }
        _ => return None,
    })
}

// ---- the window ----------------------------------------------------------------------------------------------------------

pub fn open() {
    guard("the window", || {
        if !ready() {
            let w = build();
            WIN.with(|x| x.set(w).ok());
            show();
            // Once more when macOS has put the toolbar and the sidebar in their places.
            for ms in [60, 400] {
                crate::util::on_main_after(ms, || {
                    arrange();
                    arrange_panel();
                });
            }
        }
    });
    win(|w| {
        w.win.makeKeyAndOrderFront(None);
        NSApplication::sharedApplication(mtm()).activate();
    });
}

fn controller(v: &NSView) -> Retained<NSViewController> {
    let c = NSViewController::new(mtm());
    c.setView(v);
    c
}

fn build() -> Win {
    let m = mtm();
    let does = || Some(Does { act: app::perform, hover: app::hover });
    // The middle.
    let mid = stage(arrange, 680.0, 760.0);
    let safe = NSView::initWithFrame(NSView::alloc(m), area(680.0, 760.0));
    safe.setTranslatesAutoresizingMaskIntoConstraints(false);
    mid.addSubview(&safe);
    let g = mid.safeAreaLayoutGuide();
    safe.topAnchor().constraintEqualToAnchor(&g.topAnchor()).setActive(true);
    safe.leadingAnchor().constraintEqualToAnchor(&g.leadingAnchor()).setActive(true);
    safe.bottomAnchor().constraintEqualToAnchor(&g.bottomAnchor()).setActive(true);
    safe.trailingAnchor().constraintEqualToAnchor(&g.trailingAnchor()).setActive(true);
    let panes: Vec<Pane> = PAGES.iter().map(|p| pane(p.0)).collect();
    for p in &panes {
        mid.addSubview(&p.list.scroll);
    }
    let head = Canvas::new("", does());
    mid.addSubview(&head);
    let rule = NSBox::initWithFrame(NSBox::alloc(m), area(100.0, 1.0));
    rule.setBoxType(NSBoxType::Separator);
    mid.addSubview(&rule);
    let cover = Canvas::new("", does());
    cover.setHidden(true);
    mid.addSubview(&cover);
    let bar = Canvas::new("", does());
    let glass = on_glass(&bar, size_of::BAR / 2.0);
    glass.setTranslatesAutoresizingMaskIntoConstraints(true);
    glass.setHidden(true);
    mid.addSubview(&glass);

    // The sidebar.
    let mut rows = Rows::new(|| win(|w| w.nodes.borrow().len()).unwrap_or(0), side_row);
    rows.height = Some(Box::new(|n| {
        win(|w| match w.nodes.borrow().get(n) {
            Some(Node::Head(_)) => 34.0,
            Some(Node::Disk(..)) => 46.0,
            _ => 32.0,
        })
        .unwrap_or(32.0)
    }));
    rows.head = Some(Box::new(|n| win(|w| matches!(w.nodes.borrow().get(n), Some(Node::Head(_)))).unwrap_or(false)));
    rows.fixed = Some(Box::new(|n| win(|w| matches!(w.nodes.borrow().get(n), Some(Node::Disk(..)))).unwrap_or(false)));
    rows.grouped = true;
    rows.picked = Some(Box::new(side_picked));
    let list = kit::list(NSTableViewStyle::SourceList, &[NAME], false, Ways::default(), rows);
    list.table.setAllowsEmptySelection(false);
    list.table.setAccessibilityLabel(Some(&s("Pages and disks")));
    on(&list.table, |_| side_pressed());
    let sv = NSView::initWithFrame(NSView::alloc(m), area(size_of::SIDEBAR, 760.0));
    pin(&list.scroll, &sv, 0.0, 0.0, 0.0, 0.0);

    // The panel.
    let right_side = stage(arrange_panel, size_of::PANEL, 760.0);
    let panel = Canvas::new("", does());
    let panel_scroll = NSScrollView::initWithFrame(NSScrollView::alloc(m), area(size_of::PANEL, 760.0));
    panel_scroll.setDocumentView(Some(&panel));
    panel_scroll.setDrawsBackground(false);
    panel_scroll.setHasVerticalScroller(true);
    panel_scroll.setAutohidesScrollers(true);
    panel_scroll.setBorderType(NSBorderType::NoBorder);
    right_side.addSubview(&panel_scroll);

    let split = NSSplitViewController::new(m);
    let a = NSSplitViewItem::sidebarWithViewController(&controller(&sv));
    a.setMinimumThickness(200.0);
    a.setMaximumThickness(280.0);
    let b = NSSplitViewItem::splitViewItemWithViewController(&controller(&mid));
    b.setMinimumThickness(500.0);
    let c = NSSplitViewItem::inspectorWithViewController(&controller(&right_side));
    c.setMinimumThickness(270.0);
    c.setMaximumThickness(380.0);
    c.setCanCollapse(true);
    split.addSplitViewItem(&a);
    split.addSplitViewItem(&b);
    split.addSplitViewItem(&c);
    split.splitView().setAutosaveName(Some(&s("EgretSplit3")));

    let mask = NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Miniaturizable | NSWindowStyleMask::Resizable | NSWindowStyleMask::FullSizeContentView;
    let w = unsafe { NSWindow::initWithContentRect_styleMask_backing_defer(NSWindow::alloc(m), area(1200.0, 780.0), mask, NSBackingStoreType::Buffered, false) };
    unsafe { w.setReleasedWhenClosed(false) };
    w.setTitle(&s("Free Up Space"));
    w.setContentViewController(Some(&split));
    w.setContentSize(size(1200.0, 780.0));
    w.setContentMinSize(size(990.0, 520.0));
    w.setTabbingMode(NSWindowTabbingMode::Disallowed);
    let tb = NSToolbar::initWithIdentifier(NSToolbar::alloc(m), &s("Egret3"));
    app::with_delegate(|d| tb.setDelegate(Some(ProtocolObject::from_ref(d))));
    tb.setDisplayMode(NSToolbarDisplayMode::IconOnly);
    tb.setAllowsUserCustomization(false);
    w.setToolbar(Some(&tb));
    w.setToolbarStyle(NSWindowToolbarStyle::Unified);
    w.center();
    w.setFrameAutosaveName(&s("EgretWindow3"));
    Win { win: w, side: list, nodes: RefCell::default(), stage: mid, safe, head, rule, panes, shown: Cell::new(None), cover, bar, glass, panel, panel_scroll, panel_item: c, quiet: Cell::new(false), _bar: tb }
}

// ---- questions -------------------------------------------------------------------------------------------------------------

fn alert(head: &str, text: &str) -> Retained<NSAlert> {
    let a = NSAlert::new(mtm());
    a.setMessageText(&s(head));
    a.setInformativeText(&s(text));
    a
}

fn begin(a: &NSAlert, then: impl Fn(NSModalResponse) + 'static) {
    let then = Rc::new(then);
    let b = block2::RcBlock::new(move |r: NSModalResponse| {
        let then = crate::util::Carry(then.clone());
        // Once the sheet is gone, so that the next one can come.
        on_main(move || (then.take())(r));
    });
    win(|w| a.beginSheetModalForWindow_completionHandler(&w.win, Some(&b)));
}

pub fn say(head: &str, text: &str) {
    begin(&alert(head, text), |_| {});
}

/// `last` is for what can't be undone: the Return key does not answer it.
pub fn ask(head: &str, text: &str, yes: &str, last: bool, then: impl Fn() + 'static) {
    let a = alert(head, text);
    a.setAlertStyle(NSAlertStyle::Warning);
    let b = a.addButtonWithTitle(&s(yes));
    if last {
        b.setHasDestructiveAction(true);
        b.setKeyEquivalent(&s(""));
    }
    a.addButtonWithTitle(&s("Cancel"));
    begin(&a, move |r| {
        if r == NSAlertFirstButtonReturn {
            then();
        }
    });
}

/// Long text to read and copy.
pub fn long(head: &str, text: &str) {
    let a = alert(head, "");
    let sc = NSTextView::scrollableTextView(mtm());
    sc.setFrame(area(620.0, 380.0));
    if let Some(t) = sc.documentView().and_then(|v| v.downcast::<NSTextView>().ok()) {
        t.setEditable(false);
        t.setString(&s(text));
        t.setFont(Some(&NSFont::monospacedSystemFontOfSize_weight(11.0, unsafe { NSFontWeightRegular })));
    }
    a.setAccessoryView(Some(&sc));
    a.addButtonWithTitle(&s("Done"));
    a.addButtonWithTitle(&s("Copy"));
    let text = text.to_string();
    begin(&a, move |r| {
        if r == NSAlertSecondButtonReturn {
            let p = NSPasteboard::generalPasteboard();
            p.clearContents();
            p.setString_forType(&s(&text), unsafe { NSPasteboardTypeString });
        }
    });
}


/// What looks out of place in the window, for the report.
pub fn faults() -> String {
    let missing = kit::missing();
    let bad = win(|w| {
        w.win.contentView().map(|v| {
            v.layoutSubtreeIfNeeded();
            let mut bad = kit::look_over(&v);
            let f = w.stage.frame().size;
            let p = w.panes.iter().find(|p| Some(p.page) == w.shown.get());
            let cols = p.map_or(String::new(), |p| (0..p.list.table.numberOfColumns()).map(|n| p.list.table.rectOfColumn(n)).map(|r| format!("{:.0}+{:.0}", r.origin.x, r.size.width)).collect::<Vec<_>>().join(" "));
            bad.push(format!("[middle {:.0} by {:.0}, {:.0} under the toolbar, head {:.0} high, columns {cols}, panel {:.0}, glass {}]", f.width, f.height, w.safe.frame().origin.y, w.head.frame().size.height, w.panel_scroll.contentSize().width, w.glass.class().name().to_string_lossy()));
            bad
        })
    })
    .flatten()
    .unwrap_or_else(|| vec!["the window could not be built".into()]);
    format!("Symbols missing: {}. Out of place: {}\n", if missing.is_empty() { "none".into() } else { missing.join(", ") }, bad.join("; "))
}
