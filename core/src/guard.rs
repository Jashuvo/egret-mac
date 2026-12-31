//! The last word before anything goes. Whatever the search found and whatever was pressed, each place is looked
//! at once more here, and one doubt is enough to leave it.
use crate::disk::Kind;
use crate::place::{in_or_at, inside, last, tidy, up, Mac};
use crate::rules;
use std::os::unix::fs::MetadataExt;

/// What is going on in the Mac right now.
#[derive(Clone, Debug, Default)]
pub struct Now {
    /// Files that are open, and by which program.
    pub open: Vec<(String, String)>,
    /// Bundle ids of running apps.
    pub running: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum No {
    NotThere,
    /// Its name leads through a link to somewhere else.
    Link,
    /// It is no longer what was looked at.
    Changed,
    /// Egret never touches this.
    Protected,
    /// No rule allows erasing it.
    NoRule,
    OtherDisk,
    /// It is not the person's own.
    NotYours,
    InUse(String),
    /// git keeps it.
    InGit,
    InTrash,
    Odd,
}

impl No {
    pub fn words(&self) -> String {
        match self {
            No::NotThere => "it is no longer there".into(),
            No::Link => "it is only a link to another place".into(),
            No::Changed => "something else is there now than when I looked".into(),
            No::Protected => "I never touch this place".into(),
            No::NoRule => "I'm not certain that it can go".into(),
            No::OtherDisk => "another disk begins there".into(),
            No::NotYours => "it belongs to macOS or another user".into(),
            No::InUse(w) if w.is_empty() => "it is in use".into(),
            No::InUse(w) => format!("{w} is using it"),
            No::InGit => "it is part of a project's own history".into(),
            No::InTrash => "it is in the Trash already".into(),
            No::Odd => "its name can't be read".into(),
        }
    }
}

/// Folders that stay, whatever is in them. What lies above them stays too.
const STAY: &[&str] = &[
    "~", "~/Desktop", "~/Documents", "~/Downloads", "~/Movies", "~/Music", "~/Pictures", "~/Public", "~/Applications", "~/Library", "~/Library/Application Support", "~/Library/Caches", "~/Library/Containers", "~/Library/Group Containers", "~/Library/Logs", "~/Library/Preferences", "~/Library/LaunchAgents", "~/Library/Developer", "~/Library/Developer/Xcode", "~/Library/Developer/CoreSimulator", "~/Library/Developer/CoreSimulator/Devices", "~/Library/Fonts", "~/Library/Services", "~/Library/Saved Application State", "~/Library/HTTPStorages", "~/Library/WebKit", "~/Library/Application Scripts", "~/Library/Android", "~/Library/Android/sdk", "~/Library/Application Support/Google", "~/Library/Application Support/MobileSync", "~/Library/Application Support/MobileSync/Backup", "~/Library/Application Support/Steam", "~/.cache", "~/.config", "~/.local", "~/.local/share", "~/.local/bin", "~/.npm", "~/.gradle", "~/.gradle/caches", "~/.android", "~/.android/avd", "~/.cargo", "~/.rustup", "~/.docker", "~/.claude", "~/.codex", "~/.nvm", "/Applications", "/Library", "/Users", "/Users/Shared", "/System", "/private", "/private/var", "/private/var/folders", "/private/tmp", "/opt", "/opt/homebrew", "/usr", "/usr/local", "/Volumes",
];

/// Nothing in here is ever touched, and neither are the folders themselves.
const NEVER: &[&str] = &[
    "~/Library/Keychains", "~/Library/Mail", "~/Library/Messages", "~/Library/Calendars", "~/Library/Reminders", "~/Library/Accounts", "~/Library/Safari", "~/Library/Cookies", "~/Library/Preferences", "~/Library/Passes", "~/Library/IdentityServices", "~/Library/HomeKit", "~/Library/Health", "~/Library/Autosave Information", "~/Library/Mobile Documents", "~/Library/CloudStorage", "~/Library/Application Support/AddressBook", "~/Library/Application Support/com.apple.TCC", "~/Library/Application Support/CloudDocs", "~/Library/Application Support/FileProvider", "~/Library/Application Support/CallHistoryDB", "~/Library/Application Support/Knowledge", "~/Library/Group Containers/group.com.apple.notes", "~/Library/Metadata", "~/.ssh", "~/.gnupg", "~/.aws", "~/.kube", "~/.config", "~/.password-store", "~/.git", "~/Library/Application Support/1Password", "~/Library/Application Support/Bitwarden", "~/.claude/projects", "~/.codex/sessions", "/System", "/bin", "/sbin", "/usr/bin", "/usr/lib", "/usr/libexec", "/usr/sbin", "/usr/share", "/private/etc", "/private/var/db", "/private/var/root", "/private/var/vm", "/Library/Keychains", "/Library/Preferences", "/Library/Apple", "/Library/Extensions", "/Library/SystemExtensions", "/Library/LaunchDaemons", "/Library/LaunchAgents", "/Library/PrivilegedHelperTools", "/dev", "/.Spotlight-V100", "/.DocumentRevisions-V100", "/.fseventsd", "/.vol",
];

/// Libraries that look like one file. Neither they nor anything in them.
pub const LIBRARIES: &[&str] = &[".photoslibrary", ".photolibrary", ".aplibrary", ".musiclibrary", ".tvlibrary", ".fcpbundle", ".imovielibrary", ".theater", ".keychain-db", ".keychain", ".kdbx", ".1password", ".opvault"];

pub fn never(mac: &Mac, p: &str) -> bool {
    let low = p.to_lowercase();
    // A Mac treats capitals and small letters as the same, so this does too.
    if STAY.iter().any(|s| in_or_at(&mac.full(s).to_lowercase(), &low)) || NEVER.iter().any(|s| {
        let s = mac.full(s).to_lowercase();
        in_or_at(&low, &s) || in_or_at(&s, &low)
    }) {
        return true;
    }
    if low.split('/').any(|c| LIBRARIES.iter().any(|l| c.ends_with(l))) {
        return true;
    }
    // Apple's own apps keep their data in containers.
    for d in ["~/Library/Containers", "~/Library/Group Containers"] {
        let d = mac.full(d).to_lowercase();
        if inside(&low, &d) {
            let n = low[d.len() + 1..].split('/').next().unwrap_or("");
            if (n.starts_with("com.apple.") || n.contains(".com.apple.")) && !["com.apple.mediaanalysisd", "com.apple.photoanalysisd"].contains(&n) {
                return true;
            }
        }
    }
    // A drive itself, and other people's folders.
    let parts: Vec<&str> = low.split('/').filter(|c| !c.is_empty()).collect();
    let home = mac.home.to_lowercase();
    match parts.as_slice() {
        [] | [_] => true,
        ["volumes", _] => true,
        ["users", who, ..] => !in_or_at(&low, &home) && *who != "shared",
        // Apps are removed with their own uninstallers or in Finder.
        ["applications", ..] => true,
        _ => false,
    }
}

/// Where a program could lie in wait: something in a folder with its own history is the person's work.
pub fn in_history(p: &str) -> bool {
    p.split('/').any(|c| c == ".git")
}

/// What was seen when it was found.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seen {
    pub ino: u64,
    pub kind: Kind,
}

