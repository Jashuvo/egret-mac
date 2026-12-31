//! Small helpers around Apple's own controls: text styles, colours, symbols, layout and tables. Taken over from
//! Magpie, where they have run on a real Mac.
use crate::util::{guard, log};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, ProtocolObject, Sel};
use objc2::{define_class, msg_send, sel, AllocAnyThread, ClassType, DefinedClass, MainThreadMarker, MainThreadOnly, Message};
use objc2_app_kit::*;
use objc2_foundation::*;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;

/// One of the system's text styles.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Style {
    Headline,
    Body,
    Small,
}

/// One of the system's text colours.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ink {
    First,
    Second,
}

pub fn s(t: &str) -> Retained<NSString> {
    NSString::from_str(t)
}

pub fn mtm() -> MainThreadMarker {
    MainThreadMarker::new().expect("main thread")
}

pub fn size(w: f64, h: f64) -> NSSize {
    NSSize::new(w, h)
}
pub fn area(w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(0.0, 0.0), size(w, h))
}

// ---- text ---------------------------------------------------------------------------------------------------

thread_local! {
    static FONTS: RefCell<HashMap<Style, Retained<NSFont>>> = RefCell::default();
    static ICONS: RefCell<HashMap<String, Retained<NSImage>>> = RefCell::default();
    static MISSING: RefCell<Vec<String>> = const { RefCell::new(vec![]) };
}

/// The system's own text styles, so sizes follow macOS.
pub fn font(st: Style) -> Retained<NSFont> {
    if let Some(f) = FONTS.with(|c| c.borrow().get(&st).cloned()) {
        return f;
    }
    let of = |t: &NSFontTextStyle| unsafe { NSFont::preferredFontForTextStyle_options(t, &NSDictionary::new()) };
    let f = unsafe {
        match st {
            Style::Headline => of(NSFontTextStyleHeadline),
            Style::Body => of(NSFontTextStyleBody),
            Style::Small => of(NSFontTextStyleSubheadline),
        }
    };
    FONTS.with(|c| c.borrow_mut().insert(st, f.clone()));
    f
}

pub fn ink(i: Ink) -> Retained<NSColor> {
    match i {
        Ink::First => NSColor::labelColor(),
        Ink::Second => NSColor::secondaryLabelColor(),
    }
}

/// One line of text that ends in … when there is no room.
pub fn label(t: &str, st: Style, k: Ink) -> Retained<NSTextField> {
    let l = NSTextField::labelWithString(&s(t), mtm());
    l.setFont(Some(&font(st)));
    l.setTextColor(Some(&ink(k)));
    l.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
    l.setTranslatesAutoresizingMaskIntoConstraints(false);
    l.setContentCompressionResistancePriority_forOrientation(240.0, NSLayoutConstraintOrientation::Horizontal);
    l
}

pub fn set_text(l: &NSTextField, t: &str) {
    if l.stringValue().to_string() != t {
        l.setStringValue(&s(t));
    }
}

// ---- symbols and small pictures --------------------------------------------------------------------------------

/// One of Apple's symbols. A name this Mac does not know gives a plain square and a line in the report.
pub fn symbol(name: &str, say: &str) -> Retained<NSImage> {
    let words = (!say.is_empty()).then(|| s(say));
    if let Some(i) = NSImage::imageWithSystemSymbolName_accessibilityDescription(&s(name), words.as_deref()) {
        return i;
    }
    MISSING.with(|m| {
        let mut m = m.borrow_mut();
        if !m.iter().any(|x| x == name) {
            m.push(name.into());
            log(&format!("this Mac has no symbol called {name}"));
        }
    });
    NSImage::imageWithSystemSymbolName_accessibilityDescription(&s("square"), words.as_deref()).unwrap_or_else(|| NSImage::initWithSize(NSImage::alloc(), size(16.0, 16.0)))
}

/// Symbols this Mac turned out not to have.
pub fn missing() -> Vec<String> {
    for n in ALL_SYMBOLS {
        let _ = symbol(n, "");
    }
    MISSING.with(|m| m.borrow().clone())
}

