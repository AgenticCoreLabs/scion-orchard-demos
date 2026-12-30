//! A server takes no change and no move that its author did not sign, and none that its own
//! door would not have let land. An early build took a change in the name of another person,
//! and "verify" found nothing: the first test here did it.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use orchard_core::change::{encode_change, ChangeEntry, FileMode};
use orchard_core::content::put_bytes;
use orchard_core::enc::Value;
use orchard_core::errors::OrchardError;
use orchard_core::hash::{id_of, id_to_bytes, Domain};
use orchard_core::keys::KeySigner;
use orchard_core::ledger::{encode_event, now_ms};
use orchard_core::refs::{decode_move, encode_move, encode_ref, MoveRecord};
use orchard_core::registry::append_key_event;
use orchard_core::rulebook::set_rules;
use orchard_core::seal::generate_vault_key;
use orchard_core::store::Store;
use orchard_governance::actors::{actor_add, actor_define, grant_give, load_actors_state};
use orchard_governance::assets::{asset_lock, asset_unlock};
use orchard_governance::gate::read_gate;
use orchard_governance::hidden::hide_content;
use orchard_governance::people::builder_add;
use orchard_governance::register_of;
use orchard_net::server::{http_request_with_body, start_server_background_with_token};
use orchard_net::sync::{clone_store_as, push_to_remote_as, sync_from_remote};
use orchard_vcs::door::{head_of, redo, undo, vote};
use orchard_vcs::offers::sign_decide;
use orchard_vcs::proposals::{Offer, Packet};
use orchard_vcs::signed::{move_request, Offered};
use orchard_vcs::verify::verify_store;
use orchard_vcs::work::{checkout_for, read_folder, ReadResult};

const TOKEN: &str = "a-password-of-the-test";
const PLAN: &str = "one\ntwo\nthree\nfour\nfive\nsix\nseven\n";

/// The owner, two persons, the store on a server, and a copy of it for each of the two.
struct Company {
    dir: PathBuf,
    url: String,
    owner: KeySigner,
    ann: KeySigner,
    bob: KeySigner,
}

impl Drop for Company {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn text(t: &str) -> Value {
    Value::Text(t.to_string())
}

fn company(tag: &str) -> Company {
    let dir = std::env::temp_dir().join(format!("orchard-forged-{tag}-{}-{}", std::process::id(), now_ms()));
    let (owner, ann, bob) = (KeySigner::generate(), KeySigner::generate(), KeySigner::generate());
    let mut store = Store::init(&dir.join("main"), tag, "internal", &owner.public_key, now_ms()).unwrap();
    let register = register_of(&store).unwrap();
    let me = register.person_of(&owner.key_id).unwrap().to_string();
    let rules = BTreeMap::from([("trusted".to_string(), Value::List(vec![text(&me)])), ("votes.required".to_string(), Value::Int(1))]);
    set_rules(&store.records, &store.id, &register, &owner, rules, now_ms()).unwrap();
    for (name, k) in [("ann", &ann), ("bob", &bob)] {
        let body = BTreeMap::from([
            ("key".to_string(), Value::Bytes(k.public_key.to_vec())),
            ("name".to_string(), text(name)),
            ("kind".to_string(), text("person")),
            ("person".to_string(), text(name)),
            ("roles".to_string(), Value::List(vec![])),
            ("rights".to_string(), Value::List(vec![])),
        ]);
        append_key_event(&store.records, &store.id, &owner, "add", body, now_ms()).unwrap();
        let register = register_of(&store).unwrap();
        builder_add(&mut store, &register, &owner, &k.key_id, None, None, None, None, None).unwrap();
    }
    work(&mut store, &dir.join("w-first"), &owner, "main", PLAN);
    let (addr, _) = start_server_background_with_token(&dir.join("main"), "127.0.0.1", 0, Some(TOKEN.to_string())).unwrap();
    std::env::set_var("ORCHARD_SERVER_TOKEN", TOKEN);
    let c = Company { dir, url: format!("http://{addr}"), owner, ann, bob };
    clone_store_as(&c.url, &c.dir.join("ann"), Some(&c.ann)).unwrap();
    clone_store_as(&c.url, &c.dir.join("bob"), Some(&c.bob)).unwrap();
    c
}

/// Reads the plan in on this line, with this text.
fn work(store: &mut Store, folder: &std::path::Path, who: &KeySigner, line: &str, plan: &str) -> ReadResult {
    let _ = fs::remove_dir_all(folder);
    fs::create_dir_all(folder).unwrap();
    if head_of(store, line).unwrap().is_some() {
        let gate = read_gate(store, Some(who)).unwrap();
        checkout_for(store, folder, line, true, &gate).unwrap();
    }
    fs::write(folder.join("plan.md"), plan).unwrap();
    read_folder(store, folder, line, "a change of the test", who, now_ms()).unwrap()
}

impl Company {
    fn open(&self, name: &str) -> Store {
        Store::open(&self.dir.join(name), false).unwrap()
    }

