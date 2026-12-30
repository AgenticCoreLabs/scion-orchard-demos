//! The help names only commands that are there, and what a command says is of use.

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
    /// Runs a command on the store with this name; gives its exit code and all it printed.
    fn run(&self, store: &str, args: &[&str]) -> (i32, String) {
        let out = Command::new(env!("CARGO_BIN_EXE_orchard"))
            .args(args)
            .env("ORCHARD_KEYS", self.0.join("keys"))
            .env("ORCHARD_KEY", "me")
            .env("ORCHARD_STORE", self.0.join(store))
            .env("ORCHARD_FOLDER", self.0.join("work"))
            .env("ORCHARD_KEY_PASSPHRASE", "")
            .stdin(std::process::Stdio::null())
            .output()
            .unwrap();
        let text = [out.stdout, out.stderr].map(|b| String::from_utf8_lossy(&b).to_string()).concat();
        (out.status.code().unwrap_or(-1), text)
    }

    fn ok(&self, store: &str, args: &[&str]) -> String {
        let (code, text) = self.run(store, args);
        assert_eq!(code, 0, "{args:?}: {text}");
        text
    }
}

/// A store with one file of code; no map was built of it.
fn shop(tag: &str) -> Shop {
    let s = Shop(std::env::temp_dir().join(format!("orchard-help-{tag}-{}", std::process::id())));
    let _ = fs::remove_dir_all(&s.0);
    fs::create_dir_all(s.0.join("work/src")).unwrap();
    fs::write(s.0.join("work/src/prices.js"), "export function withTax(n) { return n * 1.2; }\nexport function total(n) { return withTax(n); }\n").unwrap();
    s.ok("store", &["key", "make", "me"]);
    s.ok("store", &["init", "--name", "shop", "--class", "code"]);
    s.ok("store", &["rules", "set", "trusted=owner"]);
    s.ok("store", &["read", "--reason", "the first version"]);
    s
}

#[test]
fn every_word_of_the_help_is_a_command() {
    let s = shop("words");
    let help = s.ok("store", &["help"]);
    let mut pairs = Vec::new();
    for line in help.lines().filter(|l| l.starts_with("  ") && !l.contains("--store DIR")) {
        for part in line.split(" | ") {
            let mut words = part.split_whitespace();
            let (Some(cmd), Some(subs)) = (words.next(), words.next()) else { continue };
            let word = |w: &str| !w.is_empty() && w.chars().all(|c| c.is_ascii_lowercase() || c == '-');
            if word(cmd) && !cmd.starts_with('-') && subs.contains('|') && subs.split('|').all(word) {
                pairs.extend(subs.split('|').map(|sub| (cmd.to_string(), sub.to_string())));
            }
        }
    }
    assert!(pairs.len() > 100, "{}", pairs.len());
    for (cmd, sub) in pairs.iter().filter(|(c, w)| (c.as_str(), w.as_str()) != ("server", "start")) {
        let (code, text) = s.run("store", &[cmd, sub]);
        let known = !["unknown", "no command"].iter().any(|w| text.to_lowercase().contains(&format!("{w} ")) && text.contains("subcommand"));
        assert!(known && (0..=2).contains(&code), "{cmd} {sub}: exit {code}: {text}");
    }
    for (cmd, sub) in [("access", "list"), ("tag", "remove")] {
        assert!(!pairs.contains(&(cmd.to_string(), sub.to_string())), "{cmd} {sub} is no command");
    }
}

#[test]
fn a_file_is_shared_in_the_way_the_help_says() {
    let s = shop("share");
    let help = s.ok("store", &["share", "--help"]);
    assert!(help.contains("share give PERSON PATH"), "{help}");
    // A share is given to another person.
    s.ok("store", &["key", "make", "ben"]);
    s.ok("store", &["key", "add", "ben", "--person", "ben"]);
    let text = s.ok("store", &["share", "give", "ben", "src/prices.js", "--reason", "to look at"]);
    assert!(text.contains("Shared src/prices.js with ben"), "{text}");
    let (code, text) = s.run("store", &["share", "give", "owner", "src/prices.js"]);
    assert!(code != 0 && text.contains("not to yourself"), "{text}");
}

#[test]
fn a_team_place_is_filled_with_a_person_who_is_there() {
    let s = shop("place");
    let text = s.ok("store", &["teamplace", "fill", "sales", "owner"]);
    assert!(text.contains("Filled teamplace sales with owner"), "{text}");
    // The words of the JavaScript edition name the Playbook too: they were taken as place and person.
    for wrong in [&["launch", "sales", "owner"][..], &["sales", "sam"], &["sales"], &[]] {
        let args: Vec<&str> = ["teamplace", "fill"].iter().chain(wrong).copied().collect();
        let (code, text) = s.run("store", &args);
        assert_ne!(code, 0, "{wrong:?}: {text}");
    }
    let (code, _) = s.run("store", &["teamplace", "clear", "launch", "sales"]);
    assert_ne!(code, 0);
    let text = s.ok("store", &["teamplace", "list"]);
    assert_eq!(text.trim(), "sales  who=owner");
}

