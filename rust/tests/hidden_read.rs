//! `hidden read` opens what was sealed into a new file. On every system that file is for the
//! user who opened it alone, whatever the folder allows.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

struct Shop(PathBuf);

impl Drop for Shop {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Shop {
    fn run(&self, key: &str, args: &[&str]) -> (bool, Value) {
        let out = Command::new(env!("CARGO_BIN_EXE_orchard"))
            .args(args)
            .arg("--json")
            .env("ORCHARD_KEYS", self.0.join("keys"))
            .env("ORCHARD_KEY", key)
            .env("ORCHARD_STORE", self.0.join("store"))
            .env("ORCHARD_FOLDER", self.0.join("work"))
            .env("ORCHARD_KEY_PASSPHRASE", "")
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(if out.stdout.is_empty() { &out.stderr } else { &out.stdout }).to_string();
        (out.status.success(), serde_json::from_str(&text).unwrap_or(Value::String(text)))
    }

    fn ok(&self, key: &str, args: &[&str]) -> Value {
        let (done, v) = self.run(key, args);
        assert!(done, "{args:?}: {v}");
        v.get("result").cloned().unwrap_or(v)
    }
}

/// Who else than this user may read the file.
#[cfg(unix)]
fn others(file: &Path) -> Vec<String> {
    use std::os::unix::fs::PermissionsExt;
    let mode = fs::metadata(file).unwrap().permissions().mode() & 0o777;
    if mode == 0o600 { vec![] } else { vec![format!("mode {mode:o}")] }
}

#[cfg(windows)]
fn others(file: &Path) -> Vec<String> {
    let system = PathBuf::from(std::env::var("SystemRoot").unwrap()).join("System32");
    let me = Command::new(system.join("whoami.exe")).output().unwrap();
    let me = String::from_utf8_lossy(&me.stdout).trim().to_lowercase();
    let list = Command::new(system.join("icacls.exe")).arg(file).output().unwrap();
    let list = String::from_utf8_lossy(&list.stdout).replace(&file.display().to_string(), "");
    let entries: Vec<String> = list.lines().map(str::trim).filter(|l| l.contains(":(")).map(str::to_lowercase).collect();
    assert!(!entries.is_empty(), "no access list: {list}");
    entries.into_iter().filter(|l| !l.starts_with(&format!("{me}:"))).collect()
}

#[test]
fn an_opened_hidden_content_is_for_its_reader_alone() {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let s = Shop(std::env::temp_dir().join(format!("orchard-hidden-read-{}-{now}", std::process::id())));
    let plan = "a plan that should never have been written down here\n";
    fs::create_dir_all(s.0.join("work")).unwrap();
    fs::write(s.0.join("work/plan.txt"), plan).unwrap();
    s.ok("owner", &["key", "make", "owner"]);
    s.ok("adm", &["key", "make", "adm", "--with-vault"]);
    s.ok("owner", &["init", "--name", "Shop", "--class", "code"]);
    s.ok("owner", &["key", "add", "adm", "--role", "admin", "--name", "adm", "--person", "adm"]);
    s.ok("owner", &["rules", "set", "trusted=owner"]);
    s.ok("owner", &["read", "--reason", "the first files"]);
    let id = orchard_core::hash::id_of(orchard_core::hash::Domain::Content, plan.as_bytes());
    s.ok("adm", &["hide", &id, "--reason", "a leaked plan"]);

    // A file made the usual way in this folder can be read by others: the test would see it.
    let usual = s.0.join("usual.txt");
    fs::write(&usual, "x").unwrap();
    assert!(!others(&usual).is_empty(), "this folder is closed to others, so the test proves nothing");

    let out = s.0.join("opened.txt");
    let to = out.display().to_string();
    s.ok("adm", &["hidden", "read", &id, "--out", &to]);
    assert_eq!(fs::read_to_string(&out).unwrap(), plan);
    assert_eq!(others(&out), Vec::<String>::new(), "others can read the opened content");

    // A file that is there is never written over.
    let (done, answer) = s.run("adm", &["hidden", "read", &id, "--out", &usual.display().to_string()]);
    assert!(!done && answer.to_string().contains("EXISTS"), "{answer}");
    assert_eq!(fs::read_to_string(&usual).unwrap(), "x");
}
