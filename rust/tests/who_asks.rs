//! Who may write which record. Every act is tried by the one who may, by another person of the
//! store, by a revoked key, by a key the store never saw, and by a person who was switched off.

use std::collections::BTreeMap;
use std::path::PathBuf;

use orchard_core::enc::Value;
use orchard_core::errors::{ErrorCode, OrchardError};
use orchard_core::hash::{id_of, id_to_bytes, Domain};
use orchard_core::keys::KeySigner;
use orchard_core::ledger::{encode_ledger_row, encode_request, now_ms};
use orchard_core::registry::append_key_event;
use orchard_core::store::Store;
use orchard_governance::actors::{actor_add, actor_define, grant_give};
use orchard_governance::invite::{decode_token, invite_create, invites, join_ask, join_request};
use orchard_governance::people::{builder_add, builder_set_off, Parts};
use orchard_governance::register_of;
use orchard_governance::shares::{share_ask, share_end, share_give, share_give_as, share_pass, NewShare};
use orchard_net::ci::ci_record;
use orchard_net::server::{load_remotes, remote_add, start_server_background};
use orchard_net::sync::{clone_store, part_add, part_remove, push_to_remote, sync_from_remote};
use orchard_work::playbooks::*;
use orchard_work::runs::*;
use orchard_work::sessions::session_event;
use orchard_work::workspace::*;