pub fn image_view(i: Option<&NSImage>) -> Retained<NSImageView> {
    let v = NSImageView::initWithFrame(NSImageView::alloc(mtm()), area(16.0, 16.0));
    v.setImage(i);
    v.setEditable(false);
    v.setImageScaling(NSImageScaling::ScaleProportionallyDown);
    v.setTranslatesAutoresizingMaskIntoConstraints(false);
    v
}

/// Whether an object answers to a message. For what only a newer macOS has.
pub fn can(o: &AnyObject, what: Sel) -> bool {
    unsafe { msg_send![o, respondsToSelector: what] }
}

/// Every symbol Egret uses, so that the check can tell when a Mac lacks one.
pub const ALL_SYMBOLS: &[&str] = egret_core::desk::SIGNS;

/// Keeps a picture in memory at the one small size it is used at. App icons come in sizes up to very large.
fn shrunk(whole: &NSImage, side: f64) -> Retained<NSImage> {
    // Twice as many dots, for sharp screens.
    let mut r = area(side * 2.0, side * 2.0);
    if let Some(c) = unsafe { whole.CGImageForProposedRect_context_hints(&mut r, None, None) } {
        return NSImage::initWithCGImage_size(NSImage::alloc(), &c, size(side, side));
    }
    let i = whole.copy();
    i.setSize(size(side, side));
    i
}

pub fn kept_image(key: String, make: impl FnOnce() -> Option<Retained<NSImage>>) -> Option<Retained<NSImage>> {
    if let Some(i) = ICONS.with(|c| c.borrow().get(&key).cloned()) {
        return Some(i);
    }
    let i = make()?;
    ICONS.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() > 400 {
            c.clear();
        }
        c.insert(key, i.clone());
    });
    Some(i)
}

pub fn app_icon(id: &str, side: f64) -> Option<Retained<NSImage>> {
    if id.is_empty() {
        return None;
    }
    kept_image(format!("a{side}{id}"), || {
        let p = NSWorkspace::sharedWorkspace().URLForApplicationWithBundleIdentifier(&s(id))?.path()?;
        Some(shrunk(&NSWorkspace::sharedWorkspace().iconForFile(&p), side))
    })
}

/// The picture Finder shows for this place. Folders that look alike share one.
pub fn file_icon(p: &str, side: f64) -> Option<Retained<NSImage>> {
    kept_image(format!("f{side}{p}"), || std::path::Path::new(p).symlink_metadata().ok().map(|_| shrunk(&NSWorkspace::sharedWorkspace().iconForFile(&s(p)), side)))
}

/// A view on glass made by macOS, or on its blur where there is none.
pub fn on_glass(inside: &NSView, radius: f64) -> Retained<NSView> {
    let m = mtm();
    if objc2::runtime::AnyClass::get(c"NSGlassEffectView").is_some() {
        let made = guard("glass", || {
            let g = NSGlassEffectView::initWithFrame(NSGlassEffectView::alloc(m), area(300.0, 64.0));
            g.setCornerRadius(radius);
            // Only what is inside as its content is sure to stand above the glass.
            g.setContentView(Some(inside));
            pin_only(inside, &g);
            g
        });
        if let Some(g) = made {
            return Retained::into_super(g);
        }
        inside.removeFromSuperview();
    }
    let v = NSVisualEffectView::initWithFrame(NSVisualEffectView::alloc(m), area(300.0, 64.0));
    v.setMaterial(NSVisualEffectMaterial::Popover);
    v.setBlendingMode(NSVisualEffectBlendingMode::WithinWindow);
    v.setState(NSVisualEffectState::Active);
    v.setWantsLayer(true);
    if let Some(l) = v.layer() {
        let _: () = unsafe { msg_send![&*l, setCornerRadius: radius] };
        l.setMasksToBounds(true);
    }
    pin(inside, &v, 0.0, 0.0, 0.0, 0.0);
    Retained::into_super(v)
}

