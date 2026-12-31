//! Keeps what Egret knows, does what a press asks for, and tells the window when something changed.
use crate::hands::Real;
use crate::kit::*;
use crate::look;
use crate::util::{data_dir, guard, in_background, log, on_main, on_main_after};
use crate::{menus, quick, sys, window};
use egret_core::clean::{self, Hands, Moved, Step};
use egret_core::desk::{Busy, Column, Desk, Toast, Want};
use egret_core::facts::Facts;
use egret_core::find::{Found, Job};
use egret_core::fmt::size;
use egret_core::grow::{self, Look};
use egret_core::remove::Going;
use egret_core::scan::Progress;
use egret_core::scene::{Act, Page};
use egret_core::{keep, squeeze, view};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{define_class, msg_send, sel, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::*;
use objc2_foundation::*;
use std::cell::{Cell, OnceCell, RefCell};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex};

/// After so long the picture of the disk is made anew when the person comes back to the window.
const OLD: i64 = 30 * 60;

/// A name, where it is, its room and what of it is empty.
pub type Disk = (String, String, u64, u64);

struct State {
    desk: RefCell<Desk>,
    /// The look that goes on.
    looking: RefCell<Option<Arc<Progress>>>,
    /// The work that goes on, what it is at, and the bytes it is about.
    working: RefCell<Option<(Arc<Going>, Arc<Mutex<String>>, u64)>>,
    drive: RefCell<Option<String>>,
    disks: RefCell<Vec<Disk>>,
    looks: RefCell<Vec<Look>>,
    delegate: OnceCell<Retained<Delegate>>,
    timer: RefCell<Option<Retained<NSTimer>>>,
    /// macOS lets Egret see all folders.
    sees: Cell<bool>,
    /// The person wants to go on without that.
    partly: Cell<bool>,
    waiting: Cell<bool>,
    /// A look was broken off for some work, and is to be made after it.
    owed: Cell<bool>,
    /// Bytes in use on the disk, known before it is read.
    used: Cell<u64>,
}

thread_local!(static STATE: State = State {
    desk: RefCell::new(Desk::new(look::mac(), look::seconds())),
    looking: RefCell::default(),
    working: RefCell::default(),
    drive: RefCell::default(),
    disks: RefCell::default(),
    looks: RefCell::default(),
    delegate: OnceCell::new(),
    timer: RefCell::default(),
    sees: Cell::new(false),
    partly: Cell::new(false),
    waiting: Cell::new(false),
    owed: Cell::new(false),
    used: Cell::new(0),
});

fn state<R>(f: impl FnOnce(&State) -> R) -> R {
    STATE.with(f)
}
/// Reads what is on the desk. Nothing that asks macOS to draw or to call back may happen inside.
pub fn desk<R>(f: impl FnOnce(&Desk) -> R) -> R {
    state(|s| f(&s.desk.borrow()))
}
fn change<R>(f: impl FnOnce(&mut Desk) -> R) -> R {
    state(|s| f(&mut s.desk.borrow_mut()))
}
pub fn with_delegate<R>(f: impl FnOnce(&Delegate) -> R) -> Option<R> {
    let d = state(|s| s.delegate.get().cloned())?;
    Some(f(&d))
}
fn facts() -> Option<Arc<Facts>> {
    desk(|d| d.facts.clone())
}
fn working() -> bool {
    state(|s| s.working.borrow().is_some())
}
fn is_looking() -> bool {
    state(|s| s.looking.borrow().is_some())
}
pub fn drive() -> Option<String> {
    state(|s| s.drive.borrow().clone())
}
pub fn disks() -> Vec<Disk> {
    state(|s| s.disks.borrow().clone())
}
pub fn sums() -> [u64; 5] {
    desk(|d| d.sums())
}
/// macOS keeps most folders closed, and the person has not said that this is fine.
pub fn hello() -> bool {
    state(|s| !s.sees.get() && !s.partly.get()) && facts().is_none() && !is_looking()
}

// ---- pressed ----------------------------------------------------------------------------------------------------------

pub fn hover(a: Option<Act>) {
    if change(|d| std::mem::replace(&mut d.over, a.clone()) != a) {
        window::draw();
    }
}

