//! A share opens a closed file to the one it names, and never more than its giver reaches.
//! An early build said "Shared" and left the file closed.

use std::collections::BTreeMap;
use std::path::PathBuf;

use orchard_core::enc::Value;
use orchard_core::errors::ErrorCode;
use orchard_core::hash::{id_to_bytes, Domain};
use orchard_core::keys::KeySigner;
use orchard_core::ledger::{append_ledger, now_ms};
use orchard_core::registry::append_key_event;
use orchard_core::store::Store;
use orchard_governance::actors::{actor_add, actor_define, grant_check};
use orchard_governance::gate::read_gate;
use orchard_governance::people::{builder_add, builder_set_off};
use orchard_governance::register_of;
use orchard_governance::rights::{access_check, access_set, restricted_add};
use orchard_governance::shares::{share_end, share_give, share_give_as, share_pass, NewShare};

const HOUR: i64 = 3_600_000;

struct Firm {
    dir: PathBuf,
    store: Store,
    owner: KeySigner,
}

impl Drop for Firm {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn text(t: &str) -> Value {
    Value::Text(t.to_string())
}

fn firm(tag: &str) -> Firm {
    let dir = std::env::temp_dir().join(format!("orchard-shared-{tag}-{}-{}", std::process::id(), now_ms()));
    let owner = KeySigner::generate();
    let store = Store::init(&dir, tag, "internal", &owner.public_key, now_ms()).unwrap();
    Firm { dir, store, owner }
}

impl Firm {
    fn key(&self, name: &str, kind: &str, person: &str) -> KeySigner {
        let k = KeySigner::generate();
        let body = BTreeMap::from([
            ("key".to_string(), Value::Bytes(k.public_key.to_vec())),
            ("name".to_string(), text(name)),
            ("kind".to_string(), text(kind)),
            ("person".to_string(), text(person)),
            ("roles".to_string(), Value::List(vec![])),
            ("rights".to_string(), Value::List(vec![])),
        ]);
        append_key_event(&self.store.records, &self.store.id, &self.owner, "add", body, now_ms()).unwrap();
        k
    }

    fn person(&mut self, name: &str) -> KeySigner {
        let k = self.key(name, "person", name);
        let register = register_of(&self.store).unwrap();
        builder_add(&mut self.store, &register, &self.owner, &k.key_id, None, None, None, None, None).unwrap();
        k
    }

    fn right(&mut self, whom: &str, folder: &str, mode: &str) {
        let register = register_of(&self.store).unwrap();
        access_set(&mut self.store, &register, &[&self.owner], "person", Some(whom), Some(folder), mode, "for the test").unwrap();
    }

    fn close(&mut self, by: &KeySigner, folder: &str) {
        restricted_add(&mut self.store, by, "folder", folder, "for the test").unwrap();
    }

