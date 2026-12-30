//! `shelf` and `bisect` keep their own files in the working folder. No command that reads or
//! writes the files of the project takes them for files of the project.

use orchard_core::change::{ChangeEntry, FileMode};
use orchard_core::content::put_bytes;
use orchard_core::errors::ErrorCode;
use orchard_core::keys::KeySigner;
use orchard_core::registry::load_checked_register;
use orchard_core::rulebook::set_rules;
use orchard_core::enc::Value;
use orchard_core::store::Store;
use orchard_vcs::advanced::{bisect_reset, bisect_start, bisect_status, bisect_step, shelf_apply, shelf_drop, shelf_list, shelf_save};
use orchard_vcs::door::{note_staged, propose_in};
use orchard_vcs::proposals::{Offer, Packet};
use orchard_vcs::work::{checkout_folder, folder_status, load_folder_state, read_folder, resolve_version, save_folder_state};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

const SHELF_FILE: &str = ".orchard-shelves/before/a.txt";
const BISECT_FILE: &str = ".orchard-bisect.json";

struct World {
    root: PathBuf,
    store: Store,
    me: KeySigner,
    now: i64,
}

impl World {
    fn new(label: &str) -> Self {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let root = std::env::temp_dir().join(format!("orchard-helpers-{label}-{nanos}"));
        fs::create_dir_all(root.join("work")).unwrap();
        let me = KeySigner::generate();
        let store = Store::init(&root.join("store"), "demo", "code", &me.public_key, 1_700_000_000_000).unwrap();
        let reg = load_checked_register(&store.records, &store.id, &store.genesis.owner).unwrap();
        let trusted = BTreeMap::from([("trusted".to_string(), Value::List(vec![Value::Text("owner".to_string())]))]);
        set_rules(&store.records, &store.id, &reg, &me, trusted, 1_700_000_001_000).unwrap();
        Self { root, store, me, now: 1_700_000_002_000 }
    }

    fn work(&self) -> PathBuf {
        self.root.join("work")
    }

    fn put(&self, rel: &str, text: &str) {
        let full = self.work().join(rel);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(full, text).unwrap();
    }

    fn text(&self, rel: &str) -> String {
        fs::read_to_string(self.work().join(rel)).unwrap()
    }

    fn read(&mut self, line: &str) -> orchard_core::errors::Result<orchard_vcs::work::ReadResult> {
        self.now += 1000;
        let work = self.work();
        read_folder(&mut self.store, &work, line, "a change of the test", &self.me, self.now)
    }

    fn head(&self) -> String {
        resolve_version(&self.store, "main").unwrap()
    }

    fn stored(&self) -> Vec<String> {
        self.store.files_at(Some(&self.head())).unwrap().into_keys().collect()
    }

    /// A shelf named "before", and an open bisect over the two last changes.
    fn open_both(&self) {
        shelf_save(&self.work(), "before").unwrap();
        let first = self.store.change(&self.head()).unwrap().unwrap().parents[0].clone();
        bisect_start(&self.store, &self.work(), "main", &first, &self.head()).unwrap();
        assert!(self.work().join(SHELF_FILE).is_file() && self.work().join(BISECT_FILE).is_file());
    }

