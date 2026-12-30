//! The auditor reads and changes nothing. Whatever writes a signed record refuses the key of the
//! auditor, whatever other rights it has. The auditor still sees the overviews, takes back a key
//! that got lost, and never becomes the owner. The owner who is also the auditor acts as the owner.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};

const NO: &str = "is the key of the auditor: it reads every log and signs anchors, and it changes nothing";

struct Shop(PathBuf);

impl Drop for Shop {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Shop {
    /// A store of the owner `me` with a Playbook folder beside its files. Returns it with the id
    /// of the key `aud`, which is made but not registered yet.
    fn new(tag: &str) -> (Shop, String) {
        let s = Shop(std::env::temp_dir().join(format!("orchard-auditor-{tag}-{}", std::process::id())));
        let _ = fs::remove_dir_all(&s.0);
        for (file, text) in [
            ("work/a.md", "# A\n"),
            ("p/PLAYBOOK.md", "---\ntitle: P\ngoal: The goal of the owner\n---\n\n# P\n"),
            ("p/team.md", "# Team\n\n## boss\n- kind: builder\n\n## helper\n- kind: actor\n- of: boss\n"),
            ("p/phases/s1.md", "# One\n- lead: boss\n\n## step1\n- who: helper\n- accountable: boss\n- does: work\n"),
        ] {
            let at = s.0.join(file);
            fs::create_dir_all(at.parent().unwrap()).unwrap();
            fs::write(at, text).unwrap();
        }
        s.ok("me", &["key", "make", "me"]);
        s.ok("me", &["init", "--name", "shop", "--class", "internal"]);
        s.ok("me", &["rules", "set", "trusted=owner", "publish.on=true"]);
        s.ok("me", &["read", "--reason", "the first files"]);
        let made = s.ok("aud", &["key", "make", "aud"]);
        let at = made.find("y_").unwrap();
        (s, made[at..at + 66].to_string())
    }

    fn run(&self, who: &str, args: &[&str]) -> (bool, String) {
        let out = Command::new(env!("CARGO_BIN_EXE_orchard"))
            .args(args)
            .env("ORCHARD_KEYS", self.0.join("keys"))
            .env("ORCHARD_KEY", who)
            .env("ORCHARD_KEY_PASSPHRASE", "")
            .env("ORCHARD_STORE", self.0.join("store"))
            .env("ORCHARD_FOLDER", self.0.join("work"))
            .stdin(Stdio::null())
            .output()
            .unwrap();
        (out.status.success(), [out.stdout, out.stderr].map(|b| String::from_utf8_lossy(&b).to_string()).concat())
    }

    fn ok(&self, who: &str, args: &[&str]) -> String {
        let (done, text) = self.run(who, args);
        assert!(done, "{who}: {args:?}: {text}");
        text
    }

    fn refused(&self, who: &str, args: &[&str], why: &str) {
        let (done, text) = self.run(who, args);
        assert!(!done && text.contains(why), "{who}: {args:?}: {text}");
    }
}

#[test]
fn the_auditor_changes_nothing_and_still_sees_the_overviews() {
    let (s, _) = Shop::new("looks");
    s.ok("me", &["key", "add", "aud", "--person", "aud", "--role", "auditor", "--right", "release-internal"]);
    s.ok("lea", &["key", "make", "lea"]);
    s.ok("me", &["key", "add", "lea", "--person", "lea", "--right", "release-internal"]);
    let playbook = s.0.join("p").to_string_lossy().to_string();
    let publish = ["playbook", "publish", "p", "--path", playbook.as_str(), "--reason", "the first version"];
    let release = ["publish", "release", "a.md", "--item", "promo", "--why", "for the spring campaign of this year"];
    let acts: [&[&str]; 7] = [
        &publish,
        &release,
        &["goal", "set", "sell more"],
        &["item", "add", "write a page"],
        &["workspace", "save", "a draft"],
        &["restricted", "add", "file", "a.md", "--reason", "not for all"],
        &["asset", "lock", "a.md", "--reason", "I work on it"],
    ];
    let before = s.ok("me", &["verify", "--json"]);
    for act in acts {
        s.refused("aud", act, NO);
    }
    assert_eq!(s.ok("me", &["verify", "--json"]), before);
    assert!(s.ok("me", &["playbook", "list"]).contains("No playbooks published"));
    // The same acts are good ones for somebody else with the same rights.
    for act in acts {
        s.ok("lea", act);
    }
    for look in [&["admin", "summary"][..], &["alerts"], &["readers", "list"], &["secret", "list"], &["outbound", "log"], &["history"], &["playbook", "list"], &["verify"]] {
        s.ok("aud", look);
    }
}

#[test]
fn the_auditor_never_becomes_the_owner_but_takes_the_own_key_back() {
    let (s, aud) = Shop::new("owner");
    s.ok("me", &["key", "add", "aud", "--person", "aud"]);
    s.ok("me", &["key", "handover", &aud, "--reason", "aud takes it over"]);
    // The role came after the offer.
    s.ok("me", &["key", "change", &aud, "--role", "auditor", "--right", "handover-target"]);
    s.refused("aud", &["key", "take"], NO);
    s.ok("me", &["handover", "stop", "--reason", "somebody else takes it"]);
    s.refused("me", &["key", "handover", &aud, "--reason", "aud takes it over"], "the key of the auditor never becomes the owner key");
    s.ok("aud", &["key", "revoke", &aud, "--reason", "the key got lost"]);
    s.refused("aud", &["admin", "summary"], "");
}
