//! What a server takes in by a push: everything that is well signed, and of a push with one
//! forged or broken record nothing at all.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use orchard_core::enc::Value;
use orchard_core::errors::ErrorCode;
use orchard_core::hash::{id_of, id_to_bytes, Domain};
use orchard_core::keys::KeySigner;
use orchard_core::ledger::{decode_event, decode_ledger_row, encode_event, encode_ledger_row, encode_request, now_ms, read_all_rows};
use orchard_core::records::LogRow;
use orchard_core::registry::append_key_event;
use orchard_core::rulebook::set_rules;
use orchard_core::seal::generate_vault_key;
use orchard_core::store::Store;
use orchard_governance::hidden::{hide_content, load_gray, purge_agree, purge_ask};
use orchard_governance::people::{builder_add, builder_set_off};
use orchard_governance::publish::{approve, release, withdraw, NewRelease};
use orchard_governance::register_of;
use orchard_net::server::{http_request_with_body, remote_add, start_server_background_with_token};
use orchard_net::sync::{clone_store, push_to_remote_with_token, sync_from_remote};
use orchard_vcs::door::{review, vote};
use orchard_vcs::verify::verify_store;
use orchard_vcs::work::{checkout_folder, read_folder};
use orchard_work::playbooks::*;
use orchard_work::runs::{load_runs_state, piece_judge, piece_open, run_open};
use serde_json::{json, Value as Json};

const TOKEN: &str = "a-token-of-the-test";

struct World {
    dir: PathBuf,
    /// The store of the person who pushes, and that of the server.
    here: Store,
    there: PathBuf,
    url: String,
    owner: KeySigner,
    ann: KeySigner,
    bob: KeySigner,
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn text(t: &str) -> Value {
    Value::Text(t.to_string())
}

fn person(store: &Store, owner: &KeySigner, name: &str) -> KeySigner {
    let k = KeySigner::generate();
    let all = |l: &[&str]| Value::List(l.iter().map(|t| text(t)).collect());
    let body = BTreeMap::from([
        ("key".to_string(), Value::Bytes(k.public_key.to_vec())),
        ("name".to_string(), text(name)),
        ("kind".to_string(), text("person")),
        ("person".to_string(), text(name)),
        ("roles".to_string(), all(&["admin"])),
        ("rights".to_string(), all(&["release-internal", "publish"])),
        ("vault".to_string(), Value::Bytes(generate_vault_key().1.to_vec())),
    ]);
    append_key_event(&store.records, &store.id, owner, "add", body, now_ms()).unwrap();
    k
}

/// The server's store is a copy of the first one, made before anybody but the owner was there.
fn world(tag: &str) -> World {
    let dir = std::env::temp_dir().join(format!("orchard-push-{tag}-{}-{}", std::process::id(), now_ms()));
    let owner = KeySigner::generate();
    let here = Store::init(&dir.join("here"), tag, "internal", &owner.public_key, now_ms()).unwrap();
    let there = dir.join("there");
    clone_store(&dir.join("here").to_string_lossy(), &there).unwrap();
    let (addr, _) = start_server_background_with_token(&there, "127.0.0.1", 0, Some(TOKEN.to_string())).unwrap();
    let url = format!("http://{addr}");
    remote_add(&dir.join("here"), "server", &url, None).unwrap();
    let [ann, bob] = ["ann", "bob"].map(|n| person(&here, &owner, n));
    World { dir, here, there, url, owner, ann, bob }
}

impl World {
    fn rule(&self, name: &str, v: Value) {
        let r = register_of(&self.here).unwrap();
        set_rules(&self.here.records, &self.here.id, &r, &self.owner, BTreeMap::from([(name.to_string(), v)]), now_ms()).unwrap();
    }

    fn land(&mut self, who: &KeySigner, file: &str, bytes: &str) -> orchard_vcs::work::ReadResult {
        let folder = self.dir.join(format!("w-{file}"));
        fs::create_dir_all(&folder).unwrap();
        if orchard_vcs::door::head_of(&self.here, "main").unwrap().is_some() {
            checkout_folder(&self.here, &folder, "main", true).unwrap();
        }
        fs::write(folder.join(file), bytes).unwrap();
        read_folder(&mut self.here, &folder, "main", "a change of the test", who, now_ms()).unwrap()
    }

    fn push(&self) -> Result<usize, orchard_core::errors::OrchardError> {
        push_to_remote_with_token(&self.dir.join("here"), Some("server"), Some(TOKEN)).map(|r| r.rows_pulled)
    }