    fn reads(&self, who: &str, path: &str) -> bool {
        access_check(&self.store, &register_of(&self.store).unwrap(), who, Some(path)).unwrap().read
    }
}

#[test]
fn a_share_opens_a_closed_file_to_the_one_it_names_until_it_ends() {
    let mut f = firm("opens");
    let (ann, _bob) = (f.person("ann"), f.person("bob"));
    f.close(&f.owner.clone(), "people");
    assert!(!f.reads("ann", "people/pay.csv") && !f.reads("bob", "people/pay.csv"));
    let given = share_give(&mut f.store, &f.owner, "ann", "people/pay.csv", None, None).unwrap();
    assert!(f.reads("ann", "people/pay.csv"));
    // The gate that every read goes through says the same.
    assert!(read_gate(&f.store, Some(&ann)).unwrap().may("people/pay.csv"));
    for (who, path) in [("ann", "people/more.csv"), ("ann", "people"), ("bob", "people/pay.csv")] {
        assert!(!f.reads(who, path), "{who} {path}");
    }
    share_end(&mut f.store, &f.owner, &given.id, None).unwrap();
    assert!(!f.reads("ann", "people/pay.csv"));

    let soon = now_ms() + 400;
    share_give(&mut f.store, &f.owner, "ann", "people", Some(soon), None).unwrap();
    assert!(f.reads("ann", "people/more.csv") || now_ms() >= soon);
    while now_ms() <= soon {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert!(!f.reads("ann", "people/more.csv"), "a share is over at its end date");
}

#[test]
fn a_share_is_never_wider_than_its_giver() {
    let mut f = firm("wide");
    let (ann, bob) = (f.person("ann"), f.person("bob"));
    f.right("ann", "sales", "read");
    // By her right she reaches sales, and nothing else.
    share_give(&mut f.store, &ann, "bob", "sales/offers.md", None, None).unwrap();
    assert!(f.reads("bob", "sales/offers.md") && !f.reads("bob", "sales/other.md"));
    let refused = |r: Result<_, orchard_core::errors::OrchardError>, code: ErrorCode, says: &str| {
        let e = r.map(|_: orchard_governance::shares::ShareRecord| ()).unwrap_err();
        assert!(e.code == code && e.message.contains(says), "{}", e.message);
    };
    refused(share_give(&mut f.store, &ann, "bob", "docs/plan.md", None, None), ErrorCode::NotAllowed, "never wider");
    refused(share_give(&mut f.store, &ann, "bob", "", None, None), ErrorCode::Usage, "required");
    refused(share_give(&mut f.store, &ann, "ann", "sales", None, None), ErrorCode::Usage, "not to yourself");
    refused(share_give(&mut f.store, &ann, "nobody", "sales", None, None), ErrorCode::NotAllowed, "no person");
    refused(share_give(&mut f.store, &ann, "bob", "sales", Some(now_ms() - HOUR), None), ErrorCode::Usage, "future");
    // What bob holds by a share he does not share by himself.
    refused(share_give(&mut f.store, &bob, "ann", "sales/offers.md", None, None), ErrorCode::NotAllowed, "never wider");
    // Somebody else closed it: her right does not open it, so her share does not either.
    f.close(&f.owner.clone(), "sales");
    assert!(!f.reads("bob", "sales/offers.md"));
    refused(share_give(&mut f.store, &ann, "bob", "sales", None, None), ErrorCode::NotAllowed, "never wider");
}

#[test]
fn a_record_that_was_written_past_the_checks_opens_nothing_more() {
    let mut f = firm("forged");
    let (ann, _bob) = (f.person("ann"), f.person("bob"));
    f.right("ann", "sales", "read");
    f.close(&f.owner.clone(), "people");
    let body = BTreeMap::from([("to".to_string(), text("bob")), ("point".to_string(), text("people")), ("pass".to_string(), Value::Bool(true))]);
    append_ledger(&f.store, "shares", "share-give", body, &[&ann], now_ms()).unwrap();
    assert!(!f.reads("bob", "people/pay.csv"));
    let own = BTreeMap::from([("to".to_string(), text("ann")), ("point".to_string(), text("people"))]);
    append_ledger(&f.store, "shares", "share-give", own, &[&ann], now_ms()).unwrap();
    assert!(!f.reads("ann", "people/pay.csv"));
}

#[test]
fn a_share_ends_with_the_right_and_with_the_key_of_its_giver() {
    let mut f = firm("ends");
    let (ann, _bob) = (f.person("ann"), f.person("bob"));
    f.right("ann", "sales", "read");
    share_give(&mut f.store, &ann, "bob", "sales", None, None).unwrap();
    assert!(f.reads("bob", "sales/offers.md"));
    f.right("ann", "sales", "none");
    assert!(!f.reads("bob", "sales/offers.md"), "she lost her right");
    f.right("ann", "sales", "read");
    assert!(f.reads("bob", "sales/offers.md"));
    builder_set_off(&mut f.store, &f.owner, "ann", true, Some("left the company")).unwrap();
    assert!(!f.reads("bob", "sales/offers.md"), "she was switched off");
}

#[test]
fn a_share_is_passed_on_only_when_its_giver_allowed_it() {
    let mut f = firm("pass");
    let (ann, bob, _eve) = (f.person("ann"), f.person("bob"), f.person("eve"));
    f.close(&f.owner.clone(), "people");
    let owner = f.owner.clone();
    let kept = share_give(&mut f.store, &owner, "ann", "people", None, None).unwrap();
    let e = share_pass(&mut f.store, &ann, &kept.id, "bob", "people/pay.csv", None).unwrap_err();
    assert!(e.message.contains("--pass"), "{}", e.message);
    let given = share_give_as(&mut f.store, &owner, &NewShare { to: "ann", point: "people", until: None, pass: true, reason: None }).unwrap();
    let e = share_pass(&mut f.store, &ann, &given.id, "bob", "docs", None).unwrap_err();
    assert!(e.message.contains("not in this share"), "{}", e.message);
    let one = share_pass(&mut f.store, &ann, &given.id, "bob", "people/pay.csv", None).unwrap();
    assert!(f.reads("bob", "people/pay.csv") && !f.reads("bob", "people/more.csv"));
    share_pass(&mut f.store, &bob, &one.id, "eve", "people/pay.csv", None).unwrap();
    assert!(f.reads("eve", "people/pay.csv"));
    // With the first share all that came from it is over.
    share_end(&mut f.store, &owner, &given.id, None).unwrap();
    assert!(!f.reads("bob", "people/pay.csv") && !f.reads("eve", "people/pay.csv"));
    assert!(f.reads("ann", "people/pay.csv"), "she has the other one still");
}

#[test]
fn an_ai_actor_gets_nothing_by_a_share_to_its_builder() {
    let mut f = firm("actor");
    let ann = f.person("ann");
    let bot = f.key("ann-bot", "actor", "ann");
    actor_define(&mut f.store, &f.owner, "helper", None).unwrap();
    let register = register_of(&f.store).unwrap();
    actor_add(&mut f.store, &register, &ann, &bot.key_id, "helper", None).unwrap();
    f.close(&f.owner.clone(), "people");
    share_give(&mut f.store, &f.owner, "ann", "people", None, None).unwrap();
    assert!(f.reads("ann", "people/pay.csv"));
    let register = register_of(&f.store).unwrap();
    assert!(!grant_check(&f.store, &register, &bot.key_id, "people/pay.csv").unwrap().allowed);
    assert!(!read_gate(&f.store, Some(&bot)).is_ok_and(|g| g.may("people/pay.csv")));
}

#[test]
fn a_revoked_key_reads_nothing_by_a_share() {
    let mut f = firm("revoked");
    let ann = f.person("ann");
    f.close(&f.owner.clone(), "people");
    share_give(&mut f.store, &f.owner, "ann", "people", None, None).unwrap();
    assert!(f.reads("ann", "people/pay.csv"));
    let gone = BTreeMap::from([("id".to_string(), Value::Bytes(id_to_bytes(&ann.key_id, Some(Domain::Key)).unwrap()))]);
    append_key_event(&f.store.records, &f.store.id, &f.owner, "revoke", gone, now_ms()).unwrap();
    assert!(!f.reads("ann", "people/pay.csv"));
}
