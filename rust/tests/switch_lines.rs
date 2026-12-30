//! One person, one folder, several lines: read into line A, then into line B, then into line A
//! again. The folder never gets stuck, and the work of others stays. And: an option that a
//! command does not have is refused, and nothing is done.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

struct World(PathBuf);

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl World {
    /// A store with one trusted person.
    fn new(tag: &str) -> World {
        let w = World(std::env::temp_dir().join(format!("orchard-lines-{tag}-{}", std::process::id())));
        let _ = fs::remove_dir_all(&w.0);
        for folder in ["one", "two"] {
            fs::create_dir_all(w.0.join(folder)).unwrap();
        }
        w.ok("one", &["key", "make", "me"]);
        w.ok("one", &["init", "--name", "shop", "--class", "internal"]);
        w.ok("one", &["rules", "set", "trusted=owner"]);
        w
    }

    fn run_as(&self, key: &str, folder: &str, args: &[&str]) -> (i32, String) {
        let out = Command::new(env!("CARGO_BIN_EXE_orchard"))
            .args(args)
            .env("ORCHARD_KEYS", self.0.join("keys"))
            .env("ORCHARD_KEY", key)
            .env("ORCHARD_STORE", self.0.join("store"))
            .env("ORCHARD_FOLDER", self.0.join(folder))
            .env("ORCHARD_KEY_PASSPHRASE", "")
            .stdin(std::process::Stdio::null())
            .output()
            .unwrap();
        let text = [out.stdout, out.stderr].map(|b| String::from_utf8_lossy(&b).to_string()).concat();
        (out.status.code().unwrap_or(-1), text)
    }

    fn run(&self, folder: &str, args: &[&str]) -> (i32, String) {
        self.run_as("me", folder, args)
    }

    fn ok(&self, folder: &str, args: &[&str]) -> String {
        let (code, text) = self.run(folder, args);
        assert_eq!(code, 0, "{args:?}: {text}");
        text
    }

    fn put(&self, folder: &str, file: &str, text: &str) {
        fs::write(self.0.join(folder).join(file), text).unwrap();
    }

    fn read(&self, folder: &str, line: &str) -> String {
        self.ok(folder, &["read", "--line", line, "--reason", "a change for the test"])
    }

    fn files(&self, folder: &str) -> BTreeMap<String, String> {
        let names = fs::read_dir(self.0.join(folder)).unwrap().map(|e| e.unwrap());
        names.filter(|e| e.file_name() != ".orchard").map(|e| (e.file_name().to_string_lossy().into_owned(), fs::read_to_string(e.path()).unwrap())).collect()
    }

    /// What a line holds, written into a new folder.
    fn holds(&self, line: &str) -> BTreeMap<String, String> {
        let folder = format!("look-{line}");
        let _ = fs::remove_dir_all(self.0.join(&folder));
        self.ok(&folder, &["checkout", line]);
        self.files(&folder)
    }
}

fn these(files: &[(&str, &str)]) -> BTreeMap<String, String> {
    files.iter().map(|(n, t)| (n.to_string(), t.to_string())).collect()
}

#[test]
fn line_a_then_b_then_a_again_and_on() {
    let w = World::new("switch");
    w.put("one", "a.txt", "one\n");
    w.read("one", "main");
    w.put("one", "own.txt", "1\n");
    w.read("one", "own");
    w.put("one", "shared.txt", "1\n");
    w.read("one", "shared");
    for (n, line) in ["own", "shared", "own", "main", "own"].iter().enumerate() {
        w.put("one", "own.txt", &format!("{}\n", n + 2));
        w.read("one", line);
    }
    assert_eq!(w.holds("own"), these(&[("a.txt", "one\n"), ("own.txt", "6\n"), ("shared.txt", "1\n")]));
    assert_eq!(w.holds("shared"), these(&[("a.txt", "one\n"), ("own.txt", "3\n"), ("shared.txt", "1\n")]));
}

