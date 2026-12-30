//! The tool server, run as an AI tool runs it: `orchard tools serve --inside --actor NAME`.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{json, Value};

struct Desk {
    base: PathBuf,
}

impl Desk {
    fn command(&self, key: &str, args: &[&str]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_orchard"));
        c.args(args)
            .env("ORCHARD_KEYS", self.base.join("keys"))
            .env("ORCHARD_KEY", key)
            .env("ORCHARD_STORE", self.base.join("store"))
            .env("ORCHARD_FOLDER", self.base.join("work"))
            .env("ORCHARD_KEY_PASSPHRASE", "");
        c
    }

    fn run(&self, key: &str, args: &[&str]) -> String {
        let out = self.command(key, args).output().unwrap();
        let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert!(out.status.success(), "{args:?}: {text}");
        text
    }

    /// Starts the server with the key of the owner in ORCHARD_KEY and calls one tool.
    fn call(&self, serve: &[&str], tool: &str, args: Value) -> (bool, String) {
        let mut child = self
            .command("me", &[&["tools", "serve", "--inside"], serve].concat())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let ask = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": tool, "arguments": args}});
        // (A server that refuses to start may have closed its input already.)
        let _ = writeln!(child.stdin.take().unwrap(), "{ask}");
        let out = child.wait_with_output().unwrap();
        let Ok(answer) = serde_json::from_slice::<Value>(&out.stdout) else {
            return (false, String::from_utf8_lossy(&out.stderr).to_string() + &String::from_utf8_lossy(&out.stdout));
        };
        let result = &answer["result"];
        (result["isError"] == json!(false), result["content"][0]["text"].as_str().unwrap_or_default().to_string())
    }

    fn enter(&self, folder: &Path) -> String {
        let id = id_in(&self.run("me", &["register", "add", folder.to_str().unwrap(), "--type", "connector"]), "r_");
        self.run("ana", &["register", "review", &id]);
        self.run("ben", &["register", "review", &id]);
        id
    }
}

fn id_in(text: &str, mark: &str) -> String {
    let at = text.find(mark).unwrap_or_else(|| panic!("no {mark} in {text}"));
    text[at..].chars().take(66).collect()
}

fn connector(base: &Path, tools: &str) -> PathBuf {
    let folder = base.join("orchard");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("CONNECTOR.md"), format!("---\nname: orchard\nversion: 1.0.0\ntools:\n{tools}---\n")).unwrap();
    folder
}

