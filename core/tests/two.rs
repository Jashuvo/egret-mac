//! What version 2 learned from a real Mac: names for what had none, findings, and apps with all their files.
mod common;
use common::*;
use egret_core::clean::{self, Step};
use egret_core::find::{Job, Sure, Volume};
use egret_core::notice::{notices, Go};
use egret_core::remove::Going;
use egret_core::rules::Class;
use egret_core::tree::{self, Hue, Key};

fn volume() -> Volume {
    Volume { total: 245_000 * MB, free: 73_000 * MB, easy: 78_000 * MB, used: 0, others: vec![] }
}

#[test]
fn large_places_have_a_name() {
    let mut f = Fake::new();
    f.has("com.apple.dt.Xcode", "Xcode").has("com.google.antigravity", "Antigravity").has("com.anthropic.claudefordesktop", "Claude");
    for r in ["iOS-26-0.23A343", "iOS-26-1.23B86", "iOS-18-5.22F77"] {
        f.file(&format!("/Library/Developer/CoreSimulator/Caches/dyld/26A434/com.apple.CoreSimulator.SimRuntime.{r}/cache"), 1_500 * MB);
    }
    f.file("/opt/homebrew/share/flutter/bin/cache/artifacts/engine/ios/x", 400 * MB).file("/opt/homebrew/share/flutter/.git/objects/pack/p.pack", 330 * MB);
    f.file("/opt/homebrew/Cellar/openjdk/24/x", 390 * MB).file("/opt/homebrew/Cellar/go/1.24/x", 280 * MB).file("/opt/homebrew/lib/node_modules/sometool/node_modules/next/x", 220 * MB).file("/opt/homebrew/lib/libz", 90 * MB);
    f.file("/private/var/db/receipts/x", 350 * MB).file("/Library/Updates/142-28105/CLTools.pkg", 400 * MB).file("/Library/Java/JavaVirtualMachines/jdk-17/x", 310 * MB);
    f.file("~/.gemini/antigravity-cli/brain/1/a", 400 * MB).file("~/.gemini/tasks/x", 320 * MB).file("~/Library/Daemon Containers/ABC/Data/CompiledModels/com.foo.app/x", 400 * MB);
    f.file("~/.local/share/something/x", 330 * MB);
    let r = f.find();
    let title = |t: &str| r.items.iter().find(|i| i.title == t).unwrap_or_else(|| panic!("no {t} in {:#?}", r.items.iter().map(|i| (&i.title, &i.place)).collect::<Vec<_>>()));
    let d = title("Prepared parts of iOS simulators");
    assert!(near(d.size, 4_500 * MB) && d.class == Class::Keep && d.ways.is_empty());
    assert_eq!({ let mut v: Vec<_> = d.parts.iter().map(|p| p.name.as_str()).collect(); v.sort(); v }, ["iOS 18.5", "iOS 26.0", "iOS 26.1"]);
    assert!(near(title("Flutter").size, 730 * MB));
    assert_eq!(title("Programs Homebrew installed").parts[0].name, "openjdk");
    assert!(near(title("sometool, a command line program").size, 220 * MB));
    for t in ["Updates waiting to be installed", "macOS's own databases", "Java", "Antigravity's conversations", "What Gemini's tools keep", "AI models macOS prepared for apps", "Programs installed for the command line", "Homebrew itself"] {
        title(t);
    }
    // Nothing is left that is only called by its folder.
    assert!(!r.items.iter().any(|i| i.title.starts_with("Folder ")), "{:?}", r.items.iter().map(|i| &i.title).collect::<Vec<_>>());
    // The room of a place is counted once.
    let sum: u64 = r.items.iter().map(|i| i.size).sum();
    assert!(sum <= r.seen + 5 * MB, "{sum} of {}", r.seen);
}

