//! From the first right or restricted mark on, every command that takes files out of the store
//! folder of this computer asks what the key may read: `checkout`, `history`, `diff` and
//! `blame`, and the other ways to the same files. A key that may read nothing is refused; a key
//! that may read a part gets that part, and the rest is not even named; a key with the right
//! gets everything it asks for.

use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};

const PLAN: &str = "the prices of next year";
const PAY: &str = "what everybody earns";

struct Shop {
    dir: PathBuf,
    first: String,
}

impl Drop for Shop {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn id_in(text: &str, kind: &str) -> String {
    let at = text.match_indices(kind).find(|(i, _)| text[i + 2..].bytes().take(64).filter(u8::is_ascii_hexdigit).count() == 64);
    let (i, _) = at.unwrap_or_else(|| panic!("no {kind} id in: {text}"));
    text[i..i + 66].to_string()
}

impl Shop {
    /// Everyone works in a folder of their own. `nobody` names no key at all.
    fn run(&self, who: &str, args: &[&str]) -> (bool, String) {
        let mut c = Command::new(env!("CARGO_BIN_EXE_orchard"));
        c.args(args).env_remove("ORCHARD_KEY").env("ORCHARD_KEYS", self.dir.join("keys")).env("ORCHARD_KEY_PASSPHRASE", "");
        c.env("ORCHARD_STORE", self.dir.join("store")).env("ORCHARD_FOLDER", self.folder(who));
        if who != "nobody" {
            c.env("ORCHARD_KEY", who);
        }
        let out = c.output().unwrap();
        (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
    }

    /// What one of the tools for AI programs answers.
    fn tool(&self, who: &str, tool: &str, args: &serde_json::Value) -> String {
        let mut c = Command::new(env!("CARGO_BIN_EXE_orchard"));
        c.args(["tools", "serve", "--inside"]).env("ORCHARD_KEY", who).env("ORCHARD_KEYS", self.dir.join("keys")).env("ORCHARD_KEY_PASSPHRASE", "");
        c.env("ORCHARD_STORE", self.dir.join("store")).env("ORCHARD_FOLDER", self.folder(who));
        let mut child = c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let ask = serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": tool, "arguments": args}});
        let _ = writeln!(child.stdin.take().unwrap(), "{ask}");
        let out = child.wait_with_output().unwrap();
        format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr))
    }

    fn ok(&self, who: &str, args: &[&str]) -> String {
        let (done, text) = self.run(who, args);
        assert!(done, "{who}: {args:?} is refused:\n{text}");
        text
    }

    fn refused(&self, who: &str, args: &[&str]) {
        let (done, text) = self.run(who, args);
        assert!(!done && text.contains("NOT_ALLOWED"), "{who}: {args:?} is not refused:\n{text}");
        self.tells_nothing(who, args, &text);
    }

    fn tells_nothing(&self, who: &str, args: &[&str], text: &str) {
        // (A refusal may repeat the path that the command itself was given.)
        for closed in [PLAN, PAY, "private/plan.txt", "src/pay.txt"] {
            assert!(!text.contains(closed) || args.contains(&closed), "{who}: {args:?} tells \"{closed}\":\n{text}");
        }
    }

    fn folder(&self, who: &str) -> PathBuf {
        self.dir.join(format!("folder-{who}"))
    }

    fn has(&self, who: &str, file: &str) -> bool {
        self.folder(who).join(file).exists()
    }

    fn change(&self, who: &str, file: &str, text: &str) {
        let to = self.folder(who).join(file);
        fs::create_dir_all(to.parent().unwrap()).unwrap();
        fs::write(to, text).unwrap();
    }

    fn add_key(&self, name: &str, kind: &str, person: &str) -> String {
        let made = format!("{}{}", self.ok(name, &["key", "make", name]), self.ok(name, &["key", "show", name]));
        let public = made.lines().find_map(|l| l.to_lowercase().split_once("public key:").map(|(_, r)| r.trim()[..64].to_string())).unwrap();
        self.ok("owner", &["key", "add", &public, "--name", name, "--kind", kind, "--person", person]);
        id_in(&made, "y_")
    }

    /// A store of the owner with two changes. Nobody is limited yet.
    fn open_to_all() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!("orchard-read-rights-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        let _ = fs::remove_dir_all(&dir);
        let mut s = Self { dir, first: String::new() };
        s.ok("owner", &["key", "make", "owner"]);
        s.ok("owner", &["init", "--name", "Shop", "--class", "code"]);
        s.ok("owner", &["rules", "set", "trusted=owner"]);
        s.change("owner", "src/price.js", "export const price = 1;\n");
        s.change("owner", "src/pay.txt", &format!("{PAY}\n"));
        s.change("owner", "private/plan.txt", "a plan\n");
        s.first = id_in(&s.ok("owner", &["read", "--reason", "the first version"]), "c_");
        s.change("owner", "src/price.js", "export const price = 2;\n");
        s.change("owner", "private/plan.txt", &format!("{PLAN}\n"));
        s.ok("owner", &["read", "--reason", "new prices"]);
        s
    }