fn pin_only(a: &NSView, b: &NSView) {
    a.setTranslatesAutoresizingMaskIntoConstraints(false);
    a.topAnchor().constraintEqualToAnchor(&b.topAnchor()).setActive(true);
    a.leadingAnchor().constraintEqualToAnchor(&b.leadingAnchor()).setActive(true);
    a.bottomAnchor().constraintEqualToAnchor(&b.bottomAnchor()).setActive(true);
    a.trailingAnchor().constraintEqualToAnchor(&b.trailingAnchor()).setActive(true);
}

// ---- layout -----------------------------------------------------------------------------------------------------

fn put(parent: &NSView, child: &NSView) {
    child.setTranslatesAutoresizingMaskIntoConstraints(false);
    if unsafe { child.superview() }.is_none_or(|p| !std::ptr::eq(&*p, parent)) {
        parent.addSubview(child);
    }
}

/// Places `child` inside `parent`, this far from its top, left, bottom and right.
pub fn pin(child: &NSView, parent: &NSView, t: f64, l: f64, b: f64, r: f64) {
    put(parent, child);
    child.topAnchor().constraintEqualToAnchor_constant(&parent.topAnchor(), t).setActive(true);
    child.leadingAnchor().constraintEqualToAnchor_constant(&parent.leadingAnchor(), l).setActive(true);
    child.bottomAnchor().constraintEqualToAnchor_constant(&parent.bottomAnchor(), -b).setActive(true);
    child.trailingAnchor().constraintEqualToAnchor_constant(&parent.trailingAnchor(), -r).setActive(true);
}

pub fn left(child: &NSView, parent: &NSView, by: f64) {
    put(parent, child);
    child.leadingAnchor().constraintEqualToAnchor_constant(&parent.leadingAnchor(), by).setActive(true);
}
pub fn right(child: &NSView, parent: &NSView, by: f64) {
    put(parent, child);
    child.trailingAnchor().constraintEqualToAnchor_constant(&parent.trailingAnchor(), -by).setActive(true);
}
pub fn top(child: &NSView, parent: &NSView, by: f64) {
    put(parent, child);
    child.topAnchor().constraintEqualToAnchor_constant(&parent.topAnchor(), by).setActive(true);
}
pub fn bottom(child: &NSView, parent: &NSView, by: f64) {
    put(parent, child);
    child.bottomAnchor().constraintEqualToAnchor_constant(&parent.bottomAnchor(), -by).setActive(true);
}
pub fn middle(child: &NSView, parent: &NSView) {
    put(parent, child);
    child.centerYAnchor().constraintEqualToAnchor(&parent.centerYAnchor()).setActive(true);
}
/// `b` starts this far to the right of `a`.
pub fn after(b: &NSView, a: &NSView, by: f64) {
    b.leadingAnchor().constraintEqualToAnchor_constant(&a.trailingAnchor(), by).setActive(true);
}
/// `b` starts at least this far to the right of `a`.
pub fn clear_of(b: &NSView, a: &NSView, by: f64) {
    b.leadingAnchor().constraintGreaterThanOrEqualToAnchor_constant(&a.trailingAnchor(), by).setActive(true);
}
pub fn wide(v: &NSView, w: f64) -> Retained<NSLayoutConstraint> {
    v.setTranslatesAutoresizingMaskIntoConstraints(false);
    let c = v.widthAnchor().constraintEqualToConstant(w);
    c.setActive(true);
    c
}
pub fn tall(v: &NSView, h: f64) -> Retained<NSLayoutConstraint> {
    v.setTranslatesAutoresizingMaskIntoConstraints(false);
    let c = v.heightAnchor().constraintEqualToConstant(h);
    c.setActive(true);
    c
}

// ---- buttons and what they do -----------------------------------------------------------------------------------------

type Does = Box<dyn Fn(&AnyObject)>;

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "EgretHook"]
    #[ivars = Does]
    struct Hook;

    unsafe impl NSObjectProtocol for Hook {}

    impl Hook {
        #[unsafe(method(fire:))]
        fn fire(&self, from: Option<&AnyObject>) {
            if let Some(o) = from {
                // What it does can take the control itself away, and this with it. Both stay until it is over.
                let _both = (self.retain(), o.retain());
                guard("a button", || (self.ivars())(o));
            }
        }
    }
);