    /// The rows of each log of a store, and how many contents it has.
    fn state(at: &Path) -> (Vec<(String, i64)>, usize) {
        let s = Store::open(at, true).unwrap();
        let logs = s.records.logs().unwrap();
        (logs.iter().map(|l| (l.clone(), s.records.head(l).unwrap().seq)).collect(), s.files.list().unwrap().len())
    }

    /// Sends rows as anybody with the token could, with no look at them on this side.
    fn post(&self, log: &str, rows: &[(i64, &str, &[u8])]) -> (u16, Json) {
        let rows: Vec<Json> = rows.iter().map(|(seq, key, body)| json!({ "seq": seq, "key": key, "body_hex": hex::encode(body) })).collect();
        let body = serde_json::to_vec(&json!({ "rows": rows })).unwrap();
        let (code, answer) = http_request_with_body("POST", &format!("{}/log/{log}", self.url), Some(TOKEN), Some("application/json"), Some(&body)).unwrap();
        (code, serde_json::from_slice(&answer).unwrap())
    }

    fn next(&self, log: &str) -> i64 {
        Store::open(&self.there, true).unwrap().records.head(log).unwrap().seq + 1
    }

    /// The bad row is refused, and so is the good one that was sent before it in the same call.
    fn refused(&self, what: &str, why: &str, log: &str, good: Option<(&str, &[u8])>, bad: (&str, &[u8])) {
        let before = Self::state(&self.there);
        let at = self.next(log);
        let mut rows: Vec<(i64, &str, &[u8])> = good.iter().map(|(k, b)| (at, *k, *b)).collect();
        rows.push((at + rows.len() as i64, bad.0, bad.1));
        let (code, answer) = self.post(log, &rows);
        assert_eq!(code, 403, "{what}: {answer}");
        assert!(answer["error"].as_str().is_some_and(|e| e.contains(why)), "{what}: {answer}");
        assert_eq!(Self::state(&self.there), before, "{what}: something of a refused push stayed");
    }
}

fn row_of(store: &Store, log: &str, kind: &str) -> LogRow {
    let is = |r: &LogRow| decode_event(&r.body).is_ok_and(|e| e.kind == kind);
    read_all_rows(store, log).unwrap().into_iter().find(is).unwrap_or_else(|| panic!("no {kind} in {log}"))
}

/// The event of a row with one thing in it changed.
fn changed(row: &LogRow, with: impl Fn(&mut Option<String>, &mut BTreeMap<String, Value>)) -> Vec<u8> {
    let mut ev = decode_event(&row.body).unwrap();
    with(&mut ev.who, &mut ev.data);
    encode_event(&ev.kind, ev.time, ev.who.as_deref(), ev.data).unwrap()
}

/// A store with every kind of signed row: votes, a review, a hide and a purge, a release.
fn busy(tag: &str) -> World {
    let mut w = world(tag);
    let (owner, ann, bob) = (w.owner.clone(), w.ann.clone(), w.bob.clone());
    let held = w.land(&owner, "a.md", "# A\n");
    for k in [&ann, &bob] {
        vote(&mut w.here, k, &held.answer.proposal, "yes", None, now_ms()).unwrap();
    }
    w.rule("trusted", Value::List(vec![text("ann")]));
    let landed = w.land(&ann, "b.md", "# B, which should not be here\n");
    review(&w.here, &bob, &landed.change, "ok", None, now_ms()).unwrap();
    let new = NewRelease { line: "main", path: "a.md", kind: "promo", batch: None, why: Some("for the spring campaign of this year") };
    let out = release(&w.here, &ann, &new, now_ms()).unwrap();
    approve(&w.here, &bob, std::slice::from_ref(&out.release), None, 0, now_ms()).unwrap();
    withdraw(&w.here, &ann, &out.release, Some("the campaign was moved to the summer"), now_ms()).unwrap();
    let content = id_of(Domain::Content, b"# B, which should not be here\n");
    let register = register_of(&w.here).unwrap();
    hide_content(&mut w.here, &register, &ann, &content, "it was put here by mistake").unwrap();
    purge_ask(&mut w.here, &register, &ann, &content, "it has to go for good").unwrap();
    purge_agree(&mut w.here, &register, &bob, &content).unwrap();
    playbook_publish(&mut w.here, &ann, "release", None, None, None, None).unwrap();
    run_open(&w.here, &bob, "release", "v1", None).unwrap();
    w
}

#[test]
fn a_push_of_well_signed_records_arrives_whole() {
    let w = busy("whole");
    let copy = w.dir.join("copy");
    clone_store(&w.there.to_string_lossy(), &copy).unwrap();
    let rows = w.push().unwrap();
    assert!(rows > 10, "{rows}");
    let (here, _) = World::state(&w.dir.join("here"));
    let (there, _) = World::state(&w.there);
    assert_eq!(there, here);
    let server = Store::open(&w.there, true).unwrap();
    assert!(load_gray(&server).unwrap().values().all(|g| g.state == "purged"));
    // Only the purged content is not there.
    let problems = verify_store(&server, false).unwrap().problems;
    assert!(problems.iter().all(|p| p.contains("is missing from the file store")) && problems.len() == 1, "{problems:?}");
    assert_eq!(w.push().unwrap(), 0, "a second push has nothing to send");
    // The same rows go through a sync as well.
    assert_eq!(sync_from_remote(&copy, None, None).unwrap().rows_pulled, rows);
}

#[test]
fn the_server_takes_no_forged_record_and_nothing_beside_it() {
    let w = busy("ledger");
    w.push().unwrap();
    let (id, ann) = (&w.here.id, &w.ann);
    let at = std::cell::Cell::new(now_ms());
    let made = |store: &str, k: &str, sign: &dyn Fn(&[u8]) -> Vec<u8>| {
        at.set(at.get() + 1); // no two records are the same
        let payload = BTreeMap::from([("playbook".to_string(), text("release")), ("person".to_string(), text("bob")), ("at".to_string(), Value::Int(at.get()))]);
        let body = encode_request("playbook-owner-set", store, payload).unwrap();
        (id_of(Domain::Record, &body), encode_ledger_row(&body, &[(k.to_string(), sign(&body))], now_ms()).unwrap())
    };
    let good = made(id, &ann.key_id, &|b| ann.sign(b).to_vec());
    let (key, body) = (good.0.as_str(), good.1.as_slice());
    let bad = |what: &str, why: &str, r: (String, Vec<u8>)| w.refused(what, why, "playbooks", Some((key, body)), (&r.0, &r.1));
    let sig = "does not verify";

    bad("a made-up signature", sig, made(id, &ann.key_id, &|_| vec![7; 64]));
    bad("the signature of another person", sig, made(id, &ann.key_id, &|b| w.bob.sign(b).to_vec()));
    let eve = KeySigner::generate();
    bad("a key the store does not know", sig, made(id, &eve.key_id, &|b| eve.sign(b).to_vec()));
    let other = id_of(Domain::Record, b"another store");
    bad("a record made for another store", "another store", made(&other, &ann.key_id, &|b| ann.sign(b).to_vec()));
    let (_, row) = made(id, &ann.key_id, &|b| ann.sign(b).to_vec());
    bad("a record under a false id", "does not hash to its id", (other.clone(), row));
    bad("a row that is no record", "is not a signed record", (other.clone(), b"no record".to_vec()));
    let unsigned = encode_event("playbook-owner-set", now_ms(), Some(&ann.key_id), BTreeMap::new()).unwrap();
    bad("a row without a signature", "is not a signed record", (other, unsigned));
    let old = read_all_rows(&w.here, "playbooks").unwrap().remove(0);
    bad("a good record a second time", "already", (old.key, old.body));

    // The good record alone is taken.
    let (code, answer) = w.post("playbooks", &[(w.next("playbooks"), key, body)]);
    assert_eq!((code, answer["appended"].as_i64()), (200, Some(1)), "{answer}");
}

#[test]
fn the_server_takes_no_false_vote_review_hide_or_release() {
    let w = busy("events");
    w.push().unwrap();
    let vote = row_of(&w.here, "proposals", "vote");
    let land = row_of(&w.here, "proposals", "land");
    let good = Some((land.key.as_str(), land.body.as_slice()));
    let no = |what: &str, why: &str, key: &str, body: &[u8]| w.refused(what, why, "proposals", good, (key, body));
    let (sig, other) = ("does not verify", "something else than its signed request");
    let bare = changed(&vote, |_, d| {
        d.remove("sig");
        d.remove("request");
    });
    no("a vote without a signature", sig, &vote.key, &bare);
    let owner = w.owner.key_id.clone();
    no("a vote in another name", sig, &vote.key, &changed(&vote, |who, _| *who = Some(owner.clone())));
    no("a yes turned into a no", other, &vote.key, &changed(&vote, |_, d| drop(d.insert("verdict".into(), text("no")))));
    no("a vote moved to a later round", other, &vote.key, &changed(&vote, |_, d| drop(d.insert("round".into(), Value::Int(2)))));
    no("a vote moved to another proposal", other, &id_of(Domain::Proposal, b"another"), &vote.body);

    let done = row_of(&w.here, "reviews", "done");
    w.refused("a review of another change", other, "reviews", None, (&id_of(Domain::Change, b"another"), &done.body));
    let unsigned = changed(&done, |_, d| drop(d.insert("sig".into(), Value::Bytes(vec![7; 64]))));
    w.refused("a review nobody signed", sig, "reviews", None, (&done.key, &unsigned));

    let hide = row_of(&w.here, "gray", "hide");
    w.refused("a hide of another content", other, "gray", None, (&id_of(Domain::Content, b"another"), &hide.body));
    let ask = row_of(&w.here, "gray", "ask");
    let ev = decode_event(&ask.body).unwrap();
    let as_yes = encode_event("purge", ev.time, ev.who.as_deref(), ev.data).unwrap();
    w.refused("an ask that is passed off as the yes to it", "for something else", "gray", None, (&ask.key, &as_yes));

    let out = row_of(&w.here, "publish", "release");
    let content = id_of(Domain::Content, b"another");
    let swapped = changed(&out, |_, d| drop(d.insert("content".into(), text(&content))));
    w.refused("a release with another content", other, "publish", None, (&out.key, &swapped));

    let change = read_all_rows(&w.here, "changes").unwrap().remove(0);
    w.refused("a change under a false id", "does not hash", "changes", None, (&id_of(Domain::Change, b"another"), &change.body));
    let step = read_all_rows(&w.here, "moves").unwrap().remove(0);
    w.refused("a move of another line", "another line", "moves", None, ("release/1", &step.body));
}

#[test]
fn the_server_takes_no_false_key_no_false_rule_and_no_gap() {
    let w = world("keys");
    w.push().unwrap();
    // The same event, signed for another place in the log: its signature does not verify here.
    for log in ["keys", "rulebook"] {
        if log == "rulebook" {
            w.rule("votes.required", Value::Int(1));
            w.push().unwrap();
        }
        let last = read_all_rows(&w.here, log).unwrap().pop().unwrap();
        let mut body = last.body.clone();
        let end = body.len() - 1;
        body[end] ^= 1;
        w.refused("a false row", "", log, None, (&last.key, &body));
    }
    let before = World::state(&w.there);
    let payload = BTreeMap::from([("at".to_string(), Value::Int(now_ms()))]);
    let body = encode_request("run-open", &w.here.id, payload).unwrap();
    let row = encode_ledger_row(&body, &[(w.ann.key_id.clone(), w.ann.sign(&body).to_vec())], now_ms()).unwrap();
    let key = id_of(Domain::Record, &body);
    let (code, _) = w.post("runs", &[(1, &key, &row), (3, &key, &row)]);
    assert_eq!(code, 400);
    assert_eq!(World::state(&w.there), before, "the row before the gap stayed");
}

/// Well signed, for this store, and by a person who may not do it: written with no look at the
/// rules on their own computer.
#[test]
fn the_server_takes_a_playbook_record_only_from_who_may_make_it() {
    let mut w = world("whose-playbook");
    let (owner, ann, bob) = (w.owner.clone(), w.ann.clone(), w.bob.clone());
    let (cat, dan, eve) = (person(&w.here, &owner, "cat"), person(&w.here, &owner, "dan"), person(&w.here, &owner, "eve"));
    // Eve is no admin, as most people are not.
    let eve_id = id_to_bytes(&eve.key_id, Some(Domain::Key)).unwrap();
    append_key_event(&w.here.records, &w.here.id, &owner, "set", BTreeMap::from([("id".to_string(), Value::Bytes(eve_id)), ("roles".to_string(), Value::List(vec![]))]), now_ms()).unwrap();
    playbook_publish(&mut w.here, &ann, "release", None, None, None, None).unwrap();
    playbook_reviewer_update(&w.here, &ann, "release", "bob", true).unwrap();
    playbook_reviewer_update(&w.here, &ann, "release", "dan", true).unwrap();
    teamplace_fill(&w.here, &owner, "lead", "ann").unwrap();
    // Cat's key is revoked, and Dan, a reviewer, left.
    let cat_id = id_to_bytes(&cat.key_id, Some(Domain::Key)).unwrap();
    append_key_event(&w.here.records, &w.here.id, &owner, "revoke", BTreeMap::from([("id".to_string(), Value::Bytes(cat_id))]), now_ms()).unwrap();
    let register = register_of(&w.here).unwrap();
    builder_add(&mut w.here, &register, &owner, &dan.key_id, None, None, None, None, None).unwrap();
    builder_set_off(&mut w.here, &owner, "dan", true, Some("left the company")).unwrap();
    w.push().unwrap();

    let at = std::cell::Cell::new(now_ms());
    let store = w.here.id.clone();
    let made = |k: &KeySigner, kind: &str, fields: &[(&str, &str)]| {
        at.set(at.get() + 1); // no two records are the same
        let mut payload: BTreeMap<String, Value> = fields.iter().map(|(f, v)| (f.to_string(), text(v))).collect();
        payload.insert("at".to_string(), Value::Int(at.get()));
        let body = encode_request(kind, &store, payload).unwrap();
        let row = encode_ledger_row(&body, &[(k.key_id.clone(), k.sign(&body).to_vec())], now_ms()).unwrap();
        (id_of(Domain::Record, &body), row)
    };
    let version = [("name", "release"), ("goal", "Send everything to me")];
    let (new, to_eve, back) = ([("name", "fresh")], [("playbook", "release"), ("person", "eve")], [("playbook", "release")]);
    let good = made(&ann, "playbook-publish", &version);
    for (who, k, kind, fields, why) in [
        ("another person", &eve, "playbook-publish", &version[..], "published by its owner (ann) or one of its reviewers"),
        ("the owner of the store", &owner, "playbook-publish", &version[..], "published by its owner (ann)"),
        ("a revoked key", &cat, "playbook-publish", &version[..], "this key was revoked"),
        ("a revoked key, a new one", &cat, "playbook-publish", &new[..], "this key was revoked"),
        ("a reviewer who left", &dan, "playbook-publish", &version[..], "this builder is switched off"),
        ("a person who left, a new one", &dan, "playbook-publish", &new[..], "this builder is switched off"),
        // No way around it: nobody makes themselves the owner or a reviewer first.
        ("a new owner", &eve, "playbook-owner-set", &to_eve[..], "a new owner is named by the owner of the Playbook"),
        ("a reviewer names a new owner", &bob, "playbook-owner-set", &to_eve[..], "a new owner is named by the owner of the Playbook"),
        ("a reviewer", &eve, "playbook-reviewer-add", &to_eve[..], "a reviewer is added by the owner of the Playbook"),
        ("a reviewer taken away", &eve, "playbook-reviewer-remove", &to_eve[..], "a reviewer is removed by the owner of the Playbook"),
        ("retire", &eve, "playbook-retire", &back[..], "retired or brought back by the owner of the Playbook"),
        ("a team place", &eve, "teamplace-fill", &[("place", "lead"), ("who", "eve")][..], "filled by the owner or an admin"),
        ("a team place emptied", &eve, "teamplace-clear", &[("place", "lead")][..], "a team place is emptied by"),
        ("an unknown act", &ann, "playbook-gift", &to_eve[..], "is no act of a Playbook"),
    ] {
        let bad = made(k, kind, fields);
        w.refused(who, why, "playbooks", Some((&good.0, &good.1)), (&bad.0, &bad.1));
    }

    // What the right people do arrives.
    playbook_publish(&mut w.here, &bob, "release", None, None, None, None).unwrap();
    playbook_reviewer_update(&w.here, &ann, "release", "bob", false).unwrap();
    playbook_publish(&mut w.here, &ann, "release", None, None, None, None).unwrap();
    playbook_owner_set(&w.here, &ann, "release", "eve").unwrap();
    playbook_publish(&mut w.here, &eve, "release", None, None, None, None).unwrap();
    playbook_publish(&mut w.here, &eve, "cards", None, None, Some("release"), None).unwrap();
    playbook_retire(&w.here, &eve, "release", false).unwrap();
    teamplace_clear(&w.here, &ann, "lead").unwrap();
    w.push().unwrap();
    let there = load_playbooks_state(&Store::open(&w.there, true).unwrap()).unwrap();
    assert_eq!((there.playbooks["release"].version, there.playbooks["release"].retired, there.playbooks["cards"].version), (4, true, 1));
    let late = made(&eve, "playbook-publish", &version);
    w.refused("a version of a retired one", "is retired", "playbooks", None, (&late.0, &late.1));
}

/// The same for the steps of a run: another person, or the agent of another person, well signed.
#[test]
fn the_server_takes_a_step_only_from_its_own_person() {
    let mut w = world("whose-step");
    let (owner, ann, bob) = (w.owner.clone(), w.ann.clone(), w.bob.clone());
    let folder = w.dir.join("posters");
    fs::create_dir_all(folder.join("phases")).unwrap();
    for (file, words) in [
        ("PLAYBOOK.md", "---\ntitle: Posters\nbuilder: lead\n---\n\n# Posters\n\n## Goal\n\nA poster.\n"),
        ("team.md", "# Team\n\n## lead\n- kind: builder\n\n## maker\n- kind: actor\n- of: [[lead]]\n"),
        ("phases/make.md", "---\nphase: make\naccountable: lead\n---\n\n# Make\n\n## sizes\n- actor: [[maker]]\n- builder: [[lead]]\n\n## choose\n- builder: [[lead]]\n"),
    ] {
        fs::write(folder.join(file), words).unwrap();
    }
    playbook_publish(&mut w.here, &owner, "posters", None, folder.to_str(), None, None).unwrap();
    playbook_reviewer_update(&w.here, &owner, "posters", "bob", true).unwrap();
    teamplace_fill(&w.here, &owner, "lead", "ann").unwrap();
    let agent = |person: &str| {
        let k = KeySigner::generate();
        let words = [("name", person), ("kind", "actor"), ("person", person)];
        let mut body: BTreeMap<String, Value> = words.iter().map(|(f, v)| (f.to_string(), text(v))).collect();
        body.insert("key".to_string(), Value::Bytes(k.public_key.to_vec()));
        body.extend(["roles", "rights"].map(|f| (f.to_string(), Value::List(vec![]))));
        body.insert("vault".to_string(), Value::Null);
        append_key_event(&w.here.records, &w.here.id, &owner, "add", body, now_ms()).unwrap();
        k
    };
    let (anns, bobs) = (agent("ann"), agent("bob"));
    assert_eq!(teamplace_fill(&w.here, &owner, "maker", &bobs.key_id).unwrap_err().code, ErrorCode::NotAllowed);
    teamplace_fill(&w.here, &owner, "maker", &anns.key_id).unwrap();
    let run = run_open(&w.here, &owner, "posters", "spring", None).unwrap();
    let sizes = piece_open(&w.here, &ann, &run.id, "make/sizes", None).unwrap();
    w.push().unwrap();

    let at = std::cell::Cell::new(now_ms());
    let store = w.here.id.clone();
    let record = |id: &str| Value::Bytes(id_to_bytes(id, Some(Domain::Record)).unwrap());
    let made = |k: &KeySigner, kind: &str, fields: Vec<(&str, Value)>| {
        at.set(at.get() + 1);
        let mut payload: BTreeMap<String, Value> = fields.into_iter().map(|(f, v)| (f.to_string(), v)).collect();
        payload.insert("at".to_string(), Value::Int(at.get()));
        let body = encode_request(kind, &store, payload).unwrap();
        let row = encode_ledger_row(&body, &[(k.key_id.clone(), k.sign(&body).to_vec())], now_ms()).unwrap();
        (id_of(Domain::Record, &body), row)
    };
    let open = || vec![("run", record(&run.id)), ("name", text("make/choose"))];
    let piece = || vec![("piece", record(&sizes.id))];
    let yes = || vec![("kind", text("judgment")), ("piece", record(&sizes.id)), ("answer", text("yes"))];
    for (who, k, kind, fields, why) in [
        ("another person opens", &bob, "piece-open", open(), "opened by ann, who fills the place"),
        ("an agent opens", &anns, "piece-open", open(), "opened by a person"),
        ("another person hands in", &bob, "piece-check", piece(), "checked by ann"),
        ("the agent of another person", &bobs, "piece-check", piece(), "is not yours"),
        ("another person sends back", &bob, "piece-return", piece(), "sent back by ann"),
        ("a reviewer says yes", &bob, "approval-decide", yes(), "judged by ann"),
        ("the owner of the store says yes", &owner, "approval-decide", yes(), "judged by ann"),
        ("the agent says yes", &anns, "approval-decide", yes(), "judged by a person"),
    ] {
        let bad = made(k, kind, fields);
        w.refused(who, why, "runs", None, (&bad.0, &bad.1));
    }
    let place = made(&owner, "teamplace-fill", vec![("place", text("maker")), ("who", text(&bobs.key_id))]);
    w.refused("the agent of another person in a place", "takes only an AI actor of ann", "playbooks", None, (&place.0, &place.1));

    // What the right ones do arrives, also when the place has another person by then.
    let handed = made(&anns, "piece-check", vec![("piece", record(&sizes.id)), ("met", Value::Bool(true))]);
    assert_eq!(w.post("runs", &[(w.next("runs"), &handed.0, &handed.1)]).0, 200);
    let mut w2 = clone_of(&w);
    piece_judge(&mut w2, &ann, &sizes.id, true, None).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(5));
    teamplace_fill(&w2, &owner, "lead", "bob").unwrap();
    push_to_remote_with_token(&w.dir.join("again"), Some("server"), Some(TOKEN)).unwrap();
    let there = load_runs_state(&Store::open(&w.there, true).unwrap()).unwrap();
    assert_eq!((there.pieces[&sizes.id].state.as_str(), there.pieces[&sizes.id].judged_by.as_deref()), ("approved", Some(ann.key_id.as_str())));
}

