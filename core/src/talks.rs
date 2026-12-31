//! Conversations with AI agents. They pile up under names nobody can read, so this gives each one its title, its
//! project and its age, and says which files belong to it.
use crate::disk::{self, Entry, Kind};
use crate::fmt::{count, day, pretty, KB, MB};
use crate::json::{self, J};
use crate::place::{join, last, Mac};
use crate::squeeze;
use std::collections::HashMap;
use std::os::unix::fs::FileExt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Maker {
    Claude,
    Codex,
    Gravity,
    GravityApp,
}

impl Maker {
    pub fn name(self) -> &'static str {
        match self {
            Maker::Claude => "Claude Code",
            Maker::Codex => "Codex",
            Maker::Gravity => "Antigravity",
            Maker::GravityApp => "Antigravity app",
        }
    }
    /// Bundle id, for the picture.
    pub fn app(self) -> &'static str {
        match self {
            Maker::Claude => "com.anthropic.claudefordesktop",
            Maker::Codex => "com.openai.codex",
            Maker::Gravity | Maker::GravityApp => "com.google.antigravity",
        }
    }
}

/// One file or folder of a conversation.
#[derive(Clone, Debug, PartialEq)]
pub struct Bit {
    pub path: String,
    pub ino: u64,
    pub size: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Talk {
    pub id: String,
    pub maker: Maker,
    pub title: String,
    /// The first thing the person said.
    pub said: String,
    /// The folder it was about, as the Mac names it, or empty.
    pub project: String,
    pub born: i64,
    pub used: i64,
    pub size: u64,
    pub files: u64,
    pub bits: Vec<Bit>,
    /// Text that has lain still long enough to be kept in less room.
    pub logs: Vec<Bit>,
    /// About how much room that would save.
    pub save: u64,
    /// Files in it that are more than talk: pictures, films, documents and whatever else was made there.
    pub made: u64,
}

/// A conversation that something wrote to so lately may still be going on.
pub const WARM: i64 = 3600;
/// Text younger than this is left as it is: it may still grow.
pub const STILL: i64 = 3 * 86_400;
/// Smaller files are not worth the work.
const WORTH: u64 = 128 * KB;

impl Talk {
    pub fn warm(&self, now: i64) -> bool {
        now - self.used < WARM
    }
    /// Why it should not go along with others, when it may hold something nobody has elsewhere.
    pub fn holds(&self) -> Option<String> {
        (self.made > 0).then(|| format!("It holds {} made in it, such as pictures, films or documents. Save what you need, then remove this one by itself.", count(self.made, "file")))
    }
    /// The short name of its project.
    pub fn about(&self, mac: &Mac) -> String {
        if self.project.is_empty() || self.project == mac.home { String::new() } else { last(&self.project).to_string() }
    }
}

const CLAUDE: &str = "~/.claude/projects";
const CODEX: &[&str] = &["~/.codex/sessions", "~/.codex/archived_sessions"];
const GRAVITY: &[(&str, Maker)] = &[("~/.gemini/antigravity-cli", Maker::Gravity), ("~/.gemini/antigravity", Maker::GravityApp), ("~/.gemini/antigravity-ide", Maker::GravityApp)];
const GRAVITY_IN: &[&str] = &["conversations", "brain", "implicit"];

fn uuid(s: &str) -> bool {
    crate::tools::uuid(s)
}
/// The id at the beginning of a file's name: "<uuid>.jsonl", "<uuid>.db-wal", "<uuid>".
fn lead(n: &str) -> Option<&str> {
    let id = n.get(..36)?;
    (uuid(id) && (n.len() == 36 || n.as_bytes()[36] == b'.')).then_some(id)
}

/// Whether a place is a whole conversation or one of its files, and nothing else. Only by this may one be taken away.
pub fn is_bit(mac: &Mac, p: &str) -> bool {
    let rest = |d: &str| p.strip_prefix(&mac.full(d)).and_then(|r| r.strip_prefix('/')).map(|r| r.split('/').collect::<Vec<_>>());
    if let Some([_, n]) = rest(CLAUDE).as_deref() {
        return lead(n).is_some_and(|_| n.len() == 36 || n.ends_with(".jsonl")) || n.starts_with("agent-") && n.ends_with(".jsonl");
    }
    for d in CODEX {
        if let Some(r) = rest(d) {
            let n = r[r.len() - 1];
            return r[..r.len() - 1].iter().all(|x| x.len() <= 4 && x.chars().all(|c| c.is_ascii_digit())) && n.starts_with("rollout-") && n.contains(".jsonl");
        }
    }
    GRAVITY.iter().any(|(d, _)| matches!(rest(d).as_deref(), Some([a, n]) if GRAVITY_IN.contains(a) && lead(n).is_some()))
}

/// Whether this is text inside a conversation, which may be kept in less room.
pub fn is_log(mac: &Mac, p: &str) -> bool {
    let mut at = p;
    loop {
        if is_bit(mac, at) {
            return texty(last(p));
        }
        if at.len() <= 1 {
            return false;
        }
        at = crate::place::up(at);
    }
}
/// Whether a file is more than the talk and its records. What is not known counts as made: better one too many kept.
fn made(n: &str) -> bool {
    let end = n.rsplit_once('.').map_or("", |x| x.1).to_ascii_lowercase();
    let number = !end.is_empty() && end.bytes().all(|b| b.is_ascii_digit());
    n != ".DS_Store" && !number && !matches!(end.as_str(), "jsonl" | "json" | "txt" | "log" | "md" | "resolved" | "pb" | "db" | "db-wal" | "db-shm" | "lock")
}
fn texty(n: &str) -> bool {
    n.rsplit_once('.').is_some_and(|(s, x)| !s.is_empty() && ["jsonl", "json", "txt", "log", "md", "html", "csv", "xml"].contains(&x))
}

struct Heap {
    maker: Maker,
    bits: Vec<Bit>,
    logs: Vec<Bit>,
    files: u64,
    size: u64,
    used: i64,
    born: i64,
    /// Where its title can be read.
    read: Vec<String>,
    project: String,
    made: u64,
}

impl Heap {
    fn new(maker: Maker) -> Heap {
        Heap { maker, bits: vec![], logs: vec![], files: 0, size: 0, used: 0, born: i64::MAX, read: vec![], project: String::new(), made: 0 }
    }
    fn file(&mut self, p: &str, e: &Entry, now: i64) {
        self.files += 1;
        self.made += made(&e.name) as u64;
        self.size += e.alloc;
        self.used = self.used.max(e.changed);
        self.born = self.born.min(e.born.min(e.changed));
        if texty(&e.name) && e.alloc >= WORTH && !e.packed && !e.cloud && e.shared.is_none_or(|s| s.of <= 1) && now - e.changed > STILL {
            self.logs.push(Bit { path: p.into(), ino: e.ino, size: e.alloc });
        }
    }
    fn dir(&mut self, mac: &Mac, p: &str, now: i64, deep: u32) -> u64 {
        let mut v = vec![];
        if deep > 24 || disk::list(&mac.io(p), &mut v).is_err() {
            return 0;
        }
        let mut sum = 0;
        for e in v.iter().filter(|e| !e.odd && !e.mount) {
            let q = join(p, &e.name);
            match e.kind {
                Kind::Dir => sum += self.dir(mac, &q, now, deep + 1),
                Kind::File => {
                    self.file(&q, e, now);
                    sum += e.alloc;
                }
                _ => {}
            }
        }
        sum
    }
    fn bit(&mut self, mac: &Mac, p: &str, e: &Entry, now: i64) {
        let size = match e.kind {
            Kind::Dir => self.dir(mac, p, now, 0),
            Kind::File => {
                self.file(p, e, now);
                e.alloc
            }
            _ => return,
        };
        self.bits.push(Bit { path: p.into(), ino: e.ino, size });
    }
}

/// All conversations on this Mac, the largest first. `old`: those of the last look, whose titles need not be read again.
pub fn talks(mac: &Mac, now: i64, old: &[Talk]) -> Vec<Talk> {
    let mut all: HashMap<String, Heap> = HashMap::new();
    let ls = |p: &str| {
        let mut v = vec![];
        let _ = disk::list(&mac.io(p), &mut v);
        v.retain(|e| !e.odd && !e.cloud && !e.mount);
        v
    };

    let base = mac.full(CLAUDE);
    for d in ls(&base).iter().filter(|e| e.kind == Kind::Dir) {
        let dir = join(&base, &d.name);
        for e in ls(&dir) {
            let p = join(&dir, &e.name);
            if !is_bit(mac, &p) {
                continue;
            }
            let mut id = lead(&e.name).map(String::from);
            // Helpers of a conversation once lay beside it, and tell in their first line whose they are.
            if id.is_none() {
                id = head(mac, &p, 4096).lines().next().and_then(|l| word(l, "sessionId")).filter(|s| uuid(s));
            }
            let Some(id) = id else { continue };
            let h = all.entry(format!("claude|{id}")).or_insert_with(|| Heap::new(Maker::Claude));
            if e.kind == Kind::File && lead(&e.name).is_some() {
                h.read.push(p.clone());
            }
            if h.project.is_empty() {
                // Only a hint: the real name stands in the conversation itself.
                h.project = format!("?{}", d.name);
            }
            h.bit(mac, &p, &e, now);
        }
    }

    for d in CODEX {
        let mut at = vec![(mac.full(d), 0)];
        while let Some((dir, deep)) = at.pop() {
            for e in ls(&dir) {
                let p = join(&dir, &e.name);
                if e.kind == Kind::Dir && deep < 3 {
                    at.push((p, deep + 1));
                } else if e.kind == Kind::File && is_bit(mac, &p) {
                    let h = all.entry(format!("codex|{}", e.name)).or_insert_with(|| Heap::new(Maker::Codex));
                    h.read.push(p.clone());
                    h.bit(mac, &p, &e, now);
                }
            }
        }
    }

    let mut said: HashMap<String, (String, String)> = HashMap::new();
    for (d, maker) in GRAVITY {
        for sub in GRAVITY_IN {
            let dir = mac.full(&format!("{d}/{sub}"));
            for e in ls(&dir) {
                let Some(id) = lead(&e.name) else { continue };
                let p = join(&dir, &e.name);
                let h = all.entry(format!("{d}|{id}")).or_insert_with(|| Heap::new(*maker));
                if *sub == "brain" && e.kind == Kind::Dir {
                    h.read.push(p.clone());
                }
                h.bit(mac, &p, &e, now);
            }
        }
        // Its own list of what was typed, one line each.
        if let Some(t) = mac.read(&mac.full(&format!("{d}/history.jsonl")), 16 * MB) {
            for l in t.lines() {
                let Some(j) = json::read(l) else { continue };
                let first = |k: &[&str]| k.iter().map(|k| j.get(k).str()).find(|s| !s.is_empty()).unwrap_or("").to_string();
                let id = first(&["conversationId", "conversation_id", "sessionId", "id"]);
                let text = first(&["display", "prompt", "text", "input", "title", "content"]);
                if uuid(&id) && !text.starts_with('/') {
                    said.entry(format!("{d}|{id}")).or_insert((text, first(&["workspace", "workspacePath", "project", "cwd"])));
                }
            }
        }
    }

    let known: HashMap<&str, &Talk> = old.iter().map(|t| (t.id.as_str(), t)).collect();
    let mut v: Vec<(String, Heap)> = all.into_iter().filter(|(_, h)| h.files > 0 && h.size > 0).collect();
    v.sort_by(|a, b| b.1.size.cmp(&a.1.size).then_with(|| a.0.cmp(&b.0)));
    let one = |(id, h): &(String, Heap)| -> Talk {
        let mut t = Talk { id: id.clone(), maker: h.maker, title: String::new(), said: String::new(), project: String::new(), born: h.born.min(h.used), used: h.used, size: h.size, files: h.files, bits: h.bits.clone(), logs: h.logs.clone(), save: 0, made: h.made };
        t.bits.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.path.cmp(&b.path)));
        t.logs.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.path.cmp(&b.path)));
        if let Some(o) = known.get(id.as_str()).filter(|o| o.used == t.used && o.files == t.files) {
            (t.title, t.said, t.project) = (o.title.clone(), o.said.clone(), o.project.clone());
            if o.logs == t.logs {
                t.save = o.save;
                return t;
            }
        } else {
            name(mac, h, &mut t, said.get(id));
        }
        t.save = squeeze::saves(mac, &t.logs);
        t
    };
    let n = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 6);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut out: Vec<(usize, Talk)> = std::thread::scope(|s| {
        let hands: Vec<_> = (0..n)
            .map(|_| {
                s.spawn(|| {
                    let mut mine = vec![];
                    loop {
                        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        match v.get(i) {
                            Some(x) => mine.push((i, one(x))),
                            None => return mine,
                        }
                    }
                })
            })
            .collect();
        hands.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect()
    });
    out.sort_by_key(|x| x.0);
    out.into_iter().map(|x| x.1).collect()
}