/// Everything that can be pressed, wherever it stands.
pub fn perform(a: Act) {
    let want = change(|d| {
        d.now = look::seconds();
        d.press(a)
    });
    match want {
        Want::Nothing => {}
        Want::Show => window::show(),
        Want::Run(steps) => {
            let kept = desk(|d| if d.page == Page::Free { vec![] } else { d.trash_steps().1 });
            go(steps, kept);
        }
        Want::Ask { head, text, yes, steps } => window::ask(&head, &text, &yes, true, move || go(steps.clone(), vec![])),
        Want::QuitFirst { name, id, steps } => quit_first(name, id, steps),
        Want::PutBack(n) => put_back(n),
        Want::Erase { head, moved } => {
            let sum: u64 = moved.iter().map(|m| m.size).sum();
            window::ask(&head, &format!("{} come free. Nothing brings it back after that. What else lies in your Trash stays there.", size(sum)), "Erase", true, move || empty(moved.clone()));
        }
        Want::Say(head, text) => window::say(&head, &text),
        Want::Finder(p) => show_in_finder(&p),
        Want::Quick => quick::toggle(shown()),
        Want::Quit(id) => quit_app(&id),
        Want::Open(id) => open_app(&id),
        Want::Settings(u) => open_url(u),
        Want::Stop => stop(),
        Want::Again => look_again(),
        Want::Access => open_access(),
        Want::Partly => {
            state(|s| s.partly.set(true));
            look_again();
        }
    }
}

/// The rows the person picked.
pub fn pick(ids: Vec<String>) {
    if desk(|d| d.picked() == ids) {
        return;
    }
    change(|d| d.pick(ids));
    window::draw();
    if quick::is_open() {
        quick::follow(shown());
    }
}
/// The box of one line. When that line is one of several picked ones, it goes for them all.
pub fn tick(id: &str) {
    change(|d| {
        let all: Vec<String> = if d.picked().iter().any(|p| p == id) { d.picked().to_vec() } else { vec![id.to_string()] };
        d.tick(&all);
    });
    window::show();
}
pub fn seek(t: &str) {
    if desk(|d| d.search() != t.trim().to_lowercase()) {
        change(|d| d.seek(t));
        window::show();
    }
}
pub fn sort(c: Column) {
    change(|d| d.sort_by(c));
    window::show();
}
pub fn offers() -> Vec<(String, Act)> {
    desk(|d| d.offers())
}
/// Where the picked things lie, as Quick Look needs it.
fn shown() -> Vec<String> {
    let mac = look::mac();
    desk(|d| d.places()).iter().map(|p| mac.io(p).to_string_lossy().into_owned()).collect()
}
/// The names of what is picked, for the clipboard.
pub fn copy() {
    let t = desk(|d| {
        let ids = d.picked();
        d.lines().iter().filter(|l| ids.contains(&l.id)).map(|l| if d.page == Page::Files && !l.place.is_empty() { l.place.clone() } else { l.name.clone() }).collect::<Vec<_>>().join("\n")
    });
    if !t.is_empty() {
        let p = NSPasteboard::generalPasteboard();
        p.clearContents();
        p.setString_forType(&s(&t), unsafe { NSPasteboardTypeString });
    }
}