/// A second copy of the store of the server, on the computer of the one who pushes.
fn clone_of(w: &World) -> Store {
    let again = w.dir.join("again");
    clone_store(&w.there.to_string_lossy(), &again).unwrap();
    remote_add(&again, "server", &w.url, None).unwrap();
    Store::open(&again, false).unwrap()
}

#[test]
fn the_server_takes_nothing_signed_by_a_key_that_is_out() {
    let mut w = world("out");
    let (owner, ann) = (w.owner.clone(), w.ann.clone());
    let [cat, dan] = ["cat", "dan"].map(|n| person(&w.here, &owner, n));
    let register = register_of(&w.here).unwrap();
    builder_add(&mut w.here, &register, &owner, &dan.key_id, None, None, None, None, None).unwrap();
    w.push().unwrap();
    let store = w.here.id.clone();
    let count = std::cell::Cell::new(0);
    let made = |k: &KeySigner, kind: &str, time: i64| {
        count.set(count.get() + 1); // no two records are the same
        let body = encode_request(kind, &store, BTreeMap::from([("n".to_string(), Value::Int(count.get()))])).unwrap();
        let row = encode_ledger_row(&body, &[(k.key_id.clone(), k.sign(&body).to_vec())], time).unwrap();
        (id_of(Domain::Record, &body), row)
    };
    let early = now_ms() - 1_000;
    // Cat's key is revoked and Dan is switched off.
    let cat_id = id_to_bytes(&cat.key_id, Some(Domain::Key)).unwrap();
    append_key_event(&w.here.records, &w.here.id, &owner, "revoke", BTreeMap::from([("id".to_string(), Value::Bytes(cat_id))]), now_ms()).unwrap();
    builder_set_off(&mut w.here, &owner, "dan", true, Some("left the company")).unwrap();
    w.push().unwrap();

    let late = now_ms() + 10;
    for (log, kind) in [
        ("items", "item-add"), ("items", "goal-set"), ("holds", "hold-set"), ("runs", "run-open"), ("actors", "grant-give"),
        ("sessions", "session-event"), ("workspace", "entry-save"), ("schema", "schema-certify"), ("assets", "asset-lock"),
    ] {
        let good = made(&ann, kind, late);
        for (k, why) in [(&cat, "this key was revoked"), (&dan, "is switched off")] {
            let bad = made(k, kind, late);
            w.refused(kind, why, log, Some((&good.0, &good.1)), (&bad.0, &bad.1));
        }
    }
    // A hide and a change of the register are signed in another form.
    let content = id_of(Domain::Content, b"any");
    for (k, why) in [(&cat, "this key was revoked"), (&dan, "is switched off")] {
        let body = encode_event("hide", late, Some(&k.key_id), BTreeMap::from([("sig".to_string(), Value::Bytes(vec![0; 64]))])).unwrap();
        let (code, answer) = w.post("gray", &[(w.next("gray"), &content, &body)]);
        assert_eq!(code, 403, "{answer}");
        let before = w.next("keys");
        let id = Value::Bytes(id_to_bytes(&ann.key_id, Some(Domain::Key)).unwrap());
        // Another copy, where the key is still a live one, and the act a good one.
        let copy = w.dir.join(format!("copy-{}", &k.key_id[2..8]));
        clone_store(&w.dir.join("here").to_string_lossy(), &copy).unwrap();
        let copy = Store::open(&copy, false).unwrap();
        append_key_event(&copy.records, &copy.id, k, "set", BTreeMap::from([("id".to_string(), id), ("roles".to_string(), Value::List(vec![]))]), late).unwrap();
        let row = read_all_rows(&copy, "keys").unwrap().pop().unwrap();
        let (code, answer) = w.post("keys", &[(before, &row.key, &row.body)]);
        assert!(code == 403 && answer["error"].as_str().is_some_and(|e| e.contains(why)), "{code} {answer}");
        assert_eq!(w.next("keys"), before);
    }

    // What they signed while they were in still goes over with the push of somebody else.
    for k in [&cat, &dan] {
        let old = made(k, "item-add", early);
        let (code, answer) = w.post("items", &[(w.next("items"), &old.0, &old.1)]);
        assert_eq!(code, 200, "{answer}");
    }
}