    fn head(&self, line: &str) -> Option<String> {
        head_of(&self.open("main"), line).unwrap()
    }

    fn push(&self, name: &str, who: &KeySigner) -> Result<(), OrchardError> {
        push_to_remote_as(&self.dir.join(name), Some("origin"), Some(TOKEN), Some(who)).map(|_| ())
    }

    /// Sends what is new in a copy straight to the server. The program of an honest person
    /// looks at its rows first; a forger has a program that does not.
    fn send(&self, name: &str) -> Result<(), String> {
        let (copy, main) = (self.open(name), self.open("main"));
        let ids: Vec<String> = copy.files.list().unwrap().into_iter().map(|(id, _)| id).filter(|id| id.starts_with("f_")).collect();
        for id in ids {
            let Ok(Some(bytes)) = orchard_core::content::get_bytes(&copy.files, &id) else { continue };
            http_request_with_body("POST", &format!("{}/content/{id}", self.url), Some(TOKEN), None, Some(&bytes)).unwrap();
        }
        for log in ["lines", "changes", "proposals", "moves"] {
            let from = main.records.head(log).unwrap().seq;
            let rows: Vec<_> = copy.records.range(log, from, 100).unwrap().iter().map(|r| serde_json::json!({ "seq": r.seq, "key": r.key, "body_hex": hex::encode(&r.body) })).collect();
            if rows.is_empty() {
                continue;
            }
            let body = serde_json::to_vec(&serde_json::json!({ "rows": rows })).unwrap();
            let (code, said) = http_request_with_body("POST", &format!("{}/log/{log}", self.url), Some(TOKEN), Some("application/json"), Some(&body)).unwrap();
            if code != 200 {
                assert_eq!(code, 403, "{log}: {}", String::from_utf8_lossy(&said));
                return Err(format!("{log}: {}", String::from_utf8_lossy(&said)));
            }
        }
        Ok(())
    }

    /// The server refuses it for this reason, "verify" on the forged copy says these words,
    /// and the server stays as it was.
    fn refuses(&self, name: &str, why: &str, found: Option<&str>) {
        let before = self.head("main");
        let problems = verify_store(&self.open(name), false).unwrap().problems;
        match found {
            Some(words) => assert!(problems.iter().any(|p| p.contains(words)), "verify: {problems:?}"),
            None => assert!(problems.is_empty(), "verify: {problems:?}"),
        }
        let said = self.send(name).expect_err("the server took it");
        assert!(said.contains(why), "{said}");
        assert_eq!(self.head("main"), before);
        let there = verify_store(&self.open("main"), false).unwrap().problems;
        assert!(there.is_empty(), "the server: {there:?}");
    }
}

/// Puts a change and a move straight into a store, past the door.
struct Forged<'a> {
    store: Store,
    /// Whose name stands in the change, and whose key signs it (nobody: `None`).
    author: &'a KeySigner,
    signer: Option<&'a KeySigner>,
    /// The line that was signed for, and the line that it is put on.
    signed_line: &'a str,
    line: &'a str,
    /// The text that was signed, and the text that is in the change.
    signed_text: &'a str,
    text: &'a str,
}