/// A key pressed in a list. True when it did something.
pub fn key(code: u16, cmd: bool, _opt: bool) -> bool {
    let (page, one) = desk(|d| (d.page, d.picked().first().filter(|_| d.picked().len() == 1).cloned()));
    match (code, cmd) {
        // Return, the arrow to the right, and Command with the arrow down: into it.
        (36 | 76, false) | (125, true) => one.is_some_and(|id| {
            perform(Act::Dive(id));
            true
        }),
        (124, false) if page == Page::Files => one.is_some_and(|id| {
            if desk(|d| d.lines().iter().any(|l| l.id == id && l.deeper)) {
                perform(Act::Dive(id));
            }
            true
        }),
        (123, false) if page == Page::Files => up(),
        // The space bar ticks where there are boxes, and looks into it elsewhere.
        (49, false) => {
            let all = desk(|d| d.picked().to_vec());
            if page == Page::Free {
                change(|d| d.tick(&all));
                window::show();
            } else if !all.is_empty() {
                perform(Act::Quick);
            }
            true
        }
        (51 | 117, _) => {
            if page == Page::Past {
                // What lies in the Trash already can only go for good, and that asks first.
                if let Some(n) = one.and_then(|id| id.strip_prefix("past|")?.parse().ok()) {
                    perform(Act::Erase(Some(n)));
                }
            } else if page != Page::Free && desk(|d| !d.picked().is_empty()) {
                perform(Act::Trash);
            }
            true
        }
        (53, false) => {
            change(|d| {
                d.toast = None;
                d.pick(vec![]);
            });
            window::show();
            true
        }
        _ => false,
    }
}
/// To the folder around this one.
pub fn up() -> bool {
    let n = desk(|d| if d.page == Page::Files { d.trail().len() } else { 0 });
    if n > 1 {
        perform(Act::Up(n - 2));
    }
    true
}

// ---- looking -------------------------------------------------------------------------------------------------------

/// While something goes on, the window is told how far it is.
fn clock(on: bool) {
    let t = on.then(|| {
        let again = block2::RcBlock::new(|_: std::ptr::NonNull<NSTimer>| {
            guard("the clock", progress);
        });
        unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(0.1, true, &again) }
    });
    if let Some(old) = state(|s| std::mem::replace(&mut *s.timer.borrow_mut(), t)) {
        old.invalidate();
    }
}
fn progress() {
    let b = state(|s| {
        if let Some((g, at, all)) = &*s.working.borrow() {
            let n = g.bytes.load(Relaxed);
            return Some(Busy::Working((n as f64 / (*all).max(1) as f64).min(1.0), n, at.lock().map(|a| a.clone()).unwrap_or_default()));
        }
        let l = s.looking.borrow();
        let p = l.as_ref()?;
        let n = p.bytes.load(Relaxed);
        Some(Busy::Looking((n as f64 / s.used.get().max(1) as f64).min(0.98), n, p.files.load(Relaxed)))
    });
    change(|d| d.busy = b);
    window::tick();
}

fn look_again() {
    if working() || is_looking() {
        return;
    }
    let d = drive();
    let (all, free) = sys::space(d.as_deref().unwrap_or("/System/Volumes/Data")).unwrap_or_default();
    let pro = Arc::new(Progress::default());
    state(|s| {
        s.used.set(all.saturating_sub(free));
        s.owed.set(false);
        *s.looking.borrow_mut() = Some(pro.clone());
    });
    progress();
    clock(true);
    window::title();
    let old = facts();
    in_background("the search", move || {
        let r = look::look(d, &pro, old).map(|f| {
            let running = open_apps();
            let found = f.found(&look::mac(), running.clone());
            (Arc::new(f), found, running)
        });
        on_main(move || {
            // Something else was begun meanwhile.
            if !state(|s| s.looking.borrow().as_ref().is_some_and(|p| Arc::ptr_eq(p, &pro))) {
                return;
            }
            state(|s| *s.looking.borrow_mut() = None);
            clock(false);
            change(|d| d.busy = None);
            match r {
                Ok((f, ..)) if f.scan.stopped => log("the search was stopped"),
                Ok((f, found, running)) => {
                    log(&view::report(&found, &f.volume, f.scan.secs, f.scan.top.files));
                    if f.drive.is_none() {
                        state(|s| {
                            let mut l = s.looks.borrow_mut();
                            grow::keep(&mut l, Look::of(&found, f.when, f.volume.free));
                            save("looks.json", grow::write(&l).as_bytes());
                        });
                    }
                    take(f, found, running, true);
                }
                Err(e) => {
                    log(&format!("the search failed: {:?}", e.kind()));
                    window::say("I could not look through this disk", &e.to_string());
                }
            }
            window::show();
            rest();
        });
    });
}
/// Gives back the memory that only the work needed.
fn rest() {
    on_main_after(1500, || {
        sys::relieve();
        log(&format!("at rest with {:.0} MB", sys::my_mb()));
    });
}
fn open_apps() -> Vec<String> {
    sys::running().into_iter().map(|r| r.0).collect()
}

