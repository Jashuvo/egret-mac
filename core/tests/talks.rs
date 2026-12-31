//! Conversations with AI agents: their names, taking them away and back, and keeping them in less room.
mod common;
use common::*;
use egret_core::clean::{self, Step};
use egret_core::find::{Job, Way};
use egret_core::keep;
use egret_core::remove::Going;
use egret_core::rules::Back;
use egret_core::squeeze;
use egret_core::talks::{talks, Maker, Talk};
use std::os::unix::fs::MetadataExt;

const A: &str = "0a1b2c3d-0000-4000-8000-0123456789ab";
const B: &str = "1a1b2c3d-0000-4000-8000-0123456789ab";
const C: &str = "2a1b2c3d-0000-4000-8000-0123456789ab";

fn step(jobs: Vec<Job>) -> Step {
    Step { title: "x".into(), app: String::new(), way: Way { name: String::new(), gone: String::new(), frees: 0, back: Back::Never, jobs } }
}
fn run(f: &Fake, jobs: Vec<Job>) -> clean::Done {
    clean::run(&f.mac, &[step(jobs)], f, &Going::default(), &|_, _| {}).done.remove(0)
}
fn away(t: &Talk) -> Vec<Job> {
    t.bits.iter().map(|b| Job::Talk { path: b.path.clone(), ino: b.ino }).collect()
}
fn smaller(t: &Talk) -> Vec<Job> {
    t.logs.iter().map(|b| Job::Squeeze { path: b.path.clone(), ino: b.ino }).collect()
}

fn some() -> Fake {
    let f = Fake::new();
    let p = "~/.claude/projects/-Users-j-code-game";
    f.text(&format!("{p}/{A}.jsonl"), format!("{{\"type\":\"permission-mode\",\"x\":1}}\n{{\"type\":\"user\",\"isMeta\":true,\"cwd\":\"/Users/j/code/game\",\"message\":{{\"role\":\"user\",\"content\":\"<command-name>/x</command-name>\"}}}}\n{{\"parentUuid\":null,\"type\":\"user\",\"message\":{{\"role\":\"user\",\"content\":[{{\"type\":\"text\",\"text\":\"<system-reminder>no</system-reminder> make the dragon fly\"}}]}},\"cwd\":\"/Users/j/code/game\"}}\n{}{{\"type\":\"ai-title\",\"aiTitle\":\"Dragon flight\",\"sessionId\":\"{A}\"}}\n", "{\"type\":\"assistant\",\"n\":0}\n".repeat(30_000)));
    f.file(&format!("{p}/{A}/subagents/agent-1.jsonl"), 3 * MB).file(&format!("{p}/{A}/tool-results/b1.txt"), MB);
    f.text(&format!("{p}/{B}.jsonl"), "{\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":\"why is the disk full\"},\"cwd\":\"/Users/j\"}\n");
    f.text(&format!("{p}/memory/MEMORY.md"), "- keep me").text(&format!("{p}/agent-77.jsonl"), format!("{{\"sessionId\":\"{B}\",\"type\":\"user\"}}\n"));
    let g = "~/.gemini/antigravity-cli";
    f.text(&format!("{g}/brain/{C}/implementation_plan.md"), "# Neon racing game\nx").file(&format!("{g}/brain/{C}/clip.mp4"), 9 * MB).file(&format!("{g}/conversations/{C}.db"), 2 * MB);
    f.text(&format!("{g}/brain/{A}/.system_generated/logs/transcript.jsonl"), "{\"source\":\"USER_EXPLICIT\",\"type\":\"USER_INPUT\",\"content\":\"<USER_REQUEST>\\ndraw a cat\\n</USER_REQUEST>\"}\n").text(&format!("{g}/settings.json"), "{}");
    f.text(&format!("{g}/history.jsonl"), format!("{{\"display\":\"race\",\"timestamp\":1,\"workspace\":\"/Users/j/neon\",\"conversationId\":\"{C}\"}}\n"));
    f.text(&format!("~/.codex/sessions/2026/12/30/rollout-2026-12-30T10-00-00-{A}.jsonl"), "{\"type\":\"session_meta\",\"payload\":{\"id\":\"x\",\"cwd\":\"/Users/j/web\"}}\n{\"type\":\"response_item\",\"payload\":{\"type\":\"message\",\"role\":\"user\",\"content\":[{\"type\":\"input_text\",\"text\":\"<environment_context>x</environment_context>\"}]}}\n{\"type\":\"event_msg\",\"payload\":{\"type\":\"user_message\",\"message\":\"fix the header\"}}\n");
    f.old("~/.claude", 30).old("~/.codex", 5).old(g, 90);
    f
}

