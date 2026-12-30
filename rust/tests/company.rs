//! One company, its own setup: the setup file, the company login, joining and leaving, the
//! rule book, and who may write what. Each part is also tried the wrong way. The JavaScript
//! version has the same tests in test/door/company.test.mjs.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use orchard_core::enc::Value;
use orchard_core::errors::ErrorCode;
use orchard_core::keys::KeySigner;
use orchard_core::ledger::now_ms;
use orchard_core::registry::append_key_event;
use orchard_core::rulebook::{is_guarded, load_checked_rules, set_rules};
use orchard_core::store::Store;
use orchard_governance::invite::{decode_token, invite_approve, invite_create, join_ask, join_request, offboard, CardWords};
use orchard_governance::people::load_people_state;
use orchard_governance::register_of;
use orchard_governance::rights::access_set;
use orchard_net::auth::{company_login, JwksKeySet, Login};
use orchard_net::company::{read_setup, setup, show};
use orchard_vcs::work::read_folder;
use serde_json::{json, Value as Json};

struct Company {
    dir: PathBuf,
    work: PathBuf,
    store: Store,
    owner: KeySigner,
}

impl Drop for Company {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn company(tag: &str, class: &str) -> Company {
    let dir = std::env::temp_dir().join(format!("orchard-co-{tag}-{}-{}", std::process::id(), now_ms()));
    let work = dir.join("work");
    fs::create_dir_all(&work).unwrap();
    let owner = KeySigner::generate();
    Store::init(&dir.join("store"), tag, class, &owner.public_key, now_ms()).unwrap();
    let store = Store::open(&dir.join("store"), false).unwrap();
    // The owner is trusted, so that the owner's changes land at once.
    let register = register_of(&store).unwrap();
    let me = Value::Text(register.person_of(&owner.key_id).unwrap().to_string());
    let rules = BTreeMap::from([("trusted".to_string(), Value::List(vec![me]))]);
    set_rules(&store.records, &store.id, &register, &owner, rules, 1000).unwrap();
    Company { dir, work, store, owner }
}

impl Company {
    fn person(&self, name: &str, roles: &[&str]) -> KeySigner {
        let k = KeySigner::generate();
        let text = |t: &str| Value::Text(t.to_string());
        let body = BTreeMap::from([
            ("key".to_string(), Value::Bytes(k.public_key.to_vec())),
            ("name".to_string(), text(name)),
            ("kind".to_string(), text("person")),
            ("person".to_string(), text(name)),
            ("roles".to_string(), Value::List(roles.iter().map(|r| text(r)).collect())),
            ("rights".to_string(), Value::List(vec![])),
        ]);
        append_key_event(&self.store.records, &self.store.id, &self.owner, "add", body, now_ms()).unwrap();
        k
    }

    fn file(&self, rel: &str, text: &str) {
        let at = self.work.join(rel);
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        fs::write(at, text).unwrap();
    }

    /// `Waits`: the change is offered, and nothing is on the line before others voted.
    fn read(&mut self, who: &KeySigner, line: &str) -> Result<(), ErrorCode> {
        let r = read_folder(&mut self.store, &self.work, line, "a change of the test", who, now_ms()).map_err(|e| e.code)?;
        if r.state == "held" { Err(ErrorCode::Waits) } else { Ok(()) }
    }

    fn rules(&self, changes: &[(&str, Value)]) -> Result<BTreeMap<String, Value>, ErrorCode> {
        let changes = changes.iter().map(|(k, v)| ((*k).to_string(), v.clone())).collect();
        set_rules(&self.store.records, &self.store.id, &register_of(&self.store).unwrap(), &self.owner, changes, now_ms()).map_err(|e| e.code)
    }

