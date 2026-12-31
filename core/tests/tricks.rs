//! Everything we could think of to make it take something it should not.
mod common;
use common::*;
use egret_core::clean::{self, Done, Step};
use egret_core::find::{Job, Way};
use egret_core::remove::Going;
use egret_core::rules::Back;

fn step(jobs: Vec<Job>, app: &str) -> Step {
    Step { title: "x".into(), app: app.into(), way: Way { name: "Clear".into(), gone: String::new(), frees: 0, back: Back::Itself, jobs } }
}
fn erase(f: &Fake, rule: &str, p: &str) -> Job {
    let path = f.mac.full(p);
    let ino = egret_core::guard::seen(&f.mac, &path).map_or(0, |s| s.ino);
    Job::Erase { rule: rule.into(), path, ino, whole: false }
}
fn go(f: &Fake, s: Step) -> Done {
    clean::run(&f.mac, &[s], f, &Going::default(), &|_, _| {}).done.remove(0)
}

#[test]
fn a_cache_that_turned_into_a_link() {
    let f = Fake::new();
    f.file("~/Library/Caches/com.foo.bar/x", MB).text("~/Documents/a.txt", "mine");
    let j = erase(&f, "appcaches", "~/Library/Caches/com.foo.bar");
    std::fs::remove_dir_all(f.io("~/Library/Caches/com.foo.bar")).unwrap();
    f.real_link("~/Library/Caches/com.foo.bar", "~/Documents");
    let d = go(&f, step(vec![j], ""));
    assert!(d.nothing() && d.left[0].1.contains("link"), "{d:?}");
    // And one step further up.
    let f = Fake::new();
    f.file("~/Library/Caches/x", 1).text("~/Documents/com.foo.bar/a.txt", "mine");
    std::fs::remove_dir_all(f.io("~/Library/Caches")).unwrap();
    f.real_link("~/Library/Caches", "~/Documents");
    let j = erase(&f, "appcaches", "~/Library/Caches/com.foo.bar");
    let d = go(&f, step(vec![j], ""));
    assert!(d.nothing() && f.there("~/Documents/com.foo.bar/a.txt"), "{d:?}");
}

#[test]
fn links_inside_a_cache_lead_nowhere() {
    let f = Fake::new();
    f.file("~/Library/Caches/com.foo.bar/x", MB).text("~/Documents/a.txt", "mine").real_link("~/Library/Caches/com.foo.bar/docs", "~/Documents").real_link("~/Library/Caches/com.foo.bar/one", "~/Documents/a.txt").hard("~/Library/Caches/com.foo.bar/hard", "~/Documents/a.txt");
    let d = go(&f, step(vec![erase(&f, "appcaches", "~/Library/Caches/com.foo.bar")], ""));
    assert_eq!(d.erased.failed, 0);
    assert!(f.there("~/Documents/a.txt") && f.there("~/Library/Caches/com.foo.bar") && !f.there("~/Library/Caches/com.foo.bar/docs"));
    assert_eq!(std::fs::read_to_string(f.io("~/Documents/a.txt")).unwrap(), "mine");
}

#[test]
fn work_left_in_a_cache_stays() {
    let f = Fake::new();
    for n in ["report.docx", "logo.psd", "upload.jks", "deep/er/slides.pptx", "cert.p12"] {
        f.text(&format!("~/Library/Caches/com.foo.bar/{n}"), "work");
    }
    f.file("~/Library/Caches/com.foo.bar/junk", 30 * MB).text("~/Library/Caches/com.foo.bar/proj/.git/HEAD", "x").text("~/Library/Caches/com.foo.bar/proj/main.c", "x");
    let r = f.find();
    let i = r.items.iter().find(|i| i.id.starts_with("cache|") || i.id.starts_with("appcaches|")).unwrap();
    assert!(!i.ticked && i.hint.contains("yours"), "{i:#?}");
    let d = go(&f, Step::of(i, 0).unwrap());
    assert!(!f.there("~/Library/Caches/com.foo.bar/junk") && d.erased.kept == 6, "{d:?}");
    for n in ["report.docx", "logo.psd", "upload.jks", "deep/er/slides.pptx", "cert.p12", "proj/main.c", "proj/.git/HEAD"] {
        assert!(f.there(&format!("~/Library/Caches/com.foo.bar/{n}")), "{n}");
    }
}