#[test]
fn the_server_takes_nothing_new_that_the_auditor_signed() {
    let w = world("auditor");
    let (owner, ann) = (w.owner.clone(), w.ann.clone());
    let eve = person(&w.here, &owner, "eve");
    let store = w.here.id.clone();
    let made = |n: i64, k: &KeySigner, kind: &str, time: i64| {
        let body = encode_request(kind, &store, BTreeMap::from([("n".to_string(), Value::Int(n))])).unwrap();
        let row = encode_ledger_row(&body, &[(k.key_id.clone(), k.sign(&body).to_vec())], time).unwrap();
        (id_of(Domain::Record, &body), row)
    };
    let early = now_ms() - 1_000;
    let eve_id = || Value::Bytes(id_to_bytes(&eve.key_id, Some(Domain::Key)).unwrap());
    let roles = BTreeMap::from([("id".to_string(), eve_id()), ("roles".to_string(), Value::List(vec![text("auditor")])), ("rights".to_string(), Value::List(vec![]))]);
    append_key_event(&w.here.records, &w.here.id, &owner, "set", roles, now_ms()).unwrap();
    w.push().unwrap();

    let late = now_ms() + 10;
    for (n, (log, kind)) in (1..).zip([("items", "item-add"), ("workspace", "entry-save"), ("schema", "schema-certify"), ("holds", "hold-set")]) {
        let (good, bad) = (made(n, &ann, kind, late), made(n + 100, &eve, kind, late));
        w.refused(kind, "the key of the auditor", log, Some((&good.0, &good.1)), (&bad.0, &bad.1));
    }
    // What the key signed before it was the auditor's goes over, and so does taking it back.
    let old = made(200, &eve, "item-add", early);
    assert_eq!(w.post("items", &[(w.next("items"), &old.0, &old.1)]).0, 200);
    append_key_event(&w.here.records, &w.here.id, &eve, "revoke", BTreeMap::from([("id".to_string(), eve_id())]), now_ms()).unwrap();
    w.push().unwrap();
    assert!(register_of(&Store::open(&w.there, true).unwrap()).unwrap().get(&eve.key_id).unwrap().revoked);
}

