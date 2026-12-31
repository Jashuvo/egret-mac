//! What a person does on the pages, step by step, and what must not happen then.
mod common;
use common::*;
use egret_core::clean::{self, Outcome, Step};
use egret_core::desk::{Column, Desk, Want};
use egret_core::facts::Facts;
use egret_core::find::{Job, Volume, Way};
use egret_core::remove::Going;
use egret_core::rules::Back;
use egret_core::scene::{Act, Page, View};
use egret_core::talks;
use std::sync::Arc;

const A: &str = "0a1b2c3d-0000-4000-8000-0123456789ab";
const B: &str = "1a1b2c3d-0000-4000-8000-0123456789ab";

fn desk(f: &Fake) -> Desk {
    let mut d = Desk::new(f.mac.clone(), f.now);
    let x = Facts { scan: f.scan(), apps: f.apps.clone(), when: f.now, drive: None, volume: Volume { total: 245_000 * MB, free: 80_000 * MB, easy: 80_000 * MB, used: 165_000 * MB, others: vec![] }, docker: None, bins: Default::default(), sims: vec![], runtimes: vec![], snapshots: vec![], brew: 0, phones: vec![], talks: talks::talks(&f.mac, f.now, &[]) };
    let found = x.found(&f.mac, f.running.clone());
    d.running = f.running.clone();
    d.learn(Arc::new(x), found, None);
    d
}
fn run(f: &Fake, d: &mut Desk, steps: &[Step]) -> Outcome {
    let kept = d.trash_steps().1;
    let mut o = clean::run(&f.mac, steps, f, &Going::default(), &|_, _| {});
    let mut x = (**d.facts.as_ref().unwrap()).clone();
    x.done(&f.mac, steps, &mut o, f.now);
    let found = x.found(&f.mac, f.running.clone());
    d.past.push(o.clone());
    d.count();
    d.learn(Arc::new(x), found, None);
    d.told(d.past.len() - 1, &kept);
    o
}
fn names(d: &Desk) -> Vec<String> {
    d.lines().into_iter().filter(|l| !l.head).map(|l| l.name).collect()
}
fn id(d: &Desk, name: &str) -> String {
    d.lines().into_iter().find(|l| l.name == name).unwrap_or_else(|| panic!("no {name} among {:?}", names(d))).id
}
fn say(t: &str) -> String {
    format!("{{\"type\":\"user\",\"message\":{{\"role\":\"user\",\"content\":\"{t}\"}},\"cwd\":\"/Users/j/code\"}}\n{}", "\0".repeat(4_000_000))
}

#[test]
fn a_chat_that_goes_on_stays() {
    let f = Fake::new();
    f.text(&format!("~/.claude/projects/-Users-j-code/{A}.jsonl"), say("the old one")).old("~/.claude", 40).text(&format!("~/.claude/projects/-Users-j-code/{B}.jsonl"), say("the one going on"));
    let mut d = desk(&f);
    d.press(Act::Page(Page::Talks));
    assert_eq!(names(&d).len(), 2);
    assert!(d.lines().iter().any(|l| l.name == "the one going on" && l.when == "In use"));
    // Both are picked, and one goes.
    d.pick(d.lines().into_iter().map(|l| l.id).collect());
    let (steps, kept) = d.trash_steps();
    assert_eq!((steps.len(), kept.len(), steps[0].title.as_str(), kept[0].0.as_str()), (1, 1, "the old one", "the one going on"));
    assert!(d.squeeze_steps().iter().flat_map(|s| &s.way.jobs).all(|j| !j.path().unwrap().contains(B)));
    let Want::Run(s) = d.press(Act::Trash) else { panic!() };
    run(&f, &mut d, &s);
    assert_eq!(names(&d), ["the one going on"]);
    assert!(f.there(&format!("~/.claude/projects/-Users-j-code/{B}.jsonl")) && !f.there(&format!("~/.claude/projects/-Users-j-code/{A}.jsonl")));
    let t = d.toast.clone().unwrap();
    assert!(t.text.contains("“the old one” is in the Trash") && t.more.contains("“the one going on” stayed") && t.undo == Some(0), "{t:?}");
    // Alone, it is refused with the reason.
    d.pick(d.lines().into_iter().map(|l| l.id).collect());
    assert!(matches!(d.press(Act::Trash), Want::Say(_, why) if why.contains("last hour")));
}

