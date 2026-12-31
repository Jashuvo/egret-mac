//! Finds software projects and, in them, the folders that tools fill by themselves and can fill again. A folder
//! that merely has such a name is not enough: it has to lie in the right kind of project and hold the tool's
//! own traces, and it must not be part of what the person keeps in git.
use crate::disk::{Entry, Kind};
use crate::place::{in_or_at, join, last, up, Mac};
use std::io::Read;

#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub path: String,
    pub kind: Sort,
    /// Folders there that tools make.
    pub made: Vec<&'static str>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Sort {
    Web,
    Gradle,
    Rust,
    Flutter,
    Pods,
    Swift,
    Unity,
    Unreal,
    Godot,
    Python,
    Maven,
}

/// Every name a made folder can have.
pub const MADE: &[&str] = &["node_modules", ".next", ".nuxt", ".turbo", ".parcel-cache", ".svelte-kit", ".angular", ".expo", ".vite", "build", ".dart_tool", ".gradle", ".cxx", ".kotlin", "target", "Pods", ".build", "DerivedData", "Library", "Temp", "obj", "Intermediate", "DerivedDataCache", ".godot", ".import", ".venv", "venv", ".tox"];

impl Sort {
    pub const ALL: [Sort; 11] = [Sort::Web, Sort::Gradle, Sort::Rust, Sort::Flutter, Sort::Pods, Sort::Swift, Sort::Unity, Sort::Unreal, Sort::Godot, Sort::Python, Sort::Maven];
    pub fn name(self) -> &'static str {
        match self {
            Sort::Web => "web project",
            Sort::Gradle => "Android project",
            Sort::Rust => "Rust project",
            Sort::Flutter => "Flutter project",
            Sort::Pods | Sort::Swift => "Xcode project",
            Sort::Unity => "Unity game",
            Sort::Unreal => "Unreal game",
            Sort::Godot => "Godot game",
            Sort::Python => "Python project",
            Sort::Maven => "Java project",
        }
    }
    /// How it comes back.
    pub fn again(self) -> &'static str {
        match self {
            Sort::Web => "It comes back with npm install (or yarn, pnpm, bun) and the next build. That downloads the packages again.",
            Sort::Gradle => "Android Studio makes it again at the next build. The first one takes longer.",
            Sort::Rust => "cargo build makes it again. The first build takes longer.",
            Sort::Flutter => "flutter pub get and the next build make it again.",
            Sort::Pods => "pod install downloads it again.",
            Sort::Swift => "Xcode makes it again at the next build.",
            Sort::Unity => "Unity makes it again when you open the game. A big game can take a while.",
            Sort::Unreal => "Unreal makes it again when you open the game. A big game can take a while.",
            Sort::Godot => "Godot makes it again when you open the game.",
            Sort::Python => "Make it again from the project's requirements. Packages you added by hand and never wrote down are lost.",
            Sort::Maven => "The next build makes it again.",
        }
    }
}

const WEB: &[&str] = &["node_modules", ".next", ".nuxt", ".turbo", ".parcel-cache", ".svelte-kit", ".angular", ".expo", ".vite"];