static KEPT_BY: u8 = 0;

/// Runs `f` when this control (or menu item, or toolbar item) is used. It lives as long as the control does.
pub fn on(o: &AnyObject, f: impl Fn(&AnyObject) + 'static) {
    let h = Hook::alloc(mtm()).set_ivars(Box::new(f) as Does);
    let h: Retained<Hook> = unsafe { msg_send![super(h), init] };
    unsafe {
        let _: () = msg_send![o, setTarget: &*h];
        let _: () = msg_send![o, setAction: sel!(fire:)];
        objc2::ffi::objc_setAssociatedObject(o as *const AnyObject as *mut AnyObject, (&raw const KEPT_BY).cast(), Retained::as_ptr(&h) as *mut AnyObject, objc2::ffi::OBJC_ASSOCIATION_RETAIN_NONATOMIC);
    }
}

// ---- tables ----------------------------------------------------------------------------------------------------------------

type View = Retained<NSView>;

/// A column: its name for the cells, what stands over it, and how wide it is. The first one takes the room that is left.
#[derive(Clone, Copy)]
pub struct Col {
    pub id: &'static str,
    pub title: &'static str,
    pub wide: f64,
    pub right: bool,
}

/// What a table asks for and tells. Only the parts that are set count as answered.
pub struct Rows {
    pub count: Box<dyn Fn() -> usize>,
    /// The cell in this row and the column of this name.
    pub view: Box<dyn Fn(&NSTableView, usize, &str) -> Option<View>>,
    pub height: Option<Box<dyn Fn(usize) -> f64>>,
    /// Rows that are only headings and can't be chosen.
    pub head: Option<Box<dyn Fn(usize) -> bool>>,
    /// Rows that can be pressed but not chosen.
    pub fixed: Option<Box<dyn Fn(usize) -> bool>>,
    /// macOS draws the headings its own way, as in a sidebar.
    pub grouped: bool,
    pub picked: Option<Box<dyn Fn()>>,
    /// What typing goes by.
    pub says: Option<Box<dyn Fn(usize) -> String>>,
    /// The head of a column was pressed.
    pub sorted: Option<Box<dyn Fn(&str)>>,
}

