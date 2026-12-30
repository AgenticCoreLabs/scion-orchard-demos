//! Two copies of a store that both went on: nothing gets lost and no store gets damaged.
//! An early build copied the place of each line from one side to the other.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use orchard_core::enc::Value;
use orchard_core::errors::{ErrorCode, OrchardError};
use orchard_core::keys::KeySigner;
use orchard_core::ledger::now_ms;
use orchard_core::refs::encode_ref;
use orchard_core::rulebook::set_rules;
use orchard_core::store::Store;
use orchard_governance::register_of;
use orchard_net::server::{http_request_with_body, remote_add, remote_remove, start_server_background_with_token};
use orchard_net::sync::{clone_store, push_to_remote_with_token, sync_from_remote, SyncResult};
use orchard_vcs::advanced::{repair_lines, repair_plan};
use orchard_vcs::door::{head_of, undo};
use orchard_vcs::verify::verify_store;
use orchard_vcs::work::{checkout_folder, read_folder};
use orchard_work::workspace::workspace_save;

const TOKEN: &str = "a-token-of-the-test";

struct Two {
    dir: PathBuf,
    owner: KeySigner,
    /// The name of the remote in the clone: a folder, or a server in front of the same store.
    remote: &'static str,
}

impl Drop for Two {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

type Done = Result<SyncResult, OrchardError>;

/// The first store with one change, and a clone of it.
fn two(tag: &str, remote: &'static str) -> Two {
    let dir = std::env::temp_dir().join(format!("orchard-both-{tag}-{remote}-{}-{}", std::process::id(), now_ms()));
    let owner = KeySigner::generate();
    let first = Store::init(&dir.join("first"), tag, "code", &owner.public_key, now_ms()).unwrap();
    let register = register_of(&first).unwrap();
    let me = Value::Text(register.person_of(&owner.key_id).unwrap().to_string());
    set_rules(&first.records, &first.id, &register, &owner, BTreeMap::from([("trusted".to_string(), Value::List(vec![me]))]), now_ms()).unwrap();
    drop(first);
    let t = Two { dir, owner, remote };
    t.land("first", "main", "start.txt");
    clone_store(&t.at("first").to_string_lossy(), &t.at("clone")).unwrap();
    let (addr, _) = start_server_background_with_token(&t.at("first"), "127.0.0.1", 0, Some(TOKEN.to_string())).unwrap();
    remote_add(&t.at("clone"), "server", &format!("http://{addr}"), None).unwrap();
    std::env::set_var("ORCHARD_SERVER_TOKEN", TOKEN);
    t
}

impl Two {
    fn at(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    /// Lands a new file on a line of a store. A line that is not there yet starts from `main`.
    fn land(&self, store: &str, line: &str, file: &str) -> String {
        let mut s = Store::open(&self.at(store), false).unwrap();
        let folder = self.dir.join(format!("w-{store}-{}-{file}", line.replace('/', "-")));
        fs::create_dir_all(&folder).unwrap();
        for from in [line, "main"] {
            if head_of(&s, from).unwrap().is_some() {
                checkout_folder(&s, &folder, from, true).unwrap();
                break;
            }
        }
        fs::write(folder.join(file), format!("{file} of {store}\n")).unwrap();
        read_folder(&mut s, &folder, line, "a change of the test", &self.owner, now_ms()).unwrap().change
    }

    fn fetch(&self) -> Done {
        sync_from_remote(&self.at("clone"), Some(self.remote), Some(&self.owner))
    }

    fn push(&self) -> Done {
        push_to_remote_with_token(&self.at("clone"), Some(self.remote), Some(TOKEN))
    }

    fn head(&self, store: &str, line: &str) -> Option<String> {
        head_of(&Store::open(&self.at(store), true).unwrap(), line).unwrap()
    }

    /// Both stores check, and every line of each opens in a folder.
    fn both_whole(&self, what: &str) {
        for name in ["first", "clone"] {
            let s = Store::open(&self.at(name), true).unwrap();
            let v = verify_store(&s, true).unwrap();
            assert!(v.ok, "{what}, {name}: {:?}", v.problems);
            for (n, line) in s.records.keys("refs", "", None).unwrap().into_iter().enumerate() {
                let out = self.dir.join(format!("out-{name}-{n}"));
                let _ = fs::remove_dir_all(&out);
                fs::create_dir_all(&out).unwrap();
                checkout_folder(&s, &out, &line.key, true).unwrap();
            }
        }
    }
}

/// Every row of every log but `sync`, in which each copy notes its own fetches.
fn rows(at: &Path) -> BTreeMap<String, i64> {
    let s = Store::open(at, true).unwrap();
    s.records.logs().unwrap().into_iter().filter(|l| l != "sync").map(|l| (l.clone(), s.records.head(&l).unwrap().seq)).collect()
}

fn each(tag: &str, test: impl Fn(&Two)) {
    for remote in ["origin", "server"] {
        test(&two(tag, remote));
    }
}

#[test]
fn a_fetch_leaves_a_change_that_was_not_pushed_yet() {
    each("ahead", |t| {
        let mine = t.land("clone", "main", "mine.txt");
        assert_eq!(t.fetch().unwrap().rows_pulled, 0);
        assert_eq!(t.head("clone", "main").as_ref(), Some(&mine));
        t.both_whole("after the fetch");
        assert_eq!(t.push().unwrap().refs_updated, 1);
        assert_eq!(t.head("first", "main"), Some(mine));
        t.both_whole("after the push");
        assert_eq!(t.push().unwrap().refs_updated, 0, "nothing is sent twice");
    });
}

#[test]
fn when_both_went_on_with_one_line_nothing_is_taken_and_nothing_is_sent() {
    each("same-line", |t| {
        let mine = t.land("clone", "main", "mine.txt");
        let theirs = t.land("first", "main", "theirs.txt");
        let before = (rows(&t.at("first")), rows(&t.at("clone")));
        for (what, done) in [("fetch", t.fetch()), ("push", t.push())] {
            let err = done.expect_err(what);
            assert_eq!(err.code, ErrorCode::Stale, "{what}: {}", err.message);
            assert!(err.message.contains("the line \"main\" has new changes in both stores"), "{what}: {}", err.message);
        }
        assert_eq!((rows(&t.at("first")), rows(&t.at("clone"))), before);
        assert_eq!((t.head("first", "main"), t.head("clone", "main")), (Some(theirs), Some(mine)));
        t.both_whole("after both were refused");
    });
}

#[test]
fn changes_on_different_lines_come_together() {
    each("lines", |t| {
        let mine = [t.land("clone", "mine", "a.txt"), t.land("clone", "mine", "b.txt")];
        let theirs = [t.land("first", "main", "c.txt"), t.land("first", "theirs", "d.txt")];
        assert_eq!(t.fetch().unwrap().refs_updated, 2);
        t.both_whole("after the fetch");
        assert_eq!(t.head("clone", "mine").as_ref(), Some(&mine[1]));
        assert_eq!(t.push().unwrap().refs_updated, 1);
        t.both_whole("after the push");
        for store in ["first", "clone"] {
            let got = ["mine", "main", "theirs"].map(|l| t.head(store, l).unwrap());
            assert_eq!(got, [mine[1].clone(), theirs[0].clone(), theirs[1].clone()], "{store}");
        }
        // The rows stand in another order in each store now. That goes on working.
        let more = t.land("first", "mine", "e.txt");
        let main = t.land("clone", "main", "f.txt");
        t.fetch().unwrap();
        t.push().unwrap();
        t.both_whole("after a second round");
        for store in ["first", "clone"] {
            assert_eq!((t.head(store, "mine"), t.head(store, "main")), (Some(more.clone()), Some(main.clone())), "{store}");
        }
        assert_eq!((t.fetch().unwrap().rows_pulled, t.push().unwrap().refs_updated), (0, 0));
    });
}

#[test]
fn an_undo_on_the_other_side_arrives() {
    each("undo", |t| {
        let start = t.head("first", "main");
        t.land("first", "main", "wrong.txt");
        t.fetch().unwrap();
        undo(&Store::open(&t.at("first"), false).unwrap(), &t.owner, "main", now_ms()).unwrap();
        t.fetch().unwrap();
        assert_eq!(t.head("clone", "main"), start);
        t.both_whole("after the undo came over");
    });
}

#[test]
fn records_whose_order_counts_are_not_mixed() {
    each("ordered", |t| {
        for store in ["first", "clone"] {
            workspace_save(&mut Store::open(&t.at(store), false).unwrap(), &t.owner, "memory", "t", store).unwrap();
        }
        let before = (rows(&t.at("first")), rows(&t.at("clone")));
        for done in [t.fetch(), t.push()] {
            let err = done.expect_err("records were left out in silence");
            assert_eq!(err.code, ErrorCode::Stale);
            assert!(err.message.contains("\"workspace\""), "{}", err.message);
        }
        assert_eq!((rows(&t.at("first")), rows(&t.at("clone"))), before);
    });
}

/// What an early program, or anybody with the token, may send.
#[test]
fn a_server_never_takes_the_place_of_a_line_from_outside() {
    let t = two("server", "server");
    let url = fs::read_to_string(t.at("clone").join("remotes.json")).unwrap();
    let url = url.split('"').find(|p| p.starts_with("http://")).unwrap().to_string();
    let send = |path: &str, body: &serde_json::Value| {
        let body = serde_json::to_vec(body).unwrap();
        let (code, said) = http_request_with_body("POST", &format!("{url}{path}"), Some(TOKEN), Some("application/json"), Some(&body)).unwrap();
        println!("{path}: {code} {}", String::from_utf8_lossy(&said));
        code
    };
    let start = t.head("first", "main").unwrap();
    let mine = t.land("clone", "main", "mine.txt");
    let theirs = t.land("first", "main", "theirs.txt");
    let before = rows(&t.at("first"));
    let place = |to: &str, moves: i64| serde_json::json!({ "refs": [{ "name": "main", "target": to, "moves": moves }] });
    assert_eq!(send("/refs", &place(&mine, 2)), 409);
    assert_eq!(send("/refs", &place(&start, 1)), 409);
    assert_eq!(send("/refs", &place(&theirs, 2)), 200, "what is so may be said");

    // Another row at a place that is taken, and rows that do not fit what the server has.
    let clone = Store::open(&t.at("clone"), true).unwrap();
    let row = |log: &str, seq: i64| {
        let last = clone.records.head(log).unwrap().seq;
        let r = clone.records.at(log, last).unwrap().unwrap();
        serde_json::json!({ "rows": [{ "seq": seq, "key": r.key, "body_hex": hex::encode(r.body) }] })
    };
    for log in ["changes", "moves"] {
        assert_eq!(send(&format!("/log/{log}"), &row(log, before[log])), 409, "{log}, the place is taken");
    }
    assert_eq!(send("/log/moves", &row("moves", before["moves"] + 1)), 409, "a move to a change that is not there");
    assert_eq!(rows(&t.at("first")), before);
    // A change that fits is taken (its files first, as every client sends them), its landing is not.
    for (id, _) in clone.files.list().unwrap() {
        let bytes = orchard_core::content::get_bytes(&clone.files, &id).unwrap().unwrap();
        let sent = http_request_with_body("POST", &format!("{url}/content/{id}"), Some(TOKEN), None, Some(&bytes)).unwrap();
        assert_eq!(sent.0, 200);
    }
    assert_eq!(send("/log/changes", &row("changes", before["changes"] + 1)), 200);
    assert_eq!(send("/log/moves", &row("moves", before["moves"] + 1)), 409, "a landing beside the head of the line");
    assert_eq!(t.head("first", "main"), Some(theirs));
    t.both_whole("after all that was sent");
}

#[test]
fn a_store_can_be_cloned_from_the_address_of_a_server() {
    let t = two("by-address", "server");
    t.land("first", "side", "side.txt");
    let (addr, _) = start_server_background_with_token(&t.at("first"), "127.0.0.1", 0, Some(TOKEN.to_string())).unwrap();
    let made = clone_store(&format!("http://{addr}"), &t.at("far")).unwrap();
    assert_eq!(rows(&t.at("far")), rows(&t.at("first")));
    let all = Store::open(&t.at("first"), true).unwrap().files.list().unwrap().len();
    assert_eq!((made.changes, made.objects), (2, all));
    let far = Store::open(&t.at("far"), true).unwrap();
    assert!(verify_store(&far, true).unwrap().ok);
    assert_eq!(head_of(&far, "side").unwrap(), t.head("first", "side"));
    // The clone follows the server it came from.
    let next = t.land("first", "main", "next.txt");
    sync_from_remote(&t.at("far"), None, None).unwrap();
    assert_eq!(t.head("far", "main"), Some(next));
    // Nothing is left of a clone that failed.
    assert_eq!(clone_store("http://127.0.0.1:1", &t.at("none")).unwrap_err().code, ErrorCode::Offline);
    assert!(!t.at("none").exists());
}

#[test]
fn a_fetch_without_a_store_says_so() {
    let dir = std::env::temp_dir().join(format!("orchard-no-store-{}", now_ms()));
    for err in [sync_from_remote(&dir, Some("origin"), None), push_to_remote_with_token(&dir, Some("origin"), None)] {
        assert_eq!(err.unwrap_err().code, ErrorCode::NoStore);
    }
    assert_eq!(remote_add(&dir, "origin", "http://127.0.0.1:1", None).unwrap_err().code, ErrorCode::NoStore);
    assert_eq!(remote_remove(&dir, "origin").unwrap_err().code, ErrorCode::NoStore);
}

/// A line that stands in the wrong place, and how it is put right.
#[test]
fn repair_lines_brings_a_lost_change_back() {
    let t = two("repair", "origin");
    let start = t.head("first", "main").unwrap();
    let mine = t.land("clone", "main", "mine.txt");
    let clone = Store::open(&t.at("clone"), false).unwrap();
    clone.records.set("refs", "main", &encode_ref(Some(&start), 1).unwrap(), None).unwrap();
    clone.records.set("refs", "ghost", &encode_ref(Some(&start), 1).unwrap(), None).unwrap();
    let plan = repair_plan(&clone).unwrap();
    assert!(!plan.ok && plan.actions.iter().all(|a| a.contains("orchard repair lines")), "{:?}", plan.actions);
    for done in [t.fetch(), t.push()] {
        assert!(done.unwrap_err().message.contains("orchard repair lines"));
    }
    assert_eq!(repair_lines(&clone).unwrap(), ["main", "ghost"]);
    assert_eq!(t.head("clone", "main"), Some(mine));
    t.both_whole("after the repair");
    assert!(repair_lines(&clone).unwrap().is_empty());
}
