//! Whether sizes are true: sparse files, several names for one file, links, other people's tricks.
mod common;
use common::*;
use egret_core::find::node;
use egret_core::scan::{scan, Options, Progress};

#[test]
fn sizes_are_what_the_disk_holds() {
    let f = Fake::new();
    f.sparse("~/a/Docker.raw", 64_000 * MB, 30 * MB).file("~/a/plain", 10 * MB).file("~/b/one", 8 * MB).hard("~/b/two", "~/b/one").hard("~/c/three", "~/b/one").link("~/c/loop", "/").real_link("~/c/library", "~/a");
    let s = f.scan();
    let n = |p: &str| node(&s.top, &f.mac.full(p)).unwrap();
    assert!(near(n("~/a").size, 40 * MB), "{}", n("~/a").size);
    assert!(n("~/a").listed > 64_000 * MB);
    // One file with three names counts once in each folder, and once in all.
    assert!(near(n("~/b").size, 8 * MB));
    assert!(near(n("~/c").size, 8 * MB));
    assert!(near(n("~").size, 48 * MB), "{}", n("~").size);
    // Clearing one folder frees nothing while the file has a name elsewhere.
    assert!(n("~/b").frees < MB && n("~/c").frees < MB);
    assert!(near(n("~").frees, 48 * MB));
}

#[test]
fn agrees_with_du() {
    let f = Fake::new();
    let mut r = 12345u64;
    let mut rnd = |n: u64| {
        r ^= r << 13;
        r ^= r >> 7;
        r ^= r << 17;
        r % n
    };
    let mut made: Vec<String> = vec![];
    for i in 0..3000 {
        let p = format!("~/t{}/u{}/v{}/f{i}", rnd(9), rnd(9), rnd(9));
        if i > 100 && rnd(8) == 0 {
            f.hard(&p, &made[rnd(made.len() as u64) as usize]);
        } else {
            f.file(&p, rnd(60_000));
        }
        made.push(p);
    }
    let s = f.scan();
    // macOS and Linux spell "number and blocks of a file" differently.
    let stat = if cfg!(target_os = "macos") { "stat -f" } else { "stat -c" };
    let out = std::process::Command::new("sh").arg("-c").arg(format!("find '{}' -type f -exec {stat} '%i %b' {{}} + | sort -u | awk '{{s+=$2}} END {{print s*512}}'", f.mac.root.display())).output().unwrap();
    let du: u64 = String::from_utf8_lossy(&out.stdout).trim().parse().unwrap();
    assert_eq!(s.top.size, du);
    assert_eq!(s.top.frees, du);
    assert_eq!(s.top.files, 3000);
    // The same answer whatever the number of threads.
    let o = Options { threads: 1, ..Options::whole(&f.mac) };
    let one = scan(&o, &Progress::default()).unwrap();
    assert_eq!((one.top.size, one.top.files, one.top.listed), (s.top.size, s.top.files, s.top.listed));
}

#[test]
fn drives_are_left_out_and_can_be_looked_at_alone() {
    let mut f = Fake::new();
    f.file("/Volumes/Disk/films/a.mov", 300 * MB).file("~/x", 5 * MB);
    assert!(f.scan().top.size < 10 * MB);
    f.drive = Some("/Volumes/Disk".into());
    let s = f.scan();
    assert!(near(s.top.size, 300 * MB));
    assert!(node(&s.top, "/Volumes/Disk/films").is_some() && node(&s.top, "/Users").is_none());
}

#[test]
fn odd_names_and_deep_folders() {
    let f = Fake::new();
    use std::os::unix::ffi::OsStrExt;
    let bad = f.io("~/odd").join(std::ffi::OsStr::from_bytes(b"\xff\xfe name"));
    // A Mac's own disks refuse such a name, so only Linux tries this part.
    if std::fs::create_dir_all(&bad).is_ok() {
        std::fs::write(bad.join("x"), vec![1u8; 3_000_000]).unwrap();
    }
    f.file("~/নতুন ফোল্ডার/line\nbreak \"quote\"/ছবি.bin", 4 * MB);
    let deep = format!("~/deep{}", "/d".repeat(300));
    f.file(&format!("{deep}/x"), 6 * MB);
    let s = f.scan();
    // What has no proper name is not looked into and never offered.
    assert!(near(node(&s.top, "/Users/j").unwrap().size, 10 * MB));
    assert!(node(&s.top, "/Users/j/নতুন ফোল্ডার/line\nbreak \"quote\"").is_some());
}

#[test]
fn a_stop_ends_it() {
    let f = Fake::new();
    f.file("~/x", MB);
    let p = Progress::default();
    p.stop.store(true, std::sync::atomic::Ordering::SeqCst);
    assert!(scan(&Options::whole(&f.mac), &p).unwrap().stopped);
}
