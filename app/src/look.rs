//! Asks macOS and the tools on it for all that the search needs to know, and runs the search.
use crate::sys::{self, plist, plist_file, run, words};
use crate::util::{home, log};
use egret_core::apps::{commands, App, Apps};
use egret_core::facts::Facts;
use egret_core::find::{Phone, Volume};
use egret_core::json::J;
use egret_core::place::Mac;
use egret_core::scan::{scan, Options, Progress};
use egret_core::talks;
use egret_core::tools::{self, Bins, Docker, Runtime, Sim};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub fn mac() -> Mac {
    Mac { root: "/".into(), home: home().to_string_lossy().trim_end_matches('/').into(), uid: unsafe { libc::getuid() } }
}

pub fn seconds() -> i64 {
    crate::util::now() / 1000
}

/// Disks that can be looked through: the Mac's own first, then drives that are plugged in.
pub fn drives() -> Vec<(String, String)> {
    let own = sys::device("/System/Volumes/Data");
    let mut v = vec![("Macintosh HD".to_string(), "/".to_string())];
    for e in std::fs::read_dir("/Volumes").into_iter().flatten().flatten() {
        let Ok(n) = e.file_name().into_string() else { continue };
        let p = format!("/Volumes/{n}");
        if e.path().is_symlink() {
            // The Mac's own disk is there under its name.
            if std::fs::read_link(e.path()).is_ok_and(|t| t == Path::new("/")) {
                v[0].0 = n;
            }
            continue;
        }
        let d = sys::device(&p);
        // Opened disk images of installers are small and can only be read.
        if d.is_empty() || d == own || d == sys::device("/") || !d.starts_with("disk") || sys::space(&p).is_none_or(|s| s.0 < 4_000_000_000) || n.starts_with('.') {
            continue;
        }
        v.push((n, p));
    }
    v
}

/// `old`: the look before, whose conversations need not all be read again.
pub fn look(drive: Option<String>, pro: &Arc<Progress>, old: Option<Arc<Facts>>) -> std::io::Result<Facts> {
    let mac = mac();
    let when = seconds();
    // The questions to other programs take their time, so they are asked while the disk is read.
    let whole = drive.is_none();
    let bins = tools::bins(&mac);
    let ask = {
        let (mac, bins) = (mac.clone(), bins.clone());
        std::thread::spawn(move || {
            objc2::rc::autoreleasepool(|_| {
                let apps = apps(&mac);
                let docker = docker(&bins);
                let (sims, runtimes) = if whole { simulators() } else { (vec![], vec![]) };
                let snapshots = if whole { run(&words(&["/usr/bin/tmutil", "listlocalsnapshotdates", "/"]), 15).map(|t| tools::snapshots(&t)).unwrap_or_default() } else { vec![] };
                let phones = if whole { phones(&mac) } else { vec![] };
                (apps, docker, sims, runtimes, snapshots, phones)
            })
        })
    };
    let brew = {
        let b = bins.brew.clone().filter(|_| whole);
        std::thread::spawn(move || b.and_then(|b| run(&[b, "cleanup".into(), "--dry-run".into()], 60).ok()).map_or(0, |t| tools::brew_frees(&t)))
    };
    let chat = {
        let mac = mac.clone();
        std::thread::spawn(move || {
            let from = std::time::Instant::now();
            let v = if whole { talks::talks(&mac, when, old.as_ref().map_or(&[], |f| &f.talks)) } else { vec![] };
            (v, from.elapsed().as_millis())
        })
    };
    let h = home();
    let c = egret_core::bulk::compare(&[&h, &h.join("Library/Preferences"), &h.join("Library/Logs"), Path::new("/usr/bin"), Path::new("/Applications")]);
    log(&format!("compared {} files with the slow way: {} differ, {} bytes apart", c.0, c.1, c.2));
    let opts = match &drive {
        Some(d) => Options::drive(d, &mac),
        None => Options::whole(&mac),
    };
    let scan = scan(&opts, pro)?;
    let volume = volume(drive.as_deref(), scan.top.size);
    let (apps, docker, sims, runtimes, snapshots, phones) = ask.join().map_err(|_| std::io::ErrorKind::Other)?;
    let brew = brew.join().unwrap_or(0);
    let (talks, ms) = chat.join().unwrap_or_default();
    log(&format!("looked: {} files in {:.1} s, {} closed, {} apps, docker {}, {} simulators, {} snapshots, {} conversations in {ms} ms, asked at level {}", scan.top.files, scan.secs, scan.closed.len(), apps.all.len(), docker.is_some(), sims.len(), snapshots.len(), talks.len(), egret_core::bulk::LEVEL.load(std::sync::atomic::Ordering::Relaxed)));
    Ok(Facts { scan, apps, when, drive, volume, docker, bins, sims, runtimes, snapshots, brew, phones, talks })
}