/// Puts a new picture of the disk on the desk, and keeps it for the next time Egret is opened.
fn take(f: Arc<Facts>, found: Found, running: Vec<String>, whole: bool) {
    let grown = if f.drive.is_none() { state(|s| grow::most(&s.looks.borrow())) } else { None };
    change(|d| {
        d.now = look::seconds();
        d.running = running;
        d.stale = false;
        d.learn(f.clone(), found, grown);
    });
    count_trash();
    count_disks();
    if f.drive.is_none() && state(|s| s.sees.get()) {
        in_background("the notes", move || {
            let b = keep::write(&*f);
            save("last.bin", &b);
            if whole {
                log(&format!("the last look takes {} KB", b.len() / 1000));
            }
        });
    }
}
/// What lies in the Trash still, of each clean-up.
fn count_trash() {
    change(Desk::count);
}
fn count_disks() {
    let v = look::drives()
        .into_iter()
        .map(|(n, p)| {
            let (total, free) = sys::space(if p == "/" { "/System/Volumes/Data" } else { &p }).unwrap_or_default();
            (n, p, total, free)
        })
        .collect();
    state(|s| *s.disks.borrow_mut() = v);
}

/// The last look, from the notes. It is shown at once and made anew right after.
fn last_look() -> bool {
    let Ok(b) = std::fs::read(data_dir().join("last.bin")) else { return false };
    let Some(f) = keep::read::<Facts>(&b).filter(|f| f.drive.is_none()) else {
        log("the notes of the last look are of another kind");
        return false;
    };
    let running = open_apps();
    let found = f.found(&look::mac(), running.clone());
    let grown = state(|s| grow::most(&s.looks.borrow()));
    change(|d| {
        d.running = running;
        d.stale = true;
        d.learn(Arc::new(f), found, grown);
    });
    count_trash();
    true
}

/// An app was opened or closed: what belongs to it can go now, or can't.
fn apps_changed() {
    if state(|s| s.waiting.replace(true)) {
        return;
    }
    on_main_after(600, || {
        state(|s| s.waiting.set(false));
        let Some(f) = facts().filter(|_| !working()) else { return };
        in_background("the open apps", move || {
            let running = open_apps();
            let found = f.found(&look::mac(), running.clone());
            on_main(move || {
                if working() || !facts().is_some_and(|x| Arc::ptr_eq(&x, &f)) {
                    return;
                }
                let grown = if f.drive.is_none() { state(|s| grow::most(&s.looks.borrow())) } else { None };
                change(|d| {
                    d.running = running;
                    d.learn(f, found, grown);
                });
                window::show();
            });
        });
    });
}

pub fn set_drive(d: Option<String>) {
    if working() || drive() == d {
        return;
    }
    // A look at the other disk is of no use any more.
    if let Some(p) = state(|s| s.looking.borrow_mut().take()) {
        p.stop.store(true, Relaxed);
    }
    let whole = d.is_none();
    state(|s| *s.drive.borrow_mut() = d);
    change(|d| {
        let mut new = Desk::new(d.mac.clone(), look::seconds());
        new.past = std::mem::take(&mut d.past);
        new.kept = std::mem::take(&mut d.kept);
        new.page = d.page;
        *d = new;
    });
    if whole && state(|s| s.sees.get()) {
        last_look();
    }
    look_again();
    window::show();
}

// ---- working -----------------------------------------------------------------------------------------------------------

/// Starts some work off the main thread. `after` runs on the main thread with what it brought.
fn work<R: Send + 'static>(name: &str, all: u64, f: impl FnOnce(&Going, &Mutex<String>) -> R + Send + 'static, after: impl FnOnce(R) + Send + 'static) {
    if working() {
        return;
    }
    if let Some(p) = state(|s| s.looking.borrow_mut().take()) {
        p.stop.store(true, Relaxed);
        state(|s| s.owed.set(true));
    }
    let (going, at) = (Arc::new(Going::default()), Arc::new(Mutex::new(name.to_string())));
    state(|s| *s.working.borrow_mut() = Some((going.clone(), at.clone(), all)));
    change(|d| d.toast = None);
    progress();
    clock(true);
    in_background("the work", move || {
        let r = guard("the work", || f(&going, &at));
        on_main(move || {
            state(|s| *s.working.borrow_mut() = None);
            clock(false);
            change(|d| d.busy = None);
            if let Some(r) = r {
                after(r);
            }
            count_trash();
            window::show();
            if state(|s| s.owed.replace(false)) {
                look_again();
            }
            rest();
        });
    });
}

