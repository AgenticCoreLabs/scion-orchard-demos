//! A Playbook keeps the order of its list, a run needs a Playbook that is there, and an entry of
//! the register is what its definition file says.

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
    fn new(tag: &str) -> Self {
        let s = Self(std::env::temp_dir().join(format!("orchard-order-{tag}-{}", std::process::id())));
        let _ = fs::remove_dir_all(&s.0);
        fs::create_dir_all(s.0.join("work")).unwrap();
        s.ok(&["key", "make", "me"]);
        s.ok(&["init", "--name", "shop", "--class", "code"]);
        s
    }

    fn run(&self, args: &[&str]) -> (bool, String) {
        let out = Command::new(env!("CARGO_BIN_EXE_orchard"))
            .args(args)
            .env("ORCHARD_KEYS", self.0.join("keys"))
            .env("ORCHARD_KEY", "me")
            .env("ORCHARD_STORE", self.0.join("store"))
            .env("ORCHARD_FOLDER", self.0.join("work"))
            .env("ORCHARD_KEY_PASSPHRASE", "")
            .stdin(std::process::Stdio::null())
            .output()
            .unwrap();
        (out.status.success(), [out.stdout, out.stderr].map(|b| String::from_utf8_lossy(&b).to_string()).concat())
    }

    fn ok(&self, args: &[&str]) -> String {
        let (ok, text) = self.run(args);
        assert!(ok, "{args:?}: {text}");
        text
    }

    fn refused(&self, args: &[&str], why: &[&str]) {
        let (ok, text) = self.run(args);
        assert!(!ok && why.iter().all(|w| text.contains(w)), "{args:?} should say {why:?}: {text}");
    }

    fn id(&self, args: &[&str]) -> String {
        let text = self.ok(&[args, &["--json"]].concat());
        serde_json::from_str::<serde_json::Value>(&text).unwrap()["id"].as_str().unwrap().to_string()
    }

    /// Writes a Playbook; gives its folder. `phases`: the name of each, and more keys for its file.
    fn playbook(&self, name: &str, list: &str, phases: &[(&str, &str)]) -> String {
        let dir = self.0.join(name);
        fs::create_dir_all(dir.join("phases")).unwrap();
        fs::write(dir.join("PLAYBOOK.md"), format!("---\ntitle: {name}\n{list}---\n\n# {name}\n\n## Goal\n\nPay what is right.\n")).unwrap();
        for (phase, keys) in phases {
            fs::write(dir.join(format!("phases/{phase}.md")), format!("---\nphase: {phase}\naccountable: owner\n{keys}---\n\n# {phase}\n")).unwrap();
        }
        dir.to_str().unwrap().to_string()
    }

    fn started(&self, name: &str, list: &str, phases: &[(&str, &str)]) -> String {
        let dir = self.playbook(name, list, phases);
        self.ok(&["playbook", "publish", name, "--path", &dir, "--reason", "the first version"]);
        self.id(&["run", "open", name, "march"])
    }
}

const LIST: &str = "phases:\n  - collect\n  - check\n  - pay\n";

#[test]
fn a_phase_waits_for_the_one_before_it_in_the_list() {
    let s = Shop::new("list");
    // The names of the files would give another order: check, collect, pay.
    for (name, list) in [("bills", LIST), ("bills-in-a-row", "phases: [collect, check, pay]\n")] {
        let run = s.started(name, list, &[("collect", ""), ("check", ""), ("pay", "")]);
        s.refused(&["piece", "open", &run, "pay/all"], &["WAITS", "'check'"]);
        s.refused(&["piece", "open", &run, "check/all"], &["WAITS", "'collect'"]);
        s.refused(&["piece", "open", &run, "payment/all"], &["UNKNOWN", "has no phase \"payment\"", "check, collect, pay"]);
        let first = s.id(&["piece", "open", &run, "collect/all"]);
        s.refused(&["piece", "open", &run, "check/all"], &["WAITS", "'collect'"]);
        s.ok(&["judge", &first, "yes"]);
        s.ok(&["piece", "open", &run, "check/all"]);
        s.refused(&["piece", "open", &run, "pay/all"], &["WAITS", "'check'"]);
    }
}