impl Forged<'_> {
    fn write(mut self) {
        let head = head_of(&self.store, "main").unwrap().unwrap();
        let reason = put_bytes(&mut self.store.files, b"the owner says so").unwrap();
        let mut entry = |t: &str| vec![ChangeEntry { path: "plan.md".into(), hash: Some(put_bytes(&mut self.store.files, t.as_bytes()).unwrap()), mode: FileMode::File }];
        let (signed, landed) = (entry(self.signed_text), entry(self.text));
        self.store.files.flush().unwrap();
        let mut extra = BTreeMap::new();
        if let Some(signer) = self.signer {
            let offer = Offer { line: self.signed_line, base: Some(&head), author: &self.author.key_id, reason: &reason, entries: signed, extra: BTreeMap::new(), scheduled: false };
            let packet = Packet::new(&self.store.id, offer).unwrap();
            let with_packet = self.signed_text != self.text;
            if with_packet {
                extra.insert("p".to_string(), Value::Bytes(id_to_bytes(&packet.id, Some(Domain::Proposal)).unwrap()));
            }
            extra.insert("s".to_string(), Offered::sign(signer, "propose", BTreeMap::new(), &packet).unwrap().to_extra(&packet, with_packet));
        }
        let (id, bytes) = encode_change(&[head], &self.author.key_id, now_ms(), &reason, &landed, &extra).unwrap();
        self.store.records.append("changes", &id, &bytes).unwrap();
        put_move(&self.store, self.line, Some(&id), "land", None, None);
    }
}

fn put_move(store: &Store, line: &str, to: Option<&str>, kind: &str, who: Option<&KeySigner>, sig: Option<(i64, Vec<u8>)>) {
    let landing = kind == "land";
    let m = MoveRecord {
        ref_name: line.to_string(),
        to: to.map(String::from),
        kind: kind.to_string(),
        who: who.filter(|_| !landing).map(|w| w.key_id.clone()),
        time: (!landing).then(now_ms),
        at: sig.as_ref().map(|s| s.0),
        sig: sig.map(|s| s.1),
    };
    store.records.append("moves", line, &encode_move(&m).unwrap()).unwrap();
    let moves = store.records.find("moves", line).unwrap().len() as i64;
    store.records.set("refs", line, &encode_ref(to, moves).unwrap(), None).unwrap();
}

#[test]
fn a_change_in_the_name_of_another_person_is_refused() {
    let c = company("name");
    let forged = |signer| Forged { store: c.open("ann"), author: &c.owner, signer, signed_line: "main", line: "main", signed_text: "forged\n", text: "forged\n" };
    // Nobody signed it. An early build took this one.
    forged(None).write();
    c.refuses("ann", "carries no signature of its author", Some("1 change carries no signature of the author"));
    assert!(c.push("ann", &c.ann).unwrap_err().message.contains("carries no signature"), "her own program would send it");
}

#[test]
fn a_change_under_the_signature_of_the_wrong_key_is_refused() {
    let c = company("key");
    Forged { store: c.open("ann"), author: &c.owner, signer: Some(&c.ann), signed_line: "main", line: "main", signed_text: "forged\n", text: "forged\n" }.write();
    c.refuses("ann", "is not signed by the key it names as its author", Some("is not signed by the key it names as its author"));
}

#[test]
fn a_change_that_does_something_else_than_was_signed_is_refused() {
    let c = company("other");
    Forged { store: c.open("ann"), author: &c.owner, signer: Some(&c.owner), signed_line: "main", line: "main", signed_text: "what the owner signed\n", text: "forged\n" }.write();
    c.refuses("ann", "changes other files than its author signed", Some("changes other files than its author signed"));
}

#[test]
fn a_change_signed_for_another_line_is_refused() {
    let c = company("line");
    Forged { store: c.open("ann"), author: &c.owner, signer: Some(&c.owner), signed_line: "try/one", line: "main", signed_text: "a try\n", text: "a try\n" }.write();
    c.refuses("ann", "lands a change signed for another line", Some("signed for the line \"try/one\""));
}

#[test]
fn an_own_change_does_not_get_past_the_votes() {
    // Ann signs it herself, so the signature is good. But "main" asks for the yes of another
    // person, and her copy let it land without.
    let c = company("votes");
    Forged { store: c.open("ann"), author: &c.ann, signer: Some(&c.ann), signed_line: "main", line: "main", signed_text: "mine\n", text: "mine\n" }.write();
    c.refuses("ann", "needs the votes of others", None);
}