/// What is empty on the disk now, after something was done.
pub fn room(f: &mut Facts) {
    let at = f.drive.clone();
    if let Some((total, free)) = sys::space(at.as_deref().unwrap_or("/System/Volumes/Data")) {
        let v = &mut f.volume;
        v.used = (v.used + v.free).saturating_sub(free);
        (v.total, v.free) = (total, free);
        v.easy = sys::easy_space(at.as_deref().unwrap_or("/")).unwrap_or(free).max(free);
    }
}

fn volume(drive: Option<&str>, seen: u64) -> Volume {
    let at = drive.unwrap_or("/System/Volumes/Data");
    let (total, free) = sys::space(at).unwrap_or_default();
    let mut v = Volume { total, free, easy: sys::easy_space(drive.unwrap_or("/")).unwrap_or(free).max(free), used: 0, others: vec![] };
    let dev = sys::device(at);
    // How much each part of the disk takes, told by Disk Utility's own tool.
    if let Some(j) = run(&words(&["/usr/sbin/diskutil", "apfs", "list", "-plist"]), 20).ok().and_then(|t| plist(t.as_bytes())) {
        for c in j.get("Containers").list() {
            let vols = c.get("Volumes").list();
            if !vols.iter().any(|x| x.get("DeviceIdentifier").str() == dev) {
                continue;
            }
            for x in vols {
                let n = x.get("CapacityInUse").big();
                if x.get("DeviceIdentifier").str() == dev { v.used = n } else { v.others.push((x.get("Name").str().into(), n)) }
            }
        }
    }
    if v.used == 0 {
        // Not a disk of Apple's kind: all that is not free is in it.
        v.used = if v.others.is_empty() { total.saturating_sub(free) } else { seen };
    }
    if drive.is_some() {
        v.others.clear();
    }
    v
}

// ---- apps ------------------------------------------------------------------------------------------------------------

fn apps(mac: &Mac) -> Apps {
    let mut at: Vec<PathBuf> = vec![];
    let mut dirs: Vec<PathBuf> = ["/Applications", "/System/Applications", "/System/Library/CoreServices", "/Applications/Setapp"].iter().map(PathBuf::from).collect();
    dirs.push(home().join("Applications"));
    let mut with_apps = vec![];
    for (n, p) in drives().into_iter().skip(1) {
        dirs.push(Path::new(&p).join("Applications"));
        dirs.push(PathBuf::from(&p));
        with_apps.push((n, p));
    }
    for d in dirs {
        walk(&d, 0, &mut at);
    }
    // Spotlight knows apps in other places too. Should it know none, it is switched off, and no app counts as gone.
    let mut asked = false;
    if let Ok(t) = run(&words(&["/usr/bin/mdfind", "kMDItemContentType == 'com.apple.application-bundle'"]), 20) {
        asked = t.lines().any(|l| l.ends_with(".app"));
        at.extend(t.lines().filter(|l| l.ends_with(".app") && !l.contains("/.Trash/") && !l.contains("/.Trashes/") && !l.contains("/Library/Developer/") && !l.contains("/node_modules/") && !l.contains("/Backups.backupdb/") && l.matches(".app/").count() == 0).map(PathBuf::from));
    }
    at.sort();
    at.dedup();
    let mut all: Vec<App> = at.iter().filter_map(|p| app(p)).collect();
    all.sort_by(|a, b| (a.id.as_str(), a.path.len()).cmp(&(b.id.as_str(), b.path.len())));
    all.dedup_by(|a, b| a.id == b.id && a.path == b.path);
    when_used(&mut all);
    let sure = known_drives(&all, &with_apps) && asked;
    Apps { all, running: vec![], commands: commands(mac), sure }
}

fn walk(d: &Path, deep: u32, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
        let p = e.path();
        if p.extension().is_some_and(|x| x == "app") {
            out.push(p);
        } else if deep < 2 && e.file_type().is_ok_and(|t| t.is_dir()) && p.extension().is_none() && !e.file_name().to_string_lossy().starts_with('.') && e.file_name() != "node_modules" {
            walk(&p, deep + 1, out);
        }
    }
}

