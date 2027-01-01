//! Some things are only safe to clear through the tool that made them. These are the only commands Egret ever
//! runs, each spelled out here, and what their answers mean.
use crate::json::{self, J};
use crate::place::Mac;

#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    /// Docker's stores: "builder", "image" (nothing uses them), "image-all" (no container uses them), "container".
    Docker(&'static str),
    /// Simulators whose iOS version is no longer on this Mac.
    SimGone,
    SimDelete(String),
    SimRuntime(String),
    /// A snapshot by its date, "2026-12-30-181500".
    Snapshot(String),
    Brew,
    /// A program someone installed for the command line with npm, and the folder it lies in. A Mac can have more than
    /// one npm, and each looks only in its own place unless it is told.
    Npm(String, String),
    /// Conda's downloads that no set-up environment uses.
    Conda,
}

impl Do {
    /// Program and words, one by one: nothing passes through a shell.
    pub fn words(&self, bin: &Bins) -> Option<Vec<String>> {
        let v = |p: &str, a: &[&str]| Some(std::iter::once(p).chain(a.iter().copied()).map(String::from).collect::<Vec<_>>());
        match self {
            Do::Docker("builder") => v(bin.docker.as_deref()?, &["builder", "prune", "--force"]),
            Do::Docker("builder-all") => v(bin.docker.as_deref()?, &["builder", "prune", "--all", "--force"]),
            Do::Docker("image") => v(bin.docker.as_deref()?, &["image", "prune", "--force"]),
            Do::Docker("image-all") => v(bin.docker.as_deref()?, &["image", "prune", "--all", "--force"]),
            Do::Docker("container") => v(bin.docker.as_deref()?, &["container", "prune", "--force"]),
            Do::Docker(_) => None,
            Do::SimGone => v("/usr/bin/xcrun", &["simctl", "delete", "unavailable"]),
            Do::SimDelete(id) if uuid(id) => v("/usr/bin/xcrun", &["simctl", "delete", id]),
            Do::SimRuntime(id) if uuid(id) => v("/usr/bin/xcrun", &["simctl", "runtime", "delete", id]),
            Do::Snapshot(d) if date(d) => v("/usr/bin/tmutil", &["deletelocalsnapshots", d]),
            Do::Brew => v(bin.brew.as_deref()?, &["cleanup"]),
            Do::Npm(n, at) if npm_name(n) => v(bin.npm.as_deref()?, &["uninstall", "--global", "--prefix", at.strip_suffix(&format!("/lib/node_modules/{n}")).filter(|p| p.starts_with('/'))?, n]),
            Do::Conda => v(bin.conda.as_deref()?, &["clean", "--all", "--yes"]),
            _ => None,
        }
    }
    /// What has to be gone afterwards. A tool can say it is done and have done nothing.
    pub fn takes(&self) -> Option<&str> {
        match self {
            Do::Npm(_, at) => Some(at),
            _ => None,
        }
    }
    /// How a person would type it, to show what is run.
    pub fn told(&self) -> String {
        let bins = Bins { docker: Some("docker".into()), brew: Some("brew".into()), npm: Some("npm".into()), conda: Some("conda".into()) };
        self.words(&bins).map(|w| w.join(" ").replace("/usr/bin/", "")).unwrap_or_default()
    }
}

#[derive(Clone, Debug, Default)]
pub struct Bins {
    pub docker: Option<String>,
    pub brew: Option<String>,
    pub npm: Option<String>,
    pub conda: Option<String>,
}

pub fn bins(mac: &Mac) -> Bins {
    let first = |l: &[&str]| l.iter().map(|p| mac.full(p)).find(|p| mac.io(p).metadata().is_ok_and(|m| m.is_file()));
    Bins {
        docker: first(&["/usr/local/bin/docker", "/opt/homebrew/bin/docker", "~/.docker/bin/docker", "~/.orbstack/bin/docker", "~/.rd/bin/docker", "/Applications/Docker.app/Contents/Resources/bin/docker"]),
        brew: first(&["/opt/homebrew/bin/brew", "/usr/local/bin/brew"]),
        npm: first(&["/opt/homebrew/bin/npm", "/usr/local/bin/npm"]),
        conda: first(&["/opt/homebrew/Caskroom/miniconda/base/bin/conda", "~/miniconda3/bin/conda", "~/anaconda3/bin/conda", "~/miniforge3/bin/conda", "/opt/miniconda3/bin/conda", "/opt/anaconda3/bin/conda"]),
    }
}