type News = Option<(Arc<Facts>, Found, Vec<String>)>;

/// What is known with one more change taken in, off the main thread.
fn news(f: Option<Arc<Facts>>, edit: impl FnOnce(&mut Facts)) -> News {
    let mut f = (*f?).clone();
    edit(&mut f);
    look::room(&mut f);
    let running = open_apps();
    let found = f.found(&look::mac(), running.clone());
    Some((Arc::new(f), found, running))
}
fn heard(n: News) {
    if let Some((f, found, running)) = n {
        take(f, found, running, false);
    }
}

fn go(steps: Vec<Step>, kept: Vec<(String, String)>) {
    let all: u64 = steps.iter().map(|s| s.way.frees).sum();
    let place = drive().unwrap_or_else(|| "/System/Volumes/Data".into());
    log(&format!("clears {} things", steps.len()));
    let f = facts();
    work(
        "",
        all,
        move |going, at| {
            let (mac, hands) = (look::mac(), Real { at: place });
            if steps.iter().flat_map(|s| &s.way.jobs).any(|j| matches!(j, Job::Squeeze { .. })) {
                // Copies of an earlier run that was broken off. What they were made of is whole.
                for p in squeeze::left_over(&mac) {
                    let _ = std::fs::remove_file(mac.io(&p));
                }
            }
            let mut o = clean::run(&mac, &steps, &hands, going, &|_, t| {
                *at.lock().unwrap_or_else(|e| e.into_inner()) = t.into();
            });
            if o.done.iter().any(|d| d.erased.files > 0 || d.squeezed.0 > 0 || !d.ran.is_empty()) {
                // Freed blocks take a moment to be counted.
                std::thread::sleep(std::time::Duration::from_millis(700));
                o.after = o.after.max(hands.free());
            }
            let mut again = false;
            let n = news(f, |f| again = f.done(&mac, &steps, &mut o, look::seconds()));
            (o, n, again)
        },
        move |(o, n, again)| {
            for d in &o.done {
                // No names of files: only how many.
                log(&format!("  erased {} files, {} bytes, kept {}, failed {}, moved {}, squeezed {:?}, ran {:?}, left {:?}", d.erased.files, d.erased.bytes, d.erased.kept, d.erased.failed, d.moved.len(), d.squeezed, d.ran, d.left.iter().map(|l| &l.1).collect::<Vec<_>>()));
            }
            log(&format!("free before {} after {}", o.before, o.after));
            let nth = change(|d| {
                d.past.push(o);
                let n = d.past.len();
                if n > 200 {
                    d.past.drain(..n - 200);
                }
                d.past.len() - 1
            });
            write_past();
            heard(n);
            count_trash();
            change(|d| d.told(nth, &kept));
            fade();
            if again {
                state(|s| s.owed.set(true));
            }
        },
    );
}
fn write_past() {
    save("history.json", desk(|d| clean::write(&d.past)).as_bytes());
}
/// The words about what was done go by themselves after a while.
fn fade() {
    let was = desk(|d| d.toast.clone());
    on_main_after(25_000, move || {
        if was.is_some() && desk(|d| d.toast == was) {
            change(|d| d.toast = None);
            window::draw();
        }
    });
}