// ---- titles -------------------------------------------------------------------------------------------------------------

fn head(mac: &Mac, p: &str, most: usize) -> String {
    part(mac, p, 0, most)
}
fn part(mac: &Mac, p: &str, from: u64, most: usize) -> String {
    let Ok(f) = std::fs::File::open(mac.io(p)) else { return String::new() };
    let mut b = vec![0u8; most];
    let mut n = 0;
    while n < most {
        match f.read_at(&mut b[n..], from + n as u64) {
            Ok(0) | Err(_) => break,
            Ok(k) => n += k,
        }
    }
    b.truncate(n);
    String::from_utf8_lossy(&b).into_owned()
}

/// The text behind `"key":` in a line, without reading the whole of it: such lines can be very long.
fn word(l: &str, key: &str) -> Option<String> {
    let at = l.find(&format!("\"{key}\":"))? + key.len() + 3;
    let r = l[at..].trim_start().strip_prefix('"')?;
    let mut end = 0;
    let b = r.as_bytes();
    while end < b.len() && b[end] != b'"' {
        end += if b[end] == b'\\' { 2 } else { 1 };
    }
    if end >= b.len() {
        return None;
    }
    json::read(&format!("\"{}\"", r.get(..end)?)).map(|j| j.str().to_string())
}

/// What a person typed, without what tools put around it. Empty when nothing of the person's is left.
fn typed(t: &str) -> String {
    let mut t = t.trim().to_string();
    for (a, b) in [("<system-reminder>", "</system-reminder>"), ("<ADDITIONAL_METADATA>", "</ADDITIONAL_METADATA>"), ("<environment_context>", "</environment_context>"), ("<user_instructions>", "</user_instructions>"), ("<USER_SETTINGS_CHANGE>", "</USER_SETTINGS_CHANGE>"), ("<ide_opened_file>", "</ide_opened_file>"), ("<ide_selection>", "</ide_selection>")] {
        while let Some(i) = t.find(a) {
            let end = t[i..].find(b).map_or(t.len(), |j| i + j + b.len());
            t.replace_range(i..end, " ");
        }
    }
    let t = t.replace("<USER_REQUEST>", " ").replace("</USER_REQUEST>", " ");
    let t = t.trim();
    if t.starts_with("<command-") || t.starts_with("<local-command") || t.starts_with("Caveat:") || t.starts_with("This session is being continued") || t.starts_with("[Request interrupted") || t.starts_with("<task-notification") || t.starts_with("# AGENTS.md") || t.starts_with("Warmup") {
        return String::new();
    }
    let mut out = String::new();
    for w in t.split_whitespace() {
        if out.len() + w.len() > 400 {
            out.push('…');
            break;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(w);
    }
    out
}

/// All the text of a message, however its maker wraps it.
fn texts(j: &J) -> String {
    match j {
        J::Str(s) => s.clone(),
        J::List(l) => l.iter().filter(|x| ["text", "input_text", ""].contains(&x.get("type").str())).map(|x| if let J::Str(s) = x { s.clone() } else { x.get("text").str().to_string() }).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" "),
        _ => String::new(),
    }
}