#[test]
fn a_right_for_everybody_is_told_in_plain_words() {
    let s = shop("everybody");
    let text = s.ok("store", &["access", "set", "read", "--everyone", "--reason", "all may read"]);
    assert!(text.contains("all builders") && !text.contains("all all"), "{text}");
}

#[test]
fn brain_says_what_it_found_and_not_only_that_it_is_ready() {
    let s = shop("brain");
    for (sub, wants) in [("explain", ["src/prices.js::withTax", "Used by"]), ("context", ["n * 1.2", "tokens"])] {
        let text = s.ok("store", &["brain", sub, "withTax"]);
        for want in wants {
            assert!(text.contains(want), "brain {sub} without \"{want}\": {text}");
        }
        assert_eq!(text, s.ok("store", &if sub == "explain" { vec!["explain", "withTax"] } else { vec!["context", "withTax", "--budget", "4000"] }));
    }
}

#[test]
fn stores_are_compared_before_their_maps_are_built() {
    let s = shop("links");
    let store = s.0.join("store").display().to_string();
    let two = s.0.join("two").display().to_string();
    s.ok("store", &["clone", &store, &two]);
    let text = s.ok("store", &["store", "links", &store, &two]);
    assert!(text.contains("withTax: src/prices.js | src/prices.js"), "{text}");
}

/// All rows of all logs of the store.
fn rows(s: &Shop) -> i64 {
    let store = orchard_core::store::Store::open(&s.0.join("store"), true).unwrap();
    store.records.logs().unwrap().iter().map(|log| store.records.head(log).unwrap().seq).sum()
}

#[test]
fn a_command_that_says_nothing_writes_nothing() {
    let s = shop("empty");
    fs::create_dir_all(s.0.join("work/sales")).unwrap();
    fs::write(s.0.join("work/sales/PLAYBOOK.md"), "---\ntitle: Sales\n---\n").unwrap();
    s.ok("store", &["playbook", "publish", "sales", "--reason", "the first version"]);
    let id = |args: &[&str]| -> String {
        let text = s.ok("store", args);
        serde_json::from_str::<serde_json::Value>(&text).unwrap()["id"].as_str().unwrap().to_string()
    };
    let run = id(&["run", "open", "sales", "spring", "--json"]);
    let piece = id(&["piece", "open", &run, "build/report", "--json"]);
    let hold = id(&["hold", "set", "folder", "src", "--reason", "a case", "--json"]);

    let before = rows(&s);
    let empty: &[&[&str]] = &[
        &["hold", "set"],
        &["hold", "set", "folder"],
        &["hold", "narrow", &hold, "file"],
        &["decision", "add"],
        &["lesson", "add"],
        &["register", "deny"],
        &["share", "ask"],
        &["workspace", "handover"],
        &["session", "event"],
        &["cache", "add"],
        &["seed", "make"],
        &["teamplace", "clear"],
        &["grant", "check"],
        &["access", "check"],
        &["restricted", "add", "item"],
        &["run", "notes", &run],
        &["piece", "open", &run],
        &["piece", "note", &piece],
        &["playbook", "owner-set", "sales"],
        &["playbook", "reviewer-add", "sales"],
        &["playbook", "reviewer-remove", "sales"],
    ];
    for args in empty {
        for last in [None, Some(""), Some("  ")] {
            let args: Vec<&str> = args.iter().copied().chain(last).collect();
            let (code, text) = s.run("store", &args);
            assert!(code != 0 && text.contains("USAGE"), "{args:?}: exit {code}: {text}");
            assert_eq!(rows(&s), before, "{args:?} wrote a record");
        }
    }
    for args in [&["hold", "set", "store"][..], &["workspace", "handover", "ann"], &["register", "deny", "--hash", ""]] {
        let (code, text) = s.run("store", args);
        assert!(code != 0 && text.contains("USAGE"), "{args:?}: exit {code}: {text}");
    }
    assert_eq!(rows(&s), before);

    // Said in full, each of them is written.
    let full: &[&[&str]] = &[
        &["hold", "set", "store", "case-7"],
        &["hold", "set", "store", "--reason", "a case at court"],
        &["decision", "add", "we ship on Monday"],
        &["lesson", "add", "short mails got more answers", "--run", &run, "--playbook", "sales"],
        &["register", "deny", "old-skill", "--reason", "not in use"],
        &["share", "ask", "src/prices.js"],
        &["session", "event", "start"],
        &["run", "notes", &run, "it went well", "--worked"],
        &["piece", "note", &piece, "please look"],
        &["playbook", "owner-set", "sales", "owner"],
    ];
    for args in full {
        let n = rows(&s);
        s.ok("store", args);
        assert!(rows(&s) > n, "{args:?} wrote nothing");
    }
}

#[test]
fn a_fetch_where_there_is_no_store_says_that() {
    let s = shop("nostore");
    for cmd in ["fetch", "sync", "push"] {
        let (code, text) = s.run("nothing", &[cmd, "origin"]);
        assert!(code != 4 && text.contains("NO_STORE"), "{cmd}: exit {code}: {text}");
    }
}