fn put_back(nth: usize) {
    let moved: Vec<Moved> = desk(|d| d.kept.get(nth).cloned().unwrap_or_default());
    if moved.is_empty() {
        return;
    }
    let f = facts();
    work(
        "Putting it back",
        1,
        move |_, _| {
            let mac = look::mac();
            let (mut good, mut bad) = (vec![], vec![]);
            for m in moved {
                match clean::put_back(&mac, &m) {
                    Ok(()) => good.push(m),
                    Err(e) => bad.push(e),
                }
            }
            let n = news(f, |f| f.returned(&mac, &good, look::seconds()));
            (good, bad, n)
        },
        |(good, bad, n)| {
            log(&format!("put back {}, {} could not", good.len(), bad.len()));
            heard(n);
            let text = match &good[..] {
                [] => "Nothing could be put back".to_string(),
                [m] => format!("“{}” is back where it was", egret_core::place::last(&m.from).trim_end_matches(".app")),
                v => format!("{} things are back where they were", v.len()),
            };
            change(|d| d.toast = Some(Toast { text, more: bad.first().map_or(String::new(), |b| format!("{}.", egret_core::desk::cap(b))), undo: None, erase: None }));
            fade();
        },
    );
}

/// Only what Egret put into the Trash, not what else is in there.
fn empty(moved: Vec<Moved>) {
    let f = facts();
    work(
        "Erasing",
        moved.iter().map(|m| m.size).sum(),
        move |going, _| {
            let mac = look::mac();
            let (t, gone) = clean::empty_ours(&mac, &moved, going);
            std::thread::sleep(std::time::Duration::from_millis(700));
            let n = news(f, |f| f.emptied(&mac, &moved));
            (t, gone, moved.len(), n)
        },
        |(t, gone, all, n)| {
            log(&format!("erased {gone} of {all} from the Trash, {} bytes, failed {}", t.bytes, t.failed));
            heard(n);
            let more = if gone < all { "Something was no longer in the Trash, or macOS did not allow it." } else { "" };
            change(|d| d.toast = Some(Toast { text: format!("{} came free", size(t.bytes)), more: more.into(), undo: None, erase: None }));
            fade();
        },
    );
}

fn stop() {
    state(|s| {
        if let Some(p) = &*s.looking.borrow() {
            p.stop.store(true, Relaxed);
        }
        if let Some(w) = &*s.working.borrow() {
            w.0.stop.store(true, Relaxed);
        }
    });
}

// ---- other apps -----------------------------------------------------------------------------------------------------------

fn is_open(id: &str) -> bool {
    !id.is_empty() && sys::running().iter().any(|r| r.0.eq_ignore_ascii_case(id))
}
fn quit_app(id: &str) {
    for a in NSRunningApplication::runningApplicationsWithBundleIdentifier(&s(id)).iter() {
        // Politely: the app asks about unsaved work as always.
        a.terminate();
    }
}
/// An app has to be closed before it can go. Then the work goes on by itself.
fn quit_first(name: String, id: String, steps: Vec<Step>) {
    window::ask(&format!("Quit {name} and remove it?"), "It is open. Should it hold unsaved work, it asks you first.", "Quit and Remove", false, move || {
        quit_app(&id);
        wait_for(name.clone(), id.clone(), steps.clone(), 40);
    });
}
fn wait_for(name: String, id: String, steps: Vec<Step>, more: u32) {
    if !is_open(&id) {
        // Another of them may be open too.
        let next = steps.iter().find(|x| x.way.jobs.iter().any(|j| matches!(j, Job::App { .. })) && is_open(&x.app)).cloned();
        return match next {
            Some(x) => quit_first(x.title.trim_matches(['“', '”']).into(), x.app, steps),
            None => go(steps, vec![]),
        };
    }
    if more == 0 {
        return window::say(&format!("{name} is still open"), "It may be asking you something. Once it is closed, press Remove again.");
    }
    on_main_after(400, move || wait_for(name, id, steps, more - 1));
}
fn open_app(id: &str) {
    let w = NSWorkspace::sharedWorkspace();
    if let Some(u) = w.URLForApplicationWithBundleIdentifier(&s(id)) {
        w.openURL(&u);
    }
}
fn open_url(u: &str) {
    if let Some(u) = NSURL::URLWithString(&s(u)) {
        NSWorkspace::sharedWorkspace().openURL(&u);
    }
}
fn open_access() {
    open_url("x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension?Privacy_AllFiles");
}
fn show_in_finder(all: &[String]) {
    let mac = look::mac();
    let v: Vec<_> = all.iter().take(50).map(|p| NSURL::fileURLWithPath(&s(&mac.io(p).to_string_lossy()))).collect();
    NSWorkspace::sharedWorkspace().activateFileViewerSelectingURLs(&NSArray::from_retained_slice(&v));
}