impl Rows {
    pub fn new(count: impl Fn() -> usize + 'static, view: impl Fn(&NSTableView, usize, &str) -> Option<View> + 'static) -> Rows {
        Rows { count: Box::new(count), view: Box::new(view), height: None, head: None, fixed: None, grouped: false, picked: None, says: None, sorted: None }
    }
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "EgretRows"]
    #[ivars = Rows]
    pub struct Source;

    unsafe impl NSObjectProtocol for Source {}

    impl Source {
        /// A table only asks what its source says it can answer.
        #[unsafe(method(respondsToSelector:))]
        fn responds(&self, what: Option<Sel>) -> bool {
            match what.and_then(|w| answers(self.ivars(), w)) {
                Some(yes) => yes,
                None => unsafe { msg_send![super(self), respondsToSelector: what] },
            }
        }
    }

    unsafe impl NSControlTextEditingDelegate for Source {}

    unsafe impl NSTableViewDataSource for Source {
        #[unsafe(method(numberOfRowsInTableView:))]
        fn number_of_rows(&self, _t: &NSTableView) -> NSInteger {
            guard("rows", || (self.ivars().count)()).unwrap_or(0) as NSInteger
        }
    }

    unsafe impl NSTableViewDelegate for Source {
        #[unsafe(method_id(tableView:viewForTableColumn:row:))]
        fn view_for(&self, t: &NSTableView, c: Option<&NSTableColumn>, row: NSInteger) -> Option<View> {
            guard("a row", || {
                let id = c.map(|c| c.identifier().to_string()).unwrap_or_default();
                (self.ivars().view)(t, row as usize, &id)
            })
            .flatten()
        }
        #[unsafe(method(tableView:heightOfRow:))]
        fn height_of(&self, _t: &NSTableView, row: NSInteger) -> f64 {
            // Zero or less would stop the app here.
            guard("a row", || self.ivars().height.as_ref().map_or(24.0, |h| h(row as usize))).unwrap_or(24.0).max(1.0)
        }
        #[unsafe(method(tableView:isGroupRow:))]
        fn is_group(&self, _t: &NSTableView, row: NSInteger) -> bool {
            guard("a row", || self.ivars().head.as_ref().is_some_and(|h| h(row as usize))).unwrap_or(false)
        }
        #[unsafe(method(tableView:shouldSelectRow:))]
        fn should_select(&self, _t: &NSTableView, row: NSInteger) -> bool {
            !guard("a row", || [&self.ivars().head, &self.ivars().fixed].iter().any(|x| x.as_ref().is_some_and(|h| h(row as usize)))).unwrap_or(false)
        }
        #[unsafe(method_id(tableView:typeSelectStringForTableColumn:row:))]
        fn type_select(&self, _t: &NSTableView, c: Option<&NSTableColumn>, row: NSInteger) -> Option<Retained<NSString>> {
            guard("typing", || {
                let first = c.is_some_and(|c| c.identifier().to_string() == "name");
                self.ivars().says.as_ref().filter(|_| first).map(|f| s(&f(row as usize)))
            })
            .flatten()
        }
        #[unsafe(method(tableView:didClickTableColumn:))]
        fn column_pressed(&self, _t: &NSTableView, c: &NSTableColumn) {
            guard("a column", || {
                if let Some(f) = &self.ivars().sorted {
                    f(&c.identifier().to_string())
                }
            });
        }
        #[unsafe(method(tableViewSelectionDidChange:))]
        fn selection_changed(&self, _n: &NSNotification) {
            guard("choosing a row", || {
                if let Some(f) = &self.ivars().picked {
                    f()
                }
            });
        }
    }
);

/// Whether a source answers one of the questions that not every table wants answered.
fn answers(i: &Rows, what: Sel) -> Option<bool> {
    if what == sel!(tableView:heightOfRow:) {
        Some(i.height.is_some())
    } else if what == sel!(tableView:isGroupRow:) {
        Some(i.grouped && i.head.is_some())
    } else if what == sel!(tableView:shouldSelectRow:) {
        Some(i.head.is_some())
    } else if what == sel!(tableView:typeSelectStringForTableColumn:row:) {
        Some(i.says.is_some())
    } else if what == sel!(tableView:didClickTableColumn:) {
        Some(i.sorted.is_some())
    } else {
        None
    }
}

/// How a table behaves with the mouse and keys.
#[derive(Default)]
pub struct Ways {
    /// True when the key was used. With it: Command, and Option.
    pub key: Option<Box<dyn Fn(u16, bool, bool) -> bool>>,
    /// The menu of what is picked.
    pub menu: Option<Box<dyn Fn() -> Option<Retained<NSMenu>>>>,
    /// Set while the columns are being fitted, since that sizes the table too.
    pub fitting: Cell<bool>,
}