/// A plain name of a package, "@maker/name" too, and nothing that npm could take for a setting or a place.
pub fn npm_name(n: &str) -> bool {
    let part = |p: &str| !p.is_empty() && !p.starts_with(['.', '-', '_']) && p.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "-._".contains(c));
    n.len() <= 214 && match n.strip_prefix('@') {
        Some(r) => r.split_once('/').is_some_and(|(a, b)| part(a) && part(b)),
        None => part(n),
    }
}

pub fn uuid(s: &str) -> bool {
    s.len() == 36 && s.chars().enumerate().all(|(i, c)| if [8, 13, 18, 23].contains(&i) { c == '-' } else { c.is_ascii_hexdigit() })
}
fn date(s: &str) -> bool {
    s.len() == 17 && s.chars().enumerate().all(|(i, c)| if [4, 7, 10].contains(&i) { c == '-' } else { c.is_ascii_digit() })
}

// ---- Docker -----------------------------------------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Docker {
    pub images: Store,
    pub containers: Store,
    pub volumes: Store,
    pub cache: Store,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Store {
    pub count: u64,
    pub in_use: u64,
    pub size: u64,
    /// What nothing uses at the moment.
    pub loose: u64,
}

/// "1.2GB", "340.5MB", "12kB (3%)" as Docker writes sizes.
pub fn docker_size(s: &str) -> u64 {
    let s = s.split_whitespace().next().unwrap_or("");
    let at = s.find(|c: char| c.is_ascii_alphabetic()).unwrap_or(s.len());
    let n: f64 = s[..at].parse().unwrap_or(0.0);
    let k = match s[at..].to_lowercase().as_str() {
        "kb" => 1e3,
        "mb" => 1e6,
        "gb" => 1e9,
        "tb" => 1e12,
        "kib" => 1024.0,
        "mib" => 1048576.0,
        "gib" => 1073741824.0,
        _ => 1.0,
    };
    (n * k) as u64
}

/// The answer to `docker system df --format '{{json .}}'`: a line for each store.
pub fn docker_df(t: &str) -> Option<Docker> {
    let mut d = Docker::default();
    let mut any = false;
    for l in t.lines() {
        let Some(j) = json::read(l.trim()) else { continue };
        let s = Store { count: j.get("TotalCount").big(), in_use: j.get("Active").big(), size: docker_size(j.get("Size").str()), loose: docker_size(j.get("Reclaimable").str()) };
        any = true;
        match j.get("Type").str() {
            "Images" => d.images = s,
            "Containers" => d.containers = s,
            "Local Volumes" => d.volumes = s,
            "Build Cache" => d.cache = s,
            _ => {}
        }
    }
    any.then_some(d)
}

// ---- simulators -------------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct Sim {
    pub id: String,
    pub name: String,
    pub system: String,
    pub there: bool,
    pub on: bool,
}

/// The answer to `simctl list devices -j`.
pub fn sims(t: &str) -> Vec<Sim> {
    let Some(j) = json::read(t.trim()) else { return vec![] };
    let mut v = vec![];
    for (system, list) in j.get("devices").map() {
        let short = system.rsplit('.').next().unwrap_or(system).replacen('-', " ", 1).replace('-', ".");
        for d in list.list() {
            v.push(Sim { id: d.get("udid").str().into(), name: d.get("name").str().into(), system: short.clone(), there: d.get("isAvailable").yes(), on: d.get("state").str() != "Shutdown" });
        }
    }
    v
}

#[derive(Clone, Debug, PartialEq)]
pub struct Runtime {
    pub id: String,
    pub name: String,
    pub size: u64,
    pub used: String,
    pub can_go: bool,
}

/// The answer to `simctl runtime list -j`.
pub fn runtimes(t: &str) -> Vec<Runtime> {
    let Some(j) = json::read(t.trim()) else { return vec![] };
    j.map()
        .iter()
        .map(|(id, r)| {
            let system = r.get("runtimeIdentifier").str().rsplit('.').next().unwrap_or("").split('-').next().unwrap_or("").to_string();
            Runtime { id: id.clone(), name: format!("{} {}", if system.is_empty() { "iOS" } else { &system }, r.get("version").str()), size: r.get("sizeBytes").big(), used: r.get("lastUsedAt").str().into(), can_go: r.get("deletable") != &J::Bool(false) }
        })
        .collect()
}