/// Short enough for one line of a list.
fn short(t: &str) -> String {
    let t = t.trim().trim_start_matches(['#', '*', ' ']);
    let end = t.find(['\n', '\r']).unwrap_or(t.len());
    let t = &t[..end];
    if t.chars().count() <= 90 {
        return t.trim().into();
    }
    let cut: String = t.chars().take(88).collect();
    let cut = cut.rsplit_once(' ').map_or(cut.as_str(), |x| x.0);
    format!("{}…", cut.trim_end_matches([',', '.', ';', ':', ' ']))
}

fn name(mac: &Mac, h: &Heap, t: &mut Talk, said: Option<&(String, String)>) {
    const HEAD: usize = 256 * 1024;
    const TAIL: usize = 96 * 1024;
    let mut own = String::new();
    match h.maker {
        Maker::Claude => {
            for p in &h.read {
                let a = head(mac, p, HEAD);
                let len = mac.io(p).metadata().map_or(0, |m| m.len());
                let z = if len > a.len() as u64 { part(mac, p, len.saturating_sub(TAIL as u64).max(a.len() as u64), TAIL) } else { String::new() };
                let (mut custom, mut ai, mut sum) = (String::new(), String::new(), String::new());
                for l in a.lines().chain(z.lines()) {
                    let start = l.get(..l.len().min(400)).unwrap_or("");
                    let is = |k: &str| start.contains(&format!("\"type\":\"{k}\""));
                    let set = |to: &mut String, key: &str| {
                        if let Some(w) = word(l, key).filter(|w| !w.trim().is_empty()) {
                            *to = w;
                        }
                    };
                    if is("custom-title") {
                        set(&mut custom, "customTitle");
                    } else if is("ai-title") {
                        set(&mut ai, "aiTitle");
                    } else if is("summary") {
                        set(&mut sum, "summary");
                    } else if t.said.is_empty() && l.contains("\"type\":\"user\"") && !l.contains("\"isMeta\":true") {
                        if let Some(j) = json::read(l) {
                            t.said = typed(&texts(j.get("message").get("content")));
                        }
                    }
                    if t.project.is_empty() {
                        t.project = word(l, "cwd").filter(|c| c.starts_with('/')).unwrap_or_default();
                    }
                }
                own = [custom, ai, sum].into_iter().find(|s| !s.is_empty()).unwrap_or(own);
            }
        }
        Maker::Codex => {
            for p in &h.read {
                for l in head(mac, p, HEAD).lines() {
                    if t.project.is_empty() {
                        t.project = word(l, "cwd").filter(|c| c.starts_with('/')).unwrap_or_default();
                    }
                    if !t.said.is_empty() || !l.contains("user") {
                        continue;
                    }
                    let Some(j) = json::read(l) else { continue };
                    let m = if *j.get("payload") == J::Null { &j } else { j.get("payload") };
                    let text = if m.get("type").str() == "user_message" { m.get("message").str().to_string() } else if m.get("role").str() == "user" { texts(m.get("content")) } else { continue };
                    t.said = typed(&text);
                }
            }
        }
        Maker::Gravity | Maker::GravityApp => {
            if let Some((s, w)) = said {
                t.said = typed(s);
                t.project = w.strip_prefix("file://").unwrap_or(w).to_string();
            }
            for p in &h.read {
                for f in ["implementation_plan.md", "task.md", "walkthrough.md"] {
                    if own.is_empty() {
                        own = head(mac, &join(p, f), 4096).lines().find_map(|l| l.strip_prefix("# ")).map(|x| x.trim().to_string()).filter(|x| !["Task", "Tasks", "Implementation Plan", "Walkthrough", "Plan", "Task List"].contains(&x.as_str())).unwrap_or_default();
                    }
                }
                for f in ["transcript.jsonl", "transcript_full.jsonl"] {
                    if !t.said.is_empty() {
                        break;
                    }
                    for l in head(mac, &format!("{p}/.system_generated/logs/{f}"), HEAD).lines() {
                        if !(l.contains("USER") || l.contains("\"user\"")) {
                            continue;
                        }
                        let Some(j) = json::read(l) else { continue };
                        if !["type", "source", "role"].iter().any(|k| j.get(k).str().to_uppercase().contains("USER")) {
                            continue;
                        }
                        t.said = typed(&["content", "text", "message", "input"].iter().map(|k| texts(j.get(k))).find(|x| !x.is_empty()).unwrap_or_default());
                        if !t.said.is_empty() {
                            break;
                        }
                    }
                }
            }
        }
    }
    if t.project.is_empty() {
        // "-Users-me-code-app" can't be read back with certainty, but its end tells enough.
        if let Some(d) = h.project.strip_prefix('?') {
            let home = mac.home.replace(['/', '.'], "-");
            let rest = d.strip_prefix(&home).unwrap_or(d).trim_start_matches('-');
            t.project = if rest.is_empty() { mac.home.clone() } else { rest.to_string() };
        }
    }
    t.title = short(if own.trim().is_empty() { &t.said } else { &own });
    if t.title.is_empty() {
        let about = t.about(mac);
        t.title = if about.is_empty() { format!("Untitled, from {}", day(t.born)) } else { format!("{}, from {}", pretty(&about), day(t.born)) };
    }
}