#[test]
fn each_has_its_name() {
    let f = some();
    let v = talks(&f.mac, f.now, &[]);
    let by = |t: &str| v.iter().find(|x| x.title == t).unwrap_or_else(|| panic!("no {t} in {:?}", v.iter().map(|x| &x.title).collect::<Vec<_>>()));
    assert_eq!(v.len(), 5);
    let d = by("Dragon flight");
    assert_eq!((d.said.as_str(), d.project.as_str(), d.maker, d.files, d.bits.len()), ("make the dragon fly", "/Users/j/code/game", Maker::Claude, 3, 2));
    assert!(near(d.size, 4 * MB + 750_000) && d.logs.len() == 3 && d.save > 3 * MB, "{d:?}");
    let w = by("why is the disk full");
    // Its helper of old lies beside it and belongs to it.
    assert_eq!((w.bits.len(), w.about(&f.mac)), (2, String::new()));
    assert_eq!((by("Neon racing game").project.as_str(), by("Neon racing game").said.as_str()), ("/Users/j/neon", "race"));
    assert_eq!(by("draw a cat").maker, Maker::Gravity);
    assert_eq!((by("fix the header").maker, by("fix the header").project.as_str()), (Maker::Codex, "/Users/j/web"));
    assert_eq!(v[0].title, "Neon racing game");
    // What was read once comes from the notes, and those survive being written.
    let kept: Vec<Talk> = keep::read(&keep::write(&v)).unwrap();
    assert_eq!(kept, v);
    assert_eq!(talks(&f.mac, f.now, &kept), v);
}

#[test]
fn gone_and_back() {
    let f = some();
    let before = f.all();
    let v = talks(&f.mac, f.now, &[]);
    let mut moved = vec![];
    for t in &v {
        let d = run(&f, away(t));
        assert!(d.left.is_empty() && d.moved.len() == t.bits.len(), "{d:?}");
        moved.extend(d.moved);
    }
    assert!(talks(&f.mac, f.now, &[]).is_empty());
    for p in ["~/.claude/projects/-Users-j-code-game/memory/MEMORY.md", "~/.gemini/antigravity-cli/settings.json", "~/.gemini/antigravity-cli/history.jsonl"] {
        assert!(f.there(p));
    }
    for m in &moved {
        clean::put_back(&f.mac, m).unwrap();
    }
    assert_eq!(f.all(), before);
}

#[test]
fn what_is_no_conversation_stays() {
    let f = some();
    let ino = |p: &str| f.io(p).metadata().unwrap().ino();
    for p in ["~/.claude/projects", "~/.claude/projects/-Users-j-code-game", "~/.claude/projects/-Users-j-code-game/memory", "~/.gemini/antigravity-cli/settings.json", "~/.gemini/antigravity-cli/brain", "~/Documents"] {
        for j in [Job::Talk { path: f.mac.full(p), ino: ino(p) }, Job::Squeeze { path: f.mac.full(p), ino: ino(p) }] {
            let d = run(&f, vec![j]);
            assert!(d.moved.is_empty() && d.left.len() == 1, "{p}");
        }
    }
    // The other way in is as closed as it was.
    let p = format!("~/.claude/projects/-Users-j-code-game/{A}.jsonl");
    assert!(run(&f, vec![Job::Trash { path: f.mac.full(&p), ino: ino(&p) }]).moved.is_empty());
    // One that a program has open stays too.
    let n = ino(&p);
    let mut f = f;
    f.open = vec![(p.clone(), "claude".into())];
    assert!(run(&f, vec![Job::Talk { path: f.mac.full(&p), ino: n }]).moved.is_empty());
    assert!(run(&f, vec![Job::Squeeze { path: f.mac.full(&p), ino: n }]).squeezed.0 == 0);
}

#[test]
fn less_room_and_not_a_letter_lost() {
    let f = some();
    let p = format!("~/.claude/projects/-Users-j-code-game/{A}/subagents/agent-1.jsonl");
    f.begins(&p, 100_000, b"{\"type\":\"user\"}");
    f.old(&p, 30);
    let (was, meta) = (std::fs::read(f.io(&p)).unwrap(), f.io(&p).metadata().unwrap());
    let v = talks(&f.mac, f.now, &[]);
    let t = v.iter().find(|t| t.title == "Dragon flight").unwrap();
    let d = run(&f, smaller(t));
    assert!(d.squeezed.0 == 2 && near(d.squeezed.1, 4 * MB), "{d:?}");
    let now = f.io(&p).metadata().unwrap();
    assert_eq!(std::fs::read(f.io(&p)).unwrap(), was);
    assert_eq!((now.mtime(), now.mode(), now.len()), (meta.mtime(), meta.mode(), meta.len()));
    assert!(now.blocks() < 100 && squeeze::left_over(&f.mac).is_empty());
}