#[test]
fn caches_of_tools_known_and_unknown() {
    let mut f = Fake::new();
    f.text("~/x", "x");
    f.file("~/.cache/typescript/x", 40 * MB).file("~/.cache/rea-video/clip.mp4", 60 * MB).file("~/.cache/huggingface/hub/models--Systran--faster-whisper-small/blobs/a", 90 * MB).file("~/.cache/huggingface/blobs/b", 70 * MB);
    f.has("com.x.y", "Y");
    let r = f.find();
    assert!(get(&r, "dottools").ticked);
    let u = get(&r, "dotcache|/Users/j/.cache/rea-video");
    assert!(!u.ticked && u.class == Class::Ask && u.sure == Sure::Fair && u.ways[0].jobs.iter().all(|j| matches!(j, Job::Trash { .. })), "{u:?}");
    assert_eq!(get(&r, "huggingface|/Users/j/.cache/huggingface/hub/models--Systran--faster-whisper-small").title, "AI model “Systran/faster-whisper-small”");
    // The rest of Hugging Face's folder goes by its own name, and what the button promises happens.
    let h = get(&r, "dotcache|/Users/j/.cache/huggingface");
    assert!(near(h.size, 70 * MB) && h.title.contains("Huggingface"), "{h:?}");
    let o = clean::run(&f.mac, &[Step::of(h, 0).unwrap()], &f, &Going::default(), &|_, _| {});
    assert!(o.done[0].left.is_empty() && !o.done[0].moved.is_empty(), "{:?}", o.done);
    assert!(f.there("~/.cache/huggingface/hub/models--Systran--faster-whisper-small/blobs/a"));
}

#[test]
fn parts_around_something_known_can_go() {
    // A cache folder in which another rule knows a part: what is around it is erased, as promised.
    let mut f = Fake::new();
    f.has("com.google.Chrome", "Google Chrome");
    f.file("~/Library/Caches/Google/Chrome/Default/x", 60 * MB).file("~/Library/Caches/Google/AndroidStudio2025.1/x", 60 * MB).file("~/Library/Caches/Google/other/x", 60 * MB);
    let r = f.find();
    let all: Vec<Step> = r.items.iter().filter(|i| i.class == Class::Safe).filter_map(|i| Step::of(i, 0)).collect();
    let o = clean::run(&f.mac, &all, &f, &Going::default(), &|_, _| {});
    assert!(o.done.iter().all(|d| d.left.is_empty()), "{:?}", o.done);
    assert!(!f.there("~/Library/Caches/Google/other/x") && !f.there("~/Library/Caches/Google/AndroidStudio2025.1/x"));
}

fn with_figma(f: &mut Fake) {
    f.has("com.figma.Desktop", "Figma").has("com.brave.Browser", "Brave Browser");
    f.text("/Applications/Figma.app/Contents/Info.plist", "x").file("/Applications/Figma.app/Contents/MacOS/Figma", 200 * MB);
    f.text("/Applications/Brave Browser.app/Contents/Info.plist", "x").file("/Applications/Brave Browser.app/Contents/MacOS/Brave", 90 * MB);
    f.file("~/Library/Application Support/Figma/files", 60 * MB).file("~/Library/Caches/com.figma.Desktop/x", 30 * MB).file("~/Library/Application Support/BraveSoftware/Brave-Browser/x", 50 * MB);
    f.text("~/Library/Keychains/login.keychain-db", "secret").text("~/Documents/a.fig", "mine");
}