// ---- snapshots ----------------------------------------------------------------------------------------------------

/// The dates in the answer to `tmutil listlocalsnapshotdates /`.
pub fn snapshots(t: &str) -> Vec<String> {
    let mut v: Vec<String> = t.lines().map(|l| l.trim()).map(|l| l.strip_prefix("com.apple.TimeMachine.").and_then(|l| l.strip_suffix(".local")).unwrap_or(l)).filter(|l| date(l)).map(String::from).collect();
    v.sort();
    v.dedup();
    v
}

/// What `brew cleanup --dry-run` says it would free.
pub fn brew_frees(t: &str) -> u64 {
    t.lines().rev().find_map(|l| l.split("approximately ").nth(1)).map_or(0, |s| docker_size(s.split(" of").next().unwrap_or("")))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn docker_answers() {
        let t = r#"{"Active":"2","Reclaimable":"14.21GB (81%)","Size":"17.5GB","TotalCount":"23","Type":"Images"}
{"Active":"1","Reclaimable":"120MB (99%)","Size":"121.3MB","TotalCount":"5","Type":"Containers"}
{"Active":"1","Reclaimable":"0B (0%)","Size":"2.1GB","TotalCount":"4","Type":"Local Volumes"}
{"Active":"0","Reclaimable":"9.87GB","Size":"9.87GB","TotalCount":"140","Type":"Build Cache"}"#;
        let d = docker_df(t).unwrap();
        assert_eq!(d.images, Store { count: 23, in_use: 2, size: 17_500_000_000, loose: 14_210_000_000 });
        assert_eq!(d.cache.loose, 9_870_000_000);
        assert_eq!(d.volumes.loose, 0);
        assert!(docker_df("Cannot connect to the Docker daemon").is_none());
    }
    #[test]
    fn only_proper_names_reach_a_command() {
        let b = Bins { docker: Some("/x/docker".into()), ..Bins::default() };
        assert_eq!(Do::Snapshot("2026-12-30-181500".into()).words(&b).unwrap(), ["/usr/bin/tmutil", "deletelocalsnapshots", "2026-12-30-181500"]);
        for bad in ["/", "2026-12-30", "2026-12-30-18150;", "--all", ""] {
            assert!(Do::Snapshot(bad.into()).words(&b).is_none(), "{bad}");
        }
        for bad in ["all", "unavailable", "booted", "0E1F2A3B-0000-0000-0000-00000000000Z"] {
            assert!(Do::SimDelete(bad.into()).words(&b).is_none(), "{bad}");
        }
        assert!(Do::SimDelete("0E1F2A3B-0000-4000-8000-000000000001".into()).words(&b).is_some());
        assert!(Do::Docker("volume").words(&b).is_none() && Do::Brew.words(&b).is_none());
        assert_eq!(Do::Docker("builder").told(), "docker builder prune --force");
    }
    #[test]
    fn simulators_and_snapshots() {
        let t = r#"{"devices":{"com.apple.CoreSimulator.SimRuntime.iOS-18-1":[{"udid":"0E1F2A3B-0000-4000-8000-000000000001","isAvailable":false,"state":"Shutdown","name":"iPhone 16"}],"com.apple.CoreSimulator.SimRuntime.iOS-26-0":[{"udid":"B","isAvailable":true,"state":"Booted","name":"iPhone 17"}]}}"#;
        let s = sims(t);
        assert_eq!((s[0].system.as_str(), s[0].there, s[1].on), ("iOS 18.1", false, true));
        let r = runtimes(r#"{"AB":{"runtimeIdentifier":"com.apple.CoreSimulator.SimRuntime.iOS-18-1","version":"18.1","sizeBytes":7300000000,"deletable":true,"lastUsedAt":"2026-01-01T00:00:00Z"}}"#);
        assert_eq!((r[0].name.as_str(), r[0].size), ("iOS 18.1", 7_300_000_000));
        assert_eq!(snapshots("Snapshot dates for disk /:\n2026-12-30-181500\n2026-12-30-191500\n"), ["2026-12-30-181500", "2026-12-30-191500"]);
        assert_eq!(snapshots("com.apple.TimeMachine.2026-12-30-181500.local\ncom.apple.os.update-ABC"), ["2026-12-30-181500"]);
        assert_eq!(brew_frees("Would remove: x\n==> This operation would free approximately 1.3GB of disk space.\n"), 1_300_000_000);
    }
}
