//! A server gives a clone only what its person may read, and it knows who sent a file.
//! An early build gave every file of the store to each caller that it let in, and a change that
//! came with a push could not get its yes on the server.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use orchard_core::content::{get_bytes, put_bytes};
use orchard_core::enc::Value;
use orchard_core::errors::{ErrorCode, OrchardError};
use orchard_core::hash::{id_of, Domain};
use orchard_core::keys::KeySigner;
use orchard_core::ledger::{append_ledger, now_ms, record_id_val};
use orchard_core::registry::append_key_event;
use orchard_core::rulebook::set_rules;
use orchard_core::store::Store;
use orchard_governance::gate::read_gate;
use orchard_governance::people::{builder_add, builder_set_off};
use orchard_governance::register_of;
use orchard_governance::rights::{access_set, restricted_add, restricted_list};
use orchard_governance::shares::share_give;
use orchard_net::server::{http_request, http_request_with_body, http_request_with_headers, start_server_background_with_token};
use orchard_net::sync::{clone_store, clone_store_as, push_to_remote_as, sync_from_remote};
use orchard_vcs::door::{head_of, vote};
use orchard_vcs::proposals::{open_proposals, OPEN_MAP};
use orchard_vcs::verify::verify_store;
use orchard_vcs::work::{checkout_for, read_folder, ReadResult};

const PLAN: &str = "# The plan\n";
const PAY: &str = "name,pay\nann,1\n";
const LIST: &str = "# Offers\n";

struct Company {
    dir: PathBuf,
    url: String,
    owner: KeySigner,
}

impl Drop for Company {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn text(t: &str) -> Value {
    Value::Text(t.to_string())
}

const TOKEN: &str = "a-password-of-the-test";

/// A store with three files on a server with one password for all. The key says who is there.
fn company(tag: &str) -> Company {
    let dir = std::env::temp_dir().join(format!("orchard-served-{tag}-{}-{}", std::process::id(), now_ms()));
    let owner = KeySigner::generate();
    let mut store = Store::init(&dir.join("main"), tag, "internal", &owner.public_key, now_ms()).unwrap();
    let register = register_of(&store).unwrap();
    let me = register.person_of(&owner.key_id).unwrap().to_string();
    let rules = BTreeMap::from([("trusted".to_string(), Value::List(vec![text(&me)])), ("votes.required".to_string(), Value::Int(1))]);
    set_rules(&store.records, &store.id, &register, &owner, rules, now_ms()).unwrap();
    for (path, bytes) in [("docs/plan.md", PLAN), ("people/pay.csv", PAY), ("sales/offers.md", LIST)] {
        let at = dir.join("first").join(path);
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        fs::write(at, bytes).unwrap();
    }
    read_folder(&mut store, &dir.join("first"), "main", "the first files", &owner, now_ms()).unwrap();
    let (addr, _) = start_server_background_with_token(&dir.join("main"), "127.0.0.1", 0, Some(TOKEN.to_string())).unwrap();
    std::env::set_var("ORCHARD_SERVER_TOKEN", TOKEN);
    Company { dir, url: format!("http://{addr}"), owner }
}

impl Company {
    fn main(&self) -> Store {
        Store::open(&self.dir.join("main"), false).unwrap()
    }