#[test]
fn an_app_goes_with_all_its_files_and_comes_back() {
    let mut f = Fake::new();
    with_figma(&mut f);
    f.apps.all[0].used = Some(f.now - 200 * DAY);
    f.apps.all[1].used = Some(f.now);
    let before = f.all();
    let r = f.find();
    let c = r.apps.iter().find(|c| c.id == "com.figma.Desktop").unwrap();
    assert!(near(c.total(), 290 * MB) && near(c.spare(), 30 * MB) && c.stuck.is_none(), "{c:?}");
    assert_eq!(c.parts.iter().filter(|p| p.goes).count(), 2);
    let i = get(&r, "app|/Applications/Figma.app");
    assert!(!i.ticked && i.class == Class::Ask && i.title == "Figma");
    assert!(none(&r, "app|/Applications/Brave"));
    // Every byte is offered once, whichever way it goes.
    let offered: u64 = r.items.iter().filter(|i| i.title.contains("Figma")).map(|i| i.size).sum();
    assert!(near(offered, 290 * MB), "{offered}");
    let step = Step { title: "Figma".into(), app: c.id.clone(), way: egret_core::find::Way { name: "Remove".into(), gone: String::new(), frees: c.frees(), back: egret_core::rules::Back::Never, jobs: c.jobs() } };
    // Not while it is open.
    f.running = vec!["com.figma.Desktop".into()];
    let o = clean::run(&f.mac, std::slice::from_ref(&step), &f, &Going::default(), &|_, _| {});
    assert!(o.done[0].moved.is_empty() && o.done[0].left.len() == 3 && f.all() == before, "{:?}", o.done);
    f.running.clear();
    let o = clean::run(&f.mac, std::slice::from_ref(&step), &f, &Going::default(), &|_, _| {});
    assert_eq!(o.done[0].moved.len(), 3, "{:?}", o.done);
    assert!(!f.there("/Applications/Figma.app") && !f.there("~/Library/Application Support/Figma") && f.there("/Applications/Brave Browser.app") && f.there("~/Library/Application Support/BraveSoftware") && f.there("~/Documents/a.fig"));
    for m in &o.done[0].moved {
        clean::put_back(&f.mac, m).unwrap();
    }
    assert_eq!(f.all(), before);
}

#[test]
fn an_app_that_must_stay_keeps_its_files() {
    let mut f = Fake::new();
    with_figma(&mut f);
    let r = f.find();
    let c = r.apps.iter().find(|c| c.id == "com.figma.Desktop").unwrap();
    let mut jobs = c.jobs();
    // Another app took its place meanwhile: neither it nor the files are touched.
    if let Job::App { ino, .. } = &mut jobs[0] {
        *ino += 1;
    }
    let step = Step { title: "Figma".into(), app: c.id.clone(), way: egret_core::find::Way { name: "Remove".into(), gone: String::new(), frees: 0, back: egret_core::rules::Back::Never, jobs } };
    let before = f.all();
    let o = clean::run(&f.mac, &[step], &f, &Going::default(), &|_, _| {});
    assert!(o.done[0].moved.is_empty() && f.all() == before, "{:?}", o.done);
    // A job for something that is no app, or not in a place for apps, or Apple's own.
    f.text("~/code/shop/x.app/Contents/Info.plist", "x").text("/Applications/Safari.app/Contents/Info.plist", "x").dir("/Applications/Empty.app").real_link("/Applications/Link.app", "~/code/shop/x.app");
    let before = f.all();
    for (p, id) in [("~/code/shop/x.app", "a.b.c"), ("~/Documents", "a.b.c"), ("/Applications", "a.b.c"), ("/Applications/Safari.app", "com.apple.Safari"), ("/Applications/Figma.app", ""), ("/Applications/Empty.app", "a.b.c"), ("/Applications/Link.app", "a.b.c"), ("/Applications/Figma.app/Contents", "a.b.c"), ("/Applications/Figma.app", "app.egret.personal")] {
        let p = f.mac.full(p);
        let ino = egret_core::guard::seen(&f.mac, &p).unwrap().ino;
        let step = Step { title: "x".into(), app: id.into(), way: egret_core::find::Way { name: "Remove".into(), gone: String::new(), frees: 0, back: egret_core::rules::Back::Never, jobs: vec![Job::App { path: p.clone(), ino, id: id.into() }] } };
        let o = clean::run(&f.mac, &[step], &f, &Going::default(), &|_, _| {});
        assert!(o.done[0].moved.is_empty(), "{p}");
    }
    assert_eq!(f.all(), before);
}

#[test]
fn two_copies_of_an_app_keep_the_data() {
    let mut f = Fake::new();
    with_figma(&mut f);
    let mut other = f.apps.all[0].clone();
    other.path = "/Volumes/Disk/Applications/Figma.app".into();
    f.apps.all.push(other);
    let r = f.find();
    let c = r.apps.iter().find(|c| c.path == "/Applications/Figma.app").unwrap();
    assert!(c.parts.iter().all(|p| !p.goes) && c.jobs().len() == 1, "{c:?}");
}

