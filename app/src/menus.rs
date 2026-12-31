//! The menu bar: the usual Mac menus in the usual places. Everything Egret can do is in it, with its key.
use crate::app;
use crate::kit::*;
use egret_core::scene::{Act, PAGES};
use objc2::rc::Retained;
use objc2::runtime::Sel;
use objc2::{sel, MainThreadOnly};
use objc2_app_kit::*;
use std::cell::RefCell;

#[derive(Clone, PartialEq)]
pub enum Do {
    Act(Act),
    Find,
    Panel,
    Up,
    Report,
    Log,
}

enum Line {
    /// Its words, what it does, its key and what is held with it.
    Own(&'static str, Do, &'static str, NSEventModifierFlags),
    /// What macOS does itself.
    Usual(&'static str, Sel, &'static str, NSEventModifierFlags),
    Rule,
}

thread_local!(static ALL: RefCell<Vec<Do>> = const { RefCell::new(vec![]) });

pub fn what(tag: isize) -> Option<Do> {
    ALL.with(|a| a.borrow().get(usize::try_from(tag).ok()?.checked_sub(1)?).cloned())
}

fn menu(title: &str, lines: Vec<Line>) -> Retained<NSMenu> {
    let m = NSMenu::initWithTitle(NSMenu::alloc(mtm()), &s(title));
    for l in lines {
        let item = |t: &str, w: Sel, k: &str, mods| {
            let i = unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(NSMenuItem::alloc(mtm()), &s(t), Some(w), &s(k)) };
            i.setKeyEquivalentModifierMask(mods);
            m.addItem(&i);
            i
        };
        match l {
            Line::Own(t, d, k, mods) => {
                let i = item(t, sel!(menuPressed:), k, mods);
                i.setTag(ALL.with(|a| {
                    a.borrow_mut().push(d);
                    a.borrow().len()
                }) as isize);
                app::with_delegate(|d| unsafe { i.setTarget(Some(d)) });
            }
            Line::Usual(t, w, k, mods) => {
                item(t, w, k, mods);
            }
            Line::Rule => m.addItem(&NSMenuItem::separatorItem(mtm())),
        }
    }
    m
}

pub fn build() {
    use Line::*;
    let app = NSApplication::sharedApplication(mtm());
    let cmd = NSEventModifierFlags::Command;
    let with = |f: NSEventModifierFlags| cmd | f;
    let (opt, ctrl) = (with(NSEventModifierFlags::Option), with(NSEventModifierFlags::Control));
    let own = |t, a, k| Own(t, Do::Act(a), k, cmd);
    let main = NSMenu::new(mtm());
    let add = |m: &NSMenu| {
        let top = NSMenuItem::new(mtm());
        top.setTitle(&m.title());
        top.setSubmenu(Some(m));
        main.addItem(&top);
    };
    add(&menu(
        "Egret",
        vec![
            Usual("About Egret", sel!(orderFrontStandardAboutPanel:), "", cmd),
            Rule,
            own("Full Disk Access…", Act::Access, ""),
            Rule,
            Usual("Hide Egret", sel!(hide:), "h", cmd),
            Usual("Hide Others", sel!(hideOtherApplications:), "h", opt),
            Usual("Show All", sel!(unhideAllApplications:), "", cmd),
            Rule,
            Usual("Quit Egret", sel!(terminate:), "q", cmd),
        ],
    ));
    add(&menu(
        "File",
        vec![
            own("Clean What Is Ticked", Act::Clean, "\r"),
            own("Move to Trash", Act::Trash, "\u{8}"),
            Rule,
            own("Quick Look", Act::Quick, "y"),
            Own("Show in Finder", Do::Act(Act::Finder(String::new())), "R", cmd),
            Rule,
            own("Look Again", Act::Again, "r"),
            Rule,
            Usual("Close Window", sel!(performClose:), "w", cmd),
        ],
    ));
    add(&menu(
        "Edit",
        vec![
            own("Undo", Act::Undo, "z"),
            Rule,
            Usual("Cut", sel!(cut:), "x", cmd),
            Usual("Copy", sel!(copy:), "c", cmd),
            Usual("Paste", sel!(paste:), "v", cmd),
            Usual("Select All", sel!(selectAll:), "a", cmd),
            Usual("Deselect All", sel!(deselectAll:), "A", cmd),
            Rule,
            Own("Find", Do::Find, "f", cmd),
        ],
    ));
    let mut v: Vec<Line> = PAGES.iter().zip(["1", "2", "3", "4", "5"]).map(|(p, k)| own(p.1, Act::Page(p.0), k)).collect();
    v.extend([
        Rule,
        own("Back", Act::Back, "["),
        own("Forward", Act::Forward, "]"),
        Own("Enclosing Folder", Do::Up, "\u{f700}", cmd),
        Rule,
        Usual("Show or Hide Sidebar", sel!(toggleSidebar:), "s", ctrl),
        Own("Show or Hide Details", Do::Panel, "i", opt),
        Usual("Enter Full Screen", sel!(toggleFullScreen:), "f", ctrl),
    ]);
    add(&menu("View", v));
    let window = menu("Window", vec![Usual("Minimize", sel!(performMiniaturize:), "m", cmd), Usual("Zoom", sel!(performZoom:), "", cmd), Rule, Usual("Bring All to Front", sel!(arrangeInFront:), "", cmd)]);
    add(&window);
    let help = menu("Help", vec![Own("Show Report", Do::Report, "", cmd), Own("Show Egret's Log in Finder", Do::Log, "", cmd)]);
    add(&help);
    app.setMainMenu(Some(&main));
    app.setWindowsMenu(Some(&window));
    app.setHelpMenu(Some(&help));
}
