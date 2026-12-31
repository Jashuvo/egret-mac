//! How long the steps take that a person waits for, on a picture as large as that of a real Mac.
use egret_core::{desk::Desk, disk::Kind, facts::Facts, find::Volume, keep, place::Mac, scan::{Node, Scan}, scene::{Act, Page}};
use std::{sync::Arc, time::Instant};
fn main() {
    let mut r = 7u64;
    let mut n = |k: u64| { r ^= r << 13; r ^= r >> 7; r ^= r << 17; r % k };
    fn grow(deep: u32, count: &mut usize, n: &mut dyn FnMut(u64) -> u64) -> Node {
        let mut d = Node { name: format!("folder {}", n(1 << 40)), kind: Kind::Dir, ino: n(1 << 40), changed: 1_780_000_000 + n(9_000_000) as i64, ..Node::default() };
        for _ in 0..if deep == 0 { 30 } else { 2 + n(9) } {
            *count += 1;
            let k = if deep < 5 && n(3) > 0 { grow(deep + 1, count, n) } else { let s = 2_000_000 + 700_000_000 / (1 + n(1000)); Node { name: format!("file {}.dat", n(1 << 40)), kind: Kind::File, size: s, frees: s, listed: s, files: 1, ino: n(1 << 40), changed: 1_700_000_000 + n(90_000_000) as i64, ..Node::default() } };
            d.size += k.size; d.frees += k.frees; d.listed += k.listed; d.files += k.files;
            d.kids.push(k);
        }
        d.kids.sort_by(|a, b| b.size.cmp(&a.size));
        d
    }
    let mut count = 0;
    let mut home = grow(0, &mut count, &mut n);
    home.name = "j".into();
    for (i, name) in ["Library", "Documents", "Downloads", ".claude", "code", "Movies"].iter().enumerate() { home.kids[i].name = name.to_string(); }
    let up = |name: &str, k: Node| Node { name: name.into(), kind: Kind::Dir, size: k.size, frees: k.frees, listed: k.listed, files: k.files, kids: vec![k], ..Node::default() };
    let top = up("/", up("Users", home));
    let mac = Mac { root: "/nowhere".into(), home: "/Users/j".into(), uid: 501 };
    let f = Facts { scan: Scan { top, closed: vec![], projects: vec![], secs: 0.0, stopped: false }, apps: Default::default(), when: 1_790_000_000, drive: None, volume: Volume { total: 245_000_000_000, free: 80_000_000_000, easy: 90_000_000_000, used: 165_000_000_000, others: vec![] }, docker: None, bins: Default::default(), sims: vec![], runtimes: vec![], snapshots: vec![], brew: 0, phones: vec![], talks: vec![] };
    println!("{count} places in the picture");
    let t = |what: &str, f: &mut dyn FnMut()| { let a = Instant::now(); for _ in 0..5 { f() } println!("{what}: {:.1} ms", a.elapsed().as_secs_f64() * 200.0) };
    let b = keep::write(&f);
    println!("notes: {} KB", b.len() / 1000);
    t("write the notes", &mut || { std::hint::black_box(keep::write(&f)); });
    t("read the notes", &mut || { std::hint::black_box(keep::read::<Facts>(&b)); });
    t("copy", &mut || { std::hint::black_box(f.clone()); });
    t("find", &mut || { std::hint::black_box(f.found(&mac, vec![])); });
    let mut d = Desk::new(mac.clone(), 1_790_000_000);
    let f = Arc::new(f);
    t("learn", &mut || d.learn(f.clone(), f.found(&mac, vec![]), None));
    for p in [Page::Free, Page::Files] { d.press(Act::Page(p)); t(&format!("lines of {p:?}"), &mut || { std::hint::black_box(d.lines()); }); }
    for v in egret_core::scene::VIEWS { d.press(Act::View(v.0)); t(&format!("lines of {:?}", v.0), &mut || { std::hint::black_box(d.lines()); }); }
    d.press(Act::View(egret_core::scene::View::Folders));
    d.seek("file 12");
    t("a search", &mut || { std::hint::black_box(d.lines()); });
}