    fn at(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    fn person(&self, name: &str, roles: &[&str]) -> KeySigner {
        let k = KeySigner::generate();
        let mut store = self.main();
        let body = BTreeMap::from([
            ("key".to_string(), Value::Bytes(k.public_key.to_vec())),
            ("name".to_string(), text(name)),
            ("kind".to_string(), text("person")),
            ("person".to_string(), text(name)),
            ("roles".to_string(), Value::List(roles.iter().map(|r| text(r)).collect())),
            ("rights".to_string(), Value::List(vec![])),
        ]);
        append_key_event(&store.records, &store.id, &self.owner, "add", body, now_ms()).unwrap();
        let register = register_of(&store).unwrap();
        builder_add(&mut store, &register, &self.owner, &k.key_id, None, None, None, None, None).unwrap();
        k
    }

    fn right(&self, whom: &str, folder: Option<&str>, mode: &str) {
        let mut store = self.main();
        let register = register_of(&store).unwrap();
        access_set(&mut store, &register, &[&self.owner], "person", Some(whom), folder, mode, "for the test").unwrap();
    }

    fn close(&self, folder: &str) {
        restricted_add(&mut self.main(), &self.owner, "folder", folder, "for the test").unwrap();
    }

    fn clone(&self, name: &str, who: Option<&KeySigner>) -> Result<Store, OrchardError> {
        clone_store_as(&self.url, &self.at(name), who)?;
        Store::open(&self.at(name), false)
    }

    fn push(&self, name: &str, who: &KeySigner) -> Result<(), OrchardError> {
        push_to_remote_as(&self.at(name), Some("origin"), Some(TOKEN), Some(who)).map(|_| ())
    }

    fn fetch(&self, name: &str, who: &KeySigner) {
        sync_from_remote(&self.at(name), Some("origin"), Some(who)).unwrap();
    }
}

/// Takes a folder out of a store as this person, changes one file and reads it in again.
fn work(store: &mut Store, folder: &Path, who: &KeySigner, file: &str, bytes: &str) -> ReadResult {
    fs::create_dir_all(folder).unwrap();
    let gate = read_gate(store, Some(who)).unwrap();
    checkout_for(store, folder, "main", true, &gate).unwrap();
    let at = folder.join(file);
    fs::create_dir_all(at.parent().unwrap()).unwrap();
    fs::write(at, bytes).unwrap();
    read_folder(store, folder, "main", "a change of the test", who, now_ms()).unwrap()
}

fn holds(store: &Store, bytes: &str) -> bool {
    get_bytes(&store.files, &id_of(Domain::Content, bytes.as_bytes())).unwrap().is_some()
}

fn why<T>(r: Result<T, OrchardError>) -> String {
    let e = r.err().expect("it was not refused");
    assert_eq!(e.code, ErrorCode::NotAllowed, "{}", e.message);
    e.message
}

#[test]
fn a_store_that_limits_nobody_is_given_whole() {
    let c = company("open");
    let copy = c.clone("copy", None).unwrap();
    assert!(holds(&copy, PLAN) && holds(&copy, PAY));
    assert!(verify_store(&copy, true).unwrap().ok);
}

#[test]
fn a_clone_does_not_get_the_files_of_a_closed_folder() {
    let c = company("closed");
    let ann = c.person("ann", &[]);
    c.close("people");
    let copy = c.clone("copy", Some(&ann)).unwrap();
    assert!(holds(&copy, PLAN) && holds(&copy, LIST) && !holds(&copy, PAY));
    let found = verify_store(&copy, true).unwrap();
    assert!(found.ok && found.counts.kept_back == 1, "{found:?}");
    let pay = id_of(Domain::Content, PAY.as_bytes());
    let (code, answer) = http_request("GET", &format!("{}/content/{pay}", c.url), Some(TOKEN)).unwrap();
    assert_eq!(code, 403, "{}", String::from_utf8_lossy(&answer));

    // She works on, and the closed file stays as it is for everybody.
    let mut copy = copy;
    work(&mut copy, &c.at("w-ann"), &ann, "docs/plan.md", "# The new plan\n");
    assert!(!c.at("w-ann").join("people").exists());
    drop(copy);
    c.push("copy", &ann).unwrap();
    let main = c.main();
    assert_eq!(open_proposals(&main).unwrap()[0].packet.entries.len(), 1);
    assert!(holds(&main, PAY));

    // The owner closed the folder and does not read it either.
    let own = c.clone("own", Some(&c.owner)).unwrap();
    assert!(holds(&own, PLAN) && !holds(&own, PAY));
    // Shared by name, it comes with the next fetch.
    share_give(&mut c.main(), &c.owner, "ann", "people/pay.csv", Some(now_ms() + 3_600_000), Some("to check it")).unwrap();
    c.fetch("copy", &ann);
    let copy = Store::open(&c.at("copy"), true).unwrap();
    assert!(holds(&copy, PAY));
    assert_eq!(verify_store(&copy, true).unwrap().counts.kept_back, 0);
}

#[test]
fn who_may_not_read_the_whole_store_gets_no_copy_of_it() {
    let c = company("part");
    let (ann, bob, eve) = (c.person("ann", &[]), c.person("bob", &[]), c.person("eve", &["auditor"]));
    c.right("ann", Some("sales"), "write");
    c.right("bob", None, "read");
    assert!(why(c.clone("no-key", None)).contains("signs with their own key"));
    assert!(why(c.clone("stranger", Some(&KeySigner::generate()))).contains("not a live key"));
    assert!(why(c.clone("part", Some(&ann))).contains("may read a part of this store"));
    assert!(!c.at("part").exists());
    assert!(holds(&c.clone("bob", Some(&bob)).unwrap(), PAY));
    // The auditor gets the records by the role, and no file without a right.
    let eve = c.clone("eve", Some(&eve)).unwrap();
    assert!(!holds(&eve, PAY) && !holds(&eve, PLAN));

    let off = |who: &str| builder_set_off(&mut c.main(), &c.owner, who, true, Some("left the company")).unwrap();
    off("bob");
    assert!(why(c.clone("gone", Some(&bob))).contains("switched off"));
    assert!(why(sync_from_remote(&c.at("bob"), Some("origin"), Some(&bob))).contains("switched off"));
    assert!(why(c.push("bob", &bob)).contains("switched off"));
}

#[test]
fn the_logs_about_the_use_of_a_store_stay_with_those_who_look_after_it() {
    let c = company("logs");
    let (ann, ada) = (c.person("ann", &[]), c.person("ada", &["admin"]));
    c.close("people");
    orchard_governance::rights::append_access_log(&c.main(), &c.owner.key_id, "check", "docs", true, "right").unwrap();
    let logs = |s: Store| s.records.logs().unwrap().contains(&"access".to_string());
    assert!(!logs(c.clone("ann", Some(&ann)).unwrap()));
    assert!(logs(c.clone("ada", Some(&ada)).unwrap()));
    // What she notes herself stays in her copy, and does not stop a push.
    let mut copy = Store::open(&c.at("ann"), false).unwrap();
    orchard_governance::rights::append_access_log(&copy, &ann.key_id, "check", "docs", true, "right").unwrap();
    work(&mut copy, &c.at("w-ann"), &ann, "docs/new.md", "# New\n");
    drop(copy);
    c.push("ann", &ann).unwrap();
    assert_eq!(c.main().records.head("access").unwrap().seq, 1);
}

#[test]
fn a_change_from_a_copy_gets_its_yes_on_the_server() {
    let c = company("yes");
    let (ann, bob) = (c.person("ann", &[]), c.person("bob", &[]));
    let mut copy = c.clone("ann", Some(&ann)).unwrap();
    let held = work(&mut copy, &c.at("w-ann"), &ann, "docs/plan.md", "# The new plan\n").answer;
    assert_eq!(held.state, "held");
    drop(copy);
    c.push("ann", &ann).unwrap();

    let mut main = c.main();
    let open = open_proposals(&main).unwrap();
    assert_eq!(open.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), [held.proposal.as_str()]);
    let done = vote(&mut main, &bob, &held.proposal, "yes", None, now_ms()).unwrap();
    assert_eq!(done.state, "landed", "{done:?}");
    assert_eq!(head_of(&main, "main").unwrap(), done.change);
    assert!(open_proposals(&main).unwrap().is_empty());
    assert!(verify_store(&main, true).unwrap().ok);
    drop(main);
    c.fetch("ann", &ann);
    let copy = Store::open(&c.at("ann"), true).unwrap();
    assert_eq!(head_of(&copy, "main").unwrap(), done.change);
    assert!(open_proposals(&copy).unwrap().is_empty());
    assert!(verify_store(&copy, true).unwrap().ok);
}

#[test]
fn a_change_gets_its_yes_in_another_copy() {
    let c = company("far");
    let (ann, bob) = (c.person("ann", &[]), c.person("bob", &[]));
    let mut copy = c.clone("ann", Some(&ann)).unwrap();
    c.clone("bob", Some(&bob)).unwrap();
    let held = work(&mut copy, &c.at("w-ann"), &ann, "docs/plan.md", "# The new plan\n").answer;
    drop(copy);
    c.push("ann", &ann).unwrap();
    c.fetch("bob", &bob);
    let mut far = Store::open(&c.at("bob"), false).unwrap();
    assert_eq!(open_proposals(&far).unwrap().len(), 1);
    let done = vote(&mut far, &bob, &held.proposal, "yes", None, now_ms()).unwrap();
    assert_eq!(done.state, "landed", "{done:?}");
    drop(far);
    c.push("bob", &bob).unwrap();
    let main = c.main();
    assert_eq!(head_of(&main, "main").unwrap(), done.change);
    assert!(open_proposals(&main).unwrap().is_empty() && verify_store(&main, true).unwrap().ok);
}

#[test]
fn a_file_nobody_sent_is_not_let_in_by_its_id() {
    // Ann names the closed file by its id. She never had it, so nobody can say yes to it.
    let c = company("id");
    let (ann, bob) = (c.person("ann", &[]), c.person("bob", &[]));
    c.close("people");
    let mut copy = c.clone("ann", Some(&ann)).unwrap();
    put_bytes(&mut copy.files, PAY.as_bytes()).unwrap(); // only so that her own copy lets her go on
    copy.files.flush().unwrap();
    let held = work(&mut copy, &c.at("w-ann"), &ann, "docs/mine.csv", PAY).answer;
    copy.files.remove(&id_of(Domain::Content, PAY.as_bytes())).unwrap();
    drop(copy);
    assert!(why(c.push("ann", &ann)).contains("have not sent"));
    // Written into the store past the server, it waits there: then the door still asks.
    let copy = Store::open(&c.at("ann"), true).unwrap();
    let mut main = c.main();
    put_bytes(&mut main.files, b"a change of the test").unwrap();
    main.files.flush().unwrap();
    for row in copy.records.range("proposals", 0, 10).unwrap() {
        main.records.append("proposals", &row.key, &row.body).unwrap();
        main.records.set(OPEN_MAP, &row.key, &[], None).unwrap();
    }
    drop((copy, main));
    let done = vote(&mut c.main(), &bob, &held.proposal, "yes", None, now_ms()).unwrap();
    assert_eq!(done.state, "rejected", "{done:?}");
    assert!(done.why.unwrap().contains("have not sent"));
}

#[test]
fn a_closed_file_is_not_got_by_naming_its_id() {
    // Ann knows the id of the closed file from the records. She names it at a place that she may
    // read, as a proposal and as a change on a line of her own, to be given it with the next fetch.
    let c = company("name");
    let ann = c.person("ann", &[]);
    c.close("people");
    for (copy, line) in [("as-proposal", "main"), ("as-change", "side/ann")] {
        let mut store = c.clone(copy, Some(&ann)).unwrap();
        put_bytes(&mut store.files, PAY.as_bytes()).unwrap(); // only so that her own copy lets her go on
        store.files.flush().unwrap();
        let folder = c.at(&format!("w-{copy}"));
        fs::create_dir_all(folder.join("docs")).unwrap();
        fs::write(folder.join("docs/mine.csv"), PAY).unwrap();
        read_folder(&mut store, &folder, line, "a change of the test", &ann, now_ms()).unwrap();
        store.files.remove(&id_of(Domain::Content, PAY.as_bytes())).unwrap();
        drop(store);
        let said = why(c.push(copy, &ann));
        assert!(said.contains("have not sent"), "{copy}: {said}");
        let after = c.clone(&format!("{copy}-2"), Some(&ann)).unwrap();
        assert!(!holds(&after, PAY), "{copy}: the closed file was given");
    }
}

#[test]
fn a_file_that_just_arrived_is_not_given_before_its_record() {
    // A push sends the files first and the records after them. The server remembers for a while
    // what a person may read, and it knew nothing yet of a file that came in the meantime.
    const NEW: &str = "name,pay\nbob,2\n";
    let c = company("arrived");
    let (ann, bob) = (c.person("ann", &[]), c.person("bob", &[]));
    c.close("people");
    share_give(&mut c.main(), &c.owner, "bob", "people", Some(now_ms() + 3_600_000), Some("to check it")).unwrap();
    let there = |name: &str, who: &KeySigner| holds(&c.clone(name, Some(who)).unwrap(), NEW);
    assert!(!there("ann-1", &ann) && !there("bob-1", &bob)); // the server knows both by now

    let mut main = c.main();
    put_bytes(&mut main.files, NEW.as_bytes()).unwrap();
    main.files.flush().unwrap();
    assert!(!there("ann-2", &ann) && !there("bob-2", &bob), "a file without a record was given");

    work(&mut main, &c.at("w-main"), &c.owner, "people/new.csv", NEW);
    drop(main);
    assert!(!there("ann-3", &ann), "the file of a closed folder was given");
    assert!(there("bob-3", &bob), "who may read the folder did not get the file");
}

#[test]
fn nobody_gives_themself_a_right_with_a_push() {
    // The commands refuse all this on her own computer too. She writes the records with another
    // program and signs them with her own key, so every signature is a good one.
    let c = company("self");
    let ann = c.person("ann", &[]);
    c.person("bob", &[]);
    c.close("people");
    let mark = restricted_list(&c.main(), false).unwrap()[0].id.clone();
    let yes = || Value::Bool(true);
    let tries = [
        ("rights", "access-set", vec![("whom", text("person")), ("name", text("ann")), ("mode", text("write"))]),
        ("restricted", "restricted-remove", vec![("mark", record_id_val(&mark).unwrap())]),
        ("shares", "share-give", vec![("to", text("bob")), ("point", text("people/pay.csv")), ("pass", yes())]),
        ("people", "team-add", vec![("team", text("bosses"))]),
        ("people", "top-set", vec![("person", text("ann"))]),
        ("people", "team-member", vec![("person", text("ann")), ("team", text("bosses")), ("way", text("in"))]),
        ("people", "tree-set", vec![("person", text("bob")), ("manager", text("ann"))]),
        ("people", "builder-off", vec![("person", text("bob"))]),
    ];
    for (n, (log, kind, payload)) in tries.into_iter().enumerate() {
        let name = format!("try-{n}");
        let copy = c.clone(&name, Some(&ann)).unwrap();
        let payload = payload.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
        append_ledger(&copy, log, kind, payload, &[&ann], now_ms()).unwrap();
        drop(copy);
        let said = why(c.push(&name, &ann));
        assert!(said.contains("was not allowed"), "{kind}: {said}");
    }

    // What she may do goes over: she shares a file that she reads herself.
    let mut copy = c.clone("honest", Some(&ann)).unwrap();
    share_give(&mut copy, &ann, "bob", "docs/plan.md", None, None).unwrap();
    drop(copy);
    c.push("honest", &ann).unwrap();
    assert!(!holds(&c.clone("after", Some(&ann)).unwrap(), PAY));
}

#[test]
fn a_large_file_goes_over_in_both_directions() {
    let c = company("large");
    let ann = c.person("ann", &[]);
    let big: String = (0..700_000).map(|n| format!("{n:07}\n")).collect(); // 5.6 MB: kept in pieces
    let mut main = c.main();
    work(&mut main, &c.at("w-main"), &c.owner, "docs/big.txt", &big);
    drop(main);
    let mut copy = c.clone("ann", Some(&ann)).unwrap();
    assert!(holds(&copy, &big) && verify_store(&copy, true).unwrap().ok);
    let other = big.replace("0000001", "changed");
    work(&mut copy, &c.at("w-ann"), &ann, "docs/big.txt", &other);
    drop(copy);
    c.push("ann", &ann).unwrap();
    assert!(holds(&c.main(), &other));
    // Closed, it is kept back with all its pieces.
    c.close("docs");
    let bob = c.person("bob", &[]);
    let copy = c.clone("bob", Some(&bob)).unwrap();
    assert!(!holds(&copy, &big) && !holds(&copy, &other) && holds(&copy, LIST));
}

#[test]
fn a_write_needs_the_password_and_a_signed_request_works_once() {
    let c = company("once");
    let ann = c.person("ann", &[]);
    let id = id_of(Domain::Content, b"hello");
    let to = format!("/content/{id}");
    let (code, _) = http_request_with_body("POST", &format!("{}{to}", c.url), None, None, Some(b"hello")).unwrap();
    assert_eq!(code, 401);

    let sign = |who: &KeySigner, time: i64, store: &str, target: &str, body: &[u8]| {
        use sha2::Digest;
        let hash = hex::encode(sha2::Sha256::digest(body));
        let said = format!("orchard-request/1\n{store}\nPOST\n{target}\n{time}\nabc\n{hash}");
        let sig = hex::encode(who.sign(said.as_bytes()));
        vec![("X-Orchard-Key", who.key_id.clone()), ("X-Orchard-Time", time.to_string()), ("X-Orchard-Nonce", "abc".into()), ("X-Orchard-Body", hash), ("X-Orchard-Sign", sig)]
    };
    let send_with = |token: Option<&str>, h: &[(&str, String)], body: &[u8]| {
        let h: Vec<(&str, &str)> = h.iter().map(|(n, v)| (*n, v.as_str())).collect();
        let (code, answer) = http_request_with_headers("POST", &format!("{}{to}", c.url), token, None, Some(body), &h).unwrap();
        (code, String::from_utf8_lossy(&answer).to_string())
    };
    let send = |h: &[(&str, String)], body: &[u8]| send_with(Some(TOKEN), h, body);
    let (store, now) = (c.main().id.clone(), now_ms());
    // The signature does not stand in for the password.
    assert_eq!(send_with(None, &sign(&ann, now, &store, &to, b"hello"), b"hello").0, 401);
    let refused = |what: &str, h: Vec<(&str, String)>, body: &[u8], says: &str| {
        let (code, answer) = send(&h, body);
        assert!(code == 403 && answer.contains(says), "{what}: {code} {answer}");
        assert!(!holds(&c.main(), "hello"), "{what}");
    };
    refused("an old one", sign(&ann, now - 600_000, &store, &to, b"hello"), b"hello", "clock");
    refused("another address", sign(&ann, now, &store, "/refs", b"hello"), b"hello", "does not verify");
    refused("another store", sign(&ann, now, "r_other", &to, b"hello"), b"hello", "does not verify");
    refused("a stranger", sign(&KeySigner::generate(), now, &store, &to, b"hello"), b"hello", "not a live key");
    refused("another body", sign(&ann, now, &store, &to, b"hallo"), b"hello", "not the one that was signed");
    let good = sign(&ann, now + 1, &store, &to, b"hello");
    assert_eq!(send(&good, b"hello").0, 200);
    assert!(holds(&c.main(), "hello"));
    let (code, answer) = send(&good, b"hello");
    assert!(code == 403 && answer.contains("sent before"), "{code} {answer}");
}

#[test]
fn a_copy_from_a_folder_is_whole_as_before() {
    let c = company("folder");
    c.close("people");
    let from = c.at("main").to_string_lossy().to_string();
    clone_store(&from, &c.at("copy")).unwrap();
    assert!(holds(&Store::open(&c.at("copy"), true).unwrap(), PAY));
}
