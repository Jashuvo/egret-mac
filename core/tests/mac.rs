//! A developer's Mac, made up after the real cases: what is found, what is said, and what is left after cleaning.
mod common;
use common::*;
use egret_core::clean::{self, Step};
use egret_core::find::{Job, Phone, Sure};
use egret_core::remove::Going;
use egret_core::rules::Class;
use egret_core::tools::{docker_df, Runtime, Sim};
use egret_core::view;

const DF: &str = r#"{"Active":"2","Reclaimable":"14.2GB (81%)","Size":"17.5GB","TotalCount":"23","Type":"Images"}
{"Active":"1","Reclaimable":"120MB","Size":"121MB","TotalCount":"5","Type":"Containers"}
{"Active":"1","Reclaimable":"0B","Size":"2.1GB","TotalCount":"4","Type":"Local Volumes"}
{"Active":"0","Reclaimable":"9.8GB","Size":"9.8GB","TotalCount":"140","Type":"Build Cache"}"#;

/// Things that are the person's own, spread among all the rest.
fn own(f: &Fake) {
    f.text("~/Documents/thesis.docx", "my life").text("~/Desktop/notes.txt", "x").file("~/Pictures/Photos Library.photoslibrary/originals/1/a.heic", 40 * MB);
    f.text("~/Library/Keychains/login.keychain-db", "secret").text("~/.ssh/id_ed25519", "key").file("~/Library/Mail/V10/x.emlx", 30 * MB).file("~/Library/Messages/Attachments/a/b.mov", 30 * MB);
    f.text("~/code/shop/src/main.ts", "work").text("~/code/shop/.git/HEAD", "ref: refs/heads/main");
    f.file("~/Library/Application Support/Claude/vm_bundles/claudevm.bundle/sessiondata.img", 40 * MB).file("~/.claude/projects/shop/a.jsonl", 25 * MB);
}