    /// The owner may write everything, and `src/pay.txt` is restricted. `part` may read `src`,
    /// `all` everything, `none` nothing. The AI key `ai` has a grant, `idle` has none.
    fn limited() -> Self {
        let s = Self::open_to_all();
        for person in ["part", "all", "none"] {
            s.add_key(person, "person", person);
        }
        let ai = s.add_key("ai", "actor", "owner");
        let idle = s.add_key("idle", "actor", "owner");
        s.ok("stranger", &["key", "make", "stranger"]);
        s.ok("owner", &["actor", "define", "helper", "--reason", "an AI that helps"]);
        for key in [&ai, &idle] {
            s.ok("owner", &["actor", "add", key, "--as", "helper", "--reason", "an AI that helps"]);
        }
        s.ok("owner", &["access", "set", "write", "--person", "owner", "--reason", "the owner writes"]);
        s.ok("owner", &["access", "set", "read", "--person", "part", "--path", "src", "--reason", "works on the source"]);
        s.ok("owner", &["access", "set", "read", "--person", "all", "--reason", "reads along"]);
        s.ok("owner", &["restricted", "add", "file", "src/pay.txt", "--reason", "wages"]);
        s.ok("owner", &["grant", "give", &ai, "--scope", "src", "--minutes", "60"]);
        s
    }

    /// The four commands, each on what a reader of `src` may see.
    fn four(&self) -> [Vec<&str>; 4] {
        [vec!["checkout"], vec!["history"], vec!["diff", "--from", &self.first, "--to", "main"], vec!["blame", "src/price.js"]]
    }
}

#[test]
fn a_key_that_may_read_nothing_is_refused_on_all_four() {
    let s = Shop::limited();
    for who in ["nobody", "stranger", "none", "idle"] {
        for args in s.four() {
            s.refused(who, &args);
        }
        assert!(!s.has(who, "src") && !s.has(who, "private"), "{who}: files were written");
    }
}

#[test]
fn a_right_or_a_live_grant_opens_exactly_its_part_on_all_four() {
    let s = Shop::limited();
    for who in ["part", "ai"] {
        for args in s.four() {
            let text = s.ok(who, &args);
            s.tells_nothing(who, &args, &text);
        }
        assert!(s.has(who, "src/price.js"), "{who}: the open file was not written");
        assert!(!s.has(who, "src/pay.txt") && !s.has(who, "private"), "{who}: a closed file was written");
        assert!(s.ok(who, &s.four()[2]).contains("+export const price = 2;"), "{who}: the open change is not shown");
        for closed in ["private/plan.txt", "src/pay.txt"] {
            s.refused(who, &["blame", closed]);
        }
        let counted = s.ok(who, &["history", "--json"]);
        let counted: serde_json::Value = serde_json::from_str(&counted).unwrap();
        let changes = counted.pointer("/result/changes").or_else(|| counted.pointer("/changes")).unwrap();
        assert_eq!([&changes[0]["files"], &changes[1]["files"]], [1, 1], "{who}: closed files are counted");
    }
}

#[test]
fn a_right_to_everything_reads_everything_but_what_is_restricted() {
    let s = Shop::limited();
    for who in ["owner", "all"] {
        for args in s.four() {
            s.ok(who, &args);
        }
        assert!(s.has(who, "src/price.js") && s.has(who, "private/plan.txt"), "{who}");
        assert!(s.ok(who, &s.four()[2]).contains(PLAN), "{who}");
        assert!(s.ok(who, &["blame", "private/plan.txt"]).contains(PLAN), "{who}");
        s.refused(who, &["blame", "src/pay.txt"]);
    }
    assert!(!s.has("all", "src/pay.txt"));
    // (The file that the owner wrote themself is not taken away from their folder.)
    assert!(s.has("owner", "src/pay.txt"));
}

#[test]
fn a_restricted_mark_alone_is_enough() {
    let s = Shop::open_to_all();
    s.ok("owner", &["restricted", "add", "file", "src/pay.txt", "--reason", "wages"]);
    for args in s.four() {
        s.refused("nobody", &args);
    }
    s.refused("owner", &["blame", "src/pay.txt"]);
}

#[test]
fn an_ended_grant_closes_all_four_again() {
    let s = Shop::limited();
    s.ok("ai", &["history"]);
    let grant = id_in(&s.ok("owner", &["grant", "list"]), "r_");
    s.ok("owner", &["grant", "end", &grant]);
    for args in s.four() {
        s.refused("ai", &args);
    }
}

