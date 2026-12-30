//! The register of Skills, Connectors and Plugins: a changed file is noticed wherever it lies,
//! one version is one content, a blocked part stops a whole Plugin, and a wrong fingerprint is
//! no yes.

use serde_json::Value;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

struct Shop(PathBuf);

impl Drop for Shop {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Shop {
    /// A store of three persons: the owner, and two reviewers.
    fn new(tag: &str) -> Shop {
        let s = Shop(std::env::temp_dir().join(format!("orchard-register-{tag}-{}", std::process::id())));
        let _ = fs::remove_dir_all(&s.0);
        fs::create_dir_all(s.0.join("work")).unwrap();
        s.ok("owner", &["key", "make", "owner"]);
        s.ok("owner", &["init", "--name", "shop", "--class", "code"]);
        for who in ["ann", "ben"] {
            s.ok(who, &["key", "make", who]);
            let key = s.ok("owner", &["key", "add", who, "--person", who])["id"].as_str().unwrap().to_string();
            s.ok("owner", &["builder", "add", &key, "--name", who, "--reason", "looks at the tools"]);
            s.ok("owner", &["register", "reviewer-give", &key, "--reason", "looks at the tools"]);
        }
        s
    }

    fn run(&self, key: &str, args: &[&str]) -> (i32, Value) {
        let out = Command::new(env!("CARGO_BIN_EXE_orchard"))
            .args(args)
            .arg("--json")
            .env("ORCHARD_KEYS", self.0.join("keys"))
            .env("ORCHARD_KEY", key)
            .env("ORCHARD_STORE", self.0.join("store"))
            .env("ORCHARD_FOLDER", self.0.join("work"))
            .env("ORCHARD_KEY_PASSPHRASE", "")
            .stdin(std::process::Stdio::null())
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout).to_string();
        (out.status.code().unwrap_or(-1), serde_json::from_str(&text).unwrap_or(Value::String(text + &String::from_utf8_lossy(&out.stderr))))
    }

    fn ok(&self, key: &str, args: &[&str]) -> Value {
        let (code, said) = self.run(key, args);
        assert_eq!(code, 0, "{args:?}: {said}");
        said
    }

    fn put(&self, file: &str, text: &str) {
        let at = self.0.join(file);
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        fs::write(at, text).unwrap();
    }

    fn add(&self, folder: &str) -> (i32, Value) {
        self.run("owner", &["register", "add", self.0.join(folder).to_str().unwrap()])
    }

    /// Offers a folder and lets both reviewers say yes. Gives the entry.
    fn approved(&self, folder: &str) -> Value {
        let (code, e) = self.add(folder);
        assert_eq!(code, 0, "{e}");
        for who in ["ann", "ben"] {
            self.ok(who, &["register", "review", e["id"].as_str().unwrap()]);
        }
        e
    }

    fn check(&self, args: &[&str]) -> (bool, String) {
        let d = self.ok("owner", &[&["register", "check"], args].concat());
        (d["ok"].as_bool().unwrap(), d["reason"].as_str().unwrap().to_string())
    }
}

fn no(reason: &str) -> (bool, String) {
    (false, reason.to_string())
}

fn skill(s: &Shop, folder: &str, version: &str) {
    s.put(&format!("{folder}/SKILL.md"), &format!("---\nname: render\nversion: {version}\n---\nDraws a page.\n"));
}