fn save(name: &str, b: &[u8]) {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    static ONE: Mutex<()> = Mutex::new(());
    let _g = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let d = data_dir();
    let _ = std::fs::create_dir_all(&d);
    let new = d.join(format!("{name}.new"));
    // It names files of the person, so nobody else may read it.
    let ok = std::fs::OpenOptions::new().create(true).truncate(true).write(true).mode(0o600).open(&new).and_then(|mut f| f.write_all(b)).and_then(|_| std::fs::rename(&new, d.join(name)));
    if ok.is_err() {
        log(&format!("{name} could not be written"));
    }
}

fn report() -> String {
    let Some(f) = facts() else { return "Look through the disk first.".into() };
    let v = sys::os_version();
    let head = format!("Egret {} on macOS {}.{}.{}, sees all folders: {}, {:.0} MB of memory\n", crate::util::VERSION, v.0, v.1, v.2, sys::sees_all(), sys::my_mb());
    head + &desk(|d| view::report(&d.found, &f.volume, f.scan.secs, f.scan.top.files)) + &window::faults()
}

// ---- the app itself --------------------------------------------------------------------------------------------------------

/// Whether the words of a text field have the keyboard, so that ⌘Z is theirs.
fn typing() -> bool {
    NSApplication::sharedApplication(mtm()).keyWindow().and_then(|w| w.firstResponder()).is_some_and(|r| r.downcast_ref::<NSText>().is_some())
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "EgretDelegate"]
    pub struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl NSApplicationDelegate for Delegate {
        #[unsafe(method(applicationDidFinishLaunching:))]
        fn did_finish(&self, _n: &NSNotification) {
            guard("the start", launched);
        }
        #[unsafe(method(applicationShouldTerminateAfterLastWindowClosed:))]
        fn last_window(&self, _a: &NSApplication) -> bool {
            true
        }
        #[unsafe(method(applicationShouldTerminate:))]
        fn should_end(&self, _a: &NSApplication) -> NSApplicationTerminateReply {
            // Whatever goes on stops at the next file, so nothing is left half done.
            stop();
            NSApplicationTerminateReply::TerminateNow
        }
        #[unsafe(method(applicationDidBecomeActive:))]
        fn active(&self, _n: &NSNotification) {
            guard("coming to the front", came_back);
        }
        #[unsafe(method(applicationSupportsSecureRestorableState:))]
        fn secure(&self, _a: &NSApplication) -> bool {
            true
        }
    }

    unsafe impl NSToolbarDelegate for Delegate {
        #[unsafe(method_id(toolbar:itemForItemIdentifier:willBeInsertedIntoToolbar:))]
        fn item_for(&self, _t: &NSToolbar, id: &NSToolbarItemIdentifier, _will: bool) -> Option<Retained<NSToolbarItem>> {
            guard("toolbar", || window::tool(&id.to_string())).flatten()
        }
        #[unsafe(method_id(toolbarDefaultItemIdentifiers:))]
        fn usual(&self, _t: &NSToolbar) -> Retained<NSArray<NSToolbarItemIdentifier>> {
            window::tools()
        }
        #[unsafe(method_id(toolbarAllowedItemIdentifiers:))]
        fn allowed(&self, _t: &NSToolbar) -> Retained<NSArray<NSToolbarItemIdentifier>> {
            window::tools()
        }
    }

    impl Delegate {
        #[unsafe(method(appsChanged:))]
        fn apps_changed(&self, _n: &NSNotification) {
            guard("an app opened or closed", apps_changed);
        }
        #[unsafe(method(drivesChanged:))]
        fn drives_changed(&self, _n: &NSNotification) {
            guard("a drive came or went", || {
                count_disks();
                window::side();
            });
        }
        /// The menu items carry the number of what they do.
        #[unsafe(method(menuPressed:))]
        fn menu_pressed(&self, o: Option<&AnyObject>) {
            guard("a menu", || {
                if let Some(d) = o.and_then(|o| o.downcast_ref::<NSMenuItem>()).and_then(|i| menus::what(i.tag())) {
                    match d {
                        menus::Do::Act(Act::Undo) if typing() => {
                            let _: bool = unsafe { msg_send![&*NSApplication::sharedApplication(mtm()), sendAction: sel!(undo:), to: None::<&AnyObject>, from: o] };
                        }
                        menus::Do::Act(a) => perform(a),
                        menus::Do::Find => window::find(),
                        menus::Do::Panel => window::toggle_panel(),
                        menus::Do::Up => {
                            up();
                        }
                        menus::Do::Report => window::long("Report", &report()),
                        menus::Do::Log => {
                            let u = NSURL::fileURLWithPath(&s(&crate::util::log_file().to_string_lossy()));
                            NSWorkspace::sharedWorkspace().activateFileViewerSelectingURLs(&NSArray::from_retained_slice(&[u]));
                        }
                    }
                }
            });
        }
        #[unsafe(method(validateMenuItem:))]
        fn may_press(&self, i: &NSMenuItem) -> bool {
            guard("a menu", || match menus::what(i.tag()) {
                Some(menus::Do::Act(Act::Undo)) if typing() => true,
                Some(menus::Do::Act(a)) => {
                    if let Act::Page(p) = a {
                        i.setState(if desk(|d| d.page == p) { NSControlStateValueOn } else { NSControlStateValueOff });
                    }
                    desk(|d| d.can(&a)) && (a != Act::Again || !is_looking() && !working())
                }
                Some(menus::Do::Up) => desk(|d| d.page == Page::Files && d.trail().len() > 1),
                _ => true,
            })
            .unwrap_or(true)
        }
    }
);

