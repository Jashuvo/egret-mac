//! What Egret knows about places on a Mac: whose they are, what is in them, what happens when they go, and the
//! right way to clear each. Erasing is only ever allowed for places named here, see `may_erase`.
use crate::place::{last, path_fits, Mac};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Class {
    /// Comes back by itself, and nothing of the person's is in it.
    Safe,
    /// Can go, but only the person can say so.
    Ask,
    /// Explained, never offered.
    Keep,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Back {
    Itself,
    /// Has to be downloaded again.
    Download,
    Never,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    /// For good. What is in the folder goes, the folder stays.
    Erase,
    Trash,
    /// Egret only shows where it is and says how to do it.
    Look,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Cat {
    Machines,
    Developer,
    Ai,
    Caches,
    AppData,
    Apps,
    Media,
    Files,
    Chats,
    Backups,
    Trash,
    MacOs,
    Unseen,
}

impl Cat {
    pub const ALL: [Cat; 13] = [Cat::Machines, Cat::Developer, Cat::Ai, Cat::Caches, Cat::AppData, Cat::Apps, Cat::Media, Cat::Files, Cat::Chats, Cat::Backups, Cat::Trash, Cat::MacOs, Cat::Unseen];
    pub fn name(self) -> &'static str {
        match self {
            Cat::Machines => "Virtual machines, Docker and emulators",
            Cat::Developer => "Developer tools",
            Cat::Ai => "AI models and AI apps",
            Cat::Caches => "Caches and temporary files",
            Cat::AppData => "What your apps keep",
            Cat::Apps => "Apps",
            Cat::Media => "Videos, music and pictures",
            Cat::Files => "Your files",
            Cat::Chats => "Mail and messages",
            Cat::Backups => "Backups",
            Cat::Trash => "Trash",
            Cat::MacOs => "macOS itself",
            Cat::Unseen => "Hidden from every app",
        }
    }
}

/// The app has to be closed first.
pub const QUIT: u16 = 1;
/// Version histories (.git) inside are the tool's own copies.
pub const GIT: u16 = 2;
/// Files that look like someone's work are part of what is stored here (packages, downloads).
pub const TRUST: u16 = 4;
/// Every match is an entry of its own.
pub const EACH: u16 = 8;
/// macOS wants the administrator's password.
pub const ADMIN: u16 = 16;
/// All matches of one app make one entry.
pub const BY_APP: u16 = 32;
/// Goes together with the other caches of the same app.
pub const FAMILY: u16 = 128;
/// The thing itself goes, not only what is in it.
pub const WHOLE: u16 = 64;

#[derive(Clone, Debug)]
pub struct Rule {
    pub id: &'static str,
    pub at: &'static [&'static str],
    /// `{}` stands for the app or the name of the match.
    pub title: &'static str,
    pub what: &'static str,
    pub gone: &'static str,
    /// Bundle id and name of the app it belongs to; empty when it follows from the place.
    pub who: (&'static str, &'static str),
    pub back: Back,
    pub class: Class,
    pub how: How,
    pub cat: Cat,
    pub opts: u16,
    /// One of these has to be inside, or it is not what it seems.
    pub proof: &'static [&'static str],
    /// Only what nobody has changed for so many days.
    pub idle: u16,
}

