//! A file with a secret-looking value is stored masked. The file of the working folder is then
//! the only place with the real value: a checkout never writes the mask over it, and never
//! takes it for a change that stands in the way.

use std::fs;
use std::path::PathBuf;

use orchard_core::errors::ErrorCode;
use orchard_core::keys::KeySigner;
use orchard_core::store::Store;
use orchard_vcs::work::{checkout_folder, read_folder};

const REAL: &str = "export const password = 'kV8#tq2Lw9zR4mXe';\n";

struct World {
    root: PathBuf,
    store: Store,
    me: KeySigner,
    now: i64,
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

impl World {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("orchard-masked-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("work")).unwrap();
        let me = KeySigner::generate();
        let store = Store::init(&root.join("store"), "shop", "code", &me.public_key, 1_700_000_000_000).unwrap();
        let mut w = Self { root, store, me, now: 1_700_000_002_000 };
        w.put("config.js", REAL);
        w.put("a.js", "let a = 1;\n");
        w.read("side");
        w
    }

    fn put(&self, file: &str, text: &str) {
        fs::write(self.root.join("work").join(file), text).unwrap();
    }

    fn get(&self, file: &str) -> String {
        fs::read_to_string(self.root.join("work").join(file)).unwrap()
    }

    fn read(&mut self, line: &str) -> String {
        self.now += 1000;
        read_folder(&mut self.store, &self.root.join("work"), line, "a change of the test", &self.me, self.now).unwrap().change
    }
}

#[test]
fn a_checkout_leaves_the_real_value_and_still_goes_through() {
    let mut w = World::new("keeps");
    let first = orchard_vcs::work::resolve_version(&w.store, "side").unwrap();
    w.put("a.js", "let a = 2;\n");
    w.read("side");
    for (force, to, a) in [(false, first.as_str(), "let a = 1;\n"), (false, "side", "let a = 2;\n"), (true, first.as_str(), "let a = 1;\n")] {
        let done = checkout_folder(&w.store, &w.root.join("work"), to, force).unwrap();
        assert_eq!((done.written, done.kept), (1, vec!["config.js".to_string()]));
        assert_eq!(w.get("a.js"), a);
        assert_eq!(w.get("config.js"), REAL, "the mask was written over the real value");
    }
}

#[test]
fn another_folder_gets_the_mask() {
    let w = World::new("other");
    let there = w.root.join("other");
    assert_eq!(checkout_folder(&w.store, &there, "side", false).unwrap().written, 2);
    let text = fs::read_to_string(there.join("config.js")).unwrap();
    assert!(text.contains("**MASKED**") && !text.contains("kV8#"), "{text}");
}

#[test]
fn a_masked_file_that_the_version_has_otherwise_is_not_overwritten() {
    let mut w = World::new("differs");
    let first = orchard_vcs::work::resolve_version(&w.store, "side").unwrap();
    w.put("config.js", &format!("// new\n{REAL}"));
    w.read("side");
    let refused = checkout_folder(&w.store, &w.root.join("work"), &first, false).unwrap_err();
    assert_eq!(refused.code, ErrorCode::Dirty);
    assert_eq!(w.get("config.js"), format!("// new\n{REAL}"));
}