define_class!(
    #[unsafe(super(NSTableView, NSControl, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "EgretTable"]
    #[ivars = Ways]
    pub struct Table;

    unsafe impl NSObjectProtocol for Table {}

    impl Table {
        /// The columns always take the whole width.
        #[unsafe(method(setFrameSize:))]
        fn set_frame_size(&self, z: NSSize) {
            let _: () = unsafe { msg_send![super(self), setFrameSize: z] };
            self.refit();
        }
        #[unsafe(method(keyDown:))]
        fn key_down(&self, e: &NSEvent) {
            let f = e.modifierFlags();
            let (cmd, opt) = (f.contains(NSEventModifierFlags::Command), f.contains(NSEventModifierFlags::Option));
            let used = !f.contains(NSEventModifierFlags::Control) && self.ivars().key.as_ref().is_some_and(|k| guard("a key", || k(e.keyCode(), cmd, opt)).unwrap_or(false));
            if !used {
                let _: () = unsafe { msg_send![super(self), keyDown: e] };
            }
        }
        /// As in Finder: a press with the other button on something not picked picks it first.
        #[unsafe(method_id(menuForEvent:))]
        fn menu_for(&self, e: &NSEvent) -> Option<Retained<NSMenu>> {
            guard("a menu", || {
                let make = self.ivars().menu.as_ref()?;
                let row = self.rowAtPoint(self.convertPoint_fromView(e.locationInWindow(), None));
                if row < 0 {
                    return None;
                }
                if !self.isRowSelected(row) {
                    self.selectRowIndexes_byExtendingSelection(&NSIndexSet::indexSetWithIndex(row as usize), false);
                }
                self.isRowSelected(row).then(make).flatten()
            })
            .flatten()
        }

        #[unsafe(method(copy:))]
        fn copy(&self, _o: Option<&AnyObject>) {
            guard("copying", crate::app::copy);
        }

        // Quick Look asks along the chain of whoever has the keyboard.
        #[unsafe(method(acceptsPreviewPanelControl:))]
        fn takes_preview(&self, _p: Option<&AnyObject>) -> bool {
            self.ivars().menu.is_some()
        }
        #[unsafe(method(beginPreviewPanelControl:))]
        fn begins_preview(&self, p: Option<&AnyObject>) {
            guard("Quick Look", || crate::quick::begin(p));
        }
        #[unsafe(method(endPreviewPanelControl:))]
        fn ends_preview(&self, p: Option<&AnyObject>) {
            guard("Quick Look", || crate::quick::end(p));
        }
    }
);

impl Table {
    pub fn refit(&self) {
        if !self.ivars().fitting.replace(true) {
            guard("a column", || self.fit());
            self.ivars().fitting.set(false);
        }
    }
    /// Gives the first column the room the others leave.
    fn fit(&self) {
        let n = self.numberOfColumns();
        if n == 1 {
            return self.sizeLastColumnToFit();
        }
        if n < 2 {
            return;
        }
        let (first, last) = (self.rectOfColumn(0), self.rectOfColumn(n - 1));
        // As much room at the right as macOS leaves at the left. The table itself never gets narrower than its columns,
        // so what counts is the part of it that can be seen.
        let seen = unsafe { self.superview() }.map_or(0.0, |v| v.bounds().size.width);
        if seen < 50.0 {
            return;
        }
        let off = seen - first.origin.x - (last.origin.x + last.size.width);
        if off.abs() > 0.5 {
            if let Some(c) = self.tableColumns().firstObject() {
                c.setWidth((c.width() + off).max(150.0));
            }
        }
    }
}

pub struct List {
    pub table: Retained<Table>,
    pub scroll: Retained<NSScrollView>,
    /// The table does not keep its source alive itself.
    _source: Retained<Source>,
}