#[test]
fn a_chat_with_things_made_in_it_never_goes_along() {
    let f = Fake::new();
    let g = "~/.gemini/antigravity-cli/brain";
    f.file(&format!("{g}/{A}/a.log"), 5 * MB).file(&format!("{g}/{B}/a.log"), 5 * MB).file(&format!("{g}/{B}/poster.PNG"), 6 * MB).old("~/.gemini", 80);
    let mut d = desk(&f);
    // Not among the old ones, and not when everything is picked.
    d.press(Act::Older(30));
    assert_eq!(d.picked().len(), 1);
    d.pick(d.lines().into_iter().map(|l| l.id).collect());
    let (steps, kept) = d.trash_steps();
    assert!(steps.len() == 1 && kept.len() == 1 && kept[0].1.contains("1 file"), "{kept:?}");
    let Want::Run(s) = d.press(Act::Trash) else { panic!() };
    run(&f, &mut d, &s);
    assert!(f.there(&format!("{g}/{B}/poster.PNG")) && !f.there(&format!("{g}/{A}")));
    // By itself it can go, to the Trash.
    d.pick(d.lines().into_iter().map(|l| l.id).collect());
    let Want::Run(s) = d.press(Act::Trash) else { panic!() };
    run(&f, &mut d, &s);
    assert!(!f.there(&format!("{g}/{B}")) && f.there(&format!("~/.Trash/{B}/poster.PNG")));
}

#[test]
fn what_is_in_the_trash_goes_no_further() {
    let f = Fake::new();
    f.file("~/.Trash/old.mov", 30 * MB).file("~/Movies/a/clip.mov", 30 * MB).file("~/Movies/b/clip.mov", 40 * MB);
    let mut d = desk(&f);
    d.press(Act::Files("/Users/j/Movies/a/clip.mov".into()));
    let Want::Run(s) = d.press(Act::Trash) else { panic!("{:?}", d.picked()) };
    run(&f, &mut d, &s);
    // Shown in the Trash, and picked there once more.
    d.press(Act::Files("/Users/j/.Trash/clip.mov".into()));
    assert_eq!((d.picked(), d.trash_steps().0.len()), (&["/Users/j/.Trash/clip.mov".to_string()][..], 0));
    assert!(matches!(d.press(Act::Trash), Want::Say(_, why) if why.contains("in the Trash already")));
    // Even when a step were made for it.
    let ino = d.node("/Users/j/.Trash/clip.mov").unwrap().ino;
    let o = clean::run(&f.mac, &[Step { title: "x".into(), app: String::new(), way: Way { name: String::new(), gone: String::new(), frees: 0, back: Back::Never, jobs: vec![Job::Trash { path: "/Users/j/.Trash/clip.mov".into(), ino }] } }], &f, &Going::default(), &|_, _| {});
    assert!(o.done[0].moved.is_empty() && f.there("~/.Trash/clip.mov"), "{o:?}");
    // It is not among the largest files either.
    d.press(Act::View(View::Largest));
    assert_eq!(names(&d), ["clip.mov"]);
    // And the way back is open.
    assert_eq!(d.press(Act::Undo), Want::PutBack(0));
    clean::put_back(&f.mac, &d.kept[0][0]).unwrap();
    assert!(f.there("~/Movies/a/clip.mov"));
}

