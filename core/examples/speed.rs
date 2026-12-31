//! Looks through a folder made up to be a Mac's disk and tells how long it took and how much memory.
//! Usage: speed <root> <home>
use egret_core::{place::Mac, scan::{scan, Options, Progress}};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mac = Mac { root: a[1].clone().into(), home: a[2].clone(), uid: 0 };
    let mem = |k: &str| std::fs::read_to_string("/proc/self/status").unwrap_or_default().lines().find(|l| l.starts_with(k)).map(|l| l.to_string()).unwrap_or_default();
    let s = scan(&Options::whole(&mac), &std::sync::Arc::new(Progress::default())).unwrap();
    println!("{} files, {} MB, {:.1} s, {} {}", s.top.files, s.top.size / 1_000_000, s.secs, mem("VmHWM"), mem("VmRSS"));
}