/// The window is in front again: maybe the switch in System Settings was turned, or much time went by.
fn came_back() {
    if !window::ready() {
        return;
    }
    let sees = sys::sees_all();
    let turned = state(|s| s.sees.replace(sees)) != sees;
    count_disks();
    change(|d| d.now = look::seconds());
    count_trash();
    let old = facts().is_none_or(|f| look::seconds() - f.when > OLD);
    if !working() && !is_looking() && (turned && sees || old && !hello()) {
        look_again();
    }
    window::show();
}

fn launched() {
    let read = |n: &str| std::fs::read_to_string(data_dir().join(n)).unwrap_or_default();
    let from = std::time::Instant::now();
    egret_core::fmt::ZONE.store(NSTimeZone::localTimeZone().secondsFromGMT() as i64, Relaxed);
    state(|s| {
        s.sees.set(sys::sees_all());
        *s.looks.borrow_mut() = grow::read(&read("looks.json"));
    });
    change(|d| d.past = clean::read(&read("history.json")));
    count_trash();
    count_disks();
    let sees = state(|s| s.sees.get());
    let known = sees && last_look();
    menus::build();
    window::open();
    let c = NSWorkspace::sharedWorkspace().notificationCenter();
    with_delegate(|d| unsafe {
        for (what, n) in [(sel!(appsChanged:), NSWorkspaceDidLaunchApplicationNotification), (sel!(appsChanged:), NSWorkspaceDidTerminateApplicationNotification), (sel!(drivesChanged:), NSWorkspaceDidMountNotification), (sel!(drivesChanged:), NSWorkspaceDidUnmountNotification)] {
            c.addObserver_selector_name_object(d, what, Some(n), None);
        }
    });
    log(&format!("open after {} ms, from the notes: {known}, sees all folders: {sees}, {:.0} MB", from.elapsed().as_millis(), sys::my_mb()));
    if sees {
        look_again();
    }
    on_main_after(1200, || log(&window::faults()));
}

pub fn run() {
    let m = MainThreadMarker::new().expect("main thread");
    let app = NSApplication::sharedApplication(m);
    app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    let d = Delegate::alloc(m).set_ivars(());
    let d: Retained<Delegate> = unsafe { msg_send![super(d), init] };
    app.setDelegate(Some(ProtocolObject::from_ref(&*d)));
    state(|s| {
        let _ = s.delegate.set(d);
    });
    app.run();
}
