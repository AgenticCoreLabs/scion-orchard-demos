//! Two places take a file in even when an ignore rule names it: a Git import takes what Git
//! tracks, and "myfiles add" takes the file that the person named.

use orchard_core::enc::Value;
use orchard_core::keys::KeySigner;
use orchard_core::registry::load_checked_register;
use orchard_core::rulebook::set_rules;
use orchard_core::store::Store;
use orchard_net::brain_myfiles::myfiles_add;
use orchard_net::git::git_import;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

fn world(label: &str) -> (PathBuf, Store, KeySigner) {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let root = std::env::temp_dir().join(format!("orchard-wanted-{label}-{nanos}"));
    std::fs::create_dir_all(root.join("work")).unwrap();
    let me = KeySigner::generate();
    let store = Store::init(&root.join("store"), "demo", "code", &me.public_key, 1_700_000_000_000).unwrap();
    let reg = load_checked_register(&store.records, &store.id, &store.genesis.owner).unwrap();
    let trusted = BTreeMap::from([("trusted".to_string(), Value::List(vec![Value::Text("owner".to_string())]))]);
    set_rules(&store.records, &store.id, &reg, &me, trusted, 1_700_000_001_000).unwrap();
    (root, store, me)
}

fn put(dir: &Path, rel: &str, text: &str) {
    let full = dir.join(rel);
    std::fs::create_dir_all(full.parent().unwrap()).unwrap();
    std::fs::write(full, text).unwrap();
}

fn stored(store: &Store) -> Vec<String> {
    let head = orchard_vcs::work::resolve_version(store, "main").unwrap();
    store.files_at(Some(&head)).unwrap().keys().cloned().collect()
}

#[test]
fn a_git_import_takes_what_git_tracks_and_leaves_out_what_git_ignores() {
    let (root, mut store, me) = world("git");
    let work = root.join("work");
    let git = |args: &[&str]| {
        let done = Command::new("git").arg("-C").arg(&work).args(["-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false"]).args(args).output().unwrap();
        assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    };
    put(&work, ".gitignore", "dist/\nnode_modules/\n");
    put(&work, "dist/kept.js", "k\n");
    put(&work, "dist/made.js", "m\n");
    put(&work, "node_modules/x.js", "x\n");
    put(&work, "a.js", "a\n");
    git(&["init", "-q"]);
    git(&["add", ".gitignore", "a.js"]);
    git(&["add", "-f", "dist/kept.js"]);
    git(&["commit", "-q", "-m", "first"]);
    git_import(&mut store, &me, &work, "main", None).unwrap();
    assert_eq!(stored(&store), [".gitignore", "a.js", "dist/kept.js"]);
    drop(store);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_file_that_a_person_adds_by_name_is_taken() {
    let (root, mut store, me) = world("myfiles");
    let work = root.join("work");
    put(&work, ".gitignore", "*.pdf\n");
    orchard_vcs::work::read_folder(&mut store, &work, "main", "the first version", &me, 1_700_000_002_000).unwrap();
    put(&root, "bill.pdf", "a bill\n");
    myfiles_add(&mut store, &me, &root.join("bill.pdf"), None, "main", Some("the bill of may")).unwrap();
    assert_eq!(stored(&store), [".gitignore", "bill.pdf"]);
    drop(store);
    let _ = std::fs::remove_dir_all(&root);
}
