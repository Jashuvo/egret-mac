//! Where things are. All of Egret speaks of places as the Mac names them ("/Users/x/Library"); `Mac` turns such
//! a name into the place to open, which in the tests lies inside a made-up disk.
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct Mac {
    /// "/" on a Mac, a folder in the tests.
    pub root: PathBuf,
    /// The person's own folder, "/Users/x".
    pub home: String,
    pub uid: u32,
}

impl Mac {
    pub fn io(&self, p: &str) -> PathBuf {
        // Hidden folders at the top of the disk are only there under the data volume's own name.
        let data = self.root.join("System/Volumes/Data");
        let rel = p.trim_start_matches('/');
        if rel.starts_with('.') && self.root == Path::new("/") {
            return data.join(rel);
        }
        self.root.join(rel)
    }
    /// "~/x" spelled out.
    pub fn full(&self, p: &str) -> String {
        match p.strip_prefix('~') {
            Some(r) => format!("{}{r}", self.home),
            None => p.into(),
        }
    }
    /// The short way to write it.
    pub fn short(&self, p: &str) -> String {
        match p.strip_prefix(&self.home) {
            Some(r) if r.is_empty() || r.starts_with('/') => format!("~{r}"),
            _ => p.into(),
        }
    }
    pub fn exists(&self, p: &str) -> bool {
        self.io(p).symlink_metadata().is_ok()
    }
    pub fn read(&self, p: &str, most: u64) -> Option<String> {
        use std::io::Read;
        let f = std::fs::File::open(self.io(p)).ok()?;
        let mut b = vec![];
        f.take(most).read_to_end(&mut b).ok()?;
        Some(String::from_utf8_lossy(&b).into_owned())
    }
    pub fn names(&self, p: &str) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(self.io(p)).map(|d| d.flatten().filter_map(|e| e.file_name().into_string().ok()).collect()).unwrap_or_default();
        v.sort();
        v
    }
    /// Where a link in the last place of this name leads, as the Mac names it. None when it is no link.
    pub fn link(&self, p: &str) -> Option<String> {
        let to = std::fs::read_link(self.io(p)).ok()?;
        let to = to.to_str()?.to_string();
        Some(tidy(&if to.starts_with('/') { to } else { format!("{}/{to}", up(p)) }))
    }
}

/// `in_or_at("/a/b/c", "/a/b")`
pub fn in_or_at(p: &str, dir: &str) -> bool {
    p.strip_prefix(dir).is_some_and(|r| r.is_empty() || r.starts_with('/')) || dir == "/"
}
pub fn inside(p: &str, dir: &str) -> bool {
    p != dir && in_or_at(p, dir)
}
pub fn last(p: &str) -> &str {
    p.rsplit('/').next().unwrap_or(p)
}
pub fn up(p: &str) -> &str {
    match p.rfind('/') {
        Some(0) | None => "/",
        Some(i) => &p[..i],
    }
}
pub fn join(d: &str, n: &str) -> String {
    if d == "/" || d.is_empty() { format!("/{n}") } else { format!("{d}/{n}") }
}

/// Takes "." and ".." out of a name, without looking at the disk.
pub fn tidy(p: &str) -> String {
    let mut v: Vec<&str> = vec![];
    for c in p.split('/') {
        match c {
            "" | "." => {}
            ".." => {
                v.pop();
            }
            c => v.push(c),
        }
    }
    format!("/{}", v.join("/"))
}

/// Whether a single name fits a pattern in which `*` stands for anything. Capitals don't matter, as on a Mac.
pub fn fits(pat: &str, name: &str) -> bool {
    fn go(p: &[char], n: &[char]) -> bool {
        match p.first() {
            None => n.is_empty(),
            Some('*') => (0..=n.len()).any(|i| go(&p[1..], &n[i..])),
            Some(c) => n.first() == Some(c) && go(&p[1..], &n[1..]),
        }
    }
    if !pat.contains('*') {
        return pat == name || pat.to_lowercase() == name.to_lowercase();
    }
    if pat == "*" {
        return true;
    }
    go(&pat.to_lowercase().chars().collect::<Vec<_>>(), &name.to_lowercase().chars().collect::<Vec<_>>())
}

/// Whether a whole place fits a pattern, part by part.
pub fn path_fits(pat: &str, p: &str) -> bool {
    let (a, b): (Vec<&str>, Vec<&str>) = (pat.split('/').collect(), p.split('/').collect());
    a.len() == b.len() && a.iter().zip(&b).all(|(x, y)| fits(x, y))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn places() {
        let m = Mac { root: "/tmp/x".into(), home: "/Users/j".into(), uid: 501 };
        assert_eq!(m.full("~/Library"), "/Users/j/Library");
        assert_eq!(m.short("/Users/j/Library"), "~/Library");
        assert_eq!(m.short("/Users/jo/Library"), "/Users/jo/Library");
        assert!(in_or_at("/a/b", "/a/b") && in_or_at("/a/b/c", "/a/b") && !in_or_at("/a/bc", "/a/b"));
        assert_eq!(tidy("/a/./b/../c//d"), "/a/c/d");
        assert_eq!(tidy("/../../x"), "/x");
        assert_eq!(up("/a/b"), "/a");
        assert_eq!(up("/a"), "/");
    }
    #[test]
    fn patterns() {
        assert!(fits("AndroidStudio*", "AndroidStudio2024.1"));
        assert!(!fits("AndroidStudio*", "Android"));
        assert!(fits("*.avd", "Pixel_8.avd"));
        assert!(path_fits("/Users/j/Library/Caches/*", "/Users/j/Library/Caches/x"));
        assert!(!path_fits("/Users/j/Library/Caches/*", "/Users/j/Library/Caches/x/y"));
    }
}
