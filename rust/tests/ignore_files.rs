//! What a read, a status and a checkout do with the files that ignore rules name.

use orchard_core::enc::Value;
use orchard_core::errors::ErrorCode;
use orchard_core::keys::KeySigner;
use orchard_core::registry::load_checked_register;
use orchard_core::rulebook::set_rules;
use orchard_core::store::Store;
use orchard_vcs::ignore::Follow;
use orchard_vcs::work::{checkout_folder, folder_status, read_folder, read_folder_as, ReadOptions};
use std::collections::BTreeMap;
use std::path::PathBuf;

struct World {
    root: PathBuf,
    store: Store,
    me: KeySigner,
    now: i64,
}

impl World {
    fn new(label: &str) -> Self {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let root = std::env::temp_dir().join(format!("orchard-ignore-{label}-{nanos}"));
        std::fs::create_dir_all(root.join("work")).unwrap();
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
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, text).unwrap();
    }

    fn text(&self, rel: &str) -> String {
        std::fs::read_to_string(self.work().join(rel)).unwrap()
    }

    fn read(&mut self, options: &ReadOptions) -> orchard_vcs::work::ReadResult {
        self.now += 1000;
        let work = self.work();
        read_folder_as(&mut self.store, &work, "main", "a change of the test", &self.me, options, self.now).unwrap()
    }

    fn stored(&self) -> Vec<String> {
        let head = orchard_vcs::work::resolve_version(&self.store, "main").unwrap();
        self.store.files_at(Some(&head)).unwrap().keys().cloned().collect()
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[test]
fn a_read_leaves_out_what_the_ignore_files_name_and_says_so() {
    let mut w = World::new("read");
    w.put(".gitignore", "node_modules/\n*.log\n");
    w.put(".orchardignore", ".env\n!keep.log\n");
    w.put("src/.gitignore", "gen/*\n!gen/keep.js\n");
    w.put(".git/info/exclude", "private.txt\n");
    for rel in ["node_modules/x/a.js", "a.log", "keep.log", ".env", "private.txt", "src/a.js", "src/gen/g.js", "src/gen/keep.js", "gen/other.js"] {
        w.put(rel, "text\n");
    }
    let r = w.read(&ReadOptions::default());
    assert_eq!(w.stored(), [".gitignore", ".orchardignore", "gen/other.js", "keep.log", "src/.gitignore", "src/a.js", "src/gen/keep.js"]);
    assert_eq!(r.ignored, [".env", "a.log", "node_modules/", "private.txt", "src/gen/g.js"]);
    let status = folder_status(&w.store, &w.work(), None).unwrap();
    assert!(status.clean, "{status:?}");
    assert_eq!(status.ignored, r.ignored);

    // Without .gitignore files, .orchardignore still counts.
    let r = w.read(&ReadOptions { follow: Follow::OrchardOnly, ..ReadOptions::default() });
    assert_eq!(r.ignored, [".env"]);
    assert!(w.stored().contains(&"node_modules/x/a.js".to_string()));
}

#[test]
fn a_new_rule_never_deletes_what_the_store_holds() {
    let mut w = World::new("kept");
    w.put("a.txt", "one\n");
    w.put("old/b.txt", "b\n");
    w.put("c.log", "c\n");
    w.read(&ReadOptions::default());
    w.put(".gitignore", "old/\n*.log\n");
    w.put("a.txt", "two\n");
    for options in [ReadOptions::default(), ReadOptions { replace: true, ..ReadOptions::default() }] {
        w.put("a.txt", &format!("{}more\n", w.text("a.txt")));
        let r = w.read(&options);
        assert_eq!((r.deleted, r.now_ignored.as_slice()), (0, ["c.log".to_string(), "old/b.txt".to_string()].as_slice()));
        assert_eq!(w.stored(), [".gitignore", "a.txt", "c.log", "old/b.txt"]);
        // The folder has moved on to the new version, and nothing counts as deleted.
        assert!(folder_status(&w.store, &w.work(), None).unwrap().clean);
    }
}

#[test]
fn a_checkout_never_writes_over_an_ignored_file_that_was_changed() {
    let mut w = World::new("checkout");
    w.put("a.txt", "one\n");
    w.put("settings.env", "MODE=test\n");
    w.read(&ReadOptions::default());
    w.put(".gitignore", "*.env\nnode_modules/\n");
    w.read(&ReadOptions::default());
    w.put("node_modules/x.js", "x\n");
    // An ignored file that no version holds is in nobody's way.
    checkout_folder(&w.store, &w.work(), "main", false).unwrap();
    assert_eq!(w.text("node_modules/x.js"), "x\n");
    // One that the version holds, and that was changed here, is protected.
    w.put("settings.env", "MODE=mine\n");
    let refused = checkout_folder(&w.store, &w.work(), "main", false).unwrap_err();
    assert_eq!(refused.code, ErrorCode::Dirty);
    assert_eq!(w.text("settings.env"), "MODE=mine\n");
}

#[test]
fn a_file_that_must_be_read_is_read_from_an_ignored_folder_too() {
    let mut w = World::new("always");
    w.put(".gitignore", "dist/\n");
    w.put("dist/kept.js", "k\n");
    w.put("dist/made.js", "m\n");
    let always = ["dist/kept.js".to_string(), "dist/not-there.js".to_string()].into();
    w.read(&ReadOptions { always, ..ReadOptions::default() });
    assert_eq!(w.stored(), [".gitignore", "dist/kept.js"]);
}

#[test]
fn a_plain_read_follows_the_rules_too() {
    let mut w = World::new("plain");
    w.put(".orchardignore", "secret/\n");
    w.put("secret/s.txt", "s\n");
    let work = w.work();
    read_folder(&mut w.store, &work, "main", "a change of the test", &w.me, w.now).unwrap();
    assert_eq!(w.stored(), [".orchardignore"]);
}