#[test]
fn a_phase_file_can_set_another_order() {
    let s = Shop::new("after");
    let run = s.started("bills", LIST, &[("collect", ""), ("check", "after: []\n"), ("pay", "after: [collect]\n")]);
    s.ok(&["piece", "open", &run, "check/all"]);
    s.refused(&["piece", "open", &run, "pay/all"], &["WAITS", "'collect'"]);

    for (name, list, phases, why) in [
        ("circle", LIST, [("collect", "after: [pay]\n"), ("check", ""), ("pay", "")], "in a circle: check, collect, pay"),
        ("typo", LIST, [("collect", ""), ("check", "after: [colect]\n"), ("pay", "")], "waits for \"colect\""),
        ("not-listed", "phases: [collect, check]\n", [("collect", ""), ("check", ""), ("pay", "")], "\"pay\" has a file"),
        ("no-file", "phases: [collect, check, pay, thank]\n", [("collect", ""), ("check", ""), ("pay", "")], "\"thank\" stands in the list"),
    ] {
        let dir = s.playbook(name, list, &phases);
        s.refused(&["playbook", "publish", name, "--path", &dir, "--reason", "the first version"], &["PLAYBOOK_RULE", why]);
    }
}

#[test]
fn an_empty_playbook_is_never_published_by_accident() {
    let s = Shop::new("found");
    fs::create_dir_all(s.0.join("work/notes")).unwrap();
    // No folder of that name, a --path with a typing mistake, a folder that is no Playbook, no name.
    for (args, why) in [
        (vec!["bills"], "name the folder of the Playbook with --path"),
        (vec!["bills", "--path", "no/such/folder"], "there is no folder \"no/such/folder\""),
        (vec!["notes"], "missing PLAYBOOK.md"),
        (vec![], "say which Playbook is published"),
    ] {
        s.refused(&[vec!["playbook", "publish"], args, vec!["--reason", "the first version"]].concat(), &[why]);
    }
    assert!(s.ok(&["playbook", "list"]).contains("No playbooks published"));

    // Without --path the folder of that name in the working folder is taken, with all its phases.
    s.playbook("work/bills", LIST, &[("collect", ""), ("check", ""), ("pay", "")]);
    s.ok(&["playbook", "publish", "bills", "--reason", "the first version"]);
    let run = s.id(&["run", "open", "bills", "march"]);
    s.refused(&["piece", "open", &run, "pay/all"], &["WAITS", "'check'"]);
    s.ok(&["piece", "open", &run, "collect/all"]);
}

#[test]
fn a_run_needs_a_playbook_that_is_there() {
    let s = Shop::new("run");
    s.refused(&["run", "open", "nothing-here", "march"], &["UNKNOWN", "there is no Playbook \"nothing-here\""]);
    let dir = s.playbook("bills", "", &[]);
    s.ok(&["playbook", "publish", "bills", "--path", &dir, "--reason", "the first version"]);
    s.ok(&["run", "open", "bills", "march"]);
    s.ok(&["playbook", "retire", "bills"]);
    s.refused(&["run", "open", "bills", "april"], &["NOT_ALLOWED", "is retired"]);
    s.ok(&["playbook", "retire", "bills", "--back"]);
    s.ok(&["run", "open", "bills", "april"]);
}

#[test]
fn an_entry_is_what_its_file_says() {
    let s = Shop::new("entry");
    let folder = |name: &str, files: &[(&str, &str)]| {
        let dir = s.0.join(name);
        fs::create_dir_all(&dir).unwrap();
        for (file, text) in files {
            fs::write(dir.join(file), text).unwrap();
        }
        dir.to_str().unwrap().to_string()
    };
    let add = |dir: &str, more: &[&str]| -> (String, String, String) {
        let text = s.ok(&[&["register", "add", dir, "--json"], more].concat());
        let e: serde_json::Value = serde_json::from_str(&text).unwrap();
        let word = |k: &str| e[k].as_str().unwrap_or_else(|| panic!("{k}: {text}")).to_string();
        (word("entry_type"), word("name"), word("version"))
    };
    let is = |kind: &str, name: &str, version: &str| (kind.to_string(), name.to_string(), version.to_string());

    let bank = folder("folder-one", &[("CONNECTOR.md", "---\nname: bank-feed\nversion: 2.1.0\ntools:\n  - read_balance: reads\n  - name: changes\n---\n")]);
    assert_eq!(add(&bank, &[]), is("connector", "bank-feed", "2.1.0"));
    assert_eq!(add(&bank, &["--version", "2.1.1"]), is("connector", "bank-feed", "2.1.1"));
    s.refused(&["register", "add", &bank, "--type", "skill"], &["holds CONNECTOR.md", "not a skill"]);
    assert_eq!(add(&folder("plain", &[("SKILL.md", "# A skill\n")]), &[]), is("skill", "plain", "1.0.0"));
    assert_eq!(add(&folder("pack", &[("PLUGIN.md", "---\nname: \"month-end\"\n---\n")]), &["--type", "plugin"]), is("plugin", "month-end", "1.0.0"));
    s.refused(&["register", "add", &folder("none", &[("README.md", "hello\n")])], &["holds none of SKILL.md"]);
    s.refused(&["register", "add", &folder("two", &[("SKILL.md", "# A\n"), ("PLUGIN.md", "# B\n")])], &["holds more than one of SKILL.md"]);
}