#[test]
fn old_conversations_are_offered_and_new_ones_stay() {
    let f = Fake::new();
    f.file("~/.gemini/antigravity-cli/brain/0a1b2c3d-0000-4000-8000-0123456789ab/a.log", 80 * MB).file("~/.gemini/antigravity-cli/brain/1a1b2c3d-0000-4000-8000-0123456789ab/a.log", 80 * MB).old("~/.gemini/antigravity-cli/brain/0a1b2c3d-0000-4000-8000-0123456789ab", 90);
    // One as old, with a film in it that may be nowhere else.
    let film = "~/.gemini/antigravity-cli/brain/2a1b2c3d-0000-4000-8000-0123456789ab";
    f.file(&format!("{film}/clip.mp4"), 90 * MB).old(film, 90);
    let r = f.find();
    let i = get(&r, "oldtalks");
    assert!(!i.ticked && near(i.size, 80 * MB) && i.ways[0].jobs.len() == 1);
    assert!(i.why.iter().any(|w| w.starts_with("1 more holds files")), "{:?}", i.why);
    let o = clean::run(&f.mac, &[Step::of(i, 0).unwrap()], &f, &Going::default(), &|_, _| {});
    assert_eq!(o.done[0].moved.len(), 1);
    assert!(f.there("~/.gemini/antigravity-cli/brain/1a1b2c3d-0000-4000-8000-0123456789ab/a.log") && !f.there("~/.gemini/antigravity-cli/brain/0a1b2c3d-0000-4000-8000-0123456789ab"));
    assert!(f.there(&format!("{film}/clip.mp4")));
}

#[test]
fn findings() {
    let mut f = Fake::new();
    f.has("com.anthropic.claudefordesktop", "Claude").has("com.google.antigravity", "Antigravity").has("com.brave.Browser", "Brave Browser");
    f.file("~/.claude/projects/shop/a.jsonl", 2_200 * MB).file("~/.gemini/antigravity-cli/brain/1/a", 2_000 * MB).file("~/Documents/a.txt", 20 * MB).file("/System/Library/AssetsV2/x", 9_000 * MB);
    f.file("~/Library/Containers/com.tinyspeck.slackmacgap/Data/x", 300 * MB).file("~/Library/Application Support/Mythic/x", 400 * MB).old("~/Library/Application Support/Mythic", 300).old("~/Library/Containers/com.tinyspeck.slackmacgap", 300);
    f.file("~/Library/Caches/BraveSoftware/x", 700 * MB);
    f.running = vec!["com.brave.Browser".into()];
    let r = f.find();
    assert!(r.items.iter().any(|i| i.title == "Slack's leftovers"), "{:?}", r.items.iter().map(|i| &i.title).collect::<Vec<_>>());
    let n = notices(&r, &volume(), &f.mac, None);
    let get = |id: &str| n.iter().find(|x| x.id == id).unwrap_or_else(|| panic!("no {id} in {n:#?}"));
    let d = get("documents");
    assert!(d.text.contains("Claude takes 2.2 GB") && d.text.contains("Antigravity 2 GB") && d.go == Go::MacWay, "{}", d.text);
    assert_eq!(get("assets").title, "Apple Intelligence takes 9 GB");
    assert_eq!(get("left").title, "2 apps are gone, but 700 MB of theirs stayed");
    assert_eq!(get("left").text, "Mythic and Slack.");
    assert_eq!(get("waits").title, "700 MB more once you quit Brave Browser");
    assert_eq!(n[0].id, "assets");
    let full = notices(&r, &Volume { easy: 5_000 * MB, free: 3_000 * MB, ..volume() }, &f.mac, Some(("Docker's disk".into(), 3_000 * MB)));
    assert_eq!(full[0].id, "full");
    assert!(full.iter().any(|x| x.title == "Docker's disk grew by 3 GB"));
    for x in &n {
        assert!(x.title.len() < 60 && x.text.ends_with('.') && !x.text.contains('—'), "{x:?}");
    }
}