#[test]
fn folders_and_apps_weigh_what_is_in_them() {
    let mut f = Fake::new();
    f.has("com.foo.bar", "Foo").text("/Applications/Foo.app/Contents/Info.plist", "x").file("/Applications/Foo.app/Contents/MacOS/Foo", 60 * MB).file("~/Library/Application Support/Foo/x", 20 * MB).file("~/Movies/film/a.mov", 90 * MB).file("~/Movies/film/b.mov", 10 * MB);
    let mut d = desk(&f);
    d.press(Act::Page(Page::Files));
    for n in ["Users", "Your home folder", "Movies"] {
        let i = id(&d, n);
        assert_eq!(d.press(Act::Dive(i)), Want::Show);
    }
    let i = id(&d, "film");
    d.pick(vec![i]);
    let Want::Run(s) = d.press(Act::Trash) else { panic!() };
    let o = run(&f, &mut d, &s);
    assert!(near(o.done[0].moved[0].size, 100 * MB), "{o:?}");
    assert!(d.toast.as_ref().unwrap().text.ends_with("100 MB"), "{:?}", d.toast);
    // The folder is gone from the list at once, and the page still stands.
    assert!(names(&d).is_empty() || !names(&d).contains(&"film".to_string()));
    d.press(Act::Page(Page::Apps));
    let i = id(&d, "Foo");
    d.pick(vec![i]);
    // Open apps are closed first.
    d.running = vec!["com.foo.bar".into()];
    assert!(matches!(d.press(Act::Trash), Want::QuitFirst { .. }));
    d.running.clear();
    let Want::Run(s) = d.press(Act::Trash) else { panic!() };
    run(&f, &mut d, &s);
    assert!(names(&d).is_empty() && !f.there("/Applications/Foo.app") && !f.there("~/Library/Application Support/Foo"));
    d.press(Act::Page(Page::Past));
    let l = d.lines();
    assert_eq!((l.len(), l[0].name.as_str(), l[0].size.as_str(), l[1].size.as_str()), (2, "Foo", "80 MB", "100 MB"), "{l:?}");
    assert!(l.iter().all(|l| l.button.as_ref().is_some_and(|b| b.0 == "Put Back")));
}

#[test]
fn an_app_that_can_not_go_says_why() {
    let mut f = Fake::new();
    f.has("com.apple.dt.Xcode", "Xcode").text("/Applications/Xcode.app/Contents/Info.plist", "x").file("/Applications/Xcode.app/Contents/MacOS/Xcode", 60 * MB);
    let mut d = desk(&f);
    d.press(Act::Page(Page::Apps));
    let i = id(&d, "Xcode");
    d.pick(vec![i]);
    assert!(matches!(d.press(Act::Trash), Want::Say(head, why) if head.contains("Xcode") && why.contains("Apple's")));
    // Nor when it is picked as a file.
    d.press(Act::Files("/Applications".into()));
    d.pick(vec!["/Applications/Xcode.app".into()]);
    assert!(d.trash_steps().0.is_empty() && d.trash_steps().1.len() == 1);
}

#[test]
fn lists_are_sorted_and_searched() {
    let f = Fake::new();
    f.file("~/Movies/b.mov", 30 * MB).file("~/Movies/A.mov", 50 * MB).file("~/Movies/c.mov", 40 * MB).old("~/Movies/c.mov", 300);
    let mut d = desk(&f);
    d.press(Act::Files("/Users/j/Movies".into()));
    assert_eq!(names(&d), ["A.mov", "c.mov", "b.mov"]);
    d.sort_by(Column::Name);
    assert_eq!(names(&d), ["A.mov", "b.mov", "c.mov"]);
    d.sort_by(Column::Name);
    assert_eq!(names(&d), ["c.mov", "b.mov", "A.mov"]);
    d.sort_by(Column::Size);
    d.seek(" B.MOV ");
    assert_eq!(names(&d), ["b.mov"]);
    assert_eq!(d.lines()[0].note, "~/Movies");
    // Going up leaves the search and picks where one came from.
    d.seek("");
    assert_eq!(d.press(Act::Up(2)), Want::Show);
    assert_eq!(d.picked(), ["/Users/j/Movies"]);
    d.press(Act::Back);
    assert_eq!(names(&d).len(), 3);
}