/// A table in a scroll view. `heads`: with a title over each column.
pub fn list(style: NSTableViewStyle, cols: &[Col], heads: bool, ways: Ways, rows: Rows) -> List {
    let m = mtm();
    let t = Table::alloc(m).set_ivars(ways);
    let t: Retained<Table> = unsafe { msg_send![super(t), initWithFrame: area(300.0, 300.0)] };
    // The columns are fitted once they are all there.
    t.ivars().fitting.set(true);
    for (n, c) in cols.iter().enumerate() {
        let col = NSTableColumn::initWithIdentifier(NSTableColumn::alloc(m), &s(c.id));
        col.setTitle(&s(c.title));
        if c.right {
            col.headerCell().setAlignment(NSTextAlignment::Right);
        }
        col.setEditable(false);
        if n == 0 {
            col.setResizingMask(NSTableColumnResizingOptions::AutoresizingMask);
            col.setMinWidth(40.0);
            col.setMaxWidth(10_000.0);
            col.setWidth(c.wide);
        } else {
            col.setResizingMask(NSTableColumnResizingOptions(0));
            col.setMinWidth(c.wide);
            col.setMaxWidth(c.wide);
            col.setWidth(c.wide);
        }
        t.addTableColumn(&col);
    }
    t.setColumnAutoresizingStyle(if cols.len() == 1 { NSTableViewColumnAutoresizingStyle::LastColumnOnlyAutoresizingStyle } else { NSTableViewColumnAutoresizingStyle::NoColumnAutoresizing });
    if !heads {
        t.setHeaderView(None);
    }
    t.setStyle(style);
    t.setBackgroundColor(&NSColor::clearColor());
    t.setUsesAlternatingRowBackgroundColors(false);
    t.setIntercellSpacing(size(0.0, 0.0));
    t.setFloatsGroupRows(false);
    t.setAllowsColumnReordering(false);
    t.setAllowsColumnResizing(false);
    t.setFocusRingType(NSFocusRingType::None);
    let source = Source::alloc(m).set_ivars(rows);
    let source: Retained<Source> = unsafe { msg_send![super(source), init] };
    unsafe {
        t.setDataSource(Some(ProtocolObject::from_ref(&*source)));
        t.setDelegate(Some(ProtocolObject::from_ref(&*source)));
    }
    let scroll = NSScrollView::initWithFrame(NSScrollView::alloc(m), area(300.0, 300.0));
    scroll.setDocumentView(Some(&t));
    scroll.setDrawsBackground(false);
    scroll.setHasVerticalScroller(true);
    scroll.setAutohidesScrollers(true);
    scroll.setBorderType(NSBorderType::NoBorder);
    scroll.setTranslatesAutoresizingMaskIntoConstraints(false);
    t.ivars().fitting.set(false);
    t.fit();
    List { table: t, scroll, _source: source }
}

/// Runs `f` on a double click.
pub fn on_double(t: &NSTableView, f: impl Fn() + 'static) {
    let h = Hook::alloc(mtm()).set_ivars(Box::new(move |_: &AnyObject| f()) as Does);
    let h: Retained<Hook> = unsafe { msg_send![super(h), init] };
    unsafe {
        let _: () = msg_send![t, setTarget: &*h];
        let _: () = msg_send![t, setDoubleAction: sel!(fire:)];
        objc2::ffi::objc_setAssociatedObject(t as *const NSTableView as *mut AnyObject, (&raw const KEPT_BY).cast(), Retained::as_ptr(&h) as *mut AnyObject, objc2::ffi::OBJC_ASSOCIATION_RETAIN_NONATOMIC);
    }
}

pub fn indexes(v: impl IntoIterator<Item = usize>) -> Retained<NSIndexSet> {
    let i = NSMutableIndexSet::new();
    for n in v {
        i.addIndex(n);
    }
    Retained::into_super(i)
}