pub fn seen(mac: &Mac, p: &str) -> Option<Seen> {
    let m = mac.io(p).symlink_metadata().ok()?;
    let t = m.file_type();
    Some(Seen { ino: m.ino(), kind: if t.is_dir() { Kind::Dir } else if t.is_symlink() { Kind::Link } else if t.is_file() { Kind::File } else { Kind::Other } })
}

/// Whether this is where an app of the person's own lies: in a folder for apps, itself in no other app.
pub fn app_place(mac: &Mac, p: &str) -> bool {
    let low = p.to_lowercase();
    let dir = up(&low).to_string();
    if !low.ends_with(".app") || last(&low).len() < 5 || dir.split('/').any(|c| c.ends_with(".app")) {
        return false;
    }
    let drive = dir.strip_prefix("/volumes/").is_some_and(|r| !r.is_empty() && (!r.contains('/') || r.split('/').nth(1) == Some("applications")));
    in_or_at(&dir, "/applications") || in_or_at(&dir, &mac.full("~/Applications").to_lowercase()) || drive
}

/// Goes over everything that could be wrong with taking an app away.
pub fn check_app(mac: &Mac, p: &str, was: Option<Seen>, now: &Now, id: &str) -> Result<u64, No> {
    if !p.starts_with('/') || tidy(p) != p || p.contains('\0') {
        return Err(No::Odd);
    }
    if id.is_empty() || id.to_lowercase().starts_with("com.apple.") || id.eq_ignore_ascii_case("app.egret.personal") || !app_place(mac, p) || !mac.exists(&crate::place::join(p, "Contents/Info.plist")) {
        return Err(No::Protected);
    }
    sound(mac, p, was, now, id)
}

