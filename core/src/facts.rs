//! All that was learned at one look, which the lists are made from.
use crate::apps::Apps;
use crate::clean::{Done, Moved, Outcome, Step};
use crate::find::{find, node, Found, Job, Phone, Volume, World};
use crate::live;
use crate::place::{in_or_at, Mac};
use crate::scan::Scan;
use crate::talks::{self, Talk};
use crate::tools::{Bins, Docker, Runtime, Sim};

#[derive(Clone)]
pub struct Facts {
    pub scan: Scan,
    pub apps: Apps,
    pub when: i64,
    pub drive: Option<String>,
    pub volume: Volume,
    pub docker: Option<Docker>,
    pub bins: Bins,
    pub sims: Vec<Sim>,
    pub runtimes: Vec<Runtime>,
    pub snapshots: Vec<String>,
    pub brew: u64,
    pub phones: Vec<Phone>,
    pub talks: Vec<Talk>,
}

impl Facts {
    pub fn found(&self, mac: &Mac, running: Vec<String>) -> Found {
        let mut apps = self.apps.clone();
        apps.running = running;
        find(&World { mac, scan: &self.scan, apps: &apps, now: self.when, drive: self.drive.clone(), volume: self.volume.clone(), docker: self.docker.clone(), bins: self.bins.clone(), sims: self.sims.clone(), runtimes: self.runtimes.clone(), snapshots: self.snapshots.clone(), brew: self.brew, phones: self.phones.clone(), talks: &self.talks })
    }

    /// Takes in what a clean-up did, without another look at the whole disk. `erased`: places something was erased in.
    pub fn after(&mut self, mac: &Mac, o: &Outcome, erased: &[String]) {
        for d in &o.done {
            self.one(d);
        }
        // What was erased may have left something standing, so those few places are read again.
        let mut e: Vec<&String> = erased.iter().collect();
        e.sort();
        e.dedup();
        let mut done: Vec<&String> = vec![];
        for p in e {
            if !done.iter().any(|d| in_or_at(p, d)) {
                live::again(&mut self.scan, mac, p);
                done.push(p);
            }
        }
    }
    fn one(&mut self, d: &Done) {
        for m in &d.moved {
            self.talks.iter_mut().for_each(|t| {
                if let Some(i) = t.bits.iter().position(|b| b.path == m.from) {
                    let b = t.bits.remove(i);
                    t.size = t.size.saturating_sub(b.size);
                    t.logs.retain(|l| !in_or_at(&l.path, &b.path));
                }
            });
            self.talks.retain(|t| !t.bits.is_empty());
            live::moved(&mut self.scan, &m.from, &m.to, m.size, 1);
        }
    }
    /// The same for whole steps, conversations included. True when a tool cleared something, so that only a new look
    /// can tell what is left.
    pub fn done(&mut self, mac: &Mac, steps: &[Step], o: &mut Outcome, now: i64) -> bool {
        // A folder went in one move, so nobody has weighed it yet. The picture knows, or it is a small one.
        for m in o.done.iter_mut().flat_map(|d| &mut d.moved).filter(|m| mac.io(&m.to).symlink_metadata().is_ok_and(|x| x.is_dir())) {
            m.size = node(&self.scan.top, &m.from).map_or_else(|| weigh(&mac.io(&m.to)), |n| n.size);
        }
        let jobs = || steps.iter().flat_map(|s| &s.way.jobs);
        let erased: Vec<String> = jobs().filter(|j| !j.trashes()).filter_map(|j| j.path().map(String::from)).collect();
        self.after(mac, o, &erased);
        if jobs().any(|j| matches!(j, Job::Squeeze { .. })) {
            self.talks = talks::talks(mac, now, &self.talks);
        }
        jobs().any(|j| matches!(j, Job::Tool(_)))
    }
    /// Things came back out of the Trash.
    pub fn returned(&mut self, mac: &Mac, all: &[Moved], now: i64) {
        for m in all {
            live::back(&mut self.scan, mac, &m.to, &m.from, m.size);
        }
        if all.iter().any(|m| talks::is_bit(mac, &m.from)) {
            self.talks = talks::talks(mac, now, &self.talks);
        }
    }
    /// What Egret had put in the Trash was erased.
    pub fn emptied(&mut self, mac: &Mac, all: &[Moved]) {
        for m in all {
            live::again(&mut self.scan, mac, &m.to);
        }
    }
}

/// What the files in a folder take together, without the folder itself.
fn weigh(p: &std::path::Path) -> u64 {
    use std::os::unix::fs::MetadataExt;
    std::fs::read_dir(p).into_iter().flatten().flatten().filter_map(|e| Some((e.path(), e.path().symlink_metadata().ok()?))).map(|(q, m)| if m.is_dir() { weigh(&q) } else { m.blocks() * 512 }).sum()
}