    fn setup(&mut self, who: &KeySigner, file: &Json, yes: bool) -> Result<Json, ErrorCode> {
        let at = self.dir.join("setup.json");
        fs::write(&at, file.as_str().map_or_else(|| file.to_string(), ToString::to_string)).unwrap();
        read_setup(&at).and_then(|want| setup(&mut self.store, who, &want, yes, None)).map_err(|e| e.code)
    }
}

fn texts(list: &[&str]) -> Value {
    Value::List(list.iter().map(|t| Value::Text((*t).to_string())).collect())
}

fn sample() -> Json {
    json!({
        "company": 1,
        "rules": { "votes.required": 3, "lines.guarded": ["release/*", "main"] },
        "login": { "issuer": "https://login.example.test", "audience": "orchard" },
        "teams": ["backend", "legal"],
        "models": [{ "name": "local-llm", "kind": "inside", "address": "http://127.0.0.1:8080/ask" }],
        "restricted": [{ "kind": "folder", "path": "salaries" }]
    })
}

#[test]
fn setup_shows_first_and_changes_only_when_told() {
    let mut c = company("setup", "code");
    let owner = c.owner.clone();
    let plan = c.setup(&owner, &sample(), false).unwrap();
    assert_eq!((&plan["applied"], &plan["changes"]), (&json!(false), &json!(7)));
    let waits: Vec<&Json> = plan["steps"].as_array().unwrap().iter().filter(|s| s["waits"] == true).map(|s| &s["name"]).collect();
    assert_eq!(waits, [&json!("folder salaries")]);
    assert_eq!(show(&c.store, &owner).unwrap()["teams"], json!([]));

    assert_eq!(c.setup(&owner, &sample(), true).unwrap()["applied"], true);
    c.file("salaries/a.txt", "pay\n");
    c.file("src/a.js", "export const a = 1;\n");
    c.read(&owner, "side").unwrap();
    assert_eq!(c.setup(&owner, &sample(), true).unwrap()["changes"], 1);
    assert_eq!(c.setup(&owner, &sample(), true).unwrap()["changes"], 0);

    let mut want = sample();
    want["rules"]["lines.guarded"] = json!(["main", "release/*"]);
    want["rules"]["trusted"] = json!([register_of(&c.store).unwrap().person_of(&owner.key_id).unwrap()]);
    let shown = show(&c.store, &owner).unwrap();
    assert_eq!(shown, want);
    assert_eq!(c.setup(&owner, &shown, true).unwrap()["changes"], 0);
}

#[test]
fn setup_with_a_wrong_file_or_person_changes_nothing() {
    let mut c = company("wrong", "code");
    let owner = c.owner.clone();
    let (ann, bob) = (c.person("ann", &["admin"]), c.person("bob", &[]));
    for bad in [
        json!("{ half"),
        json!([]),
        json!({ "teams": ["backend"] }),
        json!({ "company": 2, "teams": ["backend"] }),
        json!({ "company": 1, "teams": ["backend"], "tems": [] }),
        json!({ "company": 1, "teams": ["backend"], "rules": { "nope": 1 } }),
        json!({ "company": 1, "teams": ["backend"], "rules": { "votes.required": 0 } }),
        json!({ "company": 1, "teams": ["backend"], "rules": { "votes.required": 1.5 } }),
        json!({ "company": 1, "teams": ["backend"], "rules": { "store.class": "notes" } }),
        json!({ "company": 1, "teams": ["backend"], "login": { "issuer": "with space" } }),
        json!({ "company": 1, "teams": ["backend"], "login": { "secret": "x" } }),
        json!({ "company": 1, "teams": ["backend", "backend"] }),
        json!({ "company": 1, "teams": ["Not A Word"] }),
        json!({ "company": 1, "teams": ["backend"], "models": [{ "name": "m", "kind": "inside", "address": "https://user:pass@host/x" }] }),
        json!({ "company": 1, "teams": ["backend"], "models": [{ "name": "m", "kind": "near", "address": "http://127.0.0.1/x" }] }),
        json!({ "company": 1, "teams": ["backend"], "restricted": [{ "kind": "folder", "path": "../up" }] }),
    ] {
        assert_eq!(c.setup(&owner, &bad, true).unwrap_err(), ErrorCode::Usage, "{bad}");
    }
    let good = json!({ "company": 1, "teams": ["backend"] });
    for who in [&ann, &bob, &KeySigner::generate()] {
        assert_eq!(c.setup(who, &good, true).unwrap_err(), ErrorCode::NotAllowed);
    }
    assert_eq!(show(&c.store, &bob).unwrap_err().code, ErrorCode::NotAllowed);
    assert_eq!(show(&c.store, &ann).unwrap()["teams"], json!([]));

    let mut inside = company("inside", "internal");
    let owner = inside.owner.clone();
    let outside = json!({ "company": 1, "teams": ["backend"], "models": [{ "name": "m", "kind": "outside", "address": "https://api.example.test/x" }] });
    assert_eq!(inside.setup(&owner, &outside, true).unwrap_err(), ErrorCode::StaysInside);
    assert_eq!(show(&inside.store, &owner).unwrap()["teams"], json!([]));
}

#[test]
fn rs256_takes_each_good_size_and_nothing_else() {
    let doc: Json = serde_json::from_str(include_str!("fixtures/rs256.json")).unwrap();
    let dir = std::env::temp_dir().join(format!("orchard-rs256-{}", now_ms()));
    fs::create_dir_all(&dir).unwrap();
    let (keys, refused) = (dir.join("jwks.json"), dir.join("deny.txt"));
    fs::write(&keys, doc["jwks"].to_string()).unwrap();
    // (A list that is named has to be there: an empty one, as nobody is refused yet.)
    fs::write(&refused, "").unwrap();
    assert_eq!(JwksKeySet::load_file(&keys).unwrap().len(), 6, "the key of 1024 bits is left out");
    let login = || company_login("https://login.example.test", "orchard", Some(keys.clone()), Some(refused.clone())).unwrap().unwrap();
    let door = login();
    let now = 1_800_000_000;
    let token = |name: &str| doc["tokens"][name].as_str().unwrap().to_string();
    for good in ["r2048", "r2056", "r2112", "r3072", "r4096", "e3"] {
        assert_eq!(door.check(&token(good), now).unwrap().sub, "ann@idp", "{good}");
        let parts: Vec<String> = token(good).split('.').map(ToString::to_string).collect();
        let sig = URL_SAFE_NO_PAD.decode(&parts[2]).unwrap();
        let with = |s: &[u8]| format!("{}.{}.{}", parts[0], parts[1], URL_SAFE_NO_PAD.encode(s));
        for i in [0, sig.len() / 2, sig.len() - 1] {
            let mut bent = sig.clone();
            bent[i] ^= 1;
            assert!(door.check(&with(&bent), now).is_err());
        }
        let longer = [&[0u8][..], &sig].concat();
        for wrong in [vec![], sig[1..].to_vec(), longer, vec![0; sig.len()], vec![0xff; sig.len()]] {
            assert!(door.check(&with(&wrong), now).is_err());
        }
        let claims = URL_SAFE_NO_PAD.encode(br#"{"iss":"https://login.example.test","aud":"orchard","sub":"boss","exp":4102444800}"#);
        assert!(door.check(&format!("{}.{claims}.{}", parts[0], parts[2]), now).is_err());
        for alg in ["none", "EdDSA", "HS256", "rs256"] {
            let head = URL_SAFE_NO_PAD.encode(json!({ "alg": alg, "kid": good }).to_string());
            assert!(door.check(&format!("{head}.{}.{}", parts[1], parts[2]), now).is_err());
        }
    }
    for bad in ["weak", "sha1", "pss"] {
        assert!(door.check(&token(bad), now).is_err(), "{bad}");
    }
    assert!(door.check(&token("r2048"), 4_102_444_800 + 31).is_err());

    let claims = door.check(&token("r2048"), now).unwrap();
    assert_eq!(door.missing_scope(&claims, "POST", "/join"), None);
    assert_eq!(door.missing_scope(&claims, "GET", "/content/x"), Some("orchard:read"));
    assert_eq!(door.missing_scope(&claims, "POST", "/refs"), Some("orchard:write"));

    fs::write(&refused, "sub:ann@idp\n").unwrap();
    assert!(login().check(&token("r2048"), now).is_err());
    fs::write(&refused, r#"{"revoked":["sub:ann@idp"]}"#).unwrap();
    assert!(login().check(&token("r2048"), now).is_err());

    let half = |i: &str, a: &str, k: Option<PathBuf>| company_login(i, a, k, None).err().map(|e| e.code);
    assert!(matches!(company_login("", "", None, None), Ok(None)));
    assert_eq!(half("https://x", "", Some(keys.clone())), Some(ErrorCode::Usage));
    assert_eq!(half("", "", Some(keys.clone())), Some(ErrorCode::Usage));
    assert_eq!(half("https://x", "orchard", None), Some(ErrorCode::Usage));
    assert_eq!(half("https://x", "orchard", Some(dir.join("none"))), Some(ErrorCode::Usage));
    assert!(matches!(door, Login::Company { .. }));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_rule_book_remembers_checks_and_guards() {
    let mut c = company("rules", "code");
    c.rules(&[("reason.min_chars", Value::Int(12))]).unwrap();
    let rules = c.rules(&[("lines.guarded", texts(&["main", "Release/*"]))]).unwrap();
    assert_eq!(rules["reason.min_chars"], Value::Int(12));
    let now = load_checked_rules(&c.store.records, &c.store.id, &register_of(&c.store).unwrap()).unwrap();
    assert_eq!(now["reason.min_chars"], Value::Int(12), "what an earlier version set still stands");
    for (line, guarded) in [("main", true), ("MAIN", true), ("release/1.2", true), ("release", false), ("releases/1", false), ("side", false)] {
        assert_eq!(is_guarded(&now, line), guarded, "{line}");
    }
    for (name, v) in [
        ("votes.required", Value::Int(0)),
        ("votes.required", Value::Text("2".into())),
        ("lines.guarded", texts(&["main", "main"])),
        ("paths.deny", texts(&["/etc"])),
        ("secrets.mode", Value::Text("off".into())),
        ("nope", Value::Int(1)),
    ] {
        assert_eq!(c.rules(&[(name, v)]).unwrap_err(), ErrorCode::Usage, "{name}");
    }

    c.rules(&[("code.require_review", Value::Bool(true))]).unwrap();
    let owner = c.owner.clone();
    c.file("a.txt", "one\n");
    assert_eq!(c.read(&owner, "release/1.2").unwrap_err(), ErrorCode::Waits);
    c.read(&owner, "side").unwrap();
}

#[test]
fn a_change_is_written_only_where_rules_and_rights_allow() {
    let mut c = company("write", "code");
    let owner = c.owner.clone();
    let bob = c.person("bob", &[]);
    c.file("src/a.txt", "one\n");
    c.read(&bob, "work").unwrap();

    c.rules(&[("paths.deny", texts(&["secrets"]))]).unwrap();
    c.file("Secrets/x.txt", "no\n");
    assert_eq!(c.read(&owner, "work").unwrap_err(), ErrorCode::NotAllowed);
    fs::remove_dir_all(c.work.join("Secrets")).unwrap();

    c.rules(&[("limits.file_bytes", Value::Int(10))]).unwrap();
    c.file("src/b.txt", "more than ten bytes\n");
    assert_eq!(c.read(&owner, "work").unwrap_err(), ErrorCode::TooBig);
    c.rules(&[("limits.file_bytes", Value::Int(1000))]).unwrap();
    c.read(&owner, "work").unwrap();

    let register = register_of(&c.store).unwrap();
    access_set(&mut c.store, &register, &[&owner], "person", Some("bob"), Some("docs"), "write", "bob writes the docs").unwrap();
    let nobody = access_set(&mut c.store, &register, &[&owner], "person", Some("bobb"), Some("docs"), "write", "a slip of the pen");
    assert_eq!(nobody.map(|_| ()).unwrap_err().code, ErrorCode::Unknown);
    c.file("src/b.txt", "changed\n");
    assert_eq!(c.read(&bob, "work").unwrap_err(), ErrorCode::NotAllowed);
    c.file("src/b.txt", "more than ten bytes\n");
    c.file("docs/b.txt", "changed\n");
    c.read(&bob, "work").unwrap();
    fs::remove_file(c.work.join("src/a.txt")).unwrap();
    assert_eq!(c.read(&bob, "work").unwrap_err(), ErrorCode::NotAllowed, "taking a file away is writing too");
}

#[test]
fn one_invite_lets_in_one_person_and_a_leaver_loses_everything() {
    let mut c = company("people", "code");
    let owner = c.owner.clone();
    let (ann, eve, mal) = (c.person("ann", &["admin"]), KeySigner::generate(), KeySigner::generate());
    let hour = 3_600_000;
    let card = CardWords { name: None, email: None, handle: None };
    let code = |r: Result<(), orchard_core::errors::OrchardError>| r.map_err(|e| e.code);
    assert_eq!(invite_create(&mut c.store, &eve, Default::default(), hour, None).map(|_| ()).unwrap_err().code, ErrorCode::NotAllowed);
    let (invite, text) = invite_create(&mut c.store, &ann, Default::default(), hour, None).unwrap();
    assert_eq!(code(invite_approve(&mut c.store, &[&owner], &invite.invite, &card, None).map(|_| ())), Err(ErrorCode::Waits));
    let token = decode_token(&text).unwrap();
    join_ask(&c.store, &join_request(&token, &eve, now_ms()).unwrap()).unwrap();
    assert!(join_ask(&c.store, &join_request(&token, &mal, now_ms()).unwrap()).is_err(), "a second key for the same invite");
    assert_eq!(code(invite_approve(&mut c.store, &[&ann], &invite.invite, &card, None).map(|_| ())), Err(ErrorCode::NotAllowed));
    invite_approve(&mut c.store, &[&owner], &invite.invite, &card, None).unwrap();
    assert!(invite_approve(&mut c.store, &[&owner], &invite.invite, &card, None).is_err());

    let person = register_of(&c.store).unwrap().person_of(&eve.key_id).unwrap().to_string();
    c.file("a.txt", "one\n");
    c.read(&eve, "work").unwrap();
    assert_eq!(offboard(&mut c.store, &[&eve], "ann", "out with them").map(|_| ()).unwrap_err().code, ErrorCode::NotAllowed);
    let gone = offboard(&mut c.store, &[&owner], &person, "left the company").unwrap();
    assert_eq!((gone.off, gone.keys.len(), gone.left.len()), (true, 1, 0));
    assert!(load_people_state(&c.store).unwrap().builders[&person].off);
    c.file("a.txt", "two\n");
    assert_eq!(c.read(&eve, "work").unwrap_err(), ErrorCode::NotAllowed);
    assert!(Path::new(&c.dir).exists());
}