/// "38 conversations, 11 GB" for a heading.
pub fn sum(v: &[Talk]) -> String {
    format!("{}, {}", count(v.len() as u64, "conversation"), crate::fmt::size(v.iter().map(|t| t.size).sum()))
}

#[cfg(test)]
mod tests {
    use super::*;
    const ID: &str = "0a1b2c3d-0000-4000-8000-0123456789ab";
    fn mac() -> Mac {
        Mac { root: "/nowhere".into(), home: "/Users/j".into(), uid: 501 }
    }
    #[test]
    fn only_conversations_are_conversations() {
        let m = mac();
        for p in [format!("~/.claude/projects/-Users-j-x/{ID}.jsonl"), format!("~/.claude/projects/-Users-j-x/{ID}"), "~/.claude/projects/x/agent-ab12.jsonl".into(), format!("~/.codex/sessions/2026/12/31/rollout-2026-12-31T10-00-00-{ID}.jsonl"), "~/.codex/archived_sessions/rollout-1.jsonl".into(), format!("~/.gemini/antigravity-cli/brain/{ID}"), format!("~/.gemini/antigravity-cli/conversations/{ID}.db"), format!("~/.gemini/antigravity-cli/conversations/{ID}.db-wal"), format!("~/.gemini/antigravity/conversations/{ID}.pb")] {
            assert!(is_bit(&m, &m.full(&p)), "{p}");
        }
        for p in ["~/.claude/projects", "~/.claude/projects/x", "~/.claude/projects/x/memory", "~/.claude/projects/x/memory/MEMORY.md", "~/.claude/projects/x/notes.jsonl", "~/.claude/projects/x/0a1b2c3d.jsonl", "~/.claude/settings.json", "~/.codex/auth.json", "~/.codex/sessions", "~/.codex/sessions/2026", "~/.codex/sessions/2026/12", "~/.codex/sessions/2026/12/x.jsonl", "~/.codex/archived_sessions", "~/.gemini/antigravity-cli", "~/.gemini/antigravity-cli/brain", "~/.gemini/antigravity-cli/settings.json", "~/.gemini/antigravity-cli/knowledge/0a1b2c3d-0000-4000-8000-0123456789ab", "/Users/k/.claude/projects/x/0a1b2c3d-0000-4000-8000-0123456789ab.jsonl"] {
            assert!(!is_bit(&m, &m.full(p)), "{p}");
        }
        // The files of a conversation are taken with it, not one by one, but its text may be squeezed.
        assert!(is_log(&m, &m.full(&format!("~/.claude/projects/x/{ID}/subagents/agent-1.jsonl"))));
        assert!(is_log(&m, &m.full(&format!("~/.claude/projects/x/{ID}.jsonl"))));
        assert!(!is_log(&m, &m.full(&format!("~/.gemini/antigravity-cli/conversations/{ID}.db"))));
        assert!(!is_log(&m, &m.full("~/Documents/a.txt")));
        assert!(!is_log(&m, &m.full("~/.claude/projects/x/memory/MEMORY.md")));
    }
    #[test]
    fn what_a_person_typed() {
        assert_eq!(typed("  fix\n the   test "), "fix the test");
        assert_eq!(typed("<system-reminder>be good</system-reminder>\nhello"), "hello");
        assert_eq!(typed("<command-name>/clear</command-name>"), "");
        assert_eq!(typed("<USER_REQUEST>\nmake a game\n</USER_REQUEST>\n<ADDITIONAL_METADATA>x</ADDITIONAL_METADATA>"), "make a game");
        assert_eq!(word(r#"{"a":1,"cwd":"/Users/j/a \"b\"","x":2}"#, "cwd").unwrap(), "/Users/j/a \"b\"");
        assert_eq!(word(r#"{"cwd":"/Users/j"#, "cwd"), None);
        assert_eq!(short(&"word ".repeat(40)).chars().last(), Some('…'));
    }
}