#[test]
fn when_it_goes_wrong_the_file_is_as_it_was() {
    let p = format!("~/.claude/projects/-Users-j-code-game/{A}/subagents/agent-1.jsonl");
    let tricks: Vec<(&str, Trick)> = vec![
        ("another letter", Box::new(|_, _, b| {
            use std::os::unix::fs::FileExt;
            std::fs::OpenOptions::new().write(true).open(b).unwrap().write_all_at(b"x", 2_000_000).unwrap();
        })),
        ("cut short", Box::new(|_, _, b| std::fs::OpenOptions::new().write(true).open(b).unwrap().set_len(100).unwrap())),
        ("not there", Box::new(|_, _, b| std::fs::remove_file(b).unwrap())),
        ("a link", Box::new(|_, a, b| {
            std::fs::remove_file(b).unwrap();
            std::os::unix::fs::symlink(a, b).unwrap();
        })),
        ("written to meanwhile", Box::new(|_, a, _| {
            use std::io::Write;
            std::fs::OpenOptions::new().append(true).open(a).unwrap().write_all(b"more").unwrap();
        })),
        ("changed places meanwhile", Box::new(|_, a, _| {
            let c = std::fs::read(a).unwrap();
            std::fs::remove_file(a).unwrap();
            std::fs::write(a, c).unwrap();
        })),
        ("open to others", Box::new(|_, _, b| std::fs::set_permissions(b, std::os::unix::fs::PermissionsExt::from_mode(0o777)).unwrap())),
    ];
    for (what, t) in tricks {
        let mut f = some();
        let ino = f.io(&p).metadata().unwrap().ino();
        f.trick = Some(t);
        let d = run(&f, vec![Job::Squeeze { path: f.mac.full(&p), ino }]);
        assert!(d.squeezed.0 == 0 && d.left.len() == 1, "{what}: {d:?}");
        let b = std::fs::read(f.io(&p)).unwrap();
        assert!(b.len() == 3 * MB as usize + if what.starts_with("written") { 4 } else { 0 } && b[..3 * MB as usize].iter().all(|x| *x == 0), "{what}");
        assert!(squeeze::left_over(&f.mac).is_empty(), "{what}");
    }
    // Young text is left to grow.
    let f = some();
    f.old(&p, 1);
    let ino = f.io(&p).metadata().unwrap().ino();
    assert_eq!(run(&f, vec![Job::Squeeze { path: f.mac.full(&p), ino }]).squeezed.0, 0);
    // A second name would lose touch with the first.
    f.old(&p, 30).hard("~/Documents/second.jsonl", &p);
    assert_eq!(run(&f, vec![Job::Squeeze { path: f.mac.full(&p), ino }]).squeezed.0, 0);
    // A log some program has open is left alone, and so is one that only a link leads to.
    let mut f = some();
    let ino = f.io(&p).metadata().unwrap().ino();
    f.open = vec![(p.clone(), "claude".into())];
    let d = run(&f, vec![Job::Squeeze { path: f.mac.full(&p), ino }]);
    assert!(d.squeezed.0 == 0 && d.left[0].1.contains("claude is using it"), "{d:?}");
    f.open.clear();
    let dir = f.io("~/.claude/projects/-Users-j-code-game");
    std::fs::rename(&dir, f.io("~/elsewhere")).unwrap();
    std::os::unix::fs::symlink(f.io("~/elsewhere"), &dir).unwrap();
    assert_eq!(run(&f, vec![Job::Squeeze { path: f.mac.full(&p), ino }]).squeezed.0, 0);
    // Something is written to it at the very moment it changes places: that must not be lost.
    let f = some();
    let ino = f.io(&p).metadata().unwrap().ino();
    *f.at_swap.borrow_mut() = Some(Box::new(|_, a, _| {
        use std::io::Write;
        std::fs::OpenOptions::new().append(true).open(a).unwrap().write_all(b"the last word").unwrap();
    }));
    let d = run(&f, vec![Job::Squeeze { path: f.mac.full(&p), ino }]);
    assert!(d.squeezed.0 == 0 && d.left.len() == 1, "{d:?}");
    assert!(std::fs::read(f.io(&p)).unwrap().ends_with(b"the last word") && f.io(&p).metadata().unwrap().ino() == ino);
    assert!(squeeze::left_over(&f.mac).is_empty());
}