#[test]
fn a_line_is_not_moved_by_a_forged_undo_redo_start_or_end() {
    let c = company("moves");
    let mut main = c.open("main");
    let first = head_of(&main, "main").unwrap().unwrap();
    work(&mut main, &c.dir.join("w-two"), &c.owner, "main", "the second text\n");
    work(&mut main, &c.dir.join("w-side"), &c.owner, "try/one", "a try\n");
    let side = work(&mut main, &c.dir.join("w-side"), &c.owner, "try/one", "a second try\n").answer.change.unwrap();
    let (_, back) = undo(&main, &c.owner, "try/one", now_ms()).unwrap();
    redo(&main, &c.owner, "try/one", now_ms()).unwrap();
    let old = main.records.find("moves", "try/one").unwrap().iter().map(|r| decode_move(&r.body).unwrap()).find(|m| m.kind == "undo").unwrap();
    let head = head_of(&main, "main").unwrap();
    drop(main);

    type Try<'a> = (&'a str, Box<dyn Fn(&Store) + 'a>, &'a str, Option<&'a str>);
    let sign = |who: &KeySigner, line: &str, kind: &str, from: Option<&str>, store: &Store| {
        let at = now_ms();
        Some((at, who.sign(&move_request(&store.id, line, kind, from, Some(at)).unwrap()).to_vec()))
    };
    let tries: Vec<Try> = vec![
        ("name", Box::new(|s| put_move(s, "main", Some(&first), "undo", Some(&c.owner), sign(&c.ann, "main", "undo", head.as_deref(), s))), "is not signed by the person it names", Some("is an undo that is not signed")),
        ("own", Box::new(|s| put_move(s, "main", Some(&first), "undo", Some(&c.ann), sign(&c.ann, "main", "undo", head.as_deref(), s))), "without the signature of the owner", None),
        ("again", Box::new(|s| put_move(s, "try/one", Some(&back), "undo", Some(&c.owner), Some((old.at.unwrap(), old.sig.clone().unwrap())))), "repeats a signature", Some("repeats a signature")),
        ("where", Box::new(|s| put_move(s, "try/one", Some(&first), "undo", Some(&c.owner), sign(&c.owner, "try/one", "undo", Some(&side), s))), "does not go where", Some("does not go where an undo goes")),
        ("redo", Box::new(|s| put_move(s, "main", Some(&side), "redo", Some(&c.ann), sign(&c.ann, "main", "redo", head.as_deref(), s))), "does not go where", Some("does not go where a redo goes")),
        ("end", Box::new(|s| put_move(s, "main", None, "drop", Some(&c.owner), None)), "has no signed record", Some("has no signed record")),
        ("start", Box::new(|s| put_move(s, "try/two", Some(&first), "create", Some(&c.owner), None)), "has no signed record", Some("has no signed record")),
        ("forward", Box::new(|s| put_move(s, "try/one", Some(&side), "forward", Some(&c.owner), None)), "nobody signs", Some("which nobody signed")),
        ("twice", Box::new(|s| { undo(s, &c.ann, "try/one", now_ms()).unwrap(); put_move(s, "try/one", Some(&side), "land", None, None) }), "a second time", Some("a second time")),
    ];
    for (name, forge, why, found) in tries {
        clone_store_as(&c.url, &c.dir.join(name), Some(&c.ann)).unwrap();
        forge(&c.open(name));
        c.refuses(name, why, found);
        assert_eq!(c.head("try/one"), Some(side.clone()), "{name}");
    }
}

