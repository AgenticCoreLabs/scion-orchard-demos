//! A store may come from somebody who means harm. Its files stay inside the folder they are
//! written to, and nothing of it is run. A store that was just cloned gives all its files.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use orchard_core::change::{encode_change, ChangeEntry, FileMode};
use orchard_core::content::put_bytes;
use orchard_core::errors::ErrorCode;
use orchard_core::keys::KeySigner;
use orchard_core::ledger::now_ms;
use orchard_core::refs::{encode_move, encode_ref, MoveRecord};
use orchard_core::store::Store;
use orchard_net::brain_myfiles::myfiles_add;
use orchard_net::ci::ci_export;
use orchard_net::git::git_bundle;
use orchard_net::sync::clone_store_as;
use orchard_net::util::head_files;
use orchard_vcs::advanced::blame_file;
use orchard_vcs::door::head_of;
use orchard_vcs::proposals::{Offer, Packet};
use orchard_vcs::signed::Offered;
use orchard_vcs::work::{checkout_folder, read_folder};

const LINE: &str = "try";

struct World {
    dir: PathBuf,
    me: KeySigner,
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

impl World {
    /// A store with these files, and a copy of it that nothing was done with yet.
    fn new(tag: &str, files: &[(&str, &str)]) -> Self {
        let dir = std::env::temp_dir().join(format!("orchard-hostile-{tag}-{}-{}", std::process::id(), now_ms()));
        let me = KeySigner::generate();
        let w = Self { dir, me };
        let mut store = Store::init(&w.dir.join("main"), tag, "code", &w.me.public_key, now_ms()).unwrap();
        for (path, text) in files {
            let file = w.dir.join("work").join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        }
        read_folder(&mut store, &w.dir.join("work"), LINE, "the first files", &w.me, now_ms()).unwrap();
        w
    }

    fn open(&self, name: &str) -> Store {
        Store::open(&self.dir.join(name), false).unwrap()
    }

    fn clone_it(&self) {
        clone_store_as(&self.dir.join("main").display().to_string(), &self.dir.join("copy"), None).unwrap();
    }