struct World {
    dir: PathBuf,
    store: Store,
    owner: KeySigner,
    ann: KeySigner,
    bob: KeySigner,
    /// Revoked, never registered, and switched off.
    out: Vec<(&'static str, KeySigner)>,
}

fn text(t: &str) -> Value {
    Value::Text(t.to_string())
}

fn key(store: &Store, owner: &KeySigner, person: &str, kind: &str, rights: &[&str]) -> KeySigner {
    let k = KeySigner::generate();
    let body = BTreeMap::from([
        ("key".to_string(), Value::Bytes(k.public_key.to_vec())),
        ("name".to_string(), text(person)),
        ("kind".to_string(), text(kind)),
        ("person".to_string(), text(person)),
        ("roles".to_string(), Value::List(vec![])),
        ("rights".to_string(), Value::List(rights.iter().map(|r| text(r)).collect())),
    ]);
    append_key_event(&store.records, &store.id, owner, "add", body, now_ms()).unwrap();
    k
}

fn world(tag: &str) -> World {
    let dir = std::env::temp_dir().join(format!("orchard-who-{tag}-{}", now_ms()));
    let _ = std::fs::remove_dir_all(&dir);
    let owner = KeySigner::generate();
    let mut store = Store::init(&dir.join("store"), tag, "code", &owner.public_key, now_ms()).unwrap();
    let [ann, bob, cat, dan] = ["ann", "bob", "cat", "dan"].map(|p| key(&store, &owner, p, "person", &[]));
    let gone = BTreeMap::from([("id".to_string(), Value::Bytes(id_to_bytes(&cat.key_id, Some(Domain::Key)).unwrap()))]);
    append_key_event(&store.records, &store.id, &owner, "revoke", gone, now_ms()).unwrap();
    let register = register_of(&store).unwrap();
    builder_add(&mut store, &register, &owner, &dan.key_id, None, None, None, None, None).unwrap();
    builder_set_off(&mut store, &owner, "dan", true, Some("left the company")).unwrap();
    let out = vec![("revoked", cat), ("unknown", KeySigner::generate()), ("switched off", dan)];
    World { dir, store, owner, ann, bob, out }
}

impl World {
    /// The act is refused for each of the keys that are out, and for `others`; nothing is written.
    fn refused<T>(&mut self, what: &str, others: &[&KeySigner], act: impl Fn(&mut Store, &KeySigner) -> Result<T, OrchardError>) {
        let rows = |s: &Store| s.records.logs().unwrap().iter().map(|l| s.records.head(l).unwrap().seq).sum::<i64>();
        let before = rows(&self.store);
        let out = self.out.iter().map(|(w, k)| (*w, k)).chain(others.iter().map(|k| ("another person", *k)));
        for (who, k) in out {
            match act(&mut self.store, k) {
                Ok(_) => panic!("{what}: done for a key that may not ({who})"),
                Err(e) => assert_eq!(e.code, ErrorCode::NotAllowed, "{what} ({who}): {}", e.message),
            }
        }
        assert_eq!(rows(&self.store), before, "{what}: a refused act left a record");
    }
}

#[test]
fn shares_are_given_passed_and_ended_by_the_right_person() {
    let mut w = world("shares");
    let (ann, bob) = (w.ann.clone(), w.bob.clone());
    let eve = key(&w.store, &w.owner, "eve", "person", &[]);
    w.refused("share give", &[], |s, k| share_give(s, k, "bob", "docs/a.md", None, None));
    w.refused("share ask", &[], |s, k| share_ask(s, k, "docs/a.md", None));
    // A share that was not given to be passed on ends with its receiver.
    let kept = share_give(&mut w.store, &ann, "bob", "docs/a.md", None, None).unwrap();
    w.refused("share pass of a kept one", &[&bob], |s, k| share_pass(s, k, &kept.id, "eve", "docs/a.md", None));
    let new = NewShare { to: "bob", point: "docs/a.md", until: None, pass: true, reason: None };
    let given = share_give_as(&mut w.store, &ann, &new).unwrap();
    w.refused("share pass", &[&ann, &eve], |s, k| share_pass(s, k, &given.id, "eve", "docs/a.md", None));
    let passed = share_pass(&mut w.store, &bob, &given.id, "eve", "docs/a.md", None).unwrap();
    let fay = key(&w.store, &w.owner, "fay", "person", &[]);
    w.refused("share end", &[&eve, &fay], |s, k| share_end(s, k, &given.id, None));
    // The giver of the share it came from ends what was passed on.
    share_end(&mut w.store, &ann, &passed.id, None).unwrap();
    share_end(&mut w.store, &bob, &given.id, None).unwrap();
}

#[test]
fn a_playbook_belongs_to_its_owner() {
    let mut w = world("playbooks");
    let (ann, bob, owner) = (w.ann.clone(), w.bob.clone(), w.owner.clone());
    playbook_publish(&mut w.store, &ann, "release", None, None, None, None).unwrap();
    w.refused("owner-set", &[&bob], |s, k| playbook_owner_set(s, k, "release", "bob"));
    w.refused("reviewer-add", &[&bob], |s, k| playbook_reviewer_update(s, k, "release", "bob", true));
    w.refused("retire", &[&bob], |s, k| playbook_retire(s, k, "release", false));
    playbook_reviewer_update(&w.store, &ann, "release", "bob", true).unwrap();
    // A reviewer does not remove a reviewer, and does not own the Playbook.
    w.refused("reviewer-remove", &[&bob], |s, k| playbook_reviewer_update(s, k, "release", "bob", false));
    playbook_retire(&w.store, &ann, "release", false).unwrap();
    playbook_owner_set(&w.store, &ann, "release", "bob").unwrap();
    w.refused("owner-set by the old owner", &[&ann], |s, k| playbook_owner_set(s, k, "release", "ann"));
    playbook_retire(&w.store, &bob, "release", true).unwrap();

    w.refused("teamplace fill", &[&ann], |s, k| teamplace_fill(s, k, "lead", "ann"));
    teamplace_fill(&w.store, &owner, "lead", "bob").unwrap();
    w.refused("teamplace clear", &[&ann], |s, k| teamplace_clear(s, k, "lead"));
    teamplace_clear(&w.store, &bob, "lead").unwrap();
}

#[test]
fn a_new_version_comes_from_the_owner_or_a_reviewer() {
    let mut w = world("versions");
    let (ann, bob, owner) = (w.ann.clone(), w.bob.clone(), w.owner.clone());
    let publish = |s: &mut Store, k: &KeySigner| playbook_publish(s, k, "release", None, None, None, None);
    let derive = |s: &mut Store, k: &KeySigner| playbook_publish(s, k, "cards", None, None, Some("release"), None);
    w.refused("a first version", &[], publish);
    assert_eq!(publish(&mut w.store, &ann).unwrap().version, 1);
    w.refused("derive", &[], derive);
    // Not even the owner of the store: they name another owner first.
    w.refused("a second version", &[&bob, &owner], publish);
    playbook_reviewer_update(&w.store, &ann, "release", "bob", true).unwrap();
    assert_eq!(publish(&mut w.store, &bob).unwrap().version, 2);
    assert_eq!(publish(&mut w.store, &ann).unwrap().version, 3);
    playbook_reviewer_update(&w.store, &ann, "release", "bob", false).unwrap();
    w.refused("a version of a former reviewer", &[&bob], publish);
    // Nobody brings a retired one back with a new version.
    playbook_retire(&w.store, &ann, "release", false).unwrap();
    w.refused("a version of a retired one", &[&ann, &bob, &owner], publish);
    playbook_retire(&w.store, &ann, "release", true).unwrap();

    // The owner leaves. The owner of the store stands in, and a reviewer who left does not.
    playbook_reviewer_update(&w.store, &ann, "release", "dan", true).unwrap();
    let register = register_of(&w.store).unwrap();
    builder_add(&mut w.store, &register, &owner, &ann.key_id, None, None, None, None, None).unwrap();
    builder_set_off(&mut w.store, &owner, "ann", true, Some("left the company")).unwrap();
    w.refused("a version when the owner left", &[&ann, &bob], publish);
    let pb = publish(&mut w.store, &owner).unwrap();
    assert_eq!((pb.version, pb.owner.as_deref()), (4, Some(ann.key_id.as_str())));
    // A new owner is named, and it is theirs.
    playbook_owner_set(&w.store, &owner, "release", "bob").unwrap();
    w.refused("a version of the former owner", &[&ann, &owner], publish);
    assert_eq!(publish(&mut w.store, &bob).unwrap().version, 5);
}

#[test]
fn a_run_and_its_pieces_are_answered_for() {
    let mut w = world("runs");
    let (ann, bob, owner) = (w.ann.clone(), w.bob.clone(), w.owner.clone());
    playbook_publish(&mut w.store, &ann, "release", None, None, None, None).unwrap();
    w.refused("run open", &[], |s, k| run_open(s, k, "release", "v1", None));
    let run = run_open(&w.store, &ann, "release", "v1", None).unwrap();
    w.refused("piece open", &[], |s, k| piece_open(s, k, &run.id, "build", None));
    let piece = piece_open(&w.store, &ann, &run.id, "build", None).unwrap();
    let file = w.dir.join("report.txt");
    std::fs::write(&file, "a report").unwrap();

    // Anybody who works here may write a note under their own name; a key that is out may not.
    w.refused("run note", &[], |s, k| run_add_note(s, k, &run.id, "note", "x"));
    w.refused("decision", &[], |s, k| decision_add(s, k, Some(&run.id), "x"));
    w.refused("lesson", &[], |s, k| lesson_add(s, k, Some(&run.id), None, &[], "x"));
    w.refused("piece note", &[], |s, k| piece_note(s, k, &piece.id, "piece-note", "x"));
    w.refused("piece give", &[], |s, k| piece_note(s, k, &piece.id, "piece-give", "x"));
    w.refused("artifact", &[], |s, k| artifact_save(s, k, &file, None, Some(&run.id), None));
    run_add_note(&mut w.store, &bob, &run.id, "note", "x").unwrap();
    piece_note(&mut w.store, &bob, &piece.id, "piece-note", "x").unwrap();

    w.refused("piece check", &[&bob], |s, k| piece_check(s, k, &piece.id, true, None));
    w.refused("piece return", &[&bob], |s, k| piece_note(s, k, &piece.id, "piece-return", "again"));
    w.refused("piece judge", &[&bob], |s, k| piece_judge(s, k, &piece.id, true, None));
    for kind in ["run-stop", "run-close"] {
        w.refused(kind, &[&bob], |s, k| run_set_state(s, k, &run.id, kind, false));
    }
    run_set_state(&w.store, &ann, &run.id, "run-stop", false).unwrap();
    w.refused("run-resume", &[&bob], |s, k| run_set_state(s, k, &run.id, "run-resume", false));
    run_set_state(&w.store, &owner, &run.id, "run-resume", false).unwrap();

    // A reviewer of the Playbook judges its pieces, and still does not close the run.
    playbook_publish(&mut w.store, &ann, "release", None, None, None, None).unwrap();
    playbook_reviewer_update(&w.store, &ann, "release", "bob", true).unwrap();
    piece_check(&mut w.store, &ann, &piece.id, true, None).unwrap();
    piece_judge(&mut w.store, &bob, &piece.id, true, None).unwrap();
    w.refused("run-close by a reviewer", &[&bob], |s, k| run_set_state(s, k, &run.id, "run-close", false));
    run_set_state(&w.store, &ann, &run.id, "run-close", false).unwrap();
}

#[test]
fn a_workspace_is_one_persons_own() {
    let mut w = world("workspace");
    let (ann, bob, owner) = (w.ann.clone(), w.bob.clone(), w.owner.clone());
    w.refused("save", &[], |s, k| workspace_save(s, k, "memory", "t", "x"));
    let e = workspace_save(&mut w.store, &ann, "memory", "t", "mine").unwrap();
    w.refused("edit", &[&bob, &owner], |s, k| workspace_edit(s, k, &e.id, None, "theirs"));
    for kind in ["workspace-delete", "workspace-restore", "workspace-pin", "workspace-use"] {
        w.refused(kind, &[&bob, &owner], |s, k| workspace_flag(s, k, &e.id, kind, false));
    }
    w.refused("expire", &[], |s, k| workspace_expire(s, k, true));
    workspace_edit(&mut w.store, &ann, &e.id, None, "mine, again").unwrap();

    let hr = key(&w.store, &w.owner, "hana", "person", &["hr"]);
    w.refused("handover", &[&bob, &ann], |s, k| workspace_handover(s, k, "ann", "bob"));
    // Not even HR takes the workspace of somebody who is still here, or takes one for themselves.
    w.refused("handover while here", &[&hr, &owner], |s, k| workspace_handover(s, k, "ann", "bob"));
    w.refused("handover to oneself", &[&hr], |s, k| workspace_handover(s, k, "dan", "hana"));
    workspace_handover(&w.store, &hr, "dan", "bob").unwrap();
}

#[test]
fn caches_seeds_and_build_results_have_their_own_keys() {
    let mut w = world("parts");
    let (bob, owner) = (w.bob.clone(), w.owner.clone());
    w.refused("cache add", &[&bob], |s, k| part_add(s, k, "cache", "edge-1", None));
    let part = part_add(&w.store, &owner, "cache", "edge-1", None).unwrap();
    w.refused("cache remove", &[&bob], |s, k| part_remove(s, k, &part.id));
    part_remove(&w.store, &owner, &part.id).unwrap();

    let other = key(&w.store, &owner, "printer", "machine", &[]);
    w.refused("ci record", &[&bob, &other], |s, k| ci_record(s, k, "c_1", "tests", "pass", None, None));
    let ci = key(&w.store, &owner, "ci-1", "machine", &["door-ci"]);
    ci_record(&w.store, &ci, "c_1", "tests", "pass", None, None).unwrap();
}

#[test]
fn an_ai_actor_writes_only_with_a_live_grant_and_only_its_own() {
    let mut w = world("actors");
    let (ann, bob, owner) = (w.ann.clone(), w.bob.clone(), w.owner.clone());
    let bot = key(&w.store, &owner, "ann", "actor", &[]);
    actor_define(&mut w.store, &owner, "helper", None).unwrap();
    let register = register_of(&w.store).unwrap();
    actor_add(&mut w.store, &register, &ann, &bot.key_id, "helper", None).unwrap();
    playbook_publish(&mut w.store, &ann, "release", None, None, None, None).unwrap();
    let run = run_open(&w.store, &ann, "release", "v1", None).unwrap();
    let piece = piece_open(&w.store, &ann, &run.id, "build", None).unwrap();
    let hers = workspace_save(&mut w.store, &ann, "draft", "t", "by the person").unwrap();

    w.refused("session without a grant", &[&bot], |s, k| session_event(s, k, "start", None, None, None));
    w.refused("memory without a grant", &[&bot], |s, k| workspace_save(s, k, "memory", "t", "x"));
    grant_give(&w.store, &ann, &bot.key_id, 30, None, vec![], None).unwrap();

    let session = session_event(&mut w.store, &bot, "start", None, None, None).unwrap();
    let kept = workspace_save(&mut w.store, &bot, "memory", "t", "by the actor").unwrap();
    piece_check(&mut w.store, &bot, &piece.id, true, None).unwrap();
    w.refused("the yes of an actor", &[&bot], |s, k| piece_judge(s, k, &piece.id, true, None));
    w.refused("a run by an actor", &[&bot], |s, k| run_open(s, k, "release", "v2", None));
    w.refused("a share by an actor", &[&bot], |s, k| share_give(s, k, "bob", "docs", None, None));
    w.refused("the person's own entry", &[&bot], |s, k| workspace_edit(s, k, &hers.id, None, "x"));
    workspace_edit(&mut w.store, &ann, &kept.id, None, "the person corrects it").unwrap();

    w.refused("somebody else's session", &[&bob], |s, k| session_event(s, k, "helper", Some(&session.id), None, None));
    w.refused("ending it", &[&bob], |s, k| session_event(s, k, "end", Some(&session.id), None, None));
    session_event(&mut w.store, &owner, "end", Some(&session.id), None, None).unwrap();
}

/// One record that claims to come from `claimed`, with a signature that is not theirs.
fn forged(store: &Store, claimed: &str) -> (String, Vec<u8>) {
    let payload = BTreeMap::from([("playbook".to_string(), text("release")), ("person".to_string(), text("bob")), ("at".to_string(), Value::Int(now_ms()))]);
    let body = encode_request("playbook-owner-set", &store.id, payload).unwrap();
    let row = encode_ledger_row(&body, &[(claimed.to_string(), vec![7u8; 64])], now_ms()).unwrap();
    (id_of(Domain::Record, &body), row)
}

#[test]
fn clones_made_at_the_same_moment_do_not_meet() {
    let w = world("clones");
    let from = w.dir.join("store");
    std::thread::scope(|s| {
        let all: Vec<_> = (0..8)
            .map(|n| {
                let (from, into) = (from.to_string_lossy().to_string(), w.dir.join(format!("copy-{n}")));
                s.spawn(move || clone_store(&from, &into).map(|c| c.store_id))
            })
            .collect();
        for one in all {
            assert_eq!(one.join().unwrap().unwrap(), w.store.id);
        }
    });
}

#[test]
fn a_sync_takes_no_record_with_a_false_signature() {
    let mut w = world("sync");
    let (ann, owner) = (w.ann.clone(), w.owner.clone());
    playbook_publish(&mut w.store, &ann, "release", None, None, None, None).unwrap();
    let from = w.dir.join("store");
    let [near, far] = ["near", "far"].map(|n| w.dir.join(n));
    for copy in [&near, &far] {
        clone_store(&from.to_string_lossy(), copy).unwrap();
    }
    let (addr, _server) = start_server_background(&from, "127.0.0.1", 0).unwrap();
    remote_add(&far, "web", &format!("http://{addr}"), None).unwrap();

    // What is well signed arrives, also from a person who was registered after the copy was made.
    let gil = key(&w.store, &owner, "gil", "person", &[]);
    run_open(&w.store, &gil, "release", "v1", None).unwrap();
    for (copy, remote) in [(&near, "origin"), (&far, "web")] {
        assert!(sync_from_remote(copy, Some(remote), None).unwrap().rows_pulled >= 2);
        assert_eq!(load_runs_state(&Store::open(copy, true).unwrap()).unwrap().runs.len(), 1);
    }

    // A record that names Ann and that she never signed is not taken, and nothing after it is.
    let (id, row) = forged(&w.store, &ann.key_id);
    w.store.records.append(PLAYBOOKS_LOG, &id, &row).unwrap();
    workspace_save(&mut w.store, &ann, "memory", "t", "comes after").unwrap();
    for (copy, remote) in [(&near, "origin"), (&far, "web")] {
        let before = Store::open(copy, true).unwrap().records.head("workspace").unwrap().seq;
        let err = sync_from_remote(copy, Some(remote), Some(&owner)).expect_err("a forged record was taken");
        assert_eq!(err.code, ErrorCode::BadSignature, "{}", err.message);
        let now = Store::open(copy, true).unwrap();
        assert_eq!(load_playbooks_state(&now).unwrap().playbooks["release"].owner.as_deref(), Some(ann.key_id.as_str()));
        assert_eq!(now.records.head("workspace").unwrap().seq, before, "a refused sync leaves the copy as it was");
        assert_eq!(now.records.head("sync").unwrap().seq, 0);
    }
}

/// A request to join waits in the store under a key that the register does not know yet.
#[test]
fn a_sync_takes_a_request_to_join_and_not_a_false_one() {
    let mut w = world("joining");
    let owner = w.owner.clone();
    let [good, bad] = ["good", "bad"].map(|n| w.dir.join(n));
    for copy in [&good, &bad] {
        clone_store(&w.dir.join("store").to_string_lossy(), copy).unwrap();
    }
    let (_, token) = invite_create(&mut w.store, &owner, Parts::default(), 60 * 60 * 1000, None).unwrap();
    let request = join_request(&decode_token(&token).unwrap(), &KeySigner::generate(), now_ms()).unwrap();
    join_ask(&w.store, &request).unwrap();
    sync_from_remote(&good, None, None).unwrap();
    assert_eq!(invites(&Store::open(&good, true).unwrap(), now_ms()).unwrap()[0].state, "asked");

    // The same request with the signature of the invite broken.
    let row = w.store.records.range("invites", 0, 10).unwrap().pop().unwrap();
    let ev = orchard_core::ledger::decode_ledger_row(&row).unwrap();
    let mut sigs = ev.sigs.clone();
    sigs[1].1[0] ^= 1;
    w.store.records.append("invites", &row.key, &encode_ledger_row(&ev.body, &sigs, ev.time).unwrap()).unwrap();
    assert_eq!(sync_from_remote(&bad, None, None).err().unwrap().code, ErrorCode::BadSignature);

    // A push into a folder is a sync there: refused as well, and it leaves nothing behind.
    remote_add(&w.dir.join("store"), "bad", &bad.to_string_lossy(), None).unwrap();
    assert_eq!(push_to_remote(&w.dir.join("store"), Some("bad")).err().unwrap().code, ErrorCode::BadSignature);
    assert!(load_remotes(&bad).unwrap().iter().all(|r| r.name == "origin"));
}

#[test]
fn a_sync_writes_no_record_for_a_key_that_is_out() {
    let w = world("syncnote");
    let copy = w.dir.join("copy");
    clone_store(&w.dir.join("store").to_string_lossy(), &copy).unwrap();
    for (who, k) in w.out.iter().filter(|(who, _)| *who != "switched off") {
        sync_from_remote(&copy, None, Some(k)).unwrap();
        assert_eq!(Store::open(&copy, true).unwrap().records.head("sync").unwrap().seq, 0, "{who}");
    }
    sync_from_remote(&copy, None, Some(&w.owner)).unwrap();
    assert_eq!(Store::open(&copy, true).unwrap().records.head("sync").unwrap().seq, 1);
}