#[test]
fn honest_work_still_goes_through() {
    let c = company("good");
    // Ann offers a change. The owner changes another part of the same file meanwhile. Bob says
    // yes in his own copy, where the two are put together, and his push brings it.
    let mut copy = c.open("ann");
    let held = work(&mut copy, &c.dir.join("w-ann"), &c.ann, "main", &PLAN.replace("seven", "SEVEN")).answer;
    assert_eq!(held.state, "held");
    // Her side line takes her work at once, back and forward.
    work(&mut copy, &c.dir.join("w-side"), &c.ann, "try/ann", "a try\n");
    work(&mut copy, &c.dir.join("w-side"), &c.ann, "try/ann", "a second try\n");
    undo(&copy, &c.ann, "try/ann", now_ms()).unwrap();
    drop(copy);
    c.push("ann", &c.ann).unwrap();
    let mut main = c.open("main");
    assert_eq!(work(&mut main, &c.dir.join("w-own"), &c.owner, "main", &PLAN.replace("one", "ONE")).answer.state, "landed");
    drop(main);
    sync_from_remote(&c.dir.join("bob"), Some("origin"), Some(&c.bob)).unwrap();
    let done = vote(&mut c.open("bob"), &c.bob, &held.proposal, "yes", None, now_ms()).unwrap();
    assert_eq!(done.state, "landed", "{done:?}");
    c.push("bob", &c.bob).unwrap();
    assert_eq!(c.head("main"), done.change);

    let copy = c.dir.join("new");
    clone_store_as(&c.url, &copy, Some(&c.ann)).unwrap();
    for name in ["main", "bob", "new"] {
        let store = c.open(name);
        let found = verify_store(&store, true).unwrap();
        assert!(found.ok && found.counts.merges_not_read == 0, "{name}: {found:?}");
        let files = store.files_at(done.change.as_deref()).unwrap();
        let plan = orchard_core::content::get_bytes(&store.files, &files["plan.md"].hash).unwrap().unwrap();
        assert_eq!(String::from_utf8(plan).unwrap(), PLAN.replace("one", "ONE").replace("seven", "SEVEN"));
    }
}

#[test]
fn a_change_does_not_land_without_its_files() {
    let c = company("files");
    let mut copy = c.open("ann");
    work(&mut copy, &c.dir.join("w-ann"), &c.ann, "try/ann", "a try\n");
    copy.files.remove(&id_of(Domain::Content, b"a try\n")).unwrap();
    drop(copy);
    let said = c.push("ann", &c.ann).unwrap_err().message;
    assert!(said.contains("without its file \"plan.md\""), "{said}");
    assert_eq!(c.head("try/ann"), None);
}

fn copy_folder(from: &std::path::Path, to: &std::path::Path) {
    fs::create_dir_all(to).unwrap();
    for e in fs::read_dir(from).unwrap().flatten() {
        let there = to.join(e.file_name());
        if e.path().is_dir() {
            copy_folder(&e.path(), &there);
        } else {
            fs::copy(e.path(), there).unwrap();
        }
    }
}

/// Hides a text in a store. Its sealed copy is for an admin with a vault key, who comes first.
fn hide(store: &mut Store, owner: &KeySigner, hidden: &str) {
    let keeper = KeySigner::generate();
    let body = BTreeMap::from([
        ("key".to_string(), Value::Bytes(keeper.public_key.to_vec())),
        ("name".to_string(), text("keeper")),
        ("kind".to_string(), text("person")),
        ("person".to_string(), text("keeper")),
        ("roles".to_string(), Value::List(vec![text("admin")])),
        ("rights".to_string(), Value::List(vec![])),
        ("vault".to_string(), Value::Bytes(generate_vault_key().1.to_vec())),
    ]);
    append_key_event(&store.records, &store.id, owner, "add", body, now_ms()).unwrap();
    let register = register_of(store).unwrap();
    hide_content(store, &register, owner, &id_of(Domain::Content, hidden.as_bytes()), "it names a customer").unwrap();
}

/// A change of these files that its author signed, put on a line past the door of her program.
/// `offered`: it is not put on the line; it waits there as an offer.
fn put_files(store: &mut Store, who: &KeySigner, line: &str, reason: &str, files: &[(&str, &[u8])], offered: bool) {
    let head = head_of(store, line).unwrap().unwrap();
    let reason = put_bytes(&mut store.files, reason.as_bytes()).unwrap();
    let mut entry = |(path, text): &(&str, &[u8])| ChangeEntry { path: path.to_string(), hash: Some(put_bytes(&mut store.files, text).unwrap()), mode: FileMode::File };
    let mut entries: Vec<_> = files.iter().map(&mut entry).collect();
    entries.sort_by(|a, b| a.path.as_bytes().cmp(b.path.as_bytes()));
    store.files.flush().unwrap();
    let offer = Offer { line, base: Some(&head), author: &who.key_id, reason: &reason, entries: entries.clone(), extra: BTreeMap::new(), scheduled: false };
    let packet = Packet::new(&store.id, offer).unwrap();
    let signed = Offered::sign(who, "propose", BTreeMap::new(), &packet).unwrap();
    if offered {
        let mut row = signed.event_data();
        row.extend([("packet".to_string(), Value::Bytes(packet.bytes.clone())), ("deadline".to_string(), Value::Int(now_ms() + 3_600_000))]);
        let event = encode_event("open", now_ms(), Some(&who.key_id), row).unwrap();
        store.records.append("proposals", &packet.id, &event).unwrap();
        return;
    }
    let extra = BTreeMap::from([("s".to_string(), signed.to_extra(&packet, false))]);
    let (id, bytes) = encode_change(&[head], &who.key_id, now_ms(), &reason, &entries, &extra).unwrap();
    store.records.append("changes", &id, &bytes).unwrap();
    put_move(store, line, Some(&id), "land", None, None);
}

