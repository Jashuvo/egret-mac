//! Keeps the picture of the disk true while things go and come back, so that nobody waits for another look after
//! each step.
use crate::disk::Kind;
use crate::place::{in_or_at, inside, join, last, up, Mac};
use crate::scan::{scan, Node, Options, Progress, Scan, Work};

fn less(w: &mut Work, o: &Work) {
    w.documents = w.documents.saturating_sub(o.documents);
    w.designs = w.designs.saturating_sub(o.designs);
    w.media = w.media.saturating_sub(o.media);
    w.keys = w.keys.saturating_sub(o.keys);
    w.repos = w.repos.saturating_sub(o.repos);
    if w.any() + w.media == 0 {
        w.such_as.clear();
    }
}
fn more(w: &mut Work, o: &Work) {
    w.documents += o.documents;
    w.designs += o.designs;
    w.media += o.media;
    w.keys += o.keys;
    w.repos += o.repos;
    if w.such_as.is_empty() {
        w.such_as = o.such_as.clone();
    }
}

impl Node {
    fn less(&mut self, o: &Node) {
        self.size = self.size.saturating_sub(o.size);
        self.frees = self.frees.saturating_sub(o.frees);
        self.listed = self.listed.saturating_sub(o.listed);
        self.files = self.files.saturating_sub(o.files);
        self.cloud = self.cloud.saturating_sub(o.cloud);
        self.closed = self.closed.saturating_sub(o.closed);
        if let (Some(w), Some(x)) = (&mut self.work, &o.work) {
            less(w, x);
            if **w == Work::default() {
                self.work = None;
            }
        }
    }
    fn more(&mut self, o: &Node) {
        self.size += o.size;
        self.frees += o.frees;
        self.listed += o.listed;
        self.files += o.files;
        self.cloud += o.cloud;
        self.closed += o.closed;
        self.changed = self.changed.max(o.changed);
        if let Some(x) = &o.work {
            more(self.work.get_or_insert_default(), x);
        }
    }
    fn order(&mut self) {
        self.kids.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.name.cmp(&b.name)));
    }
}

/// The names on the way from the top to this place.
fn way<'a>(top: &Node, p: &'a str) -> Option<Vec<&'a str>> {
    in_or_at(p, &top.name).then(|| p[if top.name == "/" { 0 } else { top.name.len() }..].split('/').filter(|c| !c.is_empty()).collect())
}

/// Takes a place out of the picture and gives it back. Too small to be in it: `size` and `files` go from around it.
pub fn out(s: &mut Scan, p: &str, size: u64, files: u64) -> Option<Node> {
    let w = way(&s.top, p)?;
    s.projects.retain(|x| !in_or_at(&x.path, p));
    s.closed.retain(|x| !in_or_at(x, p));
    fn go(n: &mut Node, w: &[&str], small: &Node) -> Option<Node> {
        let (c, rest) = w.split_first()?;
        let i = n.kids.iter().position(|k| k.name == *c);
        let gone = match i {
            Some(i) if rest.is_empty() => Some(n.kids.remove(i)),
            Some(i) => go(&mut n.kids[i], rest, small),
            None => None,
        };
        n.less(gone.as_ref().unwrap_or(small));
        n.order();
        gone
    }
    let small = Node { name: last(p).into(), size, frees: size, listed: size, files, ..Node::default() };
    go(&mut s.top, &w, &small)
}

/// Puts something into the picture. Folders on the way that were too small to be in it come in too.
pub fn into(s: &mut Scan, p: &str, mut n: Node) {
    let Some(w) = way(&s.top, p) else { return };
    n.name = last(p).into();
    fn go(at: &mut Node, w: &[&str], n: Node) {
        at.more(&n);
        match w {
            [] => {}
            [_] => {
                at.kids.retain(|k| k.name != n.name);
                at.kids.push(n);
            }
            [c, rest @ ..] => match at.kids.iter().position(|k| k.name == *c) {
                Some(i) => go(&mut at.kids[i], rest, n),
                None => {
                    let mut d = Node { name: (*c).into(), kind: Kind::Dir, ..Node::default() };
                    go(&mut d, rest, n);
                    at.kids.push(d);
                }
            },
        }
        at.order();
    }
    go(&mut s.top, &w, n);
}

/// Something went from one place to another on the same disk, as into the Trash.
pub fn moved(s: &mut Scan, from: &str, to: &str, size: u64, files: u64) {
    let n = out(s, from, size, files).unwrap_or(Node { size, frees: size, listed: size, files, ..Node::default() });
    into(s, to, n);
}

/// Something came back to where it was. Its folder may have been too small for the picture without it; then that is
/// read anew, and what little it held is not counted twice.
pub fn back(s: &mut Scan, mac: &Mac, from: &str, to: &str, size: u64) {
    let mut gone = None;
    let mut at = up(to);
    while at.len() > 1 && crate::find::node(&s.top, at).is_none() {
        gone = Some(at);
        at = up(at);
    }
    let Some(g) = gone else { return moved(s, from, to, size, 1) };
    let n = out(s, from, size, 1).unwrap_or(Node { size, frees: size, listed: size, files: 1, ..Node::default() });
    let o = Options { open: mac.io(g), called: g.into(), skip: vec![], ..Options::whole(mac) };
    let Ok(new) = scan(&o, &Progress::default()) else { return into(s, to, n) };
    let mut new = new.top;
    use std::os::unix::fs::MetadataExt;
    new.ino = mac.io(g).symlink_metadata().map_or(0, |m| m.ino());
    out(s, g, new.size.saturating_sub(n.size), new.files.saturating_sub(n.files));
    into(s, g, new);
}

/// Looks at one place once more and puts what is there now in the picture. For a file: at the folder it lies in.
pub fn again(s: &mut Scan, mac: &Mac, p: &str) {
    let mut p = p.to_string();
    // Up to the first folder that is still there and in the picture.
    loop {
        let dir = mac.io(&p).symlink_metadata().is_ok_and(|m| m.is_dir());
        if dir && crate::find::node(&s.top, &p).is_some() || p == s.top.name || p.len() <= 1 {
            break;
        }
        p = up(&p).to_string();
    }
    if p == s.top.name || !inside(&p, &s.top.name) {
        return;
    }
    let o = Options { open: mac.io(&p), called: p.clone(), skip: vec![], ..Options::whole(mac) };
    let Ok(new) = scan(&o, &Progress::default()) else { return };
    let old = crate::find::node(&s.top, &p).cloned().unwrap_or_default();
    let mut n = new.top;
    (n.ino, n.born, n.odd) = (old.ino, old.born, old.odd);
    if n.ino == 0 {
        use std::os::unix::fs::MetadataExt;
        n.ino = mac.io(&p).symlink_metadata().map_or(0, |m| m.ino());
    }
    out(s, &p, 0, 0);
    into(s, &p, n);
    s.projects.extend(new.projects);
    s.projects.sort_by(|a, b| a.path.cmp(&b.path));
    s.closed.extend(new.closed);
}

/// Every place in the picture, largest first within its folder.
pub fn each<'a>(n: &'a Node, p: &str, f: &mut dyn FnMut(&str, &'a Node) -> bool) {
    for k in &n.kids {
        let q = join(p, &k.name);
        if f(&q, k) {
            each(k, &q, f);
        }
    }
}
