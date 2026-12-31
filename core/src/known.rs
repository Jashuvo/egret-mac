//! Large places nothing is cleared in, but which should be called by their name. Learned from real Macs.
use crate::rules::Cat;

pub struct Known {
    /// Where it is. A star in the last place makes a line for each.
    pub at: &'static [&'static str],
    /// `{}` stands for the name of the last place.
    pub title: &'static str,
    pub what: &'static str,
    pub who: (&'static str, &'static str),
    pub cat: Cat,
    /// What the person can do about it.
    pub hint: &'static str,
}

const fn k(at: &'static [&'static str], who: (&'static str, &'static str), cat: Cat, title: &'static str, what: &'static str, hint: &'static str) -> Known {
    Known { at, title, what, who, cat, hint }
}

const LEFT: &str = "macOS looks after it by itself.";
const CODE: (&str, &str) = ("com.microsoft.VSCode", "Visual Studio Code");
const GRAVITY: (&str, &str) = ("com.google.antigravity", "Antigravity");

/// The first that fits a place has it, so what lies deeper stands first.
pub static KNOWN: &[Known] = &[
    // ---- developer tools ----------------------------------------------------------------------------------------
    k(&["/Library/Developer/CoreSimulator/Caches/dyld"], ("com.apple.dt.Xcode", "Xcode"), Cat::Developer, "Prepared parts of iOS simulators", "For each version of iOS that your simulators have, macOS joins its libraries into one large file, so that they start quickly.", "It shrinks when you remove versions of iOS you don't test on: Xcode, Settings, Components. macOS makes the rest again by itself."),
    k(&["/Library/Developer/CoreSimulator/Images", "/Library/Developer/CoreSimulator/Volumes", "/Library/Developer/CoreSimulator/Cryptex"], ("com.apple.dt.Xcode", "Xcode"), Cat::Developer, "Versions of iOS for simulators", "Whole systems of iPhones, iPads and watches that Xcode downloaded for its simulators.", "Remove those you don't test on in Xcode, Settings, Components."),
    k(&["/Library/Developer/KDKs", "/Library/Developer/Toolchains"], ("com.apple.dt.Xcode", "Xcode"), Cat::Developer, "Extra tools for Xcode", "Compilers and debugging files that were added to Xcode by hand.", "If you no longer need them, drag them to the Trash in Finder. macOS asks for your password."),
    k(&["/opt/homebrew/share/flutter", "/opt/homebrew/Caskroom/flutter", "/usr/local/Caskroom/flutter", "~/flutter", "~/development/flutter", "~/sdk/flutter", "~/fvm/versions"], ("", "Flutter"), Cat::Developer, "Flutter", "The kit for building apps with Flutter, with its engines for iPhone, Android, Mac and the web.", "If you build for some of these only, flutter config in Terminal switches the others off, and flutter precache fetches only the rest."),
    k(&["/opt/homebrew/lib/node_modules/*", "/usr/local/lib/node_modules/*", "~/.npm-global/lib/node_modules/*"], ("", "npm"), Cat::Developer, "{}, a command line program", "Someone installed it for the command line with npm, with everything it needs.", "If you don't use it any more, npm uninstall -g {} in Terminal removes it."),
    k(&["/opt/homebrew/Cellar", "/usr/local/Cellar"], ("", "Homebrew"), Cat::Developer, "Programs Homebrew installed", "Command line programs and the libraries they need.", "In Terminal, brew leaves lists those you asked for, brew uninstall removes one, and brew autoremove clears what nothing needs any more."),
    k(&["/opt/homebrew", "/usr/local/Homebrew"], ("", "Homebrew"), Cat::Developer, "Homebrew itself", "Homebrew's own files, and what its programs share.", "brew cleanup in Terminal tidies it."),
    k(&["/Library/Java"], ("", "Java"), Cat::Developer, "Java", "Versions of Java, which build tools and some apps need.", "If several versions are inside, the old ones can go to the Trash in Finder. macOS asks for your password."),
    k(&["~/.vscode/extensions", "~/.vscode"], CODE, Cat::Developer, "Extensions of Visual Studio Code", "What you added to Visual Studio Code.", "Remove those you don't use in Visual Studio Code, Extensions."),
    k(&["~/.cursor/extensions", "~/.cursor"], ("com.todesktop.230313mzl4w4u92", "Cursor"), Cat::Developer, "Extensions of Cursor", "What you added to Cursor.", "Remove those you don't use in Cursor, Extensions."),
    k(&["~/.antigravity-ide", "~/.antigravity"], GRAVITY, Cat::Ai, "Extensions of Antigravity", "What was added to Antigravity.", "Remove those you don't use in Antigravity, Extensions."),
    k(&["~/.local/share/claude"], ("com.anthropic.claudefordesktop", "Claude"), Cat::Ai, "Claude Code itself", "The program that runs when you type claude in Terminal.", "It replaces itself with each new version."),
    k(&["~/.local"], ("", "Command line tools"), Cat::Developer, "Programs installed for the command line", "Tools you or a script installed for Terminal, and what they need.", "Remove a tool the way it was installed."),
    k(&["~/.config"], ("", "Command line tools"), Cat::Developer, "Settings of command line tools", "Settings and, for some tools, their data.", "I leave it alone, because sign-ins can be in it."),
    // ---- AI ------------------------------------------------------------------------------------------------------
    k(&["~/.gemini/antigravity-cli"], GRAVITY, Cat::Ai, "Antigravity's conversations", "Every conversation with Antigravity's command line tool, with plans, pictures and files it made on the way.", "It never clears them itself. You can take them away one by one under AI Chats."),
    k(&["~/.gemini/antigravity"], GRAVITY, Cat::Ai, "Antigravity's conversations in the app", "Every conversation with Antigravity, with plans, pictures and files it made on the way.", "Delete those you are done with in Antigravity."),
    k(&["~/.gemini"], ("", "Gemini"), Cat::Ai, "What Gemini's tools keep", "Settings, tasks and programs of Gemini and Antigravity.", "I leave it alone, because work in progress can be in it."),
    k(&["~/.claude"], ("com.anthropic.claudefordesktop", "Claude"), Cat::Ai, "What Claude Code keeps", "Settings, skills and copies of files from before Claude Code changed them.", "Claude Code clears old ones itself."),
    k(&["~/.codex"], ("com.openai.codex", "Codex"), Cat::Ai, "What Codex keeps", "Settings and programs of Codex.", "I leave it alone, because work in progress can be in it."),
    // ---- macOS ---------------------------------------------------------------------------------------------------
    k(&["~/Library/Daemon Containers"], ("", "macOS"), Cat::MacOs, "AI models macOS prepared for apps", "When an app reads text in pictures or understands words, macOS prepares a model for it and keeps it.", LEFT),
    k(&["~/Library/Biome", "~/Library/DuetExpertCenter", "~/Library/IntelligencePlatform", "~/Library/Suggestions", "~/Library/Trial", "~/Library/PersonalizationPortrait"], ("", "macOS"), Cat::MacOs, "What macOS learned about your habits", "Notes for suggestions, such as which app you open when.", LEFT),
    k(&["/Library/Updates"], ("", "macOS"), Cat::MacOs, "Updates waiting to be installed", "Software macOS downloaded and has not installed yet.", "Install them in System Settings, General, Software Update, and this goes."),
    k(&["/private/var/db"], ("", "macOS"), Cat::MacOs, "macOS's own databases", "Lists macOS needs, such as which software was installed.", LEFT),
    k(&["/private/var/folders"], ("", "macOS"), Cat::MacOs, "Working files of macOS and open apps", "Things in use right now, such as prepared graphics.", "Most of it goes when the Mac starts again."),
    k(&["/Library/Logs", "/private/var/log"], ("", "macOS"), Cat::MacOs, "Records of macOS", "What macOS and its Wi-Fi write down to find faults.", LEFT),
    k(&["/Library/Application Support/Logi*"], ("com.logi.optionsplus", "Logi Options+"), Cat::AppData, "Logi Options+ files", "Parts and downloads of the software for your mouse or keyboard.", "It belongs to the app. Removing Logi Options+ with its own uninstaller removes this too."),
];
