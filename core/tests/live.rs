//! The picture of the disk is kept true by hand after each step. Here it is held against a fresh look.
mod common;
use common::*;
use egret_core::clean::{self, Step};
use egret_core::facts::Facts;
use egret_core::find::{node, Job, Volume, Way};
use egret_core::keep;
use egret_core::live;
use egret_core::place::join;
use egret_core::remove::Going;
use egret_core::rules::Back;
use egret_core::scan::Node;

fn facts(f: &Fake) -> Facts {
    Facts { scan: f.scan(), apps: f.apps.clone(), when: f.now, drive: None, volume: Volume::default(), docker: None, bins: Default::default(), sims: vec![], runtimes: vec![], snapshots: vec![], brew: 0, phones: vec![], talks: egret_core::talks::talks(&f.mac, f.now, &[]) }
}
/// Name, size, files of everything large enough that both pictures must have it.
fn lay(n: &Node, p: &str, v: &mut Vec<(String, u64, u64, u64, u64)>) {
    for k in n.kids.iter().filter(|k| k.size >= 3 * MB) {
        let q = join(p, &k.name);
        v.push((q.clone(), k.size, k.files, k.frees, k.ino));
        lay(k, &q, v);
    }
}
fn same(a: &Facts, f: &Fake, what: &str) {
    let (mut x, mut y) = (vec![], vec![]);
    lay(&a.scan.top, "/", &mut x);
    let b = f.scan();
    lay(&b.top, "/", &mut y);
    // Folders are weighed without themselves, so sizes agree to the byte; names with the same size may swap.
    x.sort();
    y.sort();
    for (a, b) in x.iter().zip(&y) {
        assert!(a.0 == b.0 && a.1 == b.1 && a.3 == b.3 && (a.4 == b.4 || a.4 == 0), "{what}: {a:?} {b:?}");
    }
    assert_eq!(x.len(), y.len(), "{what}");
    assert_eq!(a.scan.top.size, b.top.size, "{what}");
}

#[test]
fn stays_true_through_everything() {
    let mut r = 0x9E37_79B9_7F4A_7C15u64;
    let mut dice = |n: usize| {
        r ^= r << 13;
        r ^= r >> 7;
        r ^= r << 17;
        (r % n as u64) as usize
    };
    for round in 0..150 {
        let f = Fake::new();
        for _ in 0..40 {
            let mut p = ["~/Movies", "~/code", "~/Downloads", "~/Library/Caches", "~/.cache"][dice(5)].to_string();
            for _ in 0..dice(4) {
                p.push_str(["/a", "/b", "/c", "/build"][dice(4)]);
            }
            let p = format!("{p}/f{}", dice(6));
            if f.io(&p).exists() || f.io(egret_core::place::up(&p)).is_file() {
                continue;
            }
            f.file(&p, [MB / 4, 2 * MB, 5 * MB, 40 * MB][dice(4)]);
        }
        let mut a = facts(&f);
        same(&a, &f, "at first");
        let mut moved = vec![];
        for step in 0..12 {
            let mut all = vec![];
            lay(&a.scan.top, "/", &mut all);
            all.retain(|x| x.0.starts_with("/Users/j/") && !x.0.starts_with("/Users/j/.Trash"));
            if !moved.is_empty() && dice(3) == 0 {
                let m: clean::Moved = moved.remove(dice(moved.len()));
                if clean::put_back(&f.mac, &m).is_ok() {
                    a.returned(&f.mac, std::slice::from_ref(&m), f.now);
                }
            } else if !all.is_empty() {
                let x = all[dice(all.len())].clone();
                if dice(3) == 0 {
                    // Something else took it, and Egret was told to look there once more.
                    let io = f.mac.io(&x.0);
                    if io.is_dir() { std::fs::remove_dir_all(&io).unwrap() } else { std::fs::remove_file(&io).unwrap() }
                    live::again(&mut a.scan, &f.mac, &x.0);
                } else {
                    let s = Step { title: String::new(), app: String::new(), way: Way { name: String::new(), gone: String::new(), frees: 0, back: Back::Never, jobs: vec![Job::Trash { path: x.0.clone(), ino: node(&a.scan.top, &x.0).unwrap().ino }] } };
                    let o = clean::run(&f.mac, &[s], &f, &Going::default(), &|_, _| {});
                    a.after(&f.mac, &o, &[]);
                    moved.extend(o.done.into_iter().flat_map(|d| d.moved));
                }
            }
            same(&a, &f, &format!("round {round}, step {step}"));
        }
    }
}

#[test]
fn comes_back_from_a_file_as_it_was() {
    let mut f = Fake::new();
    f.has("com.foo.bar", "Foo").file("/Applications/Foo.app/Contents/MacOS/Foo", 60 * MB).text("/Applications/Foo.app/Contents/Info.plist", "x");
    f.text("~/code/app/package.json", "{}").file("~/code/app/node_modules/.bin/x", 50 * MB).file("~/Documents/a.docx", 3 * MB).file("~/Library/Caches/com.foo.bar/x", 40 * MB);
    let a = facts(&f);
    let b = keep::write(&a);
    let c: Facts = keep::read(&b).unwrap();
    assert_eq!(b, keep::write(&c));
    let (x, y) = (a.found(&f.mac, vec![]), c.found(&f.mac, vec![]));
    assert!(x.items == y.items && x.apps == y.apps && x.items.iter().any(|i| i.title.contains("node_modules") || i.id.starts_with("project")), "{:?}", x.items.iter().map(|i| &i.id).collect::<Vec<_>>());
}