pub fn spot(path: &str, e: &[Entry]) -> Option<Spot> {
    // Cheap first: most folders have no project file.
    let file = |n: &str| e.iter().any(|x| x.kind == Kind::File && x.name == n);
    let ends = |s: &str| e.iter().any(|x| x.name.ends_with(s));
    let dir = |n: &str| e.iter().any(|x| x.kind == Kind::Dir && x.name == n);
    let mut kinds: Vec<(Sort, &[&'static str])> = vec![];
    if file("package.json") {
        kinds.push((Sort::Web, WEB));
    }
    if file("pubspec.yaml") {
        kinds.push((Sort::Flutter, &["build", ".dart_tool"]));
    } else if file("build.gradle") || file("build.gradle.kts") || file("settings.gradle") || file("settings.gradle.kts") {
        kinds.push((Sort::Gradle, &["build", ".gradle", ".cxx", ".kotlin"]));
    }
    if file("Cargo.toml") {
        kinds.push((Sort::Rust, &["target"]));
    }
    if file("pom.xml") {
        kinds.push((Sort::Maven, &["target"]));
    }
    if file("Podfile") {
        kinds.push((Sort::Pods, &["Pods"]));
    }
    if file("Package.swift") || ends(".xcodeproj") {
        kinds.push((Sort::Swift, &[".build", "DerivedData"]));
    }
    if dir("Assets") && dir("ProjectSettings") {
        kinds.push((Sort::Unity, &["Library", "Temp", "obj"]));
    }
    if ends(".uproject") {
        kinds.push((Sort::Unreal, &["Intermediate", "DerivedDataCache"]));
    }
    if file("project.godot") {
        kinds.push((Sort::Godot, &[".godot", ".import"]));
    }
    if file("pyproject.toml") || file("requirements.txt") || file("setup.py") {
        kinds.push((Sort::Python, &[".venv", "venv", ".tox"]));
    }
    let (kind, _) = *kinds.first()?;
    let made: Vec<&'static str> = kinds.iter().flat_map(|k| k.1).copied().filter(|n| dir(n)).collect();
    (!made.is_empty()).then(|| Spot { path: path.into(), kind, made })
}

/// Which parts of a made folder can go, once its own traces show that a tool filled it. Built apps are kept.
/// Empty when that is not certain.
pub fn parts(mac: &Mac, project: &str, name: &str) -> Vec<String> {
    let d = join(project, name);
    let inside = mac.names(&d);
    let has = |n: &str| inside.iter().any(|x| x == n);
    let any = |l: &[&str]| l.iter().any(|n| has(n));
    let whole = |ok: bool| if ok { vec![d.clone()] } else { vec![] };
    match name {
        "node_modules" => whole(any(&[".package-lock.json", ".yarn-integrity", ".modules.yaml", ".bin", ".yarn-state.yml", ".cache"]) || inside.iter().filter(|n| mac.exists(&format!("{d}/{n}/package.json"))).count() > 2),
        ".next" | ".nuxt" | ".turbo" | ".parcel-cache" | ".svelte-kit" | ".angular" | ".vite" => whole(!inside.is_empty()),
        // .expo holds a little of the person's own set-up; only its caches go.
        ".expo" => inside.iter().filter(|n| ["web", "cache", "types"].contains(&n.as_str())).map(|n| join(&d, n)).collect(),
        "build" => inside.iter().filter(|n| ["intermediates", "tmp", "generated", "kotlin", "classes", "reports", "test-results", ".transforms", "kspCaches", "kotlinToolingMetadata"].contains(&n.as_str()) || (mac.exists(&join(project, "pubspec.yaml")) && n.as_str() != "app" && n.len() == 32)).map(|n| join(&d, n)).chain(flutter(mac, &d)).collect(),
        ".gradle" => whole(inside.iter().any(|n| n.ends_with(".lock") || n == "buildOutputCleanup" || n == "vcs-1" || n.starts_with(|c: char| c.is_ascii_digit()))),
        ".cxx" | ".kotlin" | ".dart_tool" => whole(!inside.is_empty()),
        "target" => whole(any(&["CACHEDIR.TAG", ".rustc_info.json", "maven-status"])),
        "Pods" => whole(has("Manifest.lock")),
        ".build" => whole(any(&["checkouts", "repositories", "workspace-state.json", "debug", "release", "artifacts"])),
        "DerivedData" => whole(inside.iter().any(|n| mac.exists(&format!("{d}/{n}/info.plist")) || n == "ModuleCache.noindex")),
        "Library" => whole(any(&["ArtifactDB", "ScriptAssemblies", "PackageCache", "SourceAssetDB", "metadata"])),
        "Temp" | "obj" => whole(!inside.is_empty() && mac.exists(&join(project, "Library/ScriptAssemblies"))),
        "Intermediate" | "DerivedDataCache" => whole(!inside.is_empty()),
        ".godot" | ".import" => whole(any(&["imported", "editor", "uid_cache.bin"]) || inside.iter().any(|n| n.ends_with(".md5"))),
        ".venv" | "venv" => whole(has("pyvenv.cfg")),
        ".tox" => whole(!inside.is_empty()),
        _ => vec![],
    }
}

/// A Flutter app's own build folder has the Android parts one level deeper.
fn flutter(mac: &Mac, build: &str) -> Vec<String> {
    let app = join(build, "app");
    ["intermediates", "tmp", "generated", "kotlin"].iter().map(|n| join(&app, n)).filter(|p| mac.exists(p)).collect()
}

/// The folder that holds the project's history, going up from it.
pub fn repo(mac: &Mac, p: &str) -> Option<String> {
    let mut at = p.to_string();
    while at.len() > 1 && in_or_at(&at, "/") {
        if mac.exists(&join(&at, ".git")) {
            return Some(at);
        }
        if at == mac.home {
            return None;
        }
        at = up(&at).into();
    }
    None
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kept {
    /// Some of it is in git, so it is the person's.
    Yes,
    No,
    /// There is a history, but Egret can't read it.
    Unsure,
}

/// Whether git keeps anything of this folder.
pub fn in_git(mac: &Mac, p: &str) -> Kept {
    let Some(r) = repo(mac, up(p)) else { return Kept::No };
    let mut git = join(&r, ".git");
    if let Some(t) = mac.read(&git, 4096) {
        // A worktree or submodule: a small file that says where the history is.
        let Some(to) = t.trim().strip_prefix("gitdir:") else { return Kept::Unsure };
        let to = to.trim();
        git = crate::place::tidy(&if to.starts_with('/') { to.to_string() } else { join(&r, to) });
    }
    let Ok(f) = std::fs::File::open(mac.io(&join(&git, "index"))) else {
        return if mac.exists(&join(&git, "HEAD")) { Kept::No } else { Kept::Unsure };
    };
    let mut b = vec![];
    const MOST: u64 = 200 << 20;
    if f.take(MOST).read_to_end(&mut b).is_err() || b.len() as u64 == MOST || b.len() < 12 || &b[..4] != b"DIRC" {
        return Kept::Unsure;
    }
    // From version 4 on, names are shortened and can't be searched for.
    if u32::from_be_bytes([b[4], b[5], b[6], b[7]]) > 3 {
        return Kept::Unsure;
    }
    let want = format!("{}/", p[r.len()..].trim_start_matches('/'));
    if finds(&b, want.as_bytes()) { Kept::Yes } else { Kept::No }
}

fn finds(hay: &[u8], what: &[u8]) -> bool {
    !what.is_empty() && hay.windows(what.len()).any(|w| w == what)
}

/// The project a spot belongs to: a module of an Android app belongs to the app.
pub fn root<'a>(all: &'a [Spot], s: &'a Spot) -> &'a str {
    all.iter().filter(|o| o.kind == s.kind && in_or_at(&s.path, &o.path)).map(|o| o.path.as_str()).min_by_key(|p| p.len()).unwrap_or(&s.path)
}

pub fn title(path: &str) -> String {
    let n = last(path);
    // "android" inside a larger project says little.
    if ["android", "app", "web", "frontend", "client", "server", "ios"].contains(&n) { format!("{} ({n})", last(up(path))) } else { n.into() }
}