/// The same for one conversation with an AI agent. The folders they lie in are closed to everything else.
pub fn check_talk(mac: &Mac, p: &str, was: Option<Seen>, now: &Now) -> Result<u64, No> {
    if !p.starts_with('/') || tidy(p) != p || p.contains('\0') {
        return Err(No::Odd);
    }
    if !crate::talks::is_bit(mac, p) {
        return Err(No::Protected);
    }
    sound(mac, p, was, now, "")
}

/// Goes over everything that could be wrong with taking this away.
pub fn check(mac: &Mac, p: &str, was: Option<Seen>, now: &Now, owner: &str) -> Result<u64, No> {
    if !p.starts_with('/') || tidy(p) != p || p.contains('\0') {
        return Err(No::Odd);
    }
    if never(mac, p) {
        return Err(No::Protected);
    }
    sound(mac, p, was, now, owner)
}

pub fn sound(mac: &Mac, p: &str, was: Option<Seen>, now: &Now, owner: &str) -> Result<u64, No> {
    // No part of the way may be a link: what lies behind one is somewhere else.
    let mut at = up(p).to_string();
    while at.len() > 1 {
        match mac.io(&at).symlink_metadata() {
            Ok(m) if m.file_type().is_symlink() => return Err(No::Link),
            Ok(m) if m.is_dir() => {}
            _ => return Err(No::NotThere),
        }
        at = up(&at).into();
    }
    let m = mac.io(p).symlink_metadata().map_err(|_| No::NotThere)?;
    if m.file_type().is_symlink() {
        return Err(No::Link);
    }
    if !m.is_dir() && !m.is_file() {
        return Err(No::Protected);
    }
    if was.is_some_and(|w| Some(w) != seen(mac, p)) {
        return Err(No::Changed);
    }
    if m.is_dir() && mac.io(up(p)).metadata().map_or(true, |u| u.dev() != m.dev()) {
        return Err(No::OtherDisk);
    }
    if m.uid() != mac.uid {
        return Err(No::NotYours);
    }
    if !owner.is_empty() && now.running.iter().any(|r| r.eq_ignore_ascii_case(owner)) {
        return Err(No::InUse(String::new()));
    }
    if let Some((_, by)) = now.open.iter().find(|(f, _)| in_or_at(f, p)) {
        return Err(No::InUse(by.clone()));
    }
    Ok(m.dev())
}