#[test]
fn a_developers_mac() {
    let mut f = Fake::new();
    f.has("com.docker.docker", "Docker").has("com.google.Chrome", "Google Chrome").has("com.microsoft.VSCode", "Visual Studio Code").has("com.anthropic.claudefordesktop", "Claude").has("com.google.android.studio", "Android Studio");
    own(&f);
    // Docker: 64 GB listed, 60 MB taken.
    f.sparse("~/Library/Containers/com.docker.docker/Data/vms/0/data/Docker.raw", 64_000 * MB, 60 * MB);
    f.docker = docker_df(DF);
    // An emulator with a saved state, its settings, and two Android versions, one of them unused.
    f.file("~/.android/avd/Pixel_8.avd/userdata-qemu.img.qcow2", 90 * MB).file("~/.android/avd/Pixel_8.avd/snapshots/default_boot/ram.bin", 50 * MB).text("~/.android/avd/Pixel_8.avd/config.ini", "avd.ini.displayname = Pixel 8 API 34\nimage.sysdir.1 = system-images/android-34/google_apis_playstore/arm64-v8a/\n").text("~/.android/avd/Pixel_8.ini", "path=x");
    f.file("~/Library/Android/sdk/system-images/android-34/google_apis_playstore/arm64-v8a/system.img", 70 * MB).file("~/Library/Android/sdk/system-images/android-30/google_apis/arm64-v8a/system.img", 80 * MB).dir("~/Library/Android/sdk/platform-tools").file("~/Library/Android/sdk/ndk/27.0.1/x", 40 * MB).file("~/Library/Android/sdk/ndk/9.1/x", 30 * MB).file("~/Library/Android/sdk/ndk/26.1.1/x", 30 * MB).dir("~/Library/Android/sdk/platforms/android-34");
    // A project that lay still, with its packages.
    f.text("~/code/shop/package.json", "{}").file("~/code/shop/node_modules/.bin/tool", 260 * MB).old("~/code/shop", 90);
    // Caches of apps: one large, two small.
    f.file("~/Library/Caches/com.spotify.client/Data/a", 40 * MB).file("~/Library/Caches/com.google.Chrome/x", 160 * MB).file("~/Library/Caches/com.microsoft.VSCode/x", 30 * MB).file("~/Library/Caches/com.apple.Safari/x", 30 * MB);
    f.file("~/Library/Application Support/Google/Chrome/Default/Cache/Cache_Data/f_1", 200 * MB).file("~/Library/Application Support/Code/CachedData/a/b", 30 * MB);
    f.file("~/Library/Application Support/Google/Chrome/OptGuideOnDeviceModel/2025/weights.bin", 120 * MB);
    f.file("~/.npm/_cacache/content-v2/a", 45 * MB).file("~/.gradle/caches/build-cache-1/x", 33 * MB);
    // Left by apps that are gone.
    f.file("~/Library/Application Support/Figma/x", 60 * MB).file("~/Library/Application Support/balenaEtcher/y", 25 * MB).old("~/Library/Application Support/Figma", 200).old("~/Library/Application Support/balenaEtcher", 200);
    f.file("~/.Trash/old film.mov", 70 * MB);
    f.phones = vec![Phone { path: "/Users/j/Library/Application Support/MobileSync/Backup/0001".into(), name: "Jo's iPhone".into(), date: f.now - 400 * DAY }];
    f.file("~/Library/Application Support/MobileSync/Backup/0001/ab/x", 65 * MB);
    f.sims = vec![Sim { id: "0E1F2A3B-0000-4000-8000-000000000001".into(), name: "iPhone 15".into(), system: "iOS 17.0".into(), there: false, on: false }];
    f.file("~/Library/Developer/CoreSimulator/Devices/0E1F2A3B-0000-4000-8000-000000000001/data/x", 35 * MB);
    f.runtimes = vec![Runtime { id: "AAAAAAAA-0000-4000-8000-000000000001".into(), name: "iOS 18.1".into(), size: 7_000 * MB, used: String::new(), can_go: true }];
    f.snapshots = vec!["2026-12-30-181500".into()];
    f.extra_used = 5_000 * MB;
    f.file("~/Movies/holiday.mp4", 300 * MB).begins("~/Movies/holiday.mp4", 4, b"ftypisom");
    f.file("~/mystery", 280 * MB).begins("~/mystery", 0, b"QFI\xfb");
    f.running = vec!["com.google.Chrome".into()];
    let s = f.scan();
    let r = f.find_in(&s);

    let d = get(&r, "docker");
    assert!(d.class == Class::Ask && !d.ticked && near(d.size, 60 * MB) && d.listed > 60_000 * MB);
    assert_eq!(d.ways.iter().map(|w| w.name.as_str()).collect::<Vec<_>>(), ["Clear build leftovers", "Remove images nothing uses", "Remove stopped containers"]);
    assert!(d.why.iter().any(|w| w.contains("64 GB") && w.contains("60 MB")), "{:?}", d.why);
    let e = get(&r, "avd|Pixel_8");
    assert_eq!(e.title, "Android emulator “Pixel 8 API 34”");
    assert!(near(e.size, 90 * MB) && e.why[0].contains("Android 14 with Play Store"), "{} {:?}", e.size, e.why);
    let st = get(&r, "avd-state");
    assert!(st.ticked && near(st.frees, 50 * MB));
    let im = r.items.iter().find(|i| i.id.starts_with("sysimages")).unwrap();
    assert!(near(im.size, 80 * MB) && im.parts[0].name == "Android 11 with Google's services", "{:?}", im.parts);
    let ndk = r.items.iter().find(|i| i.id.starts_with("ndk")).unwrap();
    assert_eq!(ndk.parts.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["NDK 26.1.1", "NDK 9.1"]);
    let p = get(&r, "project|/Users/j/code/shop");
    assert!(!p.ticked && p.why[0].contains("3 months") || p.why[0].contains("12 weeks"), "{:?}", p.why);
    // Chrome is open: its caches wait. Spotify's and VS Code's can go.
    let c = get(&r, "cache|Google Chrome");
    assert!(near(c.size, 360 * MB));
    assert!(!c.ticked && c.open.as_deref() == Some("Google Chrome"));
    assert!(!get(&r, "chrome-ai").ticked);
    assert!(get(&r, "spotify").ticked && get(&r, "npm").ticked && get(&r, "gradle-made").ticked);
    assert!(near(get(&r, "cache|Visual Studio Code").size, 60 * MB));
    assert!(!r.items.iter().any(|i| i.parts.iter().any(|p| p.path.contains("com.apple.Safari")) && !i.ways.is_empty()));
    let g = get(&r, "left|Figma");
    assert!(g.class == Class::Ask && g.sure == Sure::High && matches!(g.ways[0].jobs[0], Job::Trash { .. }));
    assert!(get(&r, "left|balenaEtcher").why[0].contains("no app called balenaEtcher"));
    assert!(none(&r, "left|Visual") && none(&r, "left|Claude") && none(&r, "left|Google"));
    assert!(!get(&r, "trash").ticked && get(&r, "phone|0001").title == "Backup of Jo's iPhone");
    assert_eq!(get(&r, "simgone").ways[0].jobs.len(), 1);
    assert!(get(&r, "snapshots").upto && near(get(&r, "snapshots").size, 5_000 * MB));
    assert!(get(&r, "claude-vm").ways.is_empty() && get(&r, "claude-chats").class == Class::Keep);
    assert!(get(&r, "file|/Users/j/Movies/holiday.mp4").what.contains("a video"));
    assert!(get(&r, "file|/Users/j/mystery").title.starts_with("A virtual disk"));
    assert!(get(&r, "photos|/Users/j/Pictures/Photos Library.photoslibrary").ways.is_empty());

    // Nothing is counted twice, and everything is in one of the kinds.
    let all: u64 = r.kinds.iter().map(|k| k.1).sum();
    assert!(near(all, s.top.size + 5_000 * MB), "{all} {}", s.top.size);
    // What macOS calls Documents, by name.
    let docs = r.buckets.iter().find(|b| b.name == "Documents").unwrap();
    assert!(docs.parts.iter().any(|p| p.name == "~/.android" && p.note.contains("Pixel 8")), "{:#?}", docs.parts);

    // Clean all that was chosen. Every file of the person's is still there afterwards.
    let before = f.all();
    let steps: Vec<Step> = r.items.iter().filter(|i| i.ticked).filter_map(|i| Step::of(i, 0)).collect();
    let (_, words) = clean::ask(&steps);
    assert!(words.contains("comes back when it is needed") && !words.contains("Trash"), "{words}");
    let o = clean::run(&f.mac, &steps, &f, &Going::default(), &|_, _| {});
    assert!(o.done.iter().all(|d| d.left.is_empty() && !d.nothing()), "{:#?}", o.done);
    let after = f.all();
    let gone: Vec<_> = before.iter().filter(|x| !after.contains(x)).collect();
    for g in &gone {
        assert!(["Caches/com.spotify", "_cacache", "build-cache-1", "default_boot", "com.microsoft.VSCode", "CachedData"].iter().any(|x| g.contains(x)), "{g} should have stayed");
    }
    assert_eq!(gone.len(), 6);
    println!("{}", view::report(&r, &egret_core::find::Volume::default(), 1.0, 1));
}