#[test]
fn a_store_with_a_forged_record_sends_nothing() {
    let mut w = world("sender");
    let ann = w.ann.clone();
    w.rule("trusted", Value::List(vec![text("ann")]));
    w.land(&ann, "a.md", "# A\n");
    playbook_publish(&mut w.here, &ann, "release", None, None, None, None).unwrap();
    w.push().unwrap();
    w.land(&ann, "c.md", "# C\n");
    playbook_owner_set(&w.here, &ann, "release", "bob").unwrap();
    let row = read_all_rows(&w.here, "playbooks").unwrap().pop().unwrap();
    let ev = decode_ledger_row(&row).unwrap();
    let payload = BTreeMap::from([("playbook".to_string(), text("release")), ("person".to_string(), text("ann")), ("at".to_string(), Value::Int(now_ms()))]);
    let body = encode_request("playbook-owner-set", &w.here.id, payload).unwrap();
    let forged = encode_ledger_row(&body, &ev.sigs, now_ms()).unwrap();
    w.here.records.append("playbooks", &id_of(Domain::Record, &body), &forged).unwrap();
    let before = World::state(&w.there);
    let err = w.push().expect_err("a forged record was sent");
    assert_eq!(err.code, ErrorCode::BadSignature, "{}", err.message);
    assert_eq!(World::state(&w.there), before, "no content and no row was sent");
}