#[test]
fn back_on_line_a_the_work_of_others_stays() {
    let w = World::new("others");
    w.put("one", "a.txt", "one\n");
    w.put("one", "b.txt", "one\n");
    w.read("one", "main");
    w.put("one", "a.txt", "two\n");
    w.read("one", "own");
    w.ok("two", &["checkout", "main"]);
    w.put("two", "b.txt", "of another folder\n");
    w.put("two", "c.txt", "new, of another folder\n");
    w.read("two", "main");
    w.put("one", "a.txt", "three\n");
    w.read("one", "main");
    assert_eq!(w.holds("main"), these(&[("a.txt", "three\n"), ("b.txt", "of another folder\n"), ("c.txt", "new, of another folder\n")]));
}

#[test]
fn a_checkout_starts_the_memory_of_the_lines_again() {
    let w = World::new("fresh");
    w.put("one", "a.txt", "one\n");
    w.read("one", "main");
    w.put("one", "a.txt", "two\n");
    w.read("one", "own");
    w.ok("one", &["checkout", "main"]);
    w.put("one", "b.txt", "one\n");
    // The folder holds the old a.txt of "main". It must not take the newer one of "own" back.
    w.read("one", "own");
    assert_eq!(w.holds("own"), these(&[("a.txt", "two\n"), ("b.txt", "one\n")]));
}

#[test]
fn the_way_out_that_a_conflict_names_works() {
    let w = World::new("out");
    w.put("one", "a.txt", "one\n");
    w.read("one", "own");
    w.put("two", "a.txt", "two\n");
    let read = ["read", "--line", "own", "--reason", "a second folder"];
    let (code, said) = w.run("two", &read);
    assert_eq!(code, 2, "{said}");
    assert!(said.contains("\n  2. orchard checkout own\n"), "{said}");
    fs::rename(w.0.join("two/a.txt"), w.0.join("a.txt")).unwrap();
    w.ok("two", &["checkout", "own"]);
    fs::rename(w.0.join("a.txt"), w.0.join("two/a.txt")).unwrap();
    w.read("two", "own");
    assert_eq!(w.holds("own"), these(&[("a.txt", "two\n")]));
}

#[test]
fn read_replace_makes_the_folder_the_truth_also_after_a_conflict() {
    let w = World::new("replace");
    w.put("one", "a.txt", "one\n");
    w.put("one", "gone.txt", "one\n");
    w.read("one", "own");
    w.put("two", "a.txt", "two\n");
    let read = ["read", "--line", "own", "--reason", "a second folder", "--replace"];
    assert_eq!(w.run("two", &read[..5]).0, 2);
    w.ok("two", &read);
    assert_eq!(w.holds("own"), these(&[("a.txt", "two\n")]));
}

#[test]
fn an_option_that_a_command_does_not_have_is_refused_and_nothing_is_done() {
    let w = World::new("options");
    w.put("one", "a.txt", "one\n");
    w.read("one", "main");
    w.put("one", "b.txt", "one\n");
    w.read("one", "own");
    // Once this wrote the line "main" and took b.txt out of the folder.
    let (code, said) = w.run("one", &["checkout", "--at", "own"]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("\"checkout\" has no option --at"), "{said}");
    assert_eq!(w.files("one"), these(&[("a.txt", "one\n"), ("b.txt", "one\n")]));
    w.put("one", "a.txt", "two\n");
    let before = w.ok("one", &["history", "--line", "own"]);
    let (code, said) = w.run("one", &["read", "--line", "own", "--banana", "x", "--reason", "a wrong option"]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("\"read\" has no option --banana"), "{said}");
    assert_eq!(w.ok("one", &["history", "--line", "own"]), before);
    for wrong in [&["graph", "status", "--deatil"][..], &["access", "set", "read", "--persn", "me"], &["rules", "set", "votes.required=1", "--reason", "why"], &["verify", "--quik"]] {
        assert_eq!(w.run("one", wrong).0, 1, "{wrong:?}");
    }
}