#[test]
fn names_alone_prove_nothing() {
    let f = Fake::new();
    // Folders with the names of made things, holding the person's own.
    f.file("~/Documents/node_modules/thesis.bin", 300 * MB).file("~/Movies/build/film.mov", 300 * MB).file("~/Work/target/a", 60 * MB).text("~/Work/Cargo.toml", "").file("~/Work/Library/a", 60 * MB).file("~/Documents/Caches/x", 60 * MB).file("~/Documents/DerivedData/x", 60 * MB);
    // A project that keeps its packages in git.
    f.text("~/site/package.json", "{}").file("~/site/node_modules/.bin/x", 60 * MB).text("~/site/.git/HEAD", "x").text("~/site/.git/index", b"DIRC\0\0\0\x02\0\0\0\x01....node_modules/.bin/x\0\0");
    // One whose record can't be read.
    f.text("~/site2/package.json", "{}").file("~/site2/node_modules/.bin/x", 60 * MB).text("~/site2/.git/HEAD", "x").text("~/site2/.git/index", b"DIRC\0\0\0\x04\0\0\0\x01");
    let r = f.find();
    for i in &r.items {
        for j in i.ways.iter().flat_map(|w| &w.jobs) {
            assert!(!matches!(j, Job::Erase { .. }), "{i:#?}");
        }
    }
    // Not even when asked for directly.
    for p in ["~/Documents/node_modules", "~/Movies/build", "~/Work/target", "~/site/node_modules", "~/site2/node_modules", "~/Documents"] {
        let d = go(&f, step(vec![erase(&f, "project", p)], ""));
        assert!(d.nothing(), "{p}: {d:?}");
    }
}

#[test]
fn a_wrong_rule_opens_no_door() {
    let f = Fake::new();
    f.text("~/Documents/a.txt", "mine").text("~/Library/Keychains/k", "x").file("~/.npm/_cacache/x", MB).file("~/Library/Caches/com.apple.Safari/x", MB).file("~/Library/Containers/com.apple.Notes/Data/Library/Caches/x", MB);
    for (rule, p) in [("npm", "~/Documents"), ("npm", "~"), ("trash", "~/Documents"), ("appcaches", "~/Library/Keychains"), ("appcaches", "~/Library/Caches"), ("appcaches", "~/Library/Caches/com.apple.Safari"), ("appcaches", "~/Library/Containers/com.apple.Notes/Data/Library/Caches"), ("oldversion", "~/Documents"), ("avd-state", "~/Documents"), ("project", "~"), ("", "~/.npm/_cacache"), ("parallels", "~/Documents")] {
        let d = go(&f, step(vec![erase(&f, rule, p)], ""));
        assert!(d.nothing(), "{rule} {p}: {d:?}");
    }
    for p in ["/Users/j/.npm/_cacache/../../Documents", "/Users/j//Documents", "Users/j/.npm/_cacache", "/Users/j/.npm/_cacache/"] {
        let d = go(&f, step(vec![Job::Erase { rule: "npm".into(), path: p.into(), ino: 0, whole: true }], ""));
        assert!(d.nothing(), "{p}");
    }
    let trash = |p: &str| Job::Trash { path: f.mac.full(p), ino: egret_core::guard::seen(&f.mac, &f.mac.full(p)).map_or(0, |s| s.ino) };
    for p in ["~", "~/Documents", "~/Library", "~/Library/Keychains", "~/Library/Keychains/k", "~/Library/Caches"] {
        assert!(go(&f, step(vec![trash(p)], "")).nothing(), "{p}");
    }
}