#[test]
fn docker_without_docker_and_docker_asleep() {
    let mut f = Fake::new();
    f.sparse("~/Library/Containers/com.docker.docker/Data/vms/0/data/Docker.raw", 64_000 * MB, 60 * MB);
    let d = f.find();
    let i = get(&d, "docker");
    assert!(i.title.contains("left behind") && i.ways.len() == 1 && !i.ticked);
    f.has("com.docker.docker", "Docker");
    let d = f.find();
    let i = get(&d, "docker");
    assert!(i.hint.starts_with("Open Docker") && i.ways[0].gone.contains("lost"));
    // Never while it runs.
    f.running = vec!["com.docker.docker".into()];
    assert!(get(&f.find(), "docker").ways.is_empty());
}

#[test]
fn undo_brings_everything_back() {
    let f = Fake::new();
    f.file("~/Library/Application Support/Figma/a/b", 60 * MB).text("~/Library/Application Support/Figma/settings.json", "{}").file("~/Movies/big.mov", 260 * MB).old("~/Library/Application Support/Figma", 99);
    let before = f.all();
    let r = f.find();
    let steps: Vec<Step> = ["left|Figma", "file|/Users/j/Movies/big.mov"].iter().filter_map(|i| Step::of(get(&r, i), 0)).collect();
    let o = clean::run(&f.mac, &steps, &f, &Going::default(), &|_, _| {});
    assert!(!f.there("~/Library/Application Support/Figma") && !f.there("~/Movies/big.mov"));
    // The record survives being written down.
    let o = clean::read(&clean::write(&[o])).remove(0);
    for m in o.done.iter().flat_map(|d| &d.moved) {
        clean::put_back(&f.mac, m).unwrap();
        assert!(clean::put_back(&f.mac, m).is_err());
    }
    assert_eq!(f.all(), before);
}