#[test]
fn the_server_acts_as_the_actor_and_runs_only_what_the_register_lists() {
    let base = std::env::temp_dir().join(format!("orchard-serve-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(base.join("work")).unwrap();
    fs::write(base.join("work/a.js"), "export function tax(x) { return x; }\n").unwrap();
    let d = Desk { base: base.clone() };

    d.run("me", &["key", "make", "me"]);
    d.run("me", &["init", "--name", "shop", "--class", "code"]);
    d.run("me", &["rules", "set", "trusted=owner"]);
    d.run("me", &["read", "--reason", "the first version"]);
    let ids = ["ana", "ben", "helper"].map(|k| id_in(&d.run("me", &["key", "make", k]), "y_"));
    for k in ["ana", "ben"] {
        d.run("me", &["key", "add", k, "--name", k, "--person", k]);
    }
    d.run("me", &["register", "reviewer-give", &ids[0]]);
    d.run("me", &["register", "reviewer-give", &ids[1]]);
    d.run("me", &["key", "add", "helper", "--name", "helper", "--kind", "actor", "--person", "owner"]);
    d.run("me", &["actor", "define", "helper", "--reason", "helps with code"]);
    d.run("me", &["actor", "add", &ids[2], "--as", "helper", "--reason", "my AI helper"]);
    let actor = ["--actor", "helper"];
    let search = || d.call(&actor, "orchard_search", json!({"query": "tax"}));
    let refused = |(ok, text): (bool, String), why: &str| assert!(!ok && text.contains(why), "wanted \"{why}\": {ok} {text}");

    refused(search(), "no live grant");
    d.run("me", &["grant", "give", &ids[2], "--minutes", "30"]);
    refused(search(), "is not in the register of Skills");

    // Two reviewers, then a pick.
    let folder = connector(&base, "  - orchard_search: reads\n  - orchard_offer: changes\n  - orchard_keep: reads\n");
    let first = id_in(&d.run("me", &["register", "add", folder.to_str().unwrap(), "--type", "connector"]), "r_");
    d.run("ana", &["register", "review", &first]);
    refused(search(), "1 of its 2 reviewers");
    d.run("ben", &["register", "review", &first]);
    refused(search(), "was not picked");
    d.run("me", &["register", "allow", &first, "--person", "owner"]);
    let (ok, text) = search();
    assert!(ok && text.contains("a.js"), "{text}");

    // A tool that is not listed, one with a false mark, and one that does not exist.
    refused(d.call(&actor, "orchard_history", json!({})), "does not list");
    refused(d.call(&actor, "orchard_keep", json!({"text": "a note"})), "true mark is \"changes\"");
    refused(d.call(&actor, "orchard_nothing", json!({})), "unknown MCP tool");

    // The change is offered by the actor and waits. ORCHARD_KEY names the owner, whose change
    // would land at once: that key must not be used.
    let files = json!([{"path": "ai.txt", "text": "by the AI"}]);
    let offer = json!({"line": "main", "reason": "written by the AI", "files": files});
    let (ok, text) = d.call(&actor, "orchard_offer", offer.clone());
    assert!(ok && !text.contains("\"landed\""), "{text}");
    assert!(!d.run("me", &["history"]).contains("written by the AI"));

    // The key of a person runs no tool, with --actor or without it.
    refused(d.call(&["--actor", "me"], "orchard_search", json!({"query": "tax"})), "never with the key of a person");
    refused(d.call(&[], "orchard_offer", offer), "never with the key of a person");
    refused(d.call(&["--actor", "nobody"], "orchard_lines", json!({})), "nobody");

    // Taken back from the person, then given again, then blocked for everybody.
    d.run("me", &["register", "take", &first, "--person", "owner"]);
    refused(search(), "was not picked");
    d.run("me", &["register", "allow", &first, "--person", "owner"]);
    assert!(search().0);
    d.run("me", &["register", "deny", "orchard", "--reason", "a leak"]);
    refused(search(), "deny list");

    // A second entry of the same version does not get around the block.
    let second = connector(&base.join("again"), "  - orchard_search: reads\n");
    let again = || d.command("me", &["register", "add", second.to_str().unwrap(), "--type", "connector"]).output().unwrap();
    let r = again();
    assert!(!r.status.success() && String::from_utf8_lossy(&r.stderr).contains("EXISTS"), "{r:?}");
    refused(search(), "deny list");
    d.run("me", &["register", "remove", &first]);
    assert!(again().status.success());
    refused(search(), "deny list");
    d.run("me", &["verify"]);
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn the_pick_of_a_manager_counts_for_the_people_below() {
    let base = std::env::temp_dir().join(format!("orchard-pick-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(base.join("work")).unwrap();
    fs::write(base.join("work/a.js"), "export function tax(x) { return x; }\n").unwrap();
    let d = Desk { base: base.clone() };
    d.run("me", &["key", "make", "me"]);
    d.run("me", &["init", "--name", "shop", "--class", "code"]);
    d.run("me", &["rules", "set", "trusted=owner"]);
    d.run("me", &["read", "--reason", "the first version"]);
    let ids = ["ana", "ben", "bot"].map(|k| id_in(&d.run("me", &["key", "make", k]), "y_"));
    for (k, id) in [("ana", &ids[0]), ("ben", &ids[1])] {
        d.run("me", &["key", "add", k, "--name", k, "--person", k]);
        d.run("me", &["register", "reviewer-give", id]);
        d.run("me", &["builder", "add", id]);
    }
    d.run("me", &["key", "add", "bot", "--name", "bot", "--kind", "actor", "--person", "ana"]);
    d.run("me", &["actor", "define", "bot", "--reason", "helps with code"]);
    d.run("ana", &["actor", "add", &ids[2], "--as", "bot", "--reason", "my AI helper"]);
    d.run("ana", &["grant", "give", &ids[2], "--minutes", "30"]);
    let entry = d.enter(&connector(&base, "  - orchard_search: reads\n"));
    let search = || d.call(&["--actor", "bot"], "orchard_search", json!({"query": "tax"}));

    assert!(search().1.contains("was not picked"));
    d.run("me", &["register", "allow", &entry, "--person", "owner"]);
    let (ok, text) = search();
    assert!(ok, "the owner stands above ana: {text}");
    // The pick for ana herself is nearer than the pick of the owner.
    d.run("me", &["register", "take", &entry, "--person", "ana"]);
    assert!(search().1.contains("was not picked"));
    let _ = fs::remove_dir_all(&base);
}