#[test]
fn a_store_that_limits_nobody_needs_no_key() {
    let s = Shop::open_to_all();
    for args in s.four() {
        s.ok("nobody", &args);
    }
    assert!(s.has("nobody", "private/plan.txt"));
}

#[test]
fn the_other_ways_to_the_same_files_are_closed_too() {
    let s = Shop::limited();
    let there = s.folder("idle").display().to_string();
    s.refused("idle", &["folder", "add", &there]);
    for args in [vec!["status"], vec!["myfiles"], vec!["myfiles", "open", "src/price.js"], vec!["proposal", "list"], vec!["proposal", "show", "p_"]] {
        s.refused("nobody", &args);
        s.refused("idle", &args);
    }
    assert!(!s.has("idle", "src"));
    for args in [vec!["checkout"], vec!["status"], vec!["myfiles"], vec!["myfiles", "open", "src/price.js"], vec!["proposal", "list"]] {
        let text = s.ok("part", &args);
        s.tells_nothing("part", &args, &text);
    }
    // The list of what is restricted names it, so it is for those who look after it.
    for who in ["nobody", "idle", "ai", "part"] {
        let (done, text) = s.run(who, &["restricted", "list"]);
        assert!(!done, "{who}: {text}");
        s.tells_nothing(who, &["restricted", "list"], &text);
    }
    assert!(s.ok("owner", &["restricted", "list"]).contains("src/pay.txt"));
    for closed in ["private/plan.txt", "src/pay.txt"] {
        s.refused("part", &["myfiles", "open", closed]);
    }
    s.ok("owner", &["proposal", "list"]);
}

const NO_REASON: &str = "(the reason is not shown: this change also touches files your key may not read)";
const NO_CHANGE: &str = "(a change of files your key may not read)";

/// The reason of a change speaks of all its files, so it is for a reader of all of them.
#[test]
fn a_reason_is_told_to_a_reader_of_all_the_files() {
    let s = Shop::limited();
    s.change("owner", "private/plan.txt", "another plan\n");
    let hidden = id_in(&s.ok("owner", &["read", "--reason", "a secret plan"]), "c_");
    for args in [vec!["history"], vec!["ci", "changes"], vec!["proposal", "list"], vec!["history", "--json"], vec!["ci", "changes", "--json"], vec!["proposal", "list", "--json"]] {
        for who in ["part", "ai"] {
            let text = s.ok(who, &args);
            for told in ["the first version", "new prices", "a secret plan"] {
                // (The AI works for the owner, who made these changes, but with a key of its own.)
                assert!(!text.contains(told), "{who}: {args:?} tells \"{told}\":\n{text}");
            }
            if args[0] != "proposal" && args.last() != Some(&"--json") {
                assert_eq!((text.matches(NO_REASON).count(), text.matches(NO_CHANGE).count()), (2, 1), "{who}: {args:?}:\n{text}");
            }
        }
    }
    assert!(!s.ok("part", &["proposal", "list"]).contains(&hidden), "a review of closed files is listed");
    assert!(s.ok("owner", &["history"]).contains("a secret plan"));
    assert!(s.ok("all", &["history"]).contains("a secret plan"));
}