#[test]
fn a_push_keeps_the_rules_of_the_door_about_files() {
    let c = company("rules");
    let side = "try/ann";
    work(&mut c.open("ann"), &c.dir.join("w-side"), &c.ann, side, "a try\n");
    c.push("ann", &c.ann).unwrap();
    let mut main = c.open("main");
    let register = register_of(&main).unwrap();
    set_rules(&main.records, &main.id, &register, &c.owner, BTreeMap::from([("limits.file_bytes".to_string(), Value::Int(1000))]), now_ms()).unwrap();
    asset_lock(&mut main, &c.owner, "logo.psd", None, Some("the owner draws it"), now_ms()).unwrap();
    work(&mut main, &c.dir.join("w-hide"), &c.owner, "try/old", "a text that nobody should see\n");
    hide(&mut main, &c.owner, "a text that nobody should see\n");
    drop(main);
    let before = c.head(side);
    // Every try starts from the store as it is by then: a refused change stays in it, on no
    // line. (A copy of the folder, no clone: the server counts the requests of a minute.)

    let token = format!("key = \"{}{}\"\n", "gh", "p_a8Kd02mQxZ71LrTnVb5cYw93HsJfEu46PiGo");
    let why = "a change of the test";
    type Try<'a> = (&'a str, &'a str, &'a str, &'a [u8], &'a str);
    let tries: [Try; 9] = [
        ("hook", why, ".git/hooks/post-checkout", b"#!/bin/sh\n", "belongs to the tools"),
        ("back", why, "a\\..\\..\\escaped.txt", b"out\n", "Windows cannot hold"),
        ("drive", why, "C:/escaped.txt", b"out\n", "Windows cannot hold"),
        ("case", why, "Plan.md", b"out\n", "differ only in upper and lower case"),
        ("secret", why, "notes.txt", token.as_bytes(), "holds a secret"),
        ("words", &token, "notes.txt", b"out\n", "the reason holds a secret"),
        ("lock", why, "logo.psd", b"another logo", "is locked for editing"),
        ("large", why, "large.txt", &[b'x'; 1001], "the limit of this store is 1000"),
        ("hidden", why, "notes.txt", b"a text that nobody should see\n", "was hidden or purged"),
    ];
    for (name, reason, path, bytes, said) in tries {
        for offered in [false, true] {
            // (Only a change that lands meets the lock: an offer may wait until it ends.)
            if offered && name == "lock" {
                continue;
            }
            let copy = format!("{name}-{offered}");
            copy_folder(&c.dir.join("main"), &c.dir.join(&copy));
            put_files(&mut c.open(&copy), &c.ann, if offered { "main" } else { side }, reason, &[(path, bytes)], offered);
            let told = c.send(&copy).expect_err(&copy);
            assert!(told.contains(said), "{copy}: {told}");
            assert_eq!(c.head(side), before, "{copy}");
        }
    }
    // The same way with a good file goes through.
    copy_folder(&c.dir.join("main"), &c.dir.join("good"));
    put_files(&mut c.open("good"), &c.ann, side, why, &[("notes.txt", b"good\n")], false);
    c.send("good").unwrap();
    assert_ne!(c.head(side), before);
}