const fn safe(id: &'static str, at: &'static [&'static str], who: (&'static str, &'static str), title: &'static str, what: &'static str, gone: &'static str) -> Rule {
    Rule { id, at, title, what, gone, who, back: Back::Itself, class: Class::Safe, how: How::Erase, cat: Cat::Caches, opts: 0, proof: &[], idle: 0 }
}
const fn ask(id: &'static str, at: &'static [&'static str], who: (&'static str, &'static str), title: &'static str, what: &'static str, gone: &'static str) -> Rule {
    Rule { id, at, title, what, gone, who, back: Back::Never, class: Class::Ask, how: How::Trash, cat: Cat::AppData, opts: WHOLE, proof: &[], idle: 0 }
}
const fn keep(id: &'static str, at: &'static [&'static str], who: (&'static str, &'static str), title: &'static str, what: &'static str, gone: &'static str) -> Rule {
    Rule { id, at, title, what, gone, who, back: Back::Never, class: Class::Keep, how: How::Look, cat: Cat::MacOs, opts: 0, proof: &[], idle: 0 }
}

impl Rule {
    const fn on(mut self, o: u16) -> Rule {
        self.opts |= o;
        self
    }
    const fn cat(mut self, c: Cat) -> Rule {
        self.cat = c;
        self
    }
    const fn load(mut self) -> Rule {
        self.back = Back::Download;
        self
    }
    const fn proof(mut self, p: &'static [&'static str]) -> Rule {
        self.proof = p;
        self
    }
    const fn idle(mut self, d: u16) -> Rule {
        self.idle = d;
        self
    }
    /// Asks first, but comes back, so it does not have to pass through the Trash.
    const fn erase(mut self) -> Rule {
        self.how = How::Erase;
        self.opts &= !WHOLE;
        self
    }
    const fn look(mut self) -> Rule {
        self.how = How::Look;
        self
    }
    pub fn has(&self, o: u16) -> bool {
        self.opts & o != 0
    }
}

const NONE: (&str, &str) = ("", "");
const XCODE: (&str, &str) = ("com.apple.dt.Xcode", "Xcode");
const STUDIO: (&str, &str) = ("com.google.android.studio", "Android Studio");
const GRADLE: (&str, &str) = ("", "Gradle (Android builds)");
const NODE: (&str, &str) = ("", "Node.js");
const CLAUDE: (&str, &str) = ("com.anthropic.claudefordesktop", "Claude");
const MAC: (&str, &str) = ("", "macOS");

const NEW_BUILD: &str = "The next build takes longer, once.";
const AGAIN: &str = "It is made again as you use the app, which may feel slower the first time.";
const FETCH: &str = "What you need is downloaded again the next time you use it.";

/// In order: the first rule that fits a place has it.
pub static RULES: &[Rule] = &[
    // ---- the Trash --------------------------------------------------------------------------------------------
    Rule { how: How::Erase, class: Class::Ask, cat: Cat::Trash, back: Back::Never, opts: GIT | TRUST, ..safe("trash", &["~/.Trash", "/.Trashes/{uid}", "{drive}/.Trashes/{uid}"], MAC, "The Trash", "Everything you threw away. It takes room until the Trash is emptied.", "It is gone for good. Look through the Trash first.") },
    // ---- virtual machines, Docker, emulators ----------------------------------------------------------------------
    ask("orbstack", &["~/Library/Group Containers/HUAQ24HBR6.dev.orbstack/data", "~/.orbstack/data"], ("dev.kdrag0n.MacVirt", "OrbStack"), "OrbStack's disk", "One large file with every container, image and Linux machine you made in OrbStack.", "All containers, images and Linux machines in OrbStack are lost. To free part of it, remove what you don't need in OrbStack itself.").look().cat(Cat::Machines),
    ask("colima", &["~/.colima", "~/.lima"], ("", "Colima or Lima"), "{}'s virtual machine", "A Linux machine that runs containers for the command line.", "Its containers and images are lost. The clean way is colima delete in Terminal.").look().cat(Cat::Machines).on(EACH),
    ask("podman", &["~/.local/share/containers"], ("io.podmandesktop.PodmanDesktop", "Podman"), "Podman's virtual machine", "The Linux machine Podman runs containers in.", "Its containers and images are lost. The clean way is podman machine rm in Terminal.").look().cat(Cat::Machines),
    ask("rancher", &["~/Library/Application Support/rancher-desktop"], ("io.rancherdesktop.app", "Rancher Desktop"), "Rancher Desktop's virtual machine", "The Linux machine Rancher Desktop runs containers in.", "Its containers and images are lost. In Rancher Desktop, Troubleshooting has Factory Reset.").look().cat(Cat::Machines),
    ask("applecontainer", &["~/Library/Application Support/com.apple.container"], ("", "Apple's container tool"), "Containers made with Apple's tool", "Images and machines of the command line tool called container.", "Those containers and images are lost.").look().cat(Cat::Machines),
    ask("parallels", &["~/Parallels/*.pvm", "~/Documents/Parallels/*.pvm", "/Users/Shared/Parallels/*.pvm"], ("com.parallels.desktop.console", "Parallels Desktop"), "Virtual machine “{}”", "A whole computer inside a file, with its own system, programs and files.", "Everything inside that computer goes with it. Make sure nothing in there is needed.").cat(Cat::Machines).on(EACH | QUIT),
    ask("vmware", &["~/Virtual Machines.localized/*.vmwarevm", "~/Virtual Machines/*.vmwarevm", "~/Documents/Virtual Machines.localized/*.vmwarevm"], ("com.vmware.fusion", "VMware Fusion"), "Virtual machine “{}”", "A whole computer inside a file, with its own system, programs and files.", "Everything inside that computer goes with it. Make sure nothing in there is needed.").cat(Cat::Machines).on(EACH | QUIT),
    ask("virtualbox", &["~/VirtualBox VMs/*"], ("org.virtualbox.app.VirtualBox", "VirtualBox"), "Virtual machine “{}”", "A whole computer inside a folder, with its own system, programs and files.", "Everything inside that computer goes with it. VirtualBox keeps its name in the list until you remove it there.").cat(Cat::Machines).on(EACH | QUIT),
    ask("utm", &["~/Library/Containers/com.utmapp.UTM/Data/Documents/*.utm"], ("com.utmapp.UTM", "UTM"), "Virtual machine “{}”", "A whole computer inside a file, with its own system, programs and files.", "Everything inside that computer goes with it. Make sure nothing in there is needed.").cat(Cat::Machines).on(EACH | QUIT),
    ask("tart", &["~/.tart/vms/*"], ("", "Tart"), "Virtual machine “{}”", "A macOS or Linux machine made with Tart.", "Everything inside that computer goes with it.").cat(Cat::Machines).on(EACH),
    ask("tart-cache", &["~/.tart/cache"], ("", "Tart"), "Tart's downloads", "Machine images Tart downloaded to make new machines from.", FETCH).erase().load().cat(Cat::Machines),
    ask("vagrant", &["~/.vagrant.d/boxes/*"], ("", "Vagrant"), "Vagrant box “{}”", "A ready-made machine that Vagrant copies new ones from.", "Vagrant downloads it again when a project needs it.").load().cat(Cat::Machines).on(EACH),
    safe("minikube-cache", &["~/.minikube/cache"], ("", "minikube"), "minikube's downloads", "Images minikube downloaded.", FETCH).load().cat(Cat::Machines),
    ask("minikube", &["~/.minikube/machines"], ("", "minikube"), "minikube's machine", "A small Kubernetes cluster for trying things out.", "The cluster and what runs in it are lost. The clean way is minikube delete in Terminal.").look().cat(Cat::Machines),
    ask("genymotion", &["~/.Genymobile/Genymotion/deployed/*"], ("com.genymobile.genymotion", "Genymotion"), "Android device “{}”", "A pretend Android phone in Genymotion.", "The device and the apps and data on it are lost.").cat(Cat::Machines).on(EACH | QUIT),
    ask("bluestacks", &["~/Library/BlueStacks", "~/Library/BlueStacks_*", "/Users/Shared/Library/Application Support/BlueStacks*", "~/Library/Application Support/BlueStacks*"], ("com.BlueStacks.AppPlayer", "BlueStacks"), "BlueStacks' Android disk", "The Android system, games and saves of BlueStacks.", "Games and saves that aren't in the cloud are lost.").cat(Cat::Machines).on(QUIT),
    ask("nox", &["~/Library/Application Support/Nox*", "~/Library/Application Support/MuMu*"], ("", "an Android emulator"), "{}'s Android disk", "The Android system, games and saves of an emulator for games.", "Games and saves that aren't in the cloud are lost.").cat(Cat::Machines).on(EACH),
    ask("crossover", &["~/Library/Application Support/CrossOver/Bottles/*"], ("com.codeweavers.CrossOver", "CrossOver"), "Windows programs in bottle “{}”", "A pretend Windows disk with the programs and games you put in it.", "Those Windows programs, and files or saves inside them, are lost.").cat(Cat::Machines).on(EACH | QUIT),
    ask("whisky", &["~/Library/Containers/com.isaacmarovitz.Whisky/Bottles/*"], ("com.isaacmarovitz.Whisky", "Whisky"), "Windows programs in a Whisky bottle", "A pretend Windows disk with the programs and games you put in it.", "Those Windows programs, and files or saves inside them, are lost.").cat(Cat::Machines).on(EACH | QUIT),
    // ---- Claude and other AI --------------------------------------------------------------------------------------
    ask("claude-vm", &["~/Library/Application Support/Claude/vm_bundles"], CLAUDE, "Claude's own virtual computer", "The Linux machine that Claude works in for Cowork tasks, with the files of those tasks.", "Tasks and files that only exist in it are lost. In Claude, Settings has Storage, where tasks you are done with can be removed.").look().cat(Cat::Machines),
    keep("claude-chats", &["~/.claude/projects", "~/Library/Application Support/Claude/local-agent-mode-sessions", "~/Library/Application Support/Claude/claude-code-sessions"], CLAUDE, "Your Claude Code conversations", "Every conversation with Claude Code, so that you can go on with it. Claude Code removes those older than 30 days by itself unless told otherwise.", "You could not go back to those conversations.").cat(Cat::Ai),
    keep("codex-chats", &["~/.codex/sessions", "~/.codex/archived_sessions"], ("com.openai.codex", "Codex"), "Your Codex conversations", "Every conversation with Codex, so that you can go on with it.", "You could not go back to those conversations.").cat(Cat::Ai),
    ask("gemini-recordings", &["~/.gemini/antigravity/browser_recordings"], ("com.google.antigravity", "Antigravity"), "Antigravity's screen recordings", "Films of what its agent did in the browser.", "The films are gone. Your projects and conversations stay.").erase().cat(Cat::Ai).on(QUIT),
    ask("chrome-ai", &["~/Library/Application Support/Google/Chrome/OptGuideOnDeviceModel", "~/Library/Application Support/Google/Chrome*/OptGuideOnDeviceModel"], ("com.google.Chrome", "Google Chrome"), "The AI model Chrome downloaded", "Chrome fetches a language model of several GB for its writing help, without asking.", "Chrome's writing help stops until it is downloaded again. Chrome may fetch it again by itself unless you switch off on-device AI in Chrome's settings, under System.").erase().load().cat(Cat::Ai).on(QUIT | TRUST),
    ask("edge-ai", &["~/Library/Application Support/Microsoft Edge/*OnDeviceModel*"], ("com.microsoft.edgemac", "Microsoft Edge"), "The AI model Edge downloaded", "A language model of several GB for Edge's writing help.", "Edge downloads it again if you use its writing help.").erase().load().cat(Cat::Ai).on(QUIT | TRUST),
    ask("ollama", &["~/.ollama/models"], ("com.electron.ollama", "Ollama"), "Ollama's AI models", "The models you downloaded with Ollama.", "They have to be downloaded again. To remove single ones, use ollama rm in Terminal.").load().cat(Cat::Ai).on(QUIT),
    ask("lmstudio", &["~/.lmstudio/models/*/*", "~/.cache/lm-studio/models/*/*"], ("ai.elementlabs.lmstudio", "LM Studio"), "AI model “{}”", "A model you downloaded with LM Studio.", "It has to be downloaded again if you want it back.").load().cat(Cat::Ai).on(EACH | QUIT),
    ask("huggingface", &["~/.cache/huggingface/hub/*--*"], ("", "Hugging Face"), "AI model “{}”", "Downloaded by a Python program or an AI app through Hugging Face.", "Programs that use it download it again.").load().cat(Cat::Ai).on(EACH | TRUST),
    ask("hf-other", &["~/.cache/huggingface/datasets", "~/.cache/huggingface/xet", "~/.cache/torch", "~/.cache/whisper", "~/.cache/gpt4all", "~/.cache/modelscope", "~/.cache/clip"], ("", "Python AI tools"), "AI files from “{}”", "Models and data that Python programs downloaded.", "Programs that use them download them again.").erase().load().cat(Cat::Ai).on(EACH | TRUST),
    ask("gpt4all", &["~/Library/Application Support/nomic.ai/GPT4All", "~/Library/Application Support/Jan/data/llamacpp/models", "~/jan/models", "~/.diffusionbee", "~/Library/Containers/com.liuliu.draw-things/Data/Documents/Models"], NONE, "AI models of an app", "Models an AI app downloaded.", "They have to be downloaded again if you want them back.").load().cat(Cat::Ai).on(EACH),
    // ---- Android ----------------------------------------------------------------------------------------------------
    safe("gradle-made", &["~/.gradle/caches/build-cache-*", "~/.gradle/caches/transforms-*", "~/.gradle/caches/*/transforms", "~/.gradle/caches/jars-*", "~/.gradle/caches/*/kotlin-dsl", "~/.gradle/daemon", "~/.gradle/.tmp", "~/.gradle/caches/*/fileHashes", "~/.gradle/caches/*/executionHistory", "~/.gradle/caches/*/javaCompile"], GRADLE, "Files Gradle made from past builds", "Results of earlier Android builds, kept so that the next one is faster.", NEW_BUILD).cat(Cat::Developer).on(TRUST),
    ask("gradle-libs", &["~/.gradle/caches/modules-2"], GRADLE, "Libraries Gradle downloaded", "The libraries your Android projects are built with, every version ever used.", "The next build of each project downloads what it needs, so it needs the internet and more time.").erase().load().cat(Cat::Developer).on(TRUST | GIT),
    safe("android-cache", &["~/.android/cache", "~/.android/build-cache"], STUDIO, "Android tools' cache", "Lists and parts the Android tools downloaded.", FETCH).cat(Cat::Developer),
    // ---- Xcode ------------------------------------------------------------------------------------------------------
    safe("derived", &["~/Library/Developer/Xcode/DerivedData"], XCODE, "Files Xcode made from past builds", "Results of earlier builds and Xcode's index of your code.", NEW_BUILD).cat(Cat::Developer).on(QUIT | GIT | TRUST),
    safe("previews", &["~/Library/Developer/Xcode/UserData/Previews", "~/Library/Developer/Xcode/UserData/IB Support", "~/Library/Developer/CoreSimulator/Caches", "~/Library/Developer/Xcode/DocumentationCache"], XCODE, "Xcode's previews and simulator caches", "Pictures and copies Xcode makes to show previews.", AGAIN).cat(Cat::Developer).on(QUIT | TRUST),
    ask("devicesupport", &["~/Library/Developer/Xcode/* DeviceSupport"], XCODE, "Files copied from iPhones you connected", "Xcode copies these from every iPhone or iPad, for each version of iOS, to be able to look for faults.", "Xcode copies them again when you connect that device.").erase().cat(Cat::Developer).on(QUIT | TRUST),
    ask("archives", &["~/Library/Developer/Xcode/Archives"], XCODE, "Apps you packed for release", "The finished apps you built to send to the App Store or to testers, with what is needed to read their crash reports.", "Crash reports of those versions can't be read any more, and they can't be sent again.").cat(Cat::Developer),
    ask("xctest", &["~/Library/Developer/XCTestDevices"], XCODE, "Copies of simulators made for tests", "Xcode makes a copy of a simulator for tests that run side by side.", "Xcode makes new ones at the next test.").erase().cat(Cat::Developer).on(QUIT | TRUST),
    keep("clt", &["/Library/Developer/CommandLineTools"], ("", "Apple's developer tools"), "Apple's command line tools", "Compilers and tools that Homebrew, git and many others need.", "Homebrew, git and building software would stop working.").cat(Cat::Developer),
    // ---- package managers -----------------------------------------------------------------------------------------------
    safe("npm", &["~/.npm/_cacache", "~/.npm/_npx", "~/.npm/_logs"], NODE, "npm's downloads", "Copies of packages npm downloaded, kept in case they are needed again.", FETCH).load().cat(Cat::Developer).on(TRUST | GIT),
    safe("yarn", &["~/Library/Caches/Yarn", "~/.yarn/berry/cache", "~/.cache/yarn"], NODE, "Yarn's downloads", "Copies of packages Yarn downloaded.", FETCH).load().cat(Cat::Developer).on(TRUST | GIT),
    safe("pnpm", &["~/Library/pnpm/store", "~/.local/share/pnpm/store", "~/.pnpm-store", "~/Library/Caches/pnpm"], NODE, "pnpm's downloads", "The packages pnpm shares between your projects. Projects that are set up keep theirs, so only part of the listed size comes free.", FETCH).load().cat(Cat::Developer).on(TRUST | GIT),
    safe("bun", &["~/.bun/install/cache"], ("", "Bun"), "Bun's downloads", "Copies of packages Bun downloaded.", FETCH).load().cat(Cat::Developer).on(TRUST | GIT),
    safe("nodegyp", &["~/Library/Caches/node-gyp", "~/Library/Caches/electron", "~/Library/Caches/electron-builder", "~/.cache/node", "~/.electron-gyp", "~/.nvm/.cache", "~/Library/Caches/typescript", "~/Library/Caches/deno", "~/Library/Caches/turborepo"], NODE, "Downloads of Node.js tools", "Parts that tools for web and desktop apps downloaded.", FETCH).load().cat(Cat::Developer).on(TRUST | GIT),
    ask("testbrowsers", &["~/Library/Caches/ms-playwright", "~/Library/Caches/ms-playwright-go", "~/.cache/puppeteer", "~/Library/Caches/Cypress", "~/.cache/selenium", "~/.agent-browser/browsers"], NODE, "Browsers downloaded for testing", "Whole copies of Chrome, Firefox and Safari's engine that test tools and AI agents drive.", "The tool that needs one downloads it again, some only after an install command.").erase().load().cat(Cat::Developer).on(TRUST),
    safe("pip", &["~/Library/Caches/pip", "~/.cache/pip", "~/.cache/uv", "~/Library/Caches/uv", "~/Library/Caches/pypoetry", "~/.cache/pre-commit", "~/Library/Caches/pdm"], ("", "Python"), "Python's downloads", "Copies of packages that pip, uv and others downloaded.", FETCH).load().cat(Cat::Developer).on(TRUST | GIT),
    ask("conda", &["~/miniconda3/pkgs", "~/anaconda3/pkgs", "~/miniforge3/pkgs", "~/.conda/pkgs", "/opt/homebrew/Caskroom/miniconda/base/pkgs", "/opt/miniconda3/pkgs", "/opt/anaconda3/pkgs"], ("", "Conda"), "Conda's downloads", "Packages Conda downloaded. Set-up environments share files with them.", "The clean way is conda clean --all in Terminal, which leaves what is still used.").look().cat(Cat::Developer),
    safe("cargo", &["~/.cargo/registry/cache", "~/.cargo/registry/src", "~/.cargo/registry/index", "~/.cargo/git/db", "~/.cargo/git/checkouts"], ("", "Rust"), "Rust's downloads", "Source code of packages that cargo downloaded.", FETCH).load().cat(Cat::Developer).on(TRUST | GIT),
    ask("rustup", &["~/.rustup/toolchains/*"], ("", "Rust"), "Rust version “{}”", "A version of the Rust compiler.", "Projects that need this version download it again. The clean way is rustup toolchain uninstall.").look().cat(Cat::Developer).on(EACH),
    safe("go", &["~/go/pkg/mod", "~/Library/Caches/go-build", "~/Library/Caches/gopls", "~/Library/Caches/golangci-lint"], ("", "Go"), "Go's downloads and past builds", "Packages Go downloaded and results of earlier builds.", FETCH).load().cat(Cat::Developer).on(TRUST | GIT),
    ask("maven", &["~/.m2/repository"], ("", "Java (Maven)"), "Libraries Maven downloaded", "Libraries for Java and Android projects.", "They are downloaded again, apart from any you made and installed yourself, which are lost.").load().cat(Cat::Developer),
    safe("cocoapods", &["~/Library/Caches/CocoaPods", "~/.cocoapods/repos"], ("", "CocoaPods"), "CocoaPods' downloads", "Copies of libraries for iPhone and Mac apps.", FETCH).load().cat(Cat::Developer).on(TRUST | GIT),
    safe("swiftpm", &["~/Library/Caches/org.swift.swiftpm", "~/.swiftpm/cache"], XCODE, "Swift packages' downloads", "Copies of packages that Swift projects use.", FETCH).load().cat(Cat::Developer).on(TRUST | GIT),
    safe("pub", &["~/.pub-cache/hosted*", "~/.pub-cache/git"], ("", "Flutter"), "Flutter's downloads", "Packages your Flutter projects use.", "Run flutter pub get in a project to fetch them again.").load().cat(Cat::Developer).on(TRUST | GIT),
    safe("composer", &["~/.composer/cache", "~/Library/Caches/composer", "~/.bundle/cache", "~/.gem/specs"], ("", "PHP or Ruby"), "PHP's and Ruby's downloads", "Copies of packages.", FETCH).load().cat(Cat::Developer).on(TRUST | GIT),
    safe("brewcache", &["~/Library/Caches/Homebrew/downloads", "~/Library/Caches/Homebrew/Cask"], ("", "Homebrew"), "Homebrew's downloads", "Installers of programs that Homebrew has already installed.", FETCH).load().cat(Cat::Developer).on(TRUST | GIT),
    safe("bazel", &["/private/var/tmp/_bazel_*"], ("", "Bazel"), "Bazel's past builds", "Results of earlier builds.", NEW_BUILD).cat(Cat::Developer).on(TRUST | GIT),
    ask("nvm", &["~/.nvm/versions/node/*", "~/.local/share/fnm/node-versions/*", "~/.volta/tools/image/node/*", "~/.asdf/installs/*/*", "~/.pyenv/versions/*", "~/.sdkman/candidates/*/*"], NONE, "Version {} of a language", "One of the versions you installed of Node.js, Python, Java or another language, with what you added to it.", "Projects set to this version stop working until you install it again.").look().cat(Cat::Developer).on(EACH),
    safe("ccache", &["~/Library/Caches/ccache", "~/.ccache", "~/Library/Caches/Mozilla.sccache", "~/Library/Caches/zig", "~/.cache/zig", "~/.cache/bazel", "~/.nuget/packages", "~/.konan/cache"], ("", "build tools"), "Build tools' caches", "Results and parts kept from earlier builds.", NEW_BUILD).load().cat(Cat::Developer).on(TRUST | GIT),
    ask("konan", &["~/.konan/*"], ("", "Kotlin"), "Kotlin's own compiler parts", "Tools Kotlin downloaded to build for iPhone and Mac.", "Kotlin downloads them again when a project needs them.").erase().load().cat(Cat::Developer).on(TRUST),
    // ---- game engines ---------------------------------------------------------------------------------------------------
    safe("unitycache", &["~/Library/Unity/cache", "~/Library/Caches/com.unity3d.UnityEditor", "~/Library/Unity/Asset Store-5.x"], ("com.unity3d.unityhub", "Unity"), "Unity's downloads", "Packages and store assets Unity downloaded.", FETCH).load().cat(Cat::Developer).on(TRUST | QUIT),
    ask("unityeditors", &["/Applications/Unity/Hub/Editor/*"], ("com.unity3d.unityhub", "Unity"), "Unity {}", "A whole version of the Unity editor, with the parts for Android or iPhone.", "Games made with this version ask you to install it again. Remove it in Unity Hub, under Installs.").look().cat(Cat::Developer).on(EACH),
    safe("unrealcache", &["~/Library/Application Support/Epic/UnrealEngine/Common/DerivedDataCache", "~/Library/Application Support/Epic/UnrealEngine/*/DerivedDataCache"], ("com.epicgames.UnrealEditor", "Unreal Engine"), "Unreal's prepared files", "Pictures and shaders Unreal prepared for your games.", "Unreal prepares them again, which can take a while for a big game.").cat(Cat::Developer).on(QUIT | TRUST),
    ask("steam", &["~/Library/Application Support/Steam/steamapps/common/*"], ("com.valvesoftware.steam", "Steam"), "The game “{}”", "A game installed with Steam.", "Remove it in Steam, which also keeps your saves in the cloud where the game allows it.").look().load().cat(Cat::Apps).on(EACH),
    safe("steamleft", &["~/Library/Application Support/Steam/steamapps/shadercache", "~/Library/Application Support/Steam/appcache/httpcache", "~/Library/Application Support/Steam/logs"], ("com.valvesoftware.steam", "Steam"), "Steam's cache", "Prepared graphics and pages.", AGAIN).on(QUIT | TRUST),
    // ---- making videos, music and pictures ----------------------------------------------------------------------------------
    safe("adobecache", &["~/Library/Application Support/Adobe/Common/Media Cache Files", "~/Library/Application Support/Adobe/Common/Media Cache", "~/Library/Application Support/Adobe/Common/Peak Files", "~/Library/Caches/Adobe/*"], ("", "Adobe"), "Adobe's media cache", "Sound waves and previews Premiere and After Effects make of your clips.", "Adobe makes them again when you open the project.").cat(Cat::Media).on(TRUST),
    safe("resolve", &["~/Movies/CacheClip", "~/Movies/DaVinci Resolve/CacheClip", "~/Movies/Resolve Project Backups/CacheClip"], ("com.blackmagic-design.DaVinciResolve", "DaVinci Resolve"), "DaVinci Resolve's prepared clips", "Copies of your clips that make playback smooth.", "Resolve makes them again when you open the project.").cat(Cat::Media).on(QUIT | TRUST),
    safe("capcut", &["~/Movies/CapCut/User Data/Cache", "~/Movies/JianyingPro/User Data/Cache", "~/Library/Containers/com.lemon.lvoverseas/Data/Movies/CapCut/User Data/Cache"], ("com.lemon.lvoverseas", "CapCut"), "CapCut's cache", "Effects, sounds and previews CapCut downloaded or made.", "CapCut downloads them again when you open a project.").load().cat(Cat::Media).on(QUIT | TRUST),
    keep("capcut-projects", &["~/Movies/CapCut/User Data/Projects"], ("com.lemon.lvoverseas", "CapCut"), "Your CapCut projects", "The projects you edit in CapCut.", "Your projects would be lost.").cat(Cat::Media),
    ask("loops", &["/Library/Application Support/GarageBand", "/Library/Application Support/Logic", "/Library/Audio/Apple Loops"], ("com.apple.garageband10", "GarageBand and Logic"), "Sounds and instruments of GarageBand", "The sound library that comes with GarageBand and Logic.", "Those apps offer to download it again when you open them. If you don't make music with them, you won't miss it.").look().load().cat(Cat::Media).on(ADMIN | EACH),
    ask("spotify-offline", &["~/Library/Application Support/Spotify/PersistentCache"], ("com.spotify.client", "Spotify"), "Songs Spotify stored", "Music you played or downloaded to listen to offline.", "Downloaded songs have to be downloaded again.").erase().load().cat(Cat::Media).on(QUIT),
    safe("spotify", &["~/Library/Caches/com.spotify.client"], ("com.spotify.client", "Spotify"), "Spotify's cache", "Parts of songs you played.", "Spotify streams them again.").load().on(QUIT),
    safe("stremio", &["~/Library/Application Support/stremio-server/stremio-cache", "~/.stremio-server/stremio-cache"], ("com.westbridge.stremio5-mac", "Stremio"), "Films Stremio kept while playing", "Parts of films and shows you watched in Stremio.", "They are streamed again if you watch them again.").load().on(TRUST),
    ask("fcprender", &["~/Movies/*.fcpbundle"], ("com.apple.FinalCut", "Final Cut Pro"), "Final Cut library “{}”", "Your projects and clips, and often many GB of rendered files that can be made again.", "Don't delete the library. In Final Cut Pro choose File, Delete Generated Library Files: that frees the rendered part and keeps your work.").look().cat(Cat::Media).on(EACH),
    keep("photos", &["~/Pictures/*.photoslibrary"], ("com.apple.Photos", "Photos"), "Your photo library", "All pictures and videos in Photos.", "Your pictures would be lost. With iCloud Photos, Photos' settings can keep smaller copies on this Mac.").cat(Cat::Media).on(EACH),
    keep("musiclib", &["~/Music/Music", "~/Music/iTunes", "~/Movies/TV"], ("com.apple.Music", "Music and TV"), "Your music and films from Apple", "Songs, films and shows you bought, added or downloaded.", "Remove downloads in the Music or TV app.").cat(Cat::Media).on(EACH),
    keep("ownrecordings", &["~/Movies/Myna"], ("app.myna.personal", "Myna"), "Recordings made with Myna", "Your recorded meetings.", "Your recordings would be lost. Choose single ones in the Movies folder.").cat(Cat::Media),
    ask("podcasts", &["~/Library/Group Containers/243LU875E5.groups.com.apple.podcasts"], ("com.apple.podcasts", "Podcasts"), "Downloaded podcasts", "Episodes downloaded to this Mac.", "Remove downloads in the Podcasts app, so that your subscriptions stay.").look().load().cat(Cat::Media),
    // ---- mail, messages -----------------------------------------------------------------------------------------------------
    keep("mail", &["~/Library/Mail"], ("com.apple.mail", "Mail"), "Your mail", "Messages and attachments in Apple's Mail.", "Your mail would be lost or downloaded again.").cat(Cat::Chats),
    keep("messages", &["~/Library/Messages"], ("com.apple.MobileSMS", "Messages"), "Your messages", "Messages, pictures and videos from the Messages app.", "Remove large attachments in System Settings, General, Storage, Messages.").cat(Cat::Chats),
    ask("telegram", &["~/Library/Group Containers/6N38VWS5BX.ru.keepcoder.Telegram", "~/Library/Application Support/Telegram Desktop/tdata/user_data"], ("ru.keepcoder.Telegram", "Telegram"), "Telegram's pictures and videos", "Everything you looked at in Telegram. It also stays in Telegram's cloud.", "In Telegram choose Settings, Data and Storage, Storage Usage, Clear. What you open again is downloaded again.").look().load().cat(Cat::Chats),
    ask("whatsapp", &["~/Library/Group Containers/group.net.whatsapp.WhatsApp.shared"], ("net.whatsapp.WhatsApp", "WhatsApp"), "WhatsApp's chats, pictures and videos", "Your chats and what was sent in them. WhatsApp has no copy in the cloud that it can fetch for this Mac.", "In WhatsApp choose Settings, Storage and Data, to remove large ones chat by chat.").look().cat(Cat::Chats),
    // ---- backups --------------------------------------------------------------------------------------------------------------
    safe("ipsw", &["~/Library/iTunes/*Software Updates", "~/Library/Group Containers/K36BKF7T3D.group.com.apple.configurator/Library/Caches/Firmware"], MAC, "iPhone system files already used", "Downloaded to update or restore an iPhone or iPad.", "Downloaded again if you ever restore an iPhone from this Mac.").load().cat(Cat::Backups).on(TRUST),
    ask("imazing", &["~/Library/Application Support/iMazing/Backups/*", "~/Library/Application Support/iMazing.Versions"], ("com.DigiDNA.iMazing3Mac", "iMazing"), "An iPhone backup made by iMazing", "A copy of an iPhone.", "That backup is lost. Make sure a newer one exists.").cat(Cat::Backups).on(EACH),
    // ---- macOS ------------------------------------------------------------------------------------------------------------------
    ask("installmacos", &["/Applications/Install macOS *.app"], MAC, "The installer of an older or newer macOS", "Needed only while installing macOS.", "The App Store or System Settings downloads it again when needed. Drag it to the Trash; macOS asks for your password.").look().load().cat(Cat::MacOs).on(ADMIN | EACH),
    ask("aerials", &["~/Library/Application Support/com.apple.wallpaper/aerials/videos"], MAC, "Moving wallpapers and screen savers", "Films macOS downloaded for its moving wallpapers.", "macOS downloads the one you use again.").erase().load().cat(Cat::MacOs).on(TRUST),
    ask("aerials-old", &["/Library/Application Support/com.apple.idleassetsd/Customer"], MAC, "Moving wallpapers and screen savers", "Films macOS downloaded for its moving wallpapers.", "Choose a still wallpaper, then put the folder in the Trash; macOS asks for your password. It downloads a film again if you choose it later.").look().load().cat(Cat::MacOs).on(ADMIN),
    safe("mediaanalysis", &["~/Library/Containers/com.apple.mediaanalysisd/Data/Library/Caches", "~/Library/Containers/com.apple.photoanalysisd/Data/Library/Caches"], MAC, "What macOS noted while looking through photos", "Notes from the search for faces, words and things in your pictures. On some Macs it grows without end by mistake.", "macOS makes it again bit by bit. Your photos aren't touched.").cat(Cat::MacOs).on(TRUST),
    keep("vm", &["/private/var/vm"], MAC, "Memory macOS keeps on the disk", "Used when your apps need more memory than the Mac has, and for sleep.", "Restarting the Mac shrinks it.").cat(Cat::MacOs),
    keep("spotlight", &["/.Spotlight-V100", "/private/var/db/Spotlight-V100", "~/Library/Metadata/CoreSpotlight"], MAC, "Spotlight's index", "What makes search quick.", "Search would be slow until macOS has made it again.").cat(Cat::MacOs),
    keep("versions", &["/.DocumentRevisions-V100"], MAC, "Earlier versions of your documents", "macOS keeps these so that you can go back in Pages, TextEdit and others.", "You could not go back to earlier versions.").cat(Cat::MacOs),
    keep("syslogs", &["/private/var/db/diagnostics", "/private/var/db/uuidtext", "/private/var/log"], MAC, "macOS's own records", "What macOS writes down to find faults. It limits them itself.", "macOS trims them by itself.").cat(Cat::MacOs),
    keep("assets", &["/System/Library/AssetsV2", "/System/Library/PreinstalledAssetsV2"], MAC, "Apple Intelligence, voices and dictionaries", "Models, voices, fonts and dictionaries macOS downloaded.", "You can switch off Apple Intelligence in System Settings, Apple Intelligence & Siri. macOS may take a while to clear the models, and some people report that it keeps them. I don't touch them, because macOS protects them.").cat(Cat::MacOs),
    keep("icloud", &["~/Library/Mobile Documents"], ("", "iCloud Drive"), "Your iCloud Drive", "Files that are also in iCloud.", "Deleting here deletes in iCloud and on your other devices too. In Finder, right-click a folder and choose Remove Download to keep it only in iCloud.").cat(Cat::Files),
    keep("cloudstorage", &["~/Library/CloudStorage/*"], NONE, "{} on this Mac", "Files that are also in that cloud.", "Deleting here deletes them in the cloud too. In Finder, right-click a folder and choose to keep it online only.").cat(Cat::Files).on(EACH),
    // ---- caches in general, after everything known -------------------------------------------------------------------------------
    safe("updates", &["~/Library/Caches/*.ShipIt", "~/Library/Application Support/Caches/*-updater", "~/Library/Caches/*-updater", "~/Library/Caches/*.Sparkle", "~/Library/Application Support/Google/GoogleUpdater/crx_cache", "~/Library/Caches/*/org.sparkle-project.Sparkle"], NONE, "Old app updates", "Apps download an update, install it and often forget the download. One from the last three days stays, since it may still wait to be installed.", "Apps download the next update as usual.").load().on(TRUST),
    safe("signclones", &["/private/var/folders/*/*/X/*.code_sign_clone"], NONE, "Spare copies browsers make of themselves", "Chrome and others copy themselves here at each update. The copies share their blocks with the app, so they look far larger than they are.", "The browser makes a new one at its next update.").on(TRUST | QUIT | BY_APP),
    safe("webcache", &["~/Library/Application Support/*/Cache", "~/Library/Application Support/*/Partitions/*/Cache", "~/Library/Application Support/*/*/Cache", "~/Library/Application Support/*/*/*/Cache", "~/Library/Containers/*/Data/Library/Application Support/*/Cache"], NONE, "{}'s cache", "Copies this app keeps so that it opens things faster.", AGAIN).on(QUIT | TRUST | BY_APP | FAMILY).proof(&["Cache_Data", "data_0", "index"]),
    safe("webcode", &["~/Library/Application Support/*/Code Cache", "~/Library/Application Support/*/GPUCache", "~/Library/Application Support/*/Dawn*Cache", "~/Library/Application Support/*/CachedData", "~/Library/Application Support/*/CachedExtensionVSIXs", "~/Library/Application Support/*/*/Code Cache", "~/Library/Application Support/*/*/*/Code Cache", "~/Library/Application Support/*/*/GPUCache", "~/Library/Application Support/*/*/*/GPUCache", "~/Library/Application Support/*/*/Gr*Cache", "~/Library/Application Support/*/*/ShaderCache", "~/Library/Application Support/*/*/component_crx_cache", "~/Library/Application Support/*/*/extensions_crx_cache", "~/Library/Application Support/*/Partitions/*/Code Cache", "~/Library/Containers/*/Data/Library/Application Support/*/Code Cache", "~/Library/Application Support/*/*/*/Service Worker/ScriptCache", "~/Library/Application Support/*/Service Worker/ScriptCache", "~/Library/Application Support/*/Crashpad/completed", "~/Library/Application Support/*/*/Crashpad/completed"], NONE, "{}'s cache", "Copies this app keeps so that it opens things faster.", AGAIN).on(QUIT | TRUST | BY_APP | FAMILY),
    ask("sitefiles", &["~/Library/Application Support/*/*/*/Service Worker/CacheStorage", "~/Library/Application Support/*/Service Worker/CacheStorage"], NONE, "What websites stored in {}", "Sites that also work offline keep parts of themselves here.", "Those sites load them again. Something you saved for offline use inside a site could be lost.").erase().on(QUIT | TRUST | BY_APP).cat(Cat::Caches),
    safe("othertools", &["~/Library/Caches/Google/AndroidStudio*", "~/Library/Caches/JetBrains/*"], STUDIO, "Android Studio's cache", "Its index of your code and what it downloaded.", "Android Studio reads your projects again when you open them, which takes a few minutes.").cat(Cat::Developer).on(QUIT | TRUST | GIT),
    safe("appcaches", &["~/Library/Caches/*", "~/Library/Containers/*/Data/Library/Caches", "~/Library/Group Containers/*/Library/Caches", "/private/var/folders/*/*/C/*"], NONE, "{}'s cache", "Copies this app keeps so that it opens things faster.", AGAIN).on(QUIT | BY_APP | FAMILY),
    safe("temp", &["/private/var/folders/*/*/T/*", "~/Library/Containers/*/Data/tmp"], NONE, "Temporary files left lying around", "Files apps made for a moment and forgot. Only those nobody touched for three days.", "Nothing: they were meant to be thrown away.").idle(3).on(BY_APP),
    safe("logs", &["~/Library/Logs/*", "~/Library/Application Support/*/logs", "~/Library/Containers/*/Data/Library/Logs"], NONE, "Old records apps write about themselves", "Notes for finding faults. Only those older than a week.", "Nothing you would notice.").idle(7).on(TRUST),
    safe("dottools", &["~/.cache/typescript", "~/.cache/deno", "~/.cache/vite", "~/.cache/turbo", "~/.cache/prisma", "~/.cache/starship", "~/.cache/fontconfig", "~/.cache/matplotlib", "~/.cache/mypy", "~/.cache/ruff", "~/.cache/black", "~/.cache/nvim", "~/.cache/vim", "~/.cache/zsh*", "~/.cache/oh-my-zsh", "~/.cache/gh", "~/.cache/act", "~/.cache/trivy", "~/.cache/helm", "~/.cache/opencode", "~/.cache/supabase", "~/.cache/firebase", "~/.cache/gem", "~/.cache/bundler", "~/.cache/composer", "~/.cache/pdm", "~/.cache/pypoetry", "~/.cache/virtualenv", "~/.cache/ccache", "~/.cache/sccache", "~/.cache/nix", "~/.cache/org.swift.*", "~/.cache/JetBrains", "~/.cache/rattler", "~/.cache/pixi", "~/.cache/bun", "~/.cache/pnpm", "~/.cache/corepack", "~/.cache/cypress", "~/.cache/next-swc", "~/.cache/esbuild", "~/.cache/jedi", "~/.cache/huggingface/xet/logs", "~/.cache/cycles", "~/.cache/youtube-dl", "~/.cache/yt-dlp"], ("", "Command line tools"), "Spare copies of command line tools", "Things tools for Terminal keep so that they run faster.", FETCH).load().cat(Cat::Developer),
    Rule { how: How::Trash, class: Class::Ask, opts: EACH | WHOLE, ..safe("dotcache", &["~/.cache/*"], NONE, "“{}”, from a tool I don't know", "It lies where command line tools keep spare copies, so it can most likely go. I don't know the tool, so I leave the choice to you.", "The tool that made it makes it again, if you still use that tool.").load().cat(Cat::Developer) },
    ask("libcaches", &["/Library/Caches/*"], NONE, "Caches shared by all users", "Copies kept by programs that run for everyone on this Mac.", "They are made again. Drag single folders to the Trash; macOS asks for your password.").look().cat(Cat::Caches).on(ADMIN),
    ask("cores", &["/cores/core.*"], MAC, "Memory of programs that crashed", "Only of use to the programmer who looks for the fault.", "Nothing you would notice. Drag them to the Trash; macOS asks for your password.").look().cat(Cat::Caches).on(ADMIN),
];

/// Caches in the Library that hold more than a cache, or that macOS watches over itself.
pub const NOT_A_CACHE: &[&str] = &["com.apple.*", "CloudKit", "FamilyCircle", "GeoServices", "PassKit", "app.egret.personal", "app.magpie.personal", "app.myna.personal", "Metadata", "Animoji", "familycircled", "AMPLibraryAgent", "ColorSync", "Mapbox", "MobileSync", "org.cups.PrintingPrefs", "Jedi", "knowledge-agent", "TemporaryItems", "group.com.apple.*", "Maps", "Snapshots", "Homebrew", "*.ShipIt", "*-updater", "*.Sparkle"];

/// The patterns of a rule as they read on this Mac.
pub fn spelled(mac: &Mac, pat: &str, drive: &str) -> String {
    mac.full(pat).replace("{uid}", &mac.uid.to_string()).replace("{drive}", drive)
}

pub fn by_id(id: &str) -> Option<&'static Rule> {
    RULES.iter().find(|r| r.id == id)
}

/// Whether what is in this place may be erased for good, asked again right before it happens. Only a rule that
/// says so allows it, or being a proven made folder of a project, which `projects::parts` checks anew.
pub fn may_erase(mac: &Mac, rule: &str, p: &str) -> bool {
    let Some(r) = by_id(rule) else { return false };
    if r.how != How::Erase {
        return false;
    }
    // The place itself, or something in it when a part of it belongs to something else.
    let mut at = p;
    while at.len() > 1 {
        if r.at.iter().any(|a| if a.starts_with("{drive}") { at.starts_with("/Volumes/") && path_fits(&spelled(mac, a, "/Volumes/*"), at) } else { path_fits(&spelled(mac, a, ""), at) }) {
            return !(["appcaches", "temp", "webcache", "webcode"].contains(&r.id) && left_alone(at));
        }
        if at != p && r.has(WHOLE) {
            return false;
        }
        at = crate::place::up(at);
    }
    false
}

/// Folders that only look like an ordinary app's cache.
pub fn left_alone(p: &str) -> bool {
    let not = |n: &str| NOT_A_CACHE.iter().any(|x| crate::place::fits(x, n));
    if let Some(i) = p.find("/Library/Containers/").map(|i| i + 20).or_else(|| p.find("/Library/Group Containers/").map(|i| i + 26)) {
        let n = p[i..].split('/').next().unwrap_or("");
        return n.starts_with("com.apple.") || n.contains(".com.apple.") || n.starts_with("group.com.apple.") || not(n);
    }
    not(last(p))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn mac() -> Mac {
        Mac { root: "/".into(), home: "/Users/j".into(), uid: 501 }
    }
    #[test]
    fn the_list_itself() {
        let mut ids: Vec<_> = RULES.iter().map(|r| r.id).collect();
        ids.sort();
        let n = ids.len();
        ids.dedup();
        assert_eq!(n, ids.len(), "two rules with one name");
        for r in RULES {
            assert!(!r.at.is_empty() && r.title.len() > 3 && r.what.ends_with('.') && r.gone.ends_with(['.', '!']), "{}", r.id);
            // Whatever is ticked by itself has to come back by itself.
            if r.class == Class::Safe {
                assert!(r.back != Back::Never && r.how == How::Erase, "{}", r.id);
            }
            if r.class == Class::Keep {
                assert!(r.how == How::Look, "{}", r.id);
            }
            if r.has(ADMIN) {
                assert!(r.how == How::Look, "{}: nothing is done as administrator", r.id);
            }
            for a in r.at {
                assert!(a.starts_with(['~', '/', '{']) && !a.contains("//") && !a.ends_with('/'), "{a}");
                // Never a whole top folder of the Library, nor a bare star high up.
                assert!(a.trim_start_matches("~/").matches('/').count() >= 1 || a.starts_with("~/."), "{a}");
            }
            for t in [r.title, r.what, r.gone] {
                assert!(!t.contains('—') && !t.contains('–'), "{t}");
            }
        }
    }
    #[test]
    fn erasing_needs_a_rule() {
        let m = mac();
        assert!(may_erase(&m, "npm", "/Users/j/.npm/_cacache"));
        assert!(!may_erase(&m, "npm", "/Users/j/.npm"));
        assert!(!may_erase(&m, "npm", "/Users/other/.npm/_cacache"));
        assert!(!may_erase(&m, "npm", "/Users/j/Documents"));
        assert!(!may_erase(&m, "parallels", "/Users/j/Parallels/W.pvm"));
        assert!(!may_erase(&m, "nothing", "/Users/j/.npm/_cacache"));
        assert!(may_erase(&m, "appcaches", "/Users/j/Library/Caches/com.foo.bar"));
        assert!(!may_erase(&m, "appcaches", "/Users/j/Library/Caches/com.apple.Safari"));
        assert!(!may_erase(&m, "appcaches", "/Users/j/Library/Caches"));
        assert!(!may_erase(&m, "appcaches", "/Users/j/Library/Containers/com.apple.mail/Data/Library/Caches"));
        assert!(may_erase(&m, "trash", "/Users/j/.Trash") && may_erase(&m, "trash", "/Volumes/Disk/.Trashes/501"));
        assert!(!may_erase(&m, "trash", "/Volumes/Disk/.Trashes/502") && !may_erase(&m, "trash", "/Volumes/Disk/x/.Trashes/501"));
    }
}
