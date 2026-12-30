//! A key that was taken back gets no answers any more, and neither does an AI whose time is
//! over: not from the files, and not from the records (runs, Playbooks, items, lists). `ask`
//! sends a model only what the asking key may read. And: a grant for "src/" is a grant for "src".

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use orchard_core::store::Store;

struct Shop {
    dir: PathBuf,
    /// The id of the key of the AI `helper`, which belongs to `sam`.
    helper: String,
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
    /// A store with two files, the owner, the person `sam`, and the AI `helper` of `sam`.
    fn new(tag: &str) -> Shop {
        let dir = std::env::temp_dir().join(format!("orchard-refused-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut s = Shop { dir, helper: String::new() };
        for (file, text) in [
            ("src/a.py", "def one():\n    return 1\n"),
            ("pay/list.md", "what everybody earns\n"),
            ("p/PLAYBOOK.md", "---\ntitle: P\ngoal: The goal of the owner\n---\n\n# P\n"),
            ("p/team.md", "# Team\n\n## boss\n- kind: builder\n\n## helper\n- kind: actor\n- of: boss\n"),
            ("p/phases/s1.md", "# One\n- lead: boss\n\n## step1\n- who: helper\n- accountable: boss\n- does: work\n"),
        ] {
            let at = s.dir.join("work").join(file);
            fs::create_dir_all(at.parent().unwrap()).unwrap();
            fs::write(at, text).unwrap();
        }
        s.ok("owner", &["key", "make", "owner"]);
        s.ok("owner", &["init", "--name", "shop", "--class", "internal"]);
        s.ok("owner", &["rules", "set", "trusted=owner"]);
        s.ok("owner", &["read", "--reason", "the first files"]);
        let sam = id_in(&s.ok("sam", &["key", "make", "sam", "--with-vault"]), "y_");
        s.ok("owner", &["key", "add", "sam", "--person", "sam"]);
        s.ok("owner", &["builder", "add", &sam, "--name", "sam", "--reason", "joins the team"]);
        s.helper = id_in(&s.ok("helper", &["key", "make", "helper"]), "y_");
        s.ok("owner", &["key", "add", "helper", "--person", "sam", "--kind", "actor"]);
        s.ok("owner", &["actor", "define", "helper", "--reason", "helps with code"]);
        s.ok("sam", &["actor", "add", &s.helper, "--as", "helper", "--reason", "my helper"]);
        s
    }

    /// `nobody` names no key at all.
    fn run(&self, who: &str, args: &[&str]) -> (bool, String) {
        let mut c = Command::new(env!("CARGO_BIN_EXE_orchard"));
        c.args(args).env_remove("ORCHARD_KEY").env("ORCHARD_KEYS", self.dir.join("keys")).env("ORCHARD_KEY_PASSPHRASE", "");
        c.env("ORCHARD_STORE", self.dir.join("store")).env("ORCHARD_FOLDER", self.dir.join("work"));
        if who != "nobody" {
            c.env("ORCHARD_KEY", who);
        }
        let out = c.stdin(std::process::Stdio::null()).output().unwrap();
        (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
    }

    fn ok(&self, who: &str, args: &[&str]) -> String {
        let (done, text) = self.run(who, args);
        assert!(done, "{who}: {args:?} is refused:\n{text}");
        text
    }

    fn no(&self, who: &str, args: &[&str], why: &str) {
        let (done, text) = self.run(who, args);
        assert!(!done && text.contains(why), "{who}: {args:?} is not refused with {why}:\n{text}");
    }

    /// The store limits who reads what from here on.
    fn close(&self) {
        for person in ["owner", "sam"] {
            self.ok("owner", &["access", "set", "write", "--person", person, "--reason", "our own team only"]);
        }
    }

    fn grant(&self, scope: &[&str]) -> String {
        let words = [&["grant", "give", &self.helper, "--minutes", "30"], scope].concat();
        id_in(&self.ok("sam", &words), "r_")
    }
}

#[test]
fn a_refused_key_gets_no_answer_from_the_records() {
    let s = Shop::new("records");
    let path = s.dir.join("work/p").to_string_lossy().to_string();
    s.ok("owner", &["playbook", "publish", "p", "--path", &path, "--reason", "the first version"]);
    let run = id_in(&s.ok("owner", &["run", "open", "p", "item1"]), "r_");
    let entry = id_in(&s.ok("sam", &["workspace", "save", "a draft of sam"]), "r_");
    let reads: Vec<Vec<&str>> = [
        "run list", "piece list", "decision list", "lesson list", "playbook list", "playbook show p", "teamplace list", "item list", "board", "goal list",
        "cycles", "actor list", "grant list", "register list", "register denied", "access show", "access history", "access log", "restricted list", "hold list",
        "share list", "persona list", "session list", "workspace list", "memory list", "artifact list", "model list", "tool log", "graph status",
    ]
    .iter()
    .map(|c| c.split(' ').collect())
    .chain([vec!["run", "brief", &run], vec!["run", "show", &run], vec!["workspace", "show", &entry]])
    .collect();
    s.ok("owner", &["graph", "build"]);

    // While the store limits nobody, whoever holds the folder reads it, with or without a key.
    s.ok("nobody", &["run", "brief", &run]);
    s.close();
    let grant = s.grant(&[]);
    for c in &reads {
        s.ok("helper", c);
        s.ok("sam", c);
        s.no("nobody", c, "name your key");
    }
    let brief = s.ok("helper", &["run", "brief", &run]);
    assert!(brief.contains("The goal of the owner"), "{brief}");

    s.ok("sam", &["grant", "end", &grant]);
    reads.iter().for_each(|c| s.no("helper", c, "no live grant"));

    s.grant(&[]);
    s.ok("owner", &["key", "revoke", &s.helper, "--reason", "it is not used any more"]);
    reads.iter().for_each(|c| s.no("helper", c, "not a live key"));

    s.ok("owner", &["builder", "off", "sam", "--reason", "left the company"]);
    reads.iter().for_each(|c| s.no("sam", c, "NOT_ALLOWED"));
    // The owner reads on, and anybody can still check the store itself.
    reads.iter().for_each(|c| assert!(s.run("owner", c).0, "{c:?}"));
    s.ok("nobody", &["verify"]);
}

#[test]
fn a_revoked_key_is_refused_in_an_open_store_too() {
    let s = Shop::new("open");
    s.ok("owner", &["playbook", "publish", "p", "--reason", "the first version"]);
    let run = id_in(&s.ok("owner", &["run", "open", "p", "item1"]), "r_");
    s.grant(&[]);
    s.ok("helper", &["run", "brief", &run]);
    s.ok("owner", &["key", "revoke", &s.helper, "--reason", "it is not used any more"]);
    s.no("helper", &["run", "brief", &run], "not a live key");
}

/// Commands that sign something or are for admins only. `{item}` and such are ids that `out` makes.
const ACTS: &str = "\
item add --title t --text t
item give --to bob --title t --text t
item agree {item} --yes
item plan {item}
item start {item}
item hand {item} --result done
item accept {item}
item end {item} --reason not-needed
goal set --title g --text g
goal close {goal} --how met
goal replace {goal} --title g --text g --reason a-better-goal
hold set store more --reason for-the-court
hold narrow {hold} file src/a.py --reason smaller-now
hold end {hold} --reason not-needed
hide {none} --reason a-leaked-file
purge {none} --ask --reason a-leaked-file
purge {none}
hidden read {none} --out never
actor define second --reason helps-too
actor off {helper} --reason not-needed
grant give {helper} --minutes 5
grant end {grant}
workspace save more
workspace edit {entry} --text new
workspace delete {entry}
playbook publish p --reason a-second-version
playbook derive p q --reason a-copy-of-it
playbook retire p
run open p item2
run stop {run}
run close {run} --dropped
decision add we-do-it --run {run}
lesson add we-learned --run {run}
piece open {run} step1
teamplace fill boss bob
restricted add folder p --reason closed-for-all
restricted remove {mark} --reason open-again
share give bob src
share end {share}
access set read --person bob --reason bob-reads-it
access check bob
builder off bob --reason left-the-company
team add ops --reason a-new-team
tree propose bob --manager sam --reason a-new-manager
invite create --reason a-new-person
offboard bob --reason left-the-company
key change {bob} --give-right code
key revoke {bob} --reason lost-the-key
key handover {bob} --reason a-new-owner
handover list
rules set votes.required=1
register deny somename --reason a-bad-tool
asset lock src/a.py --reason i-work-on-it
read --reason another-change
undo
revert {change} --reason take-it-back
review {change} ok
vote {change} yes
tag add src/a.py stock --reason a-tag-on-it
admin summary
alerts";

/// Sam, an admin, does something of each kind, and then is out: `how` puts them out. After that
/// every act is refused with one of the words, and no log of the store has a new row.
fn out(tag: &str, how: &[&str], says: &[&str]) {
    let s = Shop::new(tag);
    let sam = id_in(&s.ok("sam", &["key", "show", "sam"]), "y_");
    s.ok("owner", &["key", "change", &sam, "--give-role", "admin"]);
    let bob = id_in(&s.ok("bob", &["key", "make", "bob"]), "y_");
    s.ok("owner", &["key", "add", "bob", "--person", "bob", "--role", "admin"]);
    s.ok("owner", &["builder", "add", &bob, "--name", "bob", "--reason", "joins the team"]);
    s.ok("sam", &["playbook", "publish", "p", "--reason", "the first version"]);
    let made = |who: &str, act: &str| id_in(&s.ok(who, &act.split(' ').collect::<Vec<_>>()), "r_");
    let ids = [
        ("{item}", made("sam", "item add --title t --text t")),
        ("{goal}", made("sam", "goal set --title g --text g")),
        ("{hold}", made("bob", "hold set folder src --reason for-the-court")),
        ("{entry}", made("sam", "workspace save a-draft")),
        ("{run}", made("sam", "run open p item1")),
        ("{mark}", made("sam", "restricted add folder pay --reason closed-for-all")),
        ("{share}", made("sam", "share give bob src")),
        ("{grant}", s.grant(&[])),
        ("{change}", id_in(&s.ok("owner", &["--json", "history"]), "c_")),
        ("{none}", format!("x_{}", "0".repeat(64))),
        ("{helper}", s.helper.clone()),
        ("{bob}", bob),
    ];
    let how: Vec<&str> = how.iter().map(|w| if *w == "SAM" { sam.as_str() } else { w }).collect();
    s.ok("owner", &how);

    let rows = || {
        let store = Store::open(&s.dir.join("store"), true).unwrap();
        let logs = store.records.logs().unwrap();
        logs.into_iter().map(|l| (store.records.head(&l).unwrap().seq, l)).collect::<Vec<_>>()
    };
    let before = rows();
    for act in ACTS.lines() {
        let act = ids.iter().fold(act.to_string(), |a, (name, id)| a.replace(name, id));
        let (done, text) = s.run("sam", &act.split(' ').collect::<Vec<_>>());
        assert!(!done && text.contains("NOT_ALLOWED") && says.iter().any(|w| text.contains(w)), "{act}: {text}");
    }
    assert_eq!(rows(), before, "a refused act wrote something");
    // The AI of sam is out with sam when the person was switched off.
    if how[0] == "builder" {
        s.no("helper", &["workspace", "save", "more"], "switched off");
    }
}

#[test]
fn a_person_who_was_switched_off_signs_nothing_more() {
    out("off", &["builder", "off", "sam", "--reason", "left the company"], &["switched off"]);
}

#[test]
fn a_key_that_was_taken_back_signs_nothing_more() {
    let says = ["revoked", "not a live key", "an active admin key", "an active person key", "only an admin opens"];
    out("back", &["key", "revoke", "SAM", "--also", "bob", "--reason", "the key was lost"], &says);
}

#[test]
fn a_folder_with_a_slash_at_its_end_is_the_same_folder() {
    let s = Shop::new("slash");
    s.close();
    for scope in ["src", "src/"] {
        s.grant(&["--scope", scope]);
        assert!(s.ok("helper", &["grant", "check", "src/a.py"]).contains("allowed=true"), "{scope}");
        assert!(s.ok("helper", &["grant", "check", "pay/list.md"]).contains("allowed=false"), "{scope}");
        assert!(s.ok("helper", &["grant", "check", "srcs/a.py"]).contains("allowed=false"), "{scope}");
    }
    // What is no folder of the project gives no grant at all, and says so.
    for scope in [".", "../src", "a//b", ""] {
        s.no("sam", &["grant", "give", &s.helper, "--scope", scope], "is no folder in the project");
    }
}

#[test]
fn a_grant_for_one_file_opens_that_file_and_no_other() {
    let s = Shop::new("exact");
    s.close();
    let sees = |path: &str| s.ok("helper", &["grant", "check", path]).contains("allowed=true");
    for file in ["src/a.py", "file:src/a.py"] {
        s.grant(&["--exact", file]);
        assert!(sees("src/a.py") && !sees("pay/list.md") && !sees("src/b.py") && !sees("src/a.py/x"), "{file}");
    }
    // The commands that show files go by it too.
    s.ok("helper", &["blame", "src/a.py"]);
    s.no("helper", &["blame", "pay/list.md"], "may not read \"pay/list.md\"");
    s.grant(&["--scope", "pay", "--exact", "src/a.py"]);
    assert!(sees("src/a.py") && sees("pay/list.md") && !sees("p/team.md"));
    // What would open nothing is refused, and says what to write.
    s.no("sam", &["grant", "give", &s.helper, "--exact", "src"], "--scope src");
    s.no("sam", &["grant", "give", &s.helper, "--exact", "src/"], "--scope src");
    for word in ["path:src/a.py", "item:r_1", "../a.py", "file:", ""] {
        s.no("sam", &["grant", "give", &s.helper, "--exact", word], "--exact takes one file");
    }
}

#[test]
fn an_ai_writes_only_the_one_file_of_its_grant() {
    let s = Shop::new("write");
    s.close();
    s.grant(&["--exact", "src/a.py"]);
    let desk = s.dir.join("desk").to_string_lossy().to_string();
    let got = s.ok("helper", &["checkout", "--folder", &desk]);
    assert!(got.contains("1 written"), "{got}");
    let read = ["read", "--line", "try", "--reason", "a better answer", "--folder", &desk];
    fs::write(s.dir.join("desk/src/a.py"), "def one():\n    return 2\n").unwrap();
    s.ok("helper", &read);
    fs::write(s.dir.join("desk/src/b.py"), "def two():\n    return 2\n").unwrap();
    s.no("helper", &read, "does not cover \"src/b.py\"");
}

#[test]
fn a_model_is_told_only_what_the_asking_key_may_read() {
    let s = Shop::new("ask");
    s.close();
    s.ok("owner", &["model", "add", "small", "--inside", "--address", "http://127.0.0.1:9/ask", "--reason", "a model of ours"]);
    let ask = ["ask", "what does one do", "--dry-run", "--json"];
    s.no("helper", &ask, "no live grant");
    s.grant(&["--scope", "src/"]);
    let sources = |who: &str| serde_json::from_str::<serde_json::Value>(&s.ok(who, &ask)).unwrap()["sources"].to_string();
    assert_eq!(sources("helper"), "[\"src/a.py\"]");
    assert!(sources("sam").contains("pay/list.md"));
}