#[test]
fn the_holder_of_an_edit_lock_still_pushes() {
    let c = company("holder");
    work(&mut c.open("ann"), &c.dir.join("w-side"), &c.ann, "try/ann", "a try\n");
    c.push("ann", &c.ann).unwrap();
    asset_lock(&mut c.open("main"), &c.ann, "plan.md", None, Some("Ann works on the plan"), now_ms()).unwrap();
    work(&mut c.open("ann"), &c.dir.join("w-side"), &c.ann, "try/ann", "a second try\n");
    c.push("ann", &c.ann).unwrap();
    let mut bob = c.open("bob");
    work(&mut bob, &c.dir.join("w-bob"), &c.bob, "try/bob", "the plan of Bob\n");
    drop(bob);
    let said = c.push("bob", &c.bob).unwrap_err().message;
    assert!(said.contains("is locked for editing by ann"), "{said}");
    // The lock ends, and the very same push goes through.
    asset_unlock(&mut c.open("main"), &c.ann, "plan.md", Some("the plan is done"), now_ms()).unwrap();
    c.push("bob", &c.bob).unwrap();
    assert!(c.head("try/bob").is_some());
}

/// Work from before a file was hidden may still come in: hiding it was not known then.
#[test]
fn a_change_from_before_its_file_was_hidden_goes_through() {
    let c = company("before");
    work(&mut c.open("ann"), &c.dir.join("w-side"), &c.ann, "try/ann", "a name\n");
    std::thread::sleep(std::time::Duration::from_millis(5));
    let mut main = c.open("main");
    work(&mut main, &c.dir.join("w-own"), &c.owner, "try/own", "a name\n");
    hide(&mut main, &c.owner, "a name\n");
    drop(main);
    c.push("ann", &c.ann).unwrap();
    assert!(c.head("try/ann").is_some());
}

#[test]
fn the_work_of_an_ai_actor_goes_through_with_the_yes_of_its_builder() {
    let c = company("ai");
    let bot = KeySigner::generate();
    let mut main = c.open("main");
    let register = register_of(&main).unwrap();
    let body = BTreeMap::from([
        ("key".to_string(), Value::Bytes(bot.public_key.to_vec())),
        ("name".to_string(), text("helper")),
        ("kind".to_string(), text("actor")),
        ("person".to_string(), text(register.person_of(&c.ann.key_id).unwrap())),
        ("roles".to_string(), Value::List(vec![])),
        ("rights".to_string(), Value::List(vec![])),
    ]);
    append_key_event(&main.records, &main.id, &c.owner, "add", body, now_ms()).unwrap();
    actor_define(&mut main, &c.owner, "helper", Some("one definition for the test")).unwrap();
    let register = register_of(&main).unwrap();
    actor_add(&mut main, &register, &c.ann, &bot.key_id, "helper", None).unwrap();
    grant_give(&main, &c.ann, &bot.key_id, 30, None, vec![], None).unwrap();
    let own = load_actors_state(&main).unwrap().actors[&bot.key_id].line.clone();
    drop(main);
    sync_from_remote(&c.dir.join("ann"), Some("origin"), Some(&c.ann)).unwrap();

    // On its own line its work lands at once. On `main` it waits.
    let mut copy = c.open("ann");
    let tried = work(&mut copy, &c.dir.join("w-own"), &bot, &own, "a try of the helper\n").answer;
    assert_eq!(tried.state, "landed", "{tried:?}");
    let held = work(&mut copy, &c.dir.join("w-bot"), &bot, "main", "a plan of the helper\n").answer;
    assert_eq!(held.state, "held");
    sign_decide(&mut copy, &c.ann, &held.proposal, true, Some("it reads well"), false, now_ms()).unwrap();
    drop(copy);
    c.push("ann", &c.ann).unwrap();
    assert_eq!(c.head(&own), tried.change);

    sync_from_remote(&c.dir.join("bob"), Some("origin"), Some(&c.bob)).unwrap();
    let done = vote(&mut c.open("bob"), &c.bob, &held.proposal, "yes", None, now_ms()).unwrap();
    assert_eq!(done.state, "landed", "{done:?}");
    c.push("bob", &c.bob).unwrap();
    assert_eq!(c.head("main"), done.change);
    let found = verify_store(&c.open("main"), true).unwrap();
    assert!(found.ok, "{found:?}");
}