#[test]
fn what_is_open_or_changed_waits() {
    let mut f = Fake::new();
    f.file("~/Library/Caches/com.foo.bar/db", MB);
    let j = erase(&f, "appcaches", "~/Library/Caches/com.foo.bar");
    f.open = vec![("~/Library/Caches/com.foo.bar/db".into(), "Foo".into())];
    assert!(go(&f, step(vec![j.clone()], "")).left[0].1.contains("Foo is using it"));
    f.open.clear();
    f.running = vec!["com.foo.bar".into()];
    assert!(go(&f, step(vec![j.clone()], "com.foo.bar")).nothing());
    f.running.clear();
    // Another folder of the same name.
    std::fs::rename(f.io("~/Library/Caches/com.foo.bar"), f.io("~/Library/Caches/old")).unwrap();
    f.file("~/Library/Caches/com.foo.bar/new", MB);
    assert!(go(&f, step(vec![j], "com.foo.bar")).left[0].1.contains("something else"));
}

#[test]
fn another_disk_inside_stays() {
    let f = Fake::new();
    f.file("~/Library/Caches/com.foo.bar/x", MB).dir("~/Library/Caches/com.foo.bar/disk");
    let at = f.io("~/Library/Caches/com.foo.bar/disk");
    let run = |c: &str, a: &[&str]| std::process::Command::new(c).args(a).arg(&at).status().is_ok_and(|s| s.success());
    if !run("mount", &["-t", "tmpfs", "tmpfs"]) {
        eprintln!("no right to mount here: left out");
        return;
    }
    f.text("~/Library/Caches/com.foo.bar/disk/mine", "x");
    let seen = f.scan().top.size;
    let d = go(&f, step(vec![erase(&f, "appcaches", "~/Library/Caches/com.foo.bar")], ""));
    let ok = f.there("~/Library/Caches/com.foo.bar/disk/mine");
    run("umount", &[]);
    assert!(ok && !f.there("~/Library/Caches/com.foo.bar/x") && seen < 2 * MB, "{d:?}");
}

#[test]
fn read_only_folders_and_fresh_files() {
    let f = Fake::new();
    f.file("~/go/pkg/mod/x@v1/a.go", 30 * MB);
    use std::os::unix::fs::PermissionsExt;
    for p in ["~/go/pkg/mod/x@v1/a.go", "~/go/pkg/mod/x@v1", "~/go/pkg/mod"] {
        std::fs::set_permissions(f.io(p), std::fs::Permissions::from_mode(0o555)).unwrap();
    }
    let d = go(&f, step(vec![erase(&f, "go", "~/go/pkg/mod")], ""));
    assert!(!f.there("~/go/pkg/mod/x@v1") && d.erased.failed == 0, "{d:?}");
    // Temporary files: only the old ones.
    f.file("/private/var/folders/ab/cd/T/com.foo/old", MB).old("/private/var/folders/ab/cd/T/com.foo", 9).file("/private/var/folders/ab/cd/T/com.foo/new", MB);
    go(&f, step(vec![erase(&f, "temp", "/private/var/folders/ab/cd/T/com.foo")], ""));
    assert!(f.there("/private/var/folders/ab/cd/T/com.foo/new") && !f.there("/private/var/folders/ab/cd/T/com.foo/old"));
}

#[test]
fn shared_files_are_told_truly() {
    let f = Fake::new();
    // pnpm's store: half of it is still used by a project.
    f.file("~/Library/pnpm/store/v3/files/a", 40 * MB).file("~/Library/pnpm/store/v3/files/b", 40 * MB).hard("~/shop/node_modules/x", "~/Library/pnpm/store/v3/files/a");
    let r = f.find();
    let i = get(&r, "pnpm");
    assert!(near(i.size, 80 * MB) && near(i.ways[0].frees, 40 * MB) && i.why.iter().any(|w| w.contains("shares")), "{i:#?}");
}

#[test]
fn an_app_that_is_only_somewhere_else() {
    let mut f = Fake::new();
    f.file("~/Library/Application Support/Figma/x", 60 * MB).old("~/Library/Application Support/Figma", 100);
    f.apps.sure = false;
    let r = f.find();
    assert!(none(&r, "left|"), "a drive is unplugged, so nothing counts as gone");
    // Something still writes there: said so, and never chosen.
    f.apps.sure = true;
    f.file("~/Library/Application Support/Figma/y", 1);
    let r = f.find();
    let i = get(&r, "left|Figma");
    assert!(i.sure == egret_core::find::Sure::Low && !i.ticked);
}