impl List {
    /// The rows that are picked.
    pub fn picked(&self) -> Vec<usize> {
        let i = self.table.selectedRowIndexes();
        let mut v = Vec::with_capacity(i.count());
        let mut n = i.firstIndex();
        while n != NSNotFound as usize {
            v.push(n);
            n = i.indexGreaterThanIndex(n);
        }
        v
    }
    /// Picks these rows and no others. `show`: brings the first into view.
    pub fn pick(&self, rows: &[usize], show: bool) {
        if self.picked() != rows {
            self.table.selectRowIndexes_byExtendingSelection(&indexes(rows.iter().copied()), false);
        }
        if let Some(r) = rows.first().filter(|_| show) {
            self.table.scrollRowToVisible(*r as NSInteger);
        }
    }
    /// From the old rows to the new ones. `slide`: what went slides away, what came slides in.
    pub fn change(&self, old: &[String], new: &[String], slide: bool) {
        let t = &self.table;
        let sub = |a: &[String], b: &[String]| {
            // Where the lines of `b` that `a` lacks lie, when all of `a` stands in `b` in the same order.
            let (mut i, mut extra) = (0, vec![]);
            for (n, x) in b.iter().enumerate() {
                if a.get(i) == Some(x) { i += 1 } else { extra.push(n) }
            }
            (i == a.len()).then_some(extra)
        };
        let all = || {
            // The rows that stay may say something else now.
            let cols = indexes(0..t.numberOfColumns().max(0) as usize);
            t.reloadDataForRowIndexes_columnIndexes(&indexes(0..new.len()), &cols);
        };
        if old == new {
            return all();
        }
        let few = |v: &[usize]| slide && !v.is_empty() && v.len() <= 300;
        let how = NSTableViewAnimationOptions::EffectFade | NSTableViewAnimationOptions::SlideUp;
        if let Some(gone) = sub(new, old).filter(|v| few(v) && !new.is_empty()) {
            t.beginUpdates();
            t.removeRowsAtIndexes_withAnimation(&indexes(gone), how);
            t.endUpdates();
            all();
        } else if let Some(came) = sub(old, new).filter(|v| few(v) && !old.is_empty()) {
            t.beginUpdates();
            t.insertRowsAtIndexes_withAnimation(&indexes(came), how);
            t.endUpdates();
            all();
        } else {
            t.reloadData();
        }
    }
    /// The small arrow over the column the list is sorted by.
    pub fn arrow(&self, col: &str, down: bool) {
        let i = NSImage::imageNamed(&s(if down { "NSDescendingSortIndicator" } else { "NSAscendingSortIndicator" }));
        for c in self.table.tableColumns().iter() {
            let on = c.identifier().to_string() == col;
            self.table.setIndicatorImage_inTableColumn(if on { i.as_deref() } else { None }, &c);
            if on {
                self.table.setHighlightedTableColumn(Some(&c));
            }
        }
    }
}

/// A view to use again for another row, or a new one.
pub fn reuse<T: objc2::DowncastTarget + ClassType>(t: &NSTableView, name: &str, make: impl FnOnce() -> Retained<T>) -> Retained<T>
where
    T: AsRef<NSView>,
{
    if let Some(v) = unsafe { t.makeViewWithIdentifier_owner(&s(name), None) }.and_then(|v| v.downcast::<T>().ok()) {
        return v;
    }
    let v = make();
    v.as_ref().setIdentifier(Some(&s(name)));
    v
}

// ---- looking over what was built ----------------------------------------------------------------------------------------------

/// Goes through a window's controls and tells what looks wrong: places macOS could not work out, text cut
/// off that should not be, controls hanging outside their parent. For the report, since nobody can see it from afar.
pub fn look_over(v: &NSView) -> Vec<String> {
    let mut bad = vec![];
    walk(v, &mut bad, 0);
    bad.sort();
    bad.dedup();
    bad
}

fn walk(v: &NSView, bad: &mut Vec<String>, deep: usize) {
    if v.isHidden() || deep > 40 {
        return;
    }
    let class = v.class().name().to_string_lossy().into_owned();
    let name = v.identifier().map_or(class.clone(), |i| format!("{class} {i}"));
    if v.hasAmbiguousLayout() {
        bad.push(format!("no sure place: {name}"));
    }
    let b = v.frame();
    if let Some(p) = unsafe { v.superview() } {
        let o = p.bounds();
        // What scrolls is larger than where it stands, and a button's inner words are macOS's own matter.
        let own = ["NSScroll", "NSClip", "_NS", "NSTable", "NSText", "NSButtonText", "EgretTable"].iter().any(|x| class.starts_with(x));
        if !own && v.downcast_ref::<NSControl>().is_some() && b.size.width > 0.0 && (b.origin.x < -2.0 || b.origin.x + b.size.width > o.size.width + 2.0 || b.origin.y < -2.0 || b.origin.y + b.size.height > o.size.height + 2.0) {
            bad.push(format!("sticks out: {name}"));
        }
    }
    if let Some(t) = v.downcast_ref::<NSButton>() {
        let need = t.intrinsicContentSize().width;
        if b.size.width + 1.0 < need {
            bad.push(format!("cut short by {:.0}: a button", need - b.size.width));
        }
    }
    for c in v.subviews().iter() {
        walk(&c, bad, deep + 1);
    }
}
