//! Which app a folder belongs to, and whether that app is still there. Being wrong about this is how cleaners
//! destroy things, so "gone" needs proof, and the reasons are kept to be shown.
use crate::fmt::pretty;
use crate::place::{inside, Mac};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct App {
    pub id: String,
    pub name: String,
    pub path: String,
    /// Ids of helpers and extensions inside it.
    pub parts: Vec<String>,
    /// The name of its program file, and any other name it goes by.
    pub also: Vec<String>,
    pub used: Option<i64>,
    /// Who signed it, as in "UBF8T346G9".
    pub team: String,
}

#[derive(Clone, Debug, Default)]
pub struct Apps {
    pub all: Vec<App>,
    /// Ids of the programs running now.
    pub running: Vec<String>,
    /// Names of command line programs found in the usual places, small letters.
    pub commands: Vec<String>,
    /// Whether every place was looked through. With a drive unplugged, "gone" is only a guess.
    pub sure: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Here {
    Yes,
    /// Nothing of it was found.
    No,
    /// There are signs both ways.
    Unsure(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Owner {
    pub name: String,
    /// Bundle id where one is known, else empty.
    pub id: String,
    pub here: Here,
}

/// Folder names that are not the app's own name, with the app they belong to.
const ALIASES: &[(&str, &str, &str)] = &[
    ("Code", "com.microsoft.VSCode", "Visual Studio Code"),
    ("Code - Insiders", "com.microsoft.VSCodeInsiders", "Visual Studio Code Insiders"),
    ("BraveSoftware", "com.brave.Browser", "Brave"),
    ("Mozilla", "org.mozilla.firefox", "Firefox"),
    ("Firefox", "org.mozilla.firefox", "Firefox"),
    ("obs-studio", "com.obsproject.obs-studio", "OBS"),
    ("Docker Desktop", "com.docker.docker", "Docker"),
    ("com.docker.install", "com.docker.docker", "Docker"),
    ("Microsoft Edge", "com.microsoft.edgemac", "Microsoft Edge"),
    ("Claude", "com.anthropic.claudefordesktop", "Claude"),
    ("Codex", "com.openai.codex", "Codex"),
    ("Cursor", "com.todesktop.230313mzl4w4u92", "Cursor"),
    ("GitHub Desktop", "com.github.GitHubClient", "GitHub Desktop"),
    ("Arc", "company.thebrowser.Browser", "Arc"),
    ("Slack", "com.tinyspeck.slackmacgap", "Slack"),
    ("discord", "com.hnc.Discord", "Discord"),
    ("zoom.us", "us.zoom.xos", "Zoom"),
    ("Spotify", "com.spotify.client", "Spotify"),
    ("Notion", "notion.id", "Notion"),
    ("Figma", "com.figma.Desktop", "Figma"),
    ("Blender", "org.blenderfoundation.blender", "Blender"),
    ("Godot", "org.godotengine.godot", "Godot"),
    ("CrossOver", "com.codeweavers.CrossOver", "CrossOver"),
    ("Telegram Desktop", "com.tdesktop.Telegram", "Telegram"),
    ("Steam", "com.valvesoftware.steam", "Steam"),
    ("Postman", "com.postmanlabs.mac", "Postman"),
    ("LM Studio", "ai.elementlabs.lmstudio", "LM Studio"),
    ("balenaEtcher", "io.balena.etcher", "balenaEtcher"),
    ("BetterDisplay", "pro.betterdisplay.BetterDisplay", "BetterDisplay"),
    ("Chromium", "org.chromium.Chromium", "Chromium"),
    ("Final Cut Pro", "com.apple.FinalCut", "Final Cut Pro"),
    ("Firefox Developer Edition", "org.mozilla.firefoxdeveloperedition", "Firefox Developer Edition"),
    ("minecraft", "com.mojang.minecraftlauncher", "Minecraft"),
    ("Epic", "com.epicgames.EpicGamesLauncher", "Epic Games"),
    ("stremio-server", "com.stremio.service", "Stremio"),
    ("WhatsApp", "net.whatsapp.WhatsApp", "WhatsApp"),
    ("Mythic", "xyz.blackxfiied.Mythic", "Mythic"),
    ("Antigravity", "com.google.antigravity", "Antigravity"),
    ("Logi", "com.logi.optionsplus", "Logi Options+"),
    ("LogiOptionsPlus", "com.logi.optionsplus", "Logi Options+"),
    ("Telegram", "ru.keepcoder.Telegram", "Telegram"),
    ("Signal", "org.whispersystems.signal-desktop", "Signal"),
    ("Linear", "com.linear", "Linear"),
    ("Obsidian", "md.obsidian", "Obsidian"),
    ("Raycast", "com.raycast.macos", "Raycast"),
    ("1Password", "com.1password.1password", "1Password"),
    ("VLC", "org.videolan.vlc", "VLC"),
    ("IINA", "com.colliderli.iina", "IINA"),
    ("HandBrake", "fr.handbrake.HandBrake", "HandBrake"),
    ("Discord", "com.hnc.Discord", "Discord"),
    ("ChatGPT", "com.openai.chat", "ChatGPT"),
    ("Warp", "dev.warp.Warp-Stable", "Warp"),
    ("Zed", "dev.zed.Zed", "Zed"),
    ("Windsurf", "com.exafunction.windsurf", "Windsurf"),
    ("Xcode", "com.apple.dt.Xcode", "Xcode"),
    ("Android Studio", "com.google.android.studio", "Android Studio"),
];

/// Folders of macOS or shared by several makers' apps, which never count as left behind.
const NOBODYS: &[&str] = &[
    "AddressBook", "Animoji", "App Store", "AppleMediaServices", "BluetoothUserDaemon", "CallHistoryDB", "CallHistoryTransactions", "Caches", "CloudDocs", "ConfigurationProfiles", "contactsd", "ControlCenter", "CoreParsec", "CrashReporter", "default.store", "DifferentialPrivacy", "discoverd", "DiskImages", "Dock", "FaceTime", "FamilyCircle", "familycircled", "FileProvider", "GameKit", "homeenergyd", "iCloud", "icdd", "identityservicesd", "Instruments", "iTunes", "Knowledge", "locationaccessstored", "MediaAnalysis", "MobileSync", "networkserviceproxy", "Network", "NotificationCenter", "PassKit", "PrivateFiles", "ProApps", "Quick Look", "QuickLook", "ScreenTimeAgent", "Siri", "SyncServices", "System Preferences", "TCC", "tipsd", "transparencyd", "Translation", "videosubscriptionsd", "Safari", "Mail", "Messages", "Photos", "Music", "Notes", "Reminders", "Calendar", "stickersd", "dmd", "Automator", "Preview", "TextEdit", "Finder", "Shortcuts", "GarageBand", "Logic", "Apple", "Adobe", "Google", "Microsoft", "JetBrains", "Sentry", "SentryCrash", "Crashlytics", "com.crashlytics", "io.sentry", "Sparkle", "org.sparkle-project.Sparkle", "Java", "Oracle", "ms-playwright", "virtualenv", "pip", "node", "npm", "Homebrew", "go-build", "yarn", "typescript", "python", "Script Editor", "AMPLibraryAgent", "GeoServices", "PassKitCore", "Desktop Pictures", "com.apple.TCC", "Steinberg", "Native Instruments", "Avid",
];

/// The name with everything taken out that makers write one way in one place and another way elsewhere.
pub fn plain(n: &str) -> String {
    let mut s: String = n.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
    for end in ["desktop", "app", "ide", "mac", "client", "electron", "updater", "launcher", "helper", "shipit"] {
        if let Some(x) = s.strip_suffix(end).filter(|x| x.len() > 2) {
            s = x.into();
            break;
        }
    }
    s
}

/// The name people know an app by, from its id: Slack's is "com.tinyspeck.slackmacgap".
fn called(id: &str) -> Option<&'static str> {
    let l = id.to_lowercase();
    ALIASES.iter().filter(|a| a.1.contains('.')).find(|a| {
        let own = a.1.to_lowercase();
        l == own || l.strip_prefix(&own).is_some_and(|r| r.starts_with(['.', '-']))
    }).map(|a| a.2)
}

fn looks_like_id(n: &str) -> bool {
    n.split('.').count() >= 3 && n.split('.').all(|p| !p.is_empty()) && !n.contains(' ')
}

impl Apps {
    pub fn by_id(&self, id: &str) -> Option<&App> {
        let id = id.to_lowercase();
        self.all.iter().find(|a| a.id.to_lowercase() == id)
    }
    /// An app this id belongs to: its own, a helper's or an extension's, or one that begins the same way.
    fn holds(&self, id: &str) -> Option<&App> {
        self.by_id(id).or_else(|| {
            let l = id.to_lowercase();
            self.all.iter().find(|a| {
                let own = a.id.to_lowercase();
                a.parts.iter().any(|p| p.to_lowercase() == l) || (own.split('.').count() >= 3 && l.strip_prefix(&own).is_some_and(|r| r.starts_with(['.', '-'])))
            })
        })
    }
    fn by_name(&self, n: &str) -> Option<&App> {
        let p = plain(n);
        if p.is_empty() {
            return None;
        }
        self.all.iter().find(|a| plain(&a.name) == p || a.also.iter().any(|x| plain(x) == p) || a.id.split('.').next_back().is_some_and(|x| plain(x) == p))
    }
    /// Someone else's app by the same maker.
    fn maker(&self, id: &str) -> Option<&App> {
        let own = |i: &str| -> Option<String> {
            let v: Vec<&str> = i.split('.').collect();
            (v.len() >= 3 && !["github", "gitlab", "electron", "apple"].contains(&v[1])).then(|| format!("{}.{}.", v[0], v[1]).to_lowercase())
        };
        let m = own(id)?;
        self.all.iter().find(|a| a.id.to_lowercase().starts_with(&m))
    }
    pub fn runs(&self, id: &str) -> bool {
        let id = id.to_lowercase();
        !id.is_empty() && self.running.iter().any(|r| r.to_lowercase() == id)
    }
    pub fn command(&self, n: &str) -> bool {
        let n = n.to_lowercase();
        let short = n.trim_end_matches("cli").trim_end_matches(['-', '_', ' ']).to_string();
        self.commands.iter().any(|c| *c == n || (!short.is_empty() && *c == short))
    }

    /// Whose folder this is, going by the name it has in the Library.
    pub fn owner(&self, folder: &str) -> Owner {
        if let Some((_, id, name)) = ALIASES.iter().find(|a| a.0.eq_ignore_ascii_case(folder)) {
            return match self.holds(id).or_else(|| self.by_name(name)).or_else(|| self.by_name(folder)) {
                Some(a) => Owner { name: a.name.clone(), id: a.id.clone(), here: Here::Yes },
                None if self.command(folder) => Owner { name: name.to_string(), id: String::new(), here: Here::Yes },
                None => Owner { name: name.to_string(), id: id.to_string(), here: self.gone() },
            };
        }
        // Folders shared between apps carry the maker's mark in front: "UBF8T346G9.com.x", "group.com.x".
        let (mut id, mut team) = (folder, "");
        if let Some((a, b)) = folder.split_once('.') {
            if a.len() == 10 && a.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()) {
                (team, id) = (a, b);
            }
        }
        let group = id.strip_prefix("group.");
        let id = group.unwrap_or(id);
        if id.starts_with("com.apple.") || id == "com.apple" {
            return Owner { name: "macOS".into(), id: id.into(), here: Here::Yes };
        }
        if NOBODYS.iter().any(|n| n.eq_ignore_ascii_case(folder)) {
            return Owner { name: pretty(folder), id: String::new(), here: Here::Yes };
        }
        // An app's leftovers can carry a longer name: "com.x.app.ShipIt", "com.x.app.savedState".
        let cut = [".ShipIt", ".savedState", ".binarycookies", ".plist", ".helper", ".Helper"].iter().find_map(|e| id.strip_suffix(e)).unwrap_or(id);
        if let Some(a) = self.holds(cut).or_else(|| self.by_name(cut)) {
            return Owner { name: a.name.clone(), id: a.id.clone(), here: Here::Yes };
        }
        if !team.is_empty() {
            if let Some(a) = self.all.iter().find(|a| a.team == team) {
                return Owner { name: a.name.clone(), id: a.id.clone(), here: Here::Yes };
            }
            if self.all.iter().all(|a| a.team.is_empty()) {
                return Owner { name: pretty(cut), id: String::new(), here: Here::Unsure("I could not tell who made it".into()) };
            }
        }
        if self.command(folder) || self.command(&plain(folder)) {
            return Owner { name: pretty(folder), id: String::new(), here: Here::Yes };
        }
        let name = called(cut).map_or_else(|| pretty(cut), String::from);
        if let Some(a) = self.maker(cut) {
            return Owner { name, id: cut.into(), here: Here::Unsure(format!("{} is by the same maker and still here", a.name)) };
        }
        let words = plain(cut);
        if let Some(a) = self.all.iter().find(|a| {
            let p = plain(&a.name);
            p.len() > 3 && words.len() > 3 && (p.starts_with(&words) || words.starts_with(&p))
        }) {
            return Owner { name, id: if looks_like_id(cut) { cut.into() } else { String::new() }, here: Here::Unsure(format!("{} has nearly the same name and is still here", a.name)) };
        }
        if !looks_like_id(cut) && !folder.contains(' ') && folder.chars().all(|c| c.is_lowercase() || c == '-' || c == '_' || c.is_ascii_digit()) {
            // Small letters only: a command line tool or a part of some other program just as well.
            return Owner { name, id: String::new(), here: Here::Unsure("it could belong to a command line tool or be part of another app".into()) };
        }
        Owner { name, id: if looks_like_id(cut) { cut.into() } else { String::new() }, here: self.gone() }
    }

    fn gone(&self) -> Here {
        if self.sure { Here::No } else { Here::Unsure("a drive with apps on it may be unplugged".into()) }
    }

    /// The app a place lies in, for things inside an app itself.
    pub fn around(&self, p: &str) -> Option<&App> {
        self.all.iter().find(|a| p == a.path || inside(p, &a.path))
    }
}

/// Programs for the command line, by the names in the usual folders.
pub fn commands(mac: &Mac) -> Vec<String> {
    let mut v = vec![];
    for d in ["/opt/homebrew/bin", "/opt/homebrew/opt", "/opt/homebrew/Caskroom", "/usr/local/bin", "/usr/local/opt", "~/.local/bin", "~/bin", "~/.cargo/bin", "~/.bun/bin", "~/.deno/bin", "~/go/bin", "~/.npm-global/bin", "~/Library/pnpm", "~/.volta/bin", "~/.local/share/uv/tools", "~/.local/pipx/venvs"] {
        v.extend(mac.names(&mac.full(d)).into_iter().map(|n| n.to_lowercase()));
    }
    let nvm = mac.full("~/.nvm/versions/node");
    for n in mac.names(&nvm) {
        v.extend(mac.names(&format!("{nvm}/{n}/bin")).into_iter().map(|n| n.to_lowercase()));
    }
    v.sort();
    v.dedup();
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    fn app(id: &str, name: &str) -> App {
        App { id: id.into(), name: name.into(), path: format!("/Applications/{name}.app"), ..App::default() }
    }
    fn some() -> Apps {
        let mut zoom = app("us.zoom.xos", "zoom.us");
        zoom.team = "BJ4HAAB9B3".into();
        let mut chrome = app("com.google.Chrome", "Google Chrome");
        chrome.parts = vec!["com.google.Chrome.helper".into()];
        Apps { all: vec![zoom, chrome, app("com.brave.Browser", "Brave Browser"), app("ai.moonshot.kimi", "Kimi"), app("com.microsoft.VSCode", "Visual Studio Code"), app("com.anthropic.claudefordesktop", "Claude"), app("com.getmagpie.App", "Magpie")], running: vec![], commands: vec!["gk".into(), "gitkraken".into(), "ollama".into()], sure: true }
    }
    #[test]
    fn those_still_here() {
        let a = some();
        for f in ["Code", "BraveSoftware", "Claude", "kimi-desktop", "Kimi", "com.google.Chrome.helper", "com.google.Chrome.helper.plugin", "BJ4HAAB9B3.anything", "group.us.zoom.xos", "zoom.us", "com.apple.Safari", "GitKrakenCLI", "com.anthropic.claudefordesktop.ShipIt", "AddressBook", "Google"] {
            assert_eq!(a.owner(f).here, Here::Yes, "{f}");
        }
        assert_eq!(a.owner("Code").name, "Visual Studio Code");
    }
    #[test]
    fn those_gone() {
        let a = some();
        for (f, n) in [("Figma", "Figma"), ("balenaEtcher", "balenaEtcher"), ("obs-studio", "OBS"), ("iCareFone Transfer", "iCareFone Transfer"), ("com.foo.widgetmaker", "Widgetmaker"), ("Antigravity IDE", "Antigravity IDE")] {
            let o = a.owner(f);
            assert_eq!((o.here, o.name.as_str()), (Here::No, n), "{f}");
        }
    }
    #[test]
    fn those_one_can_not_tell() {
        let a = some();
        // Another app of the same maker, a nearly equal name, and what looks like a tool's folder.
        for f in ["com.google.drivefs", "Magpiee", "some-tool"] {
            assert!(matches!(a.owner(f).here, Here::Unsure(_)), "{f}: {:?}", a.owner(f));
        }
        // With a drive unplugged nothing counts as gone.
        let b = Apps { sure: false, ..some() };
        assert!(matches!(b.owner("Figma").here, Here::Unsure(_)));
    }
}