#[test]
fn the_ring_adds_up() {
    let mut f = Fake::new();
    with_figma(&mut f);
    f.file("~/Movies/holiday.mp4", 300 * MB).file("/opt/homebrew/Cellar/go/1/x", 200 * MB);
    let s = f.scan();
    let r = f.find_in(&s);
    let t = tree::kinds(&r, &volume());
    let sum: u64 = t.kids.iter().map(|k| k.size).sum();
    assert!(near(sum, s.top.size), "{sum} {}", s.top.size);
    for g in &t.kids {
        assert!(g.kids.iter().map(|k| k.size).sum::<u64>() <= g.size + 5 * MB, "{g:?}");
        assert!(g.kids.windows(2).all(|w| w[0].size >= w[1].size));
    }
    assert!(t.kids.iter().any(|k| k.key == Key::Group(Hue::Apps)));
    let d = tree::folder(&s.top, "/", &f.mac, f.now, 3);
    assert!(d.kids.iter().map(|k| k.size).sum::<u64>() == d.size);
    let h = tree::folder(egret_core::find::node(&s.top, &f.mac.home).unwrap(), &f.mac.home, &f.mac, f.now, 2);
    assert_eq!(h.name, "Your home folder");
    assert_eq!(h.kids[0].name, "Movies");
    assert_eq!(h.kids[0].hue, tree::HUES[0]);
}

#[test]
fn what_was_cleaned_does_not_come_back() {
    let mut f = Fake::new();
    f.has("com.x.y", "Y").has("com.old.app", "Old");
    // An update that came today waits until its app quits. One from last month was forgotten.
    f.file("~/Library/Caches/com.x.y.ShipIt/update.AB12/Y.app/Contents/x", 90 * MB).file("~/Library/Caches/com.old.app.ShipIt/update.CD34/Old.app/Contents/x", 70 * MB);
    f.old("~/Library/Caches/com.old.app.ShipIt", 40);
    // Homebrew's lists are made again at its next command, its installers are not.
    f.file("~/Library/Caches/Homebrew/api/formula.json", 45 * MB).file("~/Library/Caches/Homebrew/downloads/go.tar.gz", 80 * MB);
    let r = f.find();
    let paths = |id: &str| get(&r, id).ways[0].jobs.iter().filter_map(|j| match j { Job::Erase { path, .. } => Some(path.clone()), _ => None }).collect::<Vec<_>>();
    assert_eq!(paths("updates"), ["/Users/j/Library/Caches/com.old.app.ShipIt"]);
    assert_eq!(paths("brewcache"), ["/Users/j/Library/Caches/Homebrew/downloads"]);
    let steps: Vec<Step> = r.items.iter().filter(|i| i.ticked).map(|i| Step::of(i, 0).unwrap()).collect();
    clean::run(&f.mac, &steps, &f, &Going::default(), &|_, _| {});
    assert!(f.there("~/Library/Caches/com.x.y.ShipIt/update.AB12/Y.app/Contents/x") && f.there("~/Library/Caches/Homebrew/api/formula.json"));
    assert!(!f.there("~/Library/Caches/com.old.app.ShipIt/update.CD34/Old.app/Contents/x") && !f.there("~/Library/Caches/Homebrew/downloads/go.tar.gz"));
}

#[test]
fn a_tool_that_did_nothing_is_found_out() {
    let f = Fake::new();
    f.file("/opt/homebrew/lib/node_modules/sometool/x", 220 * MB);
    let r = f.find();
    let i = r.items.iter().find(|i| i.title.starts_with("sometool")).unwrap();
    let go = || clean::run(&f.mac, &[Step::of(i, 0).unwrap()], &f, &Going::default(), &|_, _| {}).done.remove(0);
    // The made-up npm says it is done and does nothing.
    let d = go();
    assert!(d.nothing() && d.left[0].1.contains("still there"), "{d:?}");
    assert_eq!(f.ran.borrow()[0], "npm uninstall --global --prefix /opt/homebrew sometool");
    std::fs::remove_dir_all(f.io("/opt/homebrew/lib/node_modules/sometool")).unwrap();
    let d = go();
    assert!(d.ran.len() == 1 && d.left.is_empty(), "{d:?}");
}