#[test]
fn only_what_egret_put_in_the_trash() {
    let f = Fake::new();
    f.text("~/.Trash/mine by hand.txt", "x").file("~/Movies/big.mov", 260 * MB).file("~/Movies/other.mov", 260 * MB);
    let r = f.find();
    let steps: Vec<Step> = ["file|/Users/j/Movies/big.mov", "file|/Users/j/Movies/other.mov"].iter().filter_map(|i| Step::of(get(&r, i), 0)).collect();
    let o = clean::run(&f.mac, &steps, &f, &Going::default(), &|_, _| {});
    let moved: Vec<_> = o.done.iter().flat_map(|d| d.moved.clone()).collect();
    // One was taken out by hand and something else has its name now.
    std::fs::remove_file(f.io(&moved[1].to)).unwrap();
    f.text(&moved[1].to, "a new thing");
    let (t, n) = clean::empty_ours(&f.mac, &moved, &Going::default());
    assert!(n == 1 && t.files == 1);
    assert!(f.there("~/.Trash/mine by hand.txt") && f.there(&moved[1].to) && !f.there(&moved[0].to));
}

#[test]
fn an_external_drive() {
    let mut f = Fake::new();
    f.drive = Some("/Volumes/Disk".into());
    f.text("/Volumes/Disk/apps/shop/settings.gradle", "").text("/Volumes/Disk/apps/shop/app/build.gradle", "").file("/Volumes/Disk/apps/shop/app/build/intermediates/x", 270 * MB).file("/Volumes/Disk/apps/shop/app/build/outputs/apk/release/app-release.apk", 40 * MB).text("/Volumes/Disk/apps/shop/app/src/Main.kt", "work");
    f.file("/Volumes/Disk/sdk/system-images/android-30/google_apis/arm64-v8a/system.img", 80 * MB).dir("/Volumes/Disk/sdk/platform-tools");
    f.file(&format!("/Volumes/Disk/.Trashes/{}/x.mov", f.mac.uid), 50 * MB);
    let r = f.find();
    let p = r.items.iter().find(|i| i.id.starts_with("project|")).unwrap();
    assert!(near(p.size, 270 * MB), "{p:#?}");
    assert!(r.items.iter().any(|i| i.id.starts_with("sysimages")) && !none(&r, "trash"));
    let steps: Vec<Step> = vec![Step::of(p, 0).unwrap()];
    let o = clean::run(&f.mac, &steps, &f, &Going::default(), &|_, _| {});
    assert!(o.done[0].left.is_empty(), "{:?}", o.done);
    // The app that was built stays.
    assert!(f.there("/Volumes/Disk/apps/shop/app/build/outputs/apk/release/app-release.apk") && f.there("/Volumes/Disk/apps/shop/app/src/Main.kt") && !f.there("/Volumes/Disk/apps/shop/app/build/intermediates"));
}

#[test]
fn an_sdk_behind_a_link() {
    let f = Fake::new();
    f.dir("/Volumes/Disk/sdk").link("~/Library/Android", "/Volumes/Disk/sdk").file("/Volumes/Disk/sdk/x", 100 * MB);
    let r = f.find();
    assert!(r.notes.iter().any(|n| n.contains("/Volumes/Disk/sdk")), "{:?}", r.notes);
    assert!(r.seen < 10 * MB);
}

#[test]
fn versions_in_use_stay() {
    let f = Fake::new();
    for v in ["2.1.9", "2.1.10", "2.0.77"] {
        f.file(&format!("~/.local/share/claude/versions/{v}"), 25 * MB);
    }
    // The link leads to one that is not the newest.
    f.link("~/.local/bin/claude", "/Users/j/.local/share/claude/versions/2.0.77");
    let r = f.find();
    let i = get(&r, "oldversion|~/.local/share/claude/versions");
    assert_eq!(i.parts.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["2.1.9"]);
}

#[test]
fn installers_after_a_week() {
    let mut f = Fake::new();
    f.has("com.spotify.client", "Spotify").file("~/Downloads/Spotify-1.2.dmg", 55 * MB).file("~/Downloads/holiday.zip", 55 * MB).file("~/Downloads/rare tool.pkg", 25 * MB);
    assert!(none(&f.find(), "installers"));
    f.now += 9 * DAY;
    let r = f.find();
    let i = get(&r, "installers");
    assert_eq!(i.parts.iter().map(|p| (p.name.as_str(), p.note.as_str())).collect::<Vec<_>>(), [("Spotify-1.2.dmg", "Spotify is installed"), ("rare tool.pkg", "")]);
    assert!(!i.ticked);
}