#[test]
fn a_changed_file_in_a_subfolder_is_another_fingerprint_and_needs_a_new_version() {
    let s = Shop::new("print");
    skill(&s, "render", "1.0.0");
    s.put("render/scripts/deep/render.py", "print('one')\n");
    let first = s.approved("render");
    s.put("render/scripts/deep/render.py", "print('two')\n");
    let (code, said) = s.add("render");
    assert_eq!(code, 1, "{said}");
    assert!(said.to_string().contains("EXISTS"), "{said}");
    skill(&s, "render", "1.0.1");
    let second = s.approved("render");
    assert_ne!(first["content_hash"], second["content_hash"]);

    // Only the file below differs, not the file at the top: the fingerprint sees it.
    for (folder, words) in [("a", "one"), ("b", "two")] {
        s.put(&format!("{folder}/SKILL.md"), &format!("---\nname: same-{folder}\nversion: 1.0.0\n---\n"));
        s.put(&format!("{folder}/lib/tool.py"), words);
    }
    let (_, a) = s.add("a");
    s.put("a2/SKILL.md", "---\nname: same-a\nversion: 1.0.0\n---\n");
    s.put("a2/lib/tool.py", "two");
    s.ok("ann", &["register", "review", a["id"].as_str().unwrap(), "--no", "--reason", "not good"]);
    // (What was refused may be offered again under its version.)
    let (code, again) = s.add("a2");
    assert_eq!(code, 0, "{again}");
    assert_ne!(a["content_hash"], again["content_hash"]);
}

#[test]
fn a_fingerprint_that_is_not_the_reviewed_one_is_no_yes() {
    let s = Shop::new("hash");
    skill(&s, "render", "1.0.0");
    let first = s.approved("render");
    let hash = first["content_hash"].as_str().unwrap();
    assert_eq!(s.check(&["render"]), (true, "approved".into()));
    assert_eq!(s.check(&["render", "--hash", hash]), (true, "approved".into()));
    let wrong = hash.replace(|c: char| c.is_ascii_digit(), "a");
    assert_eq!(s.check(&["render", "--hash", &wrong]), no("hash-changed"));
    assert_eq!(s.check(&["other", "--hash", hash]), no("not-registered"));

    // Two entries of one name: the fingerprint says which one is meant.
    skill(&s, "render", "1.0.1");
    let (_, second) = s.add("render");
    assert_eq!(s.check(&["render"]), (true, "approved".into()));
    assert_eq!(s.check(&["render", "--hash", hash]), (true, "approved".into()));
    assert_eq!(s.check(&["render", "--hash", second["content_hash"].as_str().unwrap()]), no("not-approved"));
    assert_eq!(s.check(&["render@1.0.1"]), no("not-approved"));
}

#[test]
fn a_part_that_is_blocked_or_not_approved_stops_the_whole_plugin() {
    let s = Shop::new("plugin");
    skill(&s, "render", "1.0.0");
    s.put("mail/CONNECTOR.md", "---\nname: mail\nversion: 2.0.0\ntools:\n  - send: changes\n---\n");
    s.put("desk/PLUGIN.md", "---\nname: desk\nversion: 1.0.0\nskills:\n  - render@1.0.0\nconnectors: [mail@2.0.0]\n---\n");
    // Its parts come first.
    let (code, said) = s.add("desk");
    assert_eq!(code, 1, "{said}");
    assert!(said.to_string().contains("render"), "{said}");
    let render = s.approved("render");
    let (_, mail) = s.add("mail");
    let desk = s.approved("desk");
    assert_eq!(desk["members"], serde_json::json!([render["id"], mail["id"]]));
    assert_eq!(s.ok("owner", &["register", "show", "desk"])["members"], desk["members"]);

    assert_eq!(s.check(&["desk"]), no("member-not-approved"));
    for who in ["ann", "ben"] {
        s.ok(who, &["register", "review", mail["id"].as_str().unwrap()]);
    }
    assert_eq!(s.check(&["desk"]), (true, "approved".into()));
    let block = s.ok("ann", &["register", "deny", "render", "--reason", "it sends files out"]);
    assert_eq!(s.check(&["desk"]), no("member-denied"));
    s.ok("owner", &["register", "undeny", block["id"].as_str().unwrap(), "--reason", "it was looked at"]);
    assert_eq!(s.check(&["desk"]), (true, "approved".into()));

    // A part without its exact version is no part.
    s.put("loose/PLUGIN.md", "---\nname: loose\nversion: 1.0.0\nskills:\n  - render\n---\n");
    assert_eq!(s.add("loose").0, 1);
}