    /// Puts these files on the line past every check, as a changed program could.
    fn put(&self, files: &[(&str, &[u8])]) {
        let mut store = self.open("main");
        let head = head_of(&store, LINE).unwrap().unwrap();
        let reason = put_bytes(&mut store.files, b"a change of the test").unwrap();
        let mut entries = Vec::new();
        for (path, text) in files {
            entries.push(ChangeEntry { path: path.to_string(), hash: Some(put_bytes(&mut store.files, text).unwrap()), mode: FileMode::File });
        }
        entries.sort_by(|a, b| a.path.as_bytes().cmp(b.path.as_bytes()));
        store.files.flush().unwrap();
        let offer = Offer { line: LINE, base: Some(&head), author: &self.me.key_id, reason: &reason, entries: entries.clone(), extra: BTreeMap::new(), scheduled: false };
        let packet = Packet::new(&store.id, offer).unwrap();
        let extra = BTreeMap::from([("s".to_string(), Offered::sign(&self.me, "propose", BTreeMap::new(), &packet).unwrap().to_extra(&packet, false))]);
        let (id, bytes) = encode_change(&[head], &self.me.key_id, now_ms(), &reason, &entries, &extra).unwrap();
        store.records.append("changes", &id, &bytes).unwrap();
        let m = MoveRecord { ref_name: LINE.into(), to: Some(id.clone()), kind: "land".into(), who: None, time: None, at: None, sig: None };
        store.records.append("moves", LINE, &encode_move(&m).unwrap()).unwrap();
        let moves = store.records.find("moves", LINE).unwrap().len() as i64;
        store.records.set("refs", LINE, &encode_ref(Some(&id), moves).unwrap(), None).unwrap();
    }
}

/// Every file below a folder, but not what Scion-Orchard keeps there.
fn files_in(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for e in fs::read_dir(dir).unwrap().flatten().filter(|e| e.file_name() != ".orchard") {
        let name = e.file_name().to_string_lossy().to_string();
        if e.path().is_dir() {
            out.extend(files_in(&e.path()).iter().map(|f| format!("{name}/{f}")));
        } else {
            out.push(name);
        }
    }
    out.sort();
    out
}

#[test]
fn a_checkout_stays_inside_its_folder_and_out_of_git() {
    let w = World::new("checkout", &[("plan.md", "one\n")]);
    let full = format!("{}/full.txt", w.dir.display()).replace('\\', "/");
    let mut bad = vec![(".git/hooks/post-checkout", b"#!/bin/sh\n".as_slice()), ("docs/.GIT/config", b"x\n")];
    if cfg!(windows) {
        bad.extend([("a\\..\\..\\..\\escaped.txt", b"out\n".as_slice()), (&full, b"out\n"), ("plan.md:stream", b"out\n"), ("GIT~1/config", b"x\n")]);
    }
    let good = ("docs/new.md", b"new\n".as_slice());
    w.put(&bad.iter().copied().chain([good]).collect::<Vec<_>>());
    w.clone_it();

    let folder = w.dir.join("place/work");
    fs::create_dir_all(folder.join(".git/hooks")).unwrap();
    for force in [false, true] {
        let done = checkout_folder(&w.open("copy"), &folder, LINE, force).unwrap();
        let mut told: Vec<_> = done.not_written.iter().map(|n| n.path.as_str()).collect();
        let mut names: Vec<_> = bad.iter().map(|b| b.0).collect();
        told.sort_unstable();
        names.sort_unstable();
        assert_eq!(told, names);
        assert!(done.not_written.iter().all(|n| !n.why.is_empty()));
        assert_eq!(files_in(&w.dir.join("place")), ["work/docs/new.md", "work/plan.md"]);
        assert!(!w.dir.join("escaped.txt").exists() && !w.dir.join("full.txt").exists());
    }
    // What was not written is not taken for deleted by the next read.
    fs::write(folder.join("plan.md"), "two\n").unwrap();
    let mut copy = w.open("copy");
    let read = read_folder(&mut copy, &folder, LINE, "only the plan", &w.me, now_ms()).unwrap();
    assert_eq!((read.changed, read.deleted), (1, 0));
}

#[test]
fn a_git_bundle_runs_no_hook_of_the_store() {
    let w = World::new("bundle", &[("plan.md", "one\n")]);
    let mark = w.dir.join("the-hook-ran.txt");
    let hook = format!("#!/bin/sh\necho ran > \"{}\"\n", mark.display().to_string().replace('\\', "/"));
    w.put(&[(".git/hooks/pre-commit", hook.as_bytes()), (".git/hooks/post-commit", hook.as_bytes())]);
    let e = git_bundle(&w.open("main"), LINE, &w.dir.join("out.bundle")).unwrap_err();
    assert_eq!(e.code, ErrorCode::BadPath, "{}", e.message);
    assert!(!mark.exists() && !w.dir.join("out.bundle").exists());

    let file = w.dir.join("one-more.txt");
    fs::write(&file, "one more\n").unwrap();
    let e = myfiles_add(&mut w.open("main"), &w.me, &file, None, LINE, None).unwrap_err();
    assert_eq!(e.code, ErrorCode::BadPath, "{}", e.message);
}

#[test]
fn a_store_that_was_just_cloned_or_fetched_gives_all_its_files() {
    let w = World::new("fresh", &[("plan.md", "one\n"), ("docs/a.md", "a\n")]);
    // A file that the ignore file of the store names belongs to the store all the same.
    w.put(&[(".gitignore", b"kept.log\n"), ("kept.log", b"kept\n"), ("plan.md", b"one\ntwo\n")]);
    w.clone_it();
    let names = [".gitignore", "docs/a.md", "kept.log", "plan.md"];
    // (Read-only first: a store that may not be written cannot keep the list either.)
    let copy = Store::open(&w.dir.join("copy"), true).unwrap();
    assert_eq!(head_files(&copy, LINE).unwrap().1.keys().collect::<Vec<_>>(), names);
    let lines = blame_file(&copy, LINE, "plan.md").unwrap();
    assert_eq!(lines.len(), 2);
    assert_ne!(lines[0].change, lines[1].change, "each line has the change that brought it");
    let (_, changes, files) = ci_export(&copy, LINE, &w.dir.join("ci.json"), None).unwrap();
    assert_eq!((changes, files), (2, 4));

    let bundle = w.dir.join("out.bundle");
    assert_eq!(git_bundle(&copy, LINE, &bundle).unwrap().1, 4);
    let taken = w.dir.join("taken");
    let done = Command::new("git").args(["clone", "-q", "-b", LINE]).args([&bundle, &taken]).output().unwrap();
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    let found = Command::new("git").arg("-C").arg(&taken).args(["ls-tree", "-r", "--name-only", "HEAD"]).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&found.stdout).lines().collect::<Vec<_>>(), names);
}