    /// Puts files on the line as a build did that still took these files in.
    fn land(&mut self, files: &[(&str, &str)]) {
        self.now += 1000;
        let reason = put_bytes(&mut self.store.files, b"an early build took these in").unwrap();
        let entries: Vec<ChangeEntry> = files
            .iter()
            .map(|(path, text)| ChangeEntry { path: (*path).to_string(), hash: Some(put_bytes(&mut self.store.files, text.as_bytes()).unwrap()), mode: FileMode::File })
            .collect();
        note_staged(&self.store, &self.me.key_id, entries.iter().filter_map(|e| e.hash.as_deref()).chain([reason.as_str()])).unwrap();
        let base = self.head();
        let offer = Offer { line: "main", base: Some(&base), author: &self.me.key_id, reason: &reason, entries, extra: BTreeMap::new(), scheduled: false };
        let packet = Packet::new(&self.store.id, offer).unwrap();
        let answer = propose_in(&mut self.store, &self.me, &packet, None, self.now).unwrap();
        assert_eq!(answer.state, "landed");
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// A project with two changes on its line.
fn project(label: &str) -> World {
    let mut w = World::new(label);
    w.put("a.txt", "one\n");
    w.put("src/b.txt", "b\n");
    w.read("main").unwrap();
    w.put("a.txt", "two\n");
    w.read("main").unwrap();
    w
}

#[test]
fn status_and_read_do_not_take_a_shelf_or_a_bisect_for_files_of_the_project() {
    let mut w = project("read");
    w.open_both();
    // Somebody who stands in a folder of the project has the shelf there.
    shelf_save(&w.work().join("src"), "inner").unwrap();

    let status = folder_status(&w.store, &w.work(), None).unwrap();
    assert!(status.clean && status.ignored.is_empty(), "{status:?}");
    assert_eq!(w.read("main").unwrap_err().code, ErrorCode::NoChange);

    w.put("a.txt", "three\n");
    let status = folder_status(&w.store, &w.work(), None).unwrap();
    assert_eq!((status.added.len(), status.changed.as_slice(), status.deleted.len()), (0, ["a.txt".to_string()].as_slice(), 0));
    let r = w.read("main").unwrap();
    assert_eq!((r.added, r.changed, r.deleted, r.ignored.len()), (0, 1, 0, 0));
    assert_eq!(w.stored(), ["a.txt", "src/b.txt"]);

    // Both still work.
    assert_eq!(shelf_list(&w.work()).unwrap().len(), 1);
    shelf_apply(&w.work(), "before").unwrap();
    assert_eq!(w.text("a.txt"), "two\n");
    assert!(bisect_status(&w.work()).unwrap().is_some());
    assert!(bisect_reset(&w.work()).unwrap());
    shelf_drop(&w.work(), "before").unwrap();
    assert!(shelf_list(&w.work()).unwrap().is_empty());
}

#[test]
fn a_file_with_a_name_that_only_looks_like_one_is_read() {
    let mut w = project("names");
    let near = [".orchard-shelves.txt", "docs/orchard-shelves/a.md", "orchard-bisect.json"];
    for rel in near {
        w.put(rel, "a file of the project\n");
    }
    assert_eq!(w.read("main").unwrap().added, near.len());
    assert!(near.iter().all(|rel| w.stored().contains(&(*rel).to_string())));
}

#[test]
fn a_store_that_holds_such_files_is_cleaned_by_a_read_and_harms_no_shelf() {
    let mut w = project("early");
    w.open_both();
    let mine = (w.text(SHELF_FILE), w.text(BISECT_FILE));
    w.land(&[(SHELF_FILE, "the shelf of somebody else\n"), (BISECT_FILE, "{}\n")]);
    assert!(w.stored().contains(&SHELF_FILE.to_string()));

    // A checkout writes none of them over your own, also with force.
    for force in [false, true] {
        checkout_folder(&w.store, &w.work(), "main", force).unwrap();
        assert_eq!((w.text(SHELF_FILE), w.text(BISECT_FILE)), mine);
    }
    // They do not belong to the project: the next read takes them out of the line, not of the folder.
    let status = folder_status(&w.store, &w.work(), None).unwrap();
    assert_eq!(status.deleted, [BISECT_FILE, SHELF_FILE]);
    assert_eq!(w.read("main").unwrap().deleted, 2);
    assert_eq!(w.stored(), ["a.txt", "src/b.txt"]);
    assert_eq!((w.text(SHELF_FILE), w.text(BISECT_FILE)), mine);
    assert!(folder_status(&w.store, &w.work(), None).unwrap().clean);
}

#[test]
fn a_checkout_takes_no_shelf_away_that_an_early_build_had_noted() {
    let w = project("noted");
    w.open_both();
    // An early build wrote the two into the list of the files it had read.
    let mut state = load_folder_state(&w.work(), &w.store.id);
    let stamp = state.files["a.txt"].clone();
    state.files.insert(SHELF_FILE.to_string(), stamp.clone());
    state.files.insert(BISECT_FILE.to_string(), stamp);
    save_folder_state(&w.work(), &w.store.id, &state).unwrap();
    bisect_step(&w.work(), true).unwrap();

    let first = w.store.change(&w.head()).unwrap().unwrap().parents[0].clone();
    checkout_folder(&w.store, &w.work(), &first, false).unwrap();
    assert_eq!(w.text("a.txt"), "one\n");
    assert_eq!(w.text(SHELF_FILE), "two\n");
    assert!(w.work().join(BISECT_FILE).is_file());
}