/// Whether this one may be erased for good, on the strength of the rule it was found by.
pub fn may_erase(mac: &Mac, rule: &str, p: &str) -> Result<(), No> {
    let r = match rule {
        "project" => {
            // A made folder, or one of the parts of it that can go.
            let made = |project: &str, name: &str| crate::projects::parts(mac, project, name).iter().any(|x| x == p);
            let mut at = p.to_string();
            let mut ok = false;
            for _ in 0..4 {
                let (d, n) = (up(&at).to_string(), last(&at).to_string());
                let mut here = vec![];
                if crate::disk::list(&mac.io(&d), &mut here).is_ok() && crate::projects::spot(&d, &here).is_some_and(|s| s.made.iter().any(|m| *m == n)) && made(&d, &n) {
                    ok = true;
                    break;
                }
                at = d;
            }
            if !ok {
                return Err(No::NoRule);
            }
            return match crate::projects::in_git(mac, p) {
                crate::projects::Kept::No => Ok(()),
                _ => Err(No::InGit),
            };
        }
        "avd-state" => crate::place::path_fits(&mac.full("~/.android/avd/*.avd/snapshots/*"), p),
        "oldversion" => crate::find::OLD_VERSIONS.iter().any(|o| crate::place::path_fits(&mac.full(&format!("{}/*", o.at)), p) && !crate::find::in_use_version(mac, p)),
        r => rules::may_erase(mac, r, p),
    };
    if !r {
        return Err(No::NoRule);
    }
    if in_history(p) && !rules::by_id(rule).is_some_and(|r| r.has(rules::GIT)) {
        return Err(No::InGit);
    }
    Ok(())
}

/// Whether it lies in the Trash, or is it.
pub fn in_trash(mac: &Mac, p: &str) -> bool {
    in_or_at(p, &mac.full("~/.Trash")) || p.starts_with("/Volumes/") && p.split('/').nth(3) == Some(".Trashes")
}

/// Whether the person may move this to the Trash from a list. What Egret never touches has no button.
pub fn may_go(mac: &Mac, p: &str) -> bool {
    check(mac, p, None, &Now::default(), "").is_ok() && !in_history(p) && !in_trash(mac, p)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn where_apps_lie() {
        let m = Mac { root: "/".into(), home: "/Users/j".into(), uid: 501 };
        for p in ["/Applications/Figma.app", "/Applications/Tools/X.app", "/Users/j/Applications/X.app", "/Volumes/Disk/X.app", "/Volumes/Disk/Applications/X.app"] {
            assert!(app_place(&m, p), "{p}");
        }
        for p in ["/Applications", "/Applications/.app", "/Applications/Figma", "/System/Applications/Mail.app", "/Applications/Figma.app/Contents/Helpers/Y.app", "/Users/j/code/X.app", "/Users/k/Applications/X.app", "/Volumes/Disk/code/X.app", "/Volumes/X.app", "/X.app"] {
            assert!(!app_place(&m, p), "{p}");
        }
    }
    #[test]
    fn places_nobody_may_touch() {
        let m = Mac { root: "/".into(), home: "/Users/j".into(), uid: 501 };
        for p in ["/", "/Users", "/Users/j", "/Users/j/Library", "/Users/j/library/keychains", "/Users/j/Library/Keychains/login.keychain-db", "/Users/j/Documents", "/Users/j/DOCUMENTS", "/Users/j/Pictures/Photos Library.photoslibrary", "/Users/j/Pictures/Photos Library.photoslibrary/originals/1/a.heic", "/System/Library", "/Applications/Docker.app", "/Users/k/Movies/x.mp4", "/Volumes/Disk", "/Volumes", "/Users/j/.ssh/id_ed25519", "/Users/j/Library/Containers/com.apple.Notes/Data", "/Users/j/Library/Group Containers/group.com.apple.notes/x", "/Users/j/Library/Mobile Documents/com~apple~CloudDocs/a.mov", "/private/var/db/x", "/Users/j/Library/Application Support"] {
            assert!(never(&m, p), "{p}");
        }
        for p in ["/Users/j/Documents/big.mp4", "/Users/j/Library/Caches/x", "/Volumes/Disk/old/video.mov", "/Users/j/.android/avd/Pixel.avd", "/Users/Shared/game", "/Users/j/Library/Application Support/Figma", "/Users/j/Library/Containers/com.apple.mediaanalysisd/Data/Library/Caches", "/private/var/folders/ab/cd/C/com.foo"] {
            assert!(!never(&m, p), "{p}");
        }
    }
}