fn app(p: &Path) -> Option<App> {
    let j = plist_file(&p.join("Contents/Info.plist"))?;
    let id = j.get("CFBundleIdentifier").str().to_string();
    let file = p.file_stem()?.to_str()?.to_string();
    if id.is_empty() {
        return None;
    }
    let mut parts = vec![];
    for d in ["Contents/PlugIns", "Contents/XPCServices", "Contents/Library/LoginItems", "Contents/Frameworks", "Contents/Library/SystemExtensions", "Contents/Helpers", "Contents/Extensions"] {
        for e in std::fs::read_dir(p.join(d)).into_iter().flatten().flatten().take(200) {
            let q = e.path();
            if q.extension().and_then(|x| x.to_str()).is_some_and(|x| ["appex", "xpc", "app", "systemextension", "plugin"].contains(&x)) {
                if let Some(k) = plist_file(&q.join("Contents/Info.plist")) {
                    let n = k.get("CFBundleIdentifier").str();
                    if !n.is_empty() {
                        parts.push(n.to_string());
                    }
                }
            }
        }
    }
    let mut also: Vec<String> = ["CFBundleName", "CFBundleDisplayName", "CFBundleExecutable"].iter().map(|k| j.get(k).str().to_string()).filter(|n| !n.is_empty() && *n != file).collect();
    also.dedup();
    let path = p.to_string_lossy().into_owned();
    let team = if path.starts_with("/System/") { String::new() } else { sys::team(&path) };
    Some(App { id, name: file, path, parts, also, used: None, team })
}

/// When each app was last opened, as Spotlight remembers.
fn when_used(all: &mut [App]) {
    let own: Vec<usize> = (0..all.len()).filter(|i| !all[*i].path.starts_with("/System/")).collect();
    for part in own.chunks(100) {
        let mut w = words(&["/usr/bin/mdls", "-raw", "-name", "kMDItemLastUsedDate"]);
        w.extend(part.iter().map(|i| all[*i].path.clone()));
        let Ok(t) = run(&w, 20) else { continue };
        let v: Vec<&str> = t.split('\0').collect();
        if v.len() < part.len() {
            continue;
        }
        for (i, d) in part.iter().zip(v) {
            all[*i].used = date(d);
        }
    }
}

/// "2026-12-01 10:00:00 +0000" in seconds since 1970.
fn date(t: &str) -> Option<i64> {
    let n: Vec<i64> = t.trim().split([' ', '-', ':', '+']).filter(|x| !x.is_empty()).take(6).map(|x| x.parse().ok()).collect::<Option<_>>()?;
    let [y, m, d, h, mi, s] = n[..] else { return None };
    let (y2, m2) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let days = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + (153 * m2 + 2) / 5 + d - 1 - 719_468;
    Some(days * 86_400 + h * 3600 + mi * 60 + s)
}

/// Remembers drives that had apps on them. While one of them is unplugged, no app counts as gone.
fn known_drives(all: &[App], here: &[(String, String)]) -> bool {
    let f = crate::util::data_dir().join("drives with apps");
    let mut known: Vec<String> = std::fs::read_to_string(&f).unwrap_or_default().lines().map(String::from).collect();
    for (n, p) in here {
        if all.iter().any(|a| a.path.starts_with(&format!("{p}/"))) && !known.contains(n) {
            known.push(n.clone());
        }
    }
    let _ = std::fs::create_dir_all(crate::util::data_dir());
    let _ = std::fs::write(&f, known.join("\n"));
    known.iter().all(|n| here.iter().any(|h| h.0 == *n))
}

// ---- tools --------------------------------------------------------------------------------------------------------------

fn docker(bins: &Bins) -> Option<Docker> {
    let on = sys::running().iter().any(|r| r.0 == "com.docker.docker");
    let d = bins.docker.as_ref().filter(|_| on)?;
    match run(&[d.clone(), "system".into(), "df".into(), "--format".into(), "{{json .}}".into()], 40) {
        Ok(t) => tools::docker_df(&t),
        Err(e) => {
            log(&format!("docker did not answer: {e}"));
            None
        }
    }
}

/// Only with Xcode there: without it macOS would offer to install its tools.
fn simulators() -> (Vec<Sim>, Vec<Runtime>) {
    let Ok(d) = run(&words(&["/usr/bin/xcode-select", "-p"]), 10) else { return (vec![], vec![]) };
    if !Path::new(d.trim()).join("usr/bin/simctl").exists() {
        return (vec![], vec![]);
    }
    let sims = run(&words(&["/usr/bin/xcrun", "simctl", "list", "devices", "-j"]), 60).map(|t| tools::sims(&t)).unwrap_or_default();
    let run_ = run(&words(&["/usr/bin/xcrun", "simctl", "runtime", "list", "-j"]), 60).map(|t| tools::runtimes(&t)).unwrap_or_default();
    (sims, run_)
}

fn phones(mac: &Mac) -> Vec<Phone> {
    let d = mac.full("~/Library/Application Support/MobileSync/Backup");
    mac.names(&d)
        .into_iter()
        .filter_map(|n| {
            let path = format!("{d}/{n}");
            let j = plist_file(&mac.io(&path).join("Info.plist"))?;
            let date = match j.get("Last Backup Date") {
                J::Num(n) => *n as i64,
                _ => 0,
            };
            Some(Phone { path, name: j.get("Device Name").str().into(), date })
        })
        .collect()
}
