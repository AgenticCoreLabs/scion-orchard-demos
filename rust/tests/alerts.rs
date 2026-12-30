//! After an emergency repair the program says that the owner and the auditor are told. `alerts`
//! shows it to them, and to nobody else.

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
    /// A code store where `lea` and `tom` hold the code right, `adm` is an admin and `aud` the auditor.
    fn new() -> Shop {
        let s = Shop(std::env::temp_dir().join(format!("orchard-alerts-{}", std::process::id())));
        let _ = fs::remove_dir_all(&s.0);
        fs::create_dir_all(s.0.join("me")).unwrap();
        fs::create_dir_all(s.0.join("lea")).unwrap();
        fs::write(s.0.join("me/a.js"), "export const a = 1;\n").unwrap();
        s.ok("me", &["key", "make", "me"]);
        s.ok("me", &["init", "--name", "shop", "--class", "code"]);
        s.ok("me", &["rules", "set", "trusted=owner"]);
        s.ok("me", &["read", "--reason", "the first files"]);
        for (name, what) in [("lea", ["--right", "code"]), ("tom", ["--right", "code"]), ("aud", ["--role", "auditor"]), ("adm", ["--role", "admin"])] {
            s.ok(name, &["key", "make", name]);
            s.ok("me", &["key", "add", name, "--person", name, what[0], what[1]]);
        }
        s
    }

    fn run(&self, who: &str, args: &[&str]) -> (bool, String) {
        let folder = self.0.join(if who == "lea" { "lea" } else { "me" });
        let out = Command::new(env!("CARGO_BIN_EXE_orchard"))
            .args(args)
            .env("ORCHARD_KEYS", self.0.join("keys"))
            .env("ORCHARD_KEY", who)
            .env("ORCHARD_KEY_PASSPHRASE", "")
            .env("ORCHARD_STORE", self.0.join("store"))
            .env("ORCHARD_FOLDER", folder)
            .stdin(std::process::Stdio::null())
            .output()
            .unwrap();
        (out.status.success(), [out.stdout, out.stderr].map(|b| String::from_utf8_lossy(&b).to_string()).concat())
    }

    fn ok(&self, who: &str, args: &[&str]) -> String {
        let (done, text) = self.run(who, args);
        assert!(done, "{who}: {args:?}: {text}");
        text
    }
}

#[test]
fn the_owner_and_the_auditor_see_an_emergency_repair() {
    let s = Shop::new();
    for who in ["me", "aud"] {
        let before = s.ok(who, &["alerts"]);
        assert!(before.contains("[rulebook]") && !before.contains("break-glass"), "{who}: {before}");
    }

    s.ok("lea", &["checkout"]);
    fs::write(s.0.join("lea/a.js"), "export const a = 2;\n").unwrap();
    s.ok("lea", &["read", "--line", "fix", "--reason", "repair the shop"]);
    let said = s.ok("lea", &["propose", "--from", "fix", "--reason", "the shop is down", "--break-glass", "the shop is down and nobody else is awake"]);
    assert!(said.contains("Alert \"break-glass\" goes to owner and auditor."), "{said}");
    let change = said.split_whitespace().find(|w| w.starts_with("c_")).unwrap().to_string();

    for who in ["me", "aud"] {
        let seen = s.ok(who, &["alerts"]);
        let line = seen.lines().find(|l| l.contains("[break-glass]")).unwrap_or_else(|| panic!("{who} is not told: {seen}"));
        assert!(line.contains(&change) && line.contains("by lea"), "{line}");
        let json = s.ok(who, &["alerts", "--json"]);
        assert!(json.contains("\"break-glass\"") && json.contains(&change), "{json}");
    }
    // An admin is not one of those that the log names, and the others may not ask at all.
    let admin = s.ok("adm", &["alerts"]);
    assert!(!admin.contains("break-glass"), "{admin}");
    for who in ["lea", "tom"] {
        let (done, text) = s.run(who, &["alerts"]);
        assert!(!done && text.contains("NOT_ALLOWED"), "{who}: {text}");
    }

    // A person who did not write it looks at it, and the alert stays in the list.
    s.ok("tom", &["review", &change, "ok"]);
    assert!(s.ok("me", &["alerts"]).contains(&change));
}