/// What an AI has on its own line is for its builder and the owner, until it is offered.
#[test]
fn the_line_of_an_ai_is_closed_by_its_name_and_by_the_id_of_its_change() {
    let s = Shop::limited();
    let line = "actor/owner/helper";
    s.ok("ai", &["checkout"]);
    s.change("ai", "src/price.js", "export const price = 3;\n");
    let id = id_in(&s.ok("ai", &["read", "--line", line, "--reason", "only a try"]), "c_");
    for name in [line, &id] {
        for args in [
            vec!["history", "--line", name],
            vec!["diff", "--from", "main", "--to", name],
            vec!["checkout", "--line", name],
            vec!["search", "price", "--line", name],
            vec!["explain", "price", "--line", name],
            vec!["schema", "list", "--line", name],
            vec!["term", "list", "--line", name],
            vec!["ci", "changes", "--line", name],
            vec!["propose", "--from", name, "--reason", "the work of another"],
        ] {
            let (done, text) = s.run("all", &args);
            assert!(!done && text.contains("UNKNOWN") && !text.contains("price = 3") && !text.contains("only a try"), "{args:?}:\n{text}");
        }
        for who in ["ai", "owner"] {
            assert!(s.ok(who, &["history", "--line", name]).contains("only a try"), "{who}");
        }
    }
    // The tools that an AI program calls answer the AI of another person the same.
    let theirs = s.add_key("theirs", "actor", "all");
    s.ok("all", &["actor", "add", &theirs, "--as", "helper", "--reason", "an AI that helps"]);
    s.ok("all", &["grant", "give", &theirs, "--scope", "src", "--minutes", "60"]);
    for name in [line, &id] {
        for (tool, args) in [
            ("orchard_history", serde_json::json!({ "line": name })),
            ("orchard_files", serde_json::json!({ "version": name })),
            ("orchard_file", serde_json::json!({ "path": "src/price.js", "version": name })),
            ("orchard_changed", serde_json::json!({ "from": "main", "to": name })),
        ] {
            let text = s.tool("theirs", tool, &args);
            assert!(text.contains("(UNKNOWN)") && !text.contains("price = 3") && !text.contains("only a try"), "{tool} {args}:\n{text}");
            // (Which tools its own AI may run, the register says.)
            assert!(!s.tool("ai", tool, &args).contains("(UNKNOWN)"), "{tool} {args}");
        }
    }
    // The doors to the outside do not carry it out for another person either.
    s.ok("owner", &["rules", "set", "doors.on=ci,git"]);
    s.add_key("eve", "person", "eve");
    s.ok("owner", &["access", "set", "read", "--person", "eve", "--reason", "sends the releases"]);
    let eve = id_in(&s.ok("eve", &["key", "show", "eve"]), "y_");
    s.ok("owner", &["key", "change", &eve, "--role", "maintainer"]);
    let out = s.dir.join("sent").display().to_string();
    for args in [["ci", "export", &out, "--line", line], ["git", "bundle", &out, "--line", line]] {
        let (done, text) = s.run("eve", &args);
        assert!(!done && text.contains("UNKNOWN"), "{args:?}:\n{text}");
    }
    s.ok("eve", &["ci", "export", &out, "--line", "main"]);
    // A change of a line that is open to all is still found by its id.
    s.ok("all", &["history", "--line", &s.first]);
    s.ok("owner", &["propose", "--from", line, "--reason", "looked at it"]);
}

/// A person who is asked for a vote sees what the change does, in the files they may read.
#[test]
fn a_proposal_shows_its_changed_lines_to_who_may_read_them() {
    let s = Shop::limited();
    let idle = id_in(&s.ok("idle", &["key", "show", "idle"]), "y_");
    s.ok("owner", &["grant", "give", &idle, "--minutes", "60"]);
    s.ok("idle", &["checkout"]);
    s.change("idle", "src/price.js", "export const price = 5;\n");
    s.change("idle", "private/plan.txt", "a plan of the AI\n");
    s.ok("idle", &["read", "--line", "actor/owner/helper", "--reason", "both files"]);
    let id = id_in(&s.ok("idle", &["propose", "--from", "actor/owner/helper", "--reason", "both files together"]), "p_");
    for show in [["proposal", "show", &id], ["sign", "show", &id]] {
        let all = s.ok("all", &show);
        for told in ["+export const price = 5;", "+a plan of the AI", "both files together"] {
            assert!(all.contains(told), "{show:?} does not show \"{told}\":\n{all}");
        }
        let part = s.ok("part", &show);
        assert!(part.contains("+export const price = 5;") && part.contains(NO_REASON), "{show:?}:\n{part}");
        assert!(!part.contains("a plan of the AI") && !part.contains("both files together"), "{show:?}:\n{part}");
        s.tells_nothing("part", &show, &part);
        s.refused("none", &show);
    }
}

/// A folder without the closed files is not a folder in which they were deleted.
#[test]
fn work_in_a_part_of_the_project_leaves_the_closed_files_alone() {
    let s = Shop::limited();
    let line = "actor/owner/helper";
    s.ok("ai", &["checkout"]);
    s.change("ai", "src/price.js", "export const price = 3;\n");
    assert!(s.ok("ai", &["read", "--line", line, "--reason", "a better price"]).contains("(+0 ~1 -0)"));
    assert!(s.ok("ai", &["status"]).contains("Clean"), "{}", s.ok("ai", &["status"]));
    // A second round, from the version that the first one made.
    s.change("ai", "src/price.js", "export const price = 4;\n");
    assert!(s.ok("ai", &["read", "--line", line, "--reason", "a price better still"]).contains("(+0 ~1 -0)"));
    s.ok("owner", &["propose", "--from", line, "--reason", "looked at both changes"]);
    s.ok("owner", &["checkout"]);
    let of = |file: &str| fs::read_to_string(s.folder("owner").join(file)).unwrap();
    assert_eq!(of("src/price.js"), "export const price = 4;\n");
    assert_eq!(of("private/plan.txt"), format!("{PLAN}\n"));
    // The version still holds the closed file: the owner takes the mark away and gets it.
    let mark = id_in(&s.ok("owner", &["restricted", "list"]), "r_");
    s.ok("owner", &["restricted", "remove", &mark, "--reason", "no longer closed"]);
    assert!(s.ok("owner", &["blame", "src/pay.txt"]).contains(PAY));
}
