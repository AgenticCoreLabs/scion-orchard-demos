//! Every setting of the rule book does what it says. Each test changes one setting and looks
//! at what the program does then.
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use orchard_core::enc::Value;
use orchard_core::errors::ErrorCode;
use orchard_core::keys::KeySigner;
use orchard_core::ledger::now_ms;
use orchard_core::registry::append_key_event;
use orchard_core::rulebook::set_rules;
use orchard_core::secrets::secret_fingerprint;
use orchard_core::store::Store;
use orchard_governance::actors::{actor_add, actor_define, grant_give};
use orchard_governance::assets::{asset_lock, asset_unlock};
use orchard_governance::cycles::{open_reviews, trust_of};
use orchard_governance::people::{builder_add, builder_set_off, load_people_state, team_add, team_member};
use orchard_governance::publish::{approve, public_now, release, NewRelease};
use orchard_governance::register::{pool_of, register_add_folder, register_review, register_reviewer_set, RegisterEntry};
use orchard_governance::register_of;
use orchard_governance::shares::{load_shares, share_confirm, share_give};
use orchard_graph::build::ensure_graph;
use orchard_net::ci::{ci_export_for_key, outbound_log};
use orchard_vcs::backup::{backup_store, restore_store};
use orchard_vcs::door::{head_of, propose, review, tick, undo, vote, withdraw};
use orchard_vcs::offer::{offer_line, proposal_list, proposal_show, revert_change};
use orchard_vcs::proposals::{Offer, Packet};
use orchard_vcs::offers::{more_tries, sign_decide, sign_tries};
use orchard_vcs::reviews::review_of;
use orchard_vcs::work::{checkout_folder, read_folder, ReadResult};
use orchard_work::items::{item_ask, item_give};

const DAY: i64 = 86_400_000;

struct World {
    dir: PathBuf,
    store: Store,
    owner: KeySigner,
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn text(t: &str) -> Value {
    Value::Text(t.to_string())
}

fn texts(list: &[&str]) -> Value {
    Value::List(list.iter().map(|t| text(t)).collect())
}

fn world(tag: &str, class: &str) -> World {
    let dir = std::env::temp_dir().join(format!("orchard-rules-{tag}-{}-{}", std::process::id(), now_ms()));
    fs::create_dir_all(dir.join("w")).unwrap();
    let owner = KeySigner::generate();
    Store::init(&dir.join("store"), tag, class, &owner.public_key, now_ms() - 400 * DAY).unwrap();
    let store = Store::open(&dir.join("store"), false).unwrap();
    World { dir, store, owner }
}

impl World {
    fn person(&self, name: &str, rights: &[&str]) -> KeySigner {
        self.key(name, "person", rights, now_ms() - 300 * DAY)
    }

    fn key(&self, person: &str, kind: &str, rights: &[&str], at: i64) -> KeySigner {
        let k = KeySigner::generate();
        let body = BTreeMap::from([
            ("key".to_string(), Value::Bytes(k.public_key.to_vec())),
            ("name".to_string(), text(person)),
            ("kind".to_string(), text(kind)),
            ("person".to_string(), text(person)),
            ("roles".to_string(), texts(&[])),
            ("rights".to_string(), texts(rights)),
        ]);
        append_key_event(&self.store.records, &self.store.id, &self.owner, "add", body, at).unwrap();
        k
    }

    fn me(&self) -> String {
        register_of(&self.store).unwrap().person_of(&self.owner.key_id).unwrap().to_string()
    }

    fn rule(&self, name: &str, v: Value) {
        self.try_rule(name, v).unwrap();
    }

    fn try_rule(&self, name: &str, v: Value) -> Result<(), ErrorCode> {
        self.rule_at(name, v, now_ms())
    }

    fn rule_at(&self, name: &str, v: Value, at: i64) -> Result<(), ErrorCode> {
        let r = register_of(&self.store).unwrap();
        set_rules(&self.store.records, &self.store.id, &r, &self.owner, BTreeMap::from([(name.to_string(), v)]), at).map(|_| ()).map_err(|e| e.code)
    }

    fn put(&self, folder: &str, rel: &str, bytes: &str) {
        let at = self.dir.join(folder).join(rel);
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        fs::write(at, bytes).unwrap();
    }

    fn get(&self, folder: &str, rel: &str) -> Option<String> {
        fs::read_to_string(self.dir.join(folder).join(rel)).ok()
    }

    fn read(&mut self, who: &KeySigner, folder: &str, line: &str, at: i64) -> Result<ReadResult, ErrorCode> {
        read_folder(&mut self.store, &self.dir.join(folder), line, "a change of the test", who, at).map_err(|e| e.code)
    }

    fn out(&self, folder: &str) {
        checkout_folder(&self.store, &self.dir.join(folder), "main", true).unwrap();
    }

    fn builder(&mut self, k: &KeySigner, team: Option<&str>, manager: Option<&str>) {
        let r = register_of(&self.store).unwrap();
        builder_add(&mut self.store, &r, &self.owner, &k.key_id, None, None, None, None, manager).unwrap();
        if let Some(t) = team {
            if !load_people_state(&self.store).unwrap().teams.contains_key(t) {
                team_add(&self.store, &self.owner, t).unwrap();
            }
            team_member(&self.store, &self.owner, r.person_of(&k.key_id).unwrap(), t, "in").unwrap();
        }
    }
}

#[test]
fn votes_and_trusted_people() {
    let mut w = world("votes", "internal");
    let owner = w.owner.clone();
    let (ann, bob) = (w.person("ann", &[]), w.person("bob", &[]));
    let now = now_ms();

    // Nobody is trusted at first: also the change of the owner waits for two votes.
    w.put("w", "a.txt", "a\n");
    let r = w.read(&owner, "w", "main", now).unwrap();
    assert_eq!((r.state.as_str(), r.answer.needed), ("held", Some(2)));
    let id = r.answer.proposal;
    assert_eq!(vote(&mut w.store, &owner, &id, "yes", None, now).unwrap_err().code, ErrorCode::NotAllowed);
    assert_eq!(vote(&mut w.store, &ann, &id, "yes", None, now).unwrap().state, "held");
    assert_eq!(vote(&mut w.store, &bob, &id, "yes", None, now).unwrap().state, "landed");

    // One vote is enough where the owner says so.
    w.rule("votes.required", Value::Int(1));
    w.out("x");
    w.put("x", "b.txt", "b\n");
    let r = w.read(&ann, "x", "main", now).unwrap();
    assert_eq!((r.state.as_str(), r.answer.needed), ("held", Some(1)));
    assert_eq!(vote(&mut w.store, &bob, &r.answer.proposal, "yes", None, now).unwrap().state, "landed");

    // A trusted person lands at once, and somebody else reviews it within the window.
    w.rule("trusted", texts(&["ann"]));
    w.rule("review.window_days", Value::Int(2));
    w.out("y");
    w.put("y", "c.txt", "c\n");
    let r = w.read(&ann, "y", "main", now).unwrap();
    assert_eq!(r.state, "landed");
    let due = r.answer.review.unwrap().due;
    assert!(due > now && due <= now + 5 * DAY, "two working days, and a weekend at most");
    let open = |w: &World| review_of(&w.store, &register_of(&w.store).unwrap(), &r.change).unwrap().unwrap().open;
    assert!(open(&w));
    assert_eq!(review(&w.store, &ann, &r.change, "ok", None, now).unwrap_err().code, ErrorCode::NotAllowed);
    review(&w.store, &bob, &r.change, "ok", None, now).unwrap();
    assert!(!open(&w));

    // A round of votes ends at its deadline, and the next one starts.
    w.rule("votes.deadline_ms", Value::Int(60_000));
    w.out("z");
    w.put("z", "d.txt", "d\n");
    let id = w.read(&bob, "z", "main", now).unwrap().answer.proposal;
    tick(&mut w.store, now + 59_000).unwrap();
    assert_eq!(proposal_show(&w.store, &id).unwrap().round, 1);
    assert_eq!(vote(&mut w.store, &ann, &id, "yes", None, now + 61_000).unwrap_err().code, ErrorCode::Stale);
    tick(&mut w.store, now + 61_000).unwrap();
    assert_eq!(proposal_show(&w.store, &id).unwrap().round, 2);
    assert_eq!(vote(&mut w.store, &ann, &id, "yes", None, now + 62_000).unwrap().state, "landed");
}

#[test]
fn the_rule_book_changes_only_with_the_signature_of_the_owner() {
    let w = world("book", "internal");
    let ann = w.person("ann", &["admin"]);
    let set = |k: &KeySigner| {
        let one = BTreeMap::from([("votes.required".to_string(), Value::Int(1))]);
        set_rules(&w.store.records, &w.store.id, &register_of(&w.store).unwrap(), k, one, now_ms()).map(|_| ()).map_err(|e| e.code)
    };
    assert_eq!(set(&ann), Err(ErrorCode::NeverAutomatic));
    assert_eq!(set(&KeySigner::generate()), Err(ErrorCode::NotAllowed), "a key nobody knows");
    assert_eq!(set(&w.owner), Ok(()));
}

#[test]
fn a_code_store_asks_the_holders_of_the_code_right() {
    let mut w = world("code", "code");
    let owner = w.owner.clone();
    let (ann, bob, cat) = (w.person("ann", &["code"]), w.person("bob", &["code"]), w.person("cat", &[]));
    let now = now_ms();
    w.put("w", "a.txt", "a\n");
    let id = w.read(&owner, "w", "main", now).unwrap().answer.proposal;
    let _ = vote(&mut w.store, &cat, &id, "yes", None, now);
    assert_eq!(proposal_show(&w.store, &id).unwrap().state, "held", "a vote without the code right lands nothing");
    assert_eq!(vote(&mut w.store, &ann, &id, "yes", None, now).unwrap().state, "landed");

    w.rule("code.approvals", Value::Int(2));
    w.out("x");
    w.put("x", "b.txt", "b\n");
    let id = w.read(&owner, "x", "main", now).unwrap().answer.proposal;
    assert_eq!(vote(&mut w.store, &ann, &id, "yes", None, now).unwrap().state, "held");
    assert_eq!(vote(&mut w.store, &bob, &id, "yes", None, now).unwrap().state, "landed");
}

#[test]
fn a_change_that_deletes_much_waits_and_undos_are_counted() {
    let mut w = world("guard", "code");
    let owner = w.owner.clone();
    w.person("ann", &[]);
    w.rule("trusted", texts(&[&w.me()]));
    let now = now_ms();
    for i in 0..12 {
        w.put("w", &format!("f/{i}.txt"), &format!("{i}\n"));
    }
    assert_eq!(w.read(&owner, "w", "main", now).unwrap().state, "landed");
    let drop = |w: &World, from: usize, to: usize| (from..to).for_each(|i| fs::remove_file(w.dir.join(format!("w/f/{i}.txt"))).unwrap());
    drop(&w, 0, 7);
    assert_eq!(w.read(&owner, "w", "main", now).unwrap().state, "held", "7 of 12 is more than half");
    w.rule("guard.shrink_percent", Value::Int(0));
    w.put("w", "more.txt", "more\n");
    assert_eq!(w.read(&owner, "w", "main", now).unwrap().state, "landed", "the guard is off");

    w.rule("undo.per_hour", Value::Int(1));
    let ann = w.person("eve", &["code"]);
    for t in ["one\n", "two\n", "three\n"] {
        w.put("s", "s.txt", t);
        w.read(&ann, "s", "side", now).unwrap();
    }
    undo(&w.store, &ann, "side", now).unwrap();
    assert_eq!(undo(&w.store, &ann, "side", now).unwrap_err().code, ErrorCode::NeverAutomatic, "the second undo in an hour needs the owner");
    undo(&w.store, &owner, "side", now).unwrap();
}

#[test]
fn names_and_look_alikes() {
    let mut w = world("names", "code");
    let owner = w.owner.clone();
    w.rule("trusted", texts(&[&w.me()]));
    let now = now_ms();
    w.put("w", "good.txt", "good\n");
    w.put("w", "a;b.txt", "fine too\n");
    #[cfg(not(windows))]
    w.put("w", "aux.txt", "a bad name\n");
    let r = w.read(&owner, "w", "main", now).unwrap();
    assert_eq!(r.added, 2, "a bad name is left out, and the other files are taken");
    #[cfg(not(windows))]
    {
        assert_eq!(r.skipped.len(), 1);
        w.rule("paths.portable", Value::Bool(false));
        assert_eq!(w.read(&owner, "w", "main", now).unwrap().added, 1);
    }

    // A look-alike is masked until the owner accepts its fingerprint.
    let value = ["AKIA", "QWERTYUIOP2SDFGH"].concat();
    w.put("w", "k.txt", &format!("one {value}\n"));
    assert_eq!(w.read(&owner, "w", "main", now).unwrap().masked, ["k.txt"]);
    let mark = secret_fingerprint(&w.store.id, value.as_bytes()).unwrap();
    w.rule("secrets.accepted", texts(&[&mark]));
    assert_eq!(w.try_rule("secrets.accepted", texts(&["not a mark"])).unwrap_err(), ErrorCode::Usage);
    w.put("w", "k.txt", &format!("two {value}\n"));
    assert!(w.read(&owner, "w", "main", now).unwrap().masked.is_empty());
    w.out("x");
    assert_eq!(w.get("x", "k.txt").unwrap(), format!("two {value}\n"));
}

#[test]
fn ai_actors_offer_a_limited_number_of_times_and_their_builder_signs() {
    let mut w = world("offers", "internal");
    let owner = w.owner.clone();
    let now = now_ms();
    let ann = w.person("ann", &[]);
    let bot = w.key("ann", "actor", &[], now - 300 * DAY);
    w.rule("trusted", texts(&[&w.me()]));
    w.rule("votes.required", Value::Int(1));
    w.builder(&ann, None, None);
    actor_define(&mut w.store, &owner, "helper", Some("one definition for the test")).unwrap();
    let r = register_of(&w.store).unwrap();
    actor_add(&mut w.store, &r, &ann, &bot.key_id, "helper", None).unwrap();
    w.rule("actors.grant_minutes", Value::Int(30));
    assert_eq!(grant_give(&w.store, &ann, &bot.key_id, 45, None, vec![], None).unwrap_err().code, ErrorCode::Usage);
    grant_give(&w.store, &ann, &bot.key_id, 30, None, vec![], None).unwrap();
    w.put("w", "a.txt", "a\n");
    w.read(&owner, "w", "main", now_ms()).unwrap();

    w.rule("actors.offers", Value::Int(2));
    let mut last = String::new();
    for n in 1..=2 {
        w.put("w", &format!("o{n}.txt"), "an offer\n");
        last = w.read(&bot, "w", "main", now_ms()).unwrap().answer.proposal;
    }
    w.put("w", "o3.txt", "an offer\n");
    assert_eq!(w.read(&bot, "w", "main", now_ms()).unwrap_err(), ErrorCode::NotAllowed, "the third offer is one too many");
    more_tries(&mut w.store, &ann, &bot.key_id, None, Some("it was nearly right"), now_ms()).unwrap();
    assert_eq!(sign_tries(&w.store, &ann, &bot.key_id, None, now_ms()).unwrap().limit, 3);
    w.read(&bot, "w", "main", now_ms()).unwrap();

    // The builder signs once; the same version is not decided twice, and the vote is still needed.
    sign_decide(&mut w.store, &ann, &last, true, Some("it reads well"), false, now_ms()).unwrap();
    assert!(sign_decide(&mut w.store, &ann, &last, false, Some("on second thought"), false, now_ms()).is_err());
    assert_eq!(proposal_show(&w.store, &last).unwrap().state, "held");
    assert_eq!(vote(&mut w.store, &owner, &last, "yes", None, now_ms()).unwrap().state, "landed");
}

#[test]
fn who_may_be_asked_and_given_work() {
    let mut w = world("ask", "internal");
    let owner = w.owner.clone();
    let (ann, bob, cat) = (w.person("ann", &[]), w.person("bob", &[]), w.person("cat", &[]));
    w.builder(&ann, Some("shop"), None);
    w.builder(&bob, Some("press"), None);
    w.builder(&cat, None, Some("bob"));
    team_member(&w.store, &bob, "cat", "press", "in").unwrap();
    let ask = |w: &mut World, to: &str| item_ask(&mut w.store, &ann, to, None, "please help", None).map(|_| ()).map_err(|e| e.code);
    assert_eq!((ask(&mut w, "bob"), ask(&mut w, "cat")), (Err(ErrorCode::NotAllowed), Err(ErrorCode::NotAllowed)));
    w.rule("items.cross_team_ask", text("directors"));
    assert_eq!((ask(&mut w, "bob"), ask(&mut w, "cat")), (Ok(()), Err(ErrorCode::NotAllowed)));
    w.rule("items.cross_team_ask", text("all"));
    assert_eq!((ask(&mut w, "bob"), ask(&mut w, "cat")), (Ok(()), Ok(())));
    assert_eq!(ask(&mut w, "nobody"), Err(ErrorCode::Unknown));

    // Work is given to those who report to the giver directly, and to nobody else.
    let give = |w: &mut World, k: &KeySigner, to: &str| item_give(&mut w.store, k, to, None, "please do this", None).map(|_| ()).map_err(|e| e.code);
    assert_eq!(give(&mut w, &bob, "cat"), Ok(()));
    assert_eq!(give(&mut w, &cat, "bob"), Err(ErrorCode::NotAllowed));
    assert_eq!(give(&mut w, &owner, "cat"), Err(ErrorCode::NotAllowed));
}

#[test]
fn what_leaves_through_the_outside_doors() {
    let mut w = world("doors", "code");
    let owner = w.owner.clone();
    w.rule("trusted", texts(&[&w.me()]));
    let runner = w.key("runner", "machine", &["door-ci"], now_ms() - 300 * DAY);
    let other = w.key("other", "machine", &[], now_ms() - 300 * DAY);
    w.put("w", "a.txt", "a\n");
    w.read(&owner, "w", "main", now_ms()).unwrap();
    let to = w.dir.join("out.json");
    ci_export_for_key(&w.store, Some(&runner), "main", &to, None).unwrap();
    assert_eq!(ci_export_for_key(&w.store, Some(&other), "main", &to, None).unwrap_err().code, ErrorCode::NotAllowed);
    w.rule("doors.on", texts(&["git"]));
    assert_eq!(ci_export_for_key(&w.store, Some(&runner), "main", &to, None).unwrap_err().code, ErrorCode::StaysInside);
    let log = outbound_log(&w.store).unwrap();
    assert_eq!(log.iter().map(|e| e.status.as_str()).collect::<Vec<_>>(), ["ok", "refused", "refused"]);
}

#[test]
fn an_item_is_public_only_after_its_approvals() {
    let mut w = world("public", "internal");
    let owner = w.owner.clone();
    let people: Vec<KeySigner> = ["ann", "bob", "cat"].iter().map(|n| w.person(n, &["release-internal", "publish", "publish-third"])).collect();
    w.rule("trusted", texts(&[&w.me()]));
    w.put("w", "promo.md", "# Spring\n");
    w.read(&owner, "w", "main", now_ms()).unwrap();
    let new = |kind| NewRelease { line: "main", path: "promo.md", kind, batch: None, why: Some("for the spring campaign of this year") };
    let now = now_ms();
    let one = release(&w.store, &people[0], &new("promo"), now).unwrap();
    assert_eq!(approve(&w.store, &people[0], std::slice::from_ref(&one.release), None, 0, now).unwrap_err().code, ErrorCode::NotAllowed, "nobody approves their own release");
    approve(&w.store, &people[1], std::slice::from_ref(&one.release), None, 0, now).unwrap();
    assert!(public_now(&w.store, now).unwrap().is_empty());
    // The path is off until the owner turns it on, and only then something leaves.
    let runner = w.key("runner", "machine", &["door-ci"], now - 300 * DAY);
    let to = w.dir.join("out.json");
    assert_eq!(ci_export_for_key(&w.store, Some(&runner), "main", &to, None).unwrap_err().code, ErrorCode::StaysInside);
    w.rule("publish.on", Value::Bool(true));
    assert_eq!(public_now(&w.store, now).unwrap().len(), 1);
    assert_eq!(ci_export_for_key(&w.store, Some(&runner), "main", &to, None).unwrap().2, 1);

    w.rule("publish.third_for", texts(&["press"]));
    w.put("w", "news.md", "# News\n");
    w.read(&owner, "w", "main", now).unwrap();
    let news = release(&w.store, &people[0], &NewRelease { path: "news.md", ..new("press") }, now).unwrap();
    approve(&w.store, &people[1], std::slice::from_ref(&news.release), None, 0, now).unwrap();
    assert_eq!(public_now(&w.store, now).unwrap().len(), 1, "a press item needs a third person");
    approve(&w.store, &people[2], &[news.release], None, 0, now).unwrap();
    assert_eq!(public_now(&w.store, now).unwrap().len(), 2);
}

#[test]
fn the_register_needs_two_reviewers() {
    let mut w = world("register", "code");
    let owner = w.owner.clone();
    let (ann, bob) = (w.person("ann", &[]), w.person("bob", &[]));
    w.put("skill", "SKILL.md", "# Skill\n");
    let folder = w.dir.join("skill");
    assert!(pool_of(&w.store).unwrap().stopped);
    w.rule("register.reviewers_min", Value::Int(2));
    w.rule("register.review_days", Value::Int(7));
    w.rule("register.fix_days", Value::Int(2));
    for k in [&ann, &bob] {
        register_reviewer_set(&mut w.store, &[&owner], &k.key_id, true, Some("reads skills well")).unwrap();
    }
    let pool = pool_of(&w.store).unwrap();
    assert_eq!((pool.have, pool.want, pool.low, pool.stopped), (2, 2, false, false));
    let e = register_add_folder(&mut w.store, &owner, &folder, "skill", "1.0.0", false, &[]).unwrap();
    let days = |x: &RegisterEntry| (x.due - x.at) / DAY;
    assert!((7..=11).contains(&days(&e)), "seven working days: {}", days(&e));
    assert_eq!(register_review(&mut w.store, &ann, &e.id, true, None).unwrap().state, "waiting");
    assert!(register_review(&mut w.store, &ann, &e.id, true, None).is_err(), "one person counts once");
    assert_eq!(register_review(&mut w.store, &bob, &e.id, true, None).unwrap().state, "approved");
    w.put("skill", "SKILL.md", "# Skill, repaired\n");
    let fix = register_add_folder(&mut w.store, &owner, &folder, "skill", "1.0.1", true, &["ann".into()]).unwrap();
    assert!((2..=4).contains(&days(&fix)), "two working days: {}", days(&fix));
    assert_eq!(register_review(&mut w.store, &ann, &fix.id, true, None).unwrap_err().code, ErrorCode::NotAllowed, "nobody signs what they wrote");
}

#[test]
fn a_share_ends_when_its_giver_left_and_nobody_confirms_it() {
    let mut w = world("shares", "internal");
    let owner = w.owner.clone();
    let (mia, ann, bob) = (w.person("mia", &[]), w.person("ann", &[]), w.person("bob", &[]));
    w.builder(&mia, None, None);
    w.builder(&ann, None, Some("mia"));
    w.builder(&bob, None, Some("mia"));
    let s = share_give(&mut w.store, &ann, "bob", "docs/a.md", Some(now_ms() + 90 * DAY), Some("to read it well")).unwrap();
    assert!(load_shares(&w.store).unwrap().0[0].wait.is_none());
    builder_set_off(&mut w.store, &owner, "ann", true, Some("left the company")).unwrap();
    w.rule("shares.grace_days", Value::Int(10));
    let wait = load_shares(&w.store).unwrap().0[0].wait.clone().unwrap();
    assert_eq!((wait.due - wait.from) / DAY, 10);
    assert_eq!(share_confirm(&mut w.store, &bob, &s.id, "yes", None).unwrap_err().code, ErrorCode::NotAllowed);
    assert_eq!(share_confirm(&mut w.store, &mia, &s.id, "no", None).unwrap_err().code, ErrorCode::NeedsReason);
    share_confirm(&mut w.store, &mia, &s.id, "yes", None).unwrap();
    assert!(load_shares(&w.store).unwrap().0[0].wait.is_none());
}

#[test]
fn a_locked_asset_is_changed_by_its_holder_only_and_the_lock_ends() {
    let mut w = world("locks", "internal");
    let owner = w.owner.clone();
    let (ann, bob) = (w.person("ann", &[]), w.person("bob", &[]));
    w.rule("trusted", texts(&[&w.me(), "ann", "bob"]));
    let now = now_ms();
    w.put("w", "logo.svg", "<svg/>\n");
    w.read(&owner, "w", "main", now).unwrap();
    w.rule("assets.lock_minutes", Value::Int(30));
    assert_eq!(asset_lock(&mut w.store, &ann, "logo.svg", Some(31), Some("a new logo"), now).unwrap_err().code, ErrorCode::Usage);
    let lock = asset_lock(&mut w.store, &ann, "logo.svg", None, Some("a new logo"), now).unwrap();
    assert_eq!((lock.until - lock.since) / 60_000, 30);
    w.put("w", "logo.svg", "<svg>bob</svg>\n");
    assert!(w.read(&bob, "w", "main", now + 60_000).is_err(), "ann holds the lock");
    w.read(&bob, "w", "main", now + 31 * 60_000).unwrap();
    assert!(asset_unlock(&mut w.store, &ann, "logo.svg", None, now + 31 * 60_000).is_err(), "the lock ended by itself");
}

#[test]
fn the_graph_reads_no_file_above_the_limit() {
    let mut w = world("graph", "code");
    let owner = w.owner.clone();
    w.rule("trusted", texts(&[&w.me()]));
    w.put("w", "big.mjs", &format!("export function biggest() {{ return 1; }}\n{}", "// words\n".repeat(300)));
    w.put("w", "small.mjs", "export function smallest() { return 2; }\n");
    w.read(&owner, "w", "main", now_ms()).unwrap();
    let has = |w: &World, name: &str| ensure_graph(&w.store, "main").unwrap().nodes.values().any(|n| n.name == name);
    assert!(has(&w, "biggest") && has(&w, "smallest"));
    w.rule("graph.max_file_bytes", Value::Int(1024));
    assert!(!has(&w, "biggest") && has(&w, "smallest"));
    w.rule("graph.max_file_bytes", Value::Int(2_097_152));
    assert!(has(&w, "biggest"));
}

#[test]
fn a_trusted_person_is_paused_when_nobody_reviews_them() {
    let mut w = world("cycles", "code");
    let ann = w.person("ann", &[]);
    let start = now_ms() - 200 * DAY;
    w.rule_at("trusted", texts(&["ann"]), start).unwrap();
    let paused = |w: &World, day: i64| trust_of(&w.store, "ann", start + day * DAY).unwrap().unwrap().paused;
    assert!(!paused(&w, 80) && paused(&w, 125), "a review is due after three months, and pauses 28 days later");
    w.rule("reviews.powerful_months", Value::Int(6));
    assert!(!paused(&w, 125));
    w.rule("reviews.powerful_months", Value::Int(1));
    w.rule("reviews.pause_day", Value::Int(15));
    assert!(!paused(&w, 40) && paused(&w, 50));
    w.rule("reviews.named", texts(&["trusted=ann"]));
    assert!(open_reviews(&w.store, start + 40 * DAY).unwrap().iter().all(|r| r.place != "trusted:ann" || r.reviewer != "ann"), "nobody reviews themselves");
    // Paused means: the change waits for votes, like that of anybody else.
    w.put("w", "a.txt", "a\n");
    assert_eq!(w.read(&ann, "w", "main", now_ms()).unwrap().state, "held");
    assert_eq!(proposal_list(&w.store, now_ms()).unwrap().proposals.len(), 1);
}

#[test]
fn a_backup_of_a_store_that_somebody_works_in_is_whole() {
    let mut w = world("backup", "code");
    let owner = w.owner.clone();
    w.rule("trusted", texts(&[&w.me()]));
    w.put("w", "a.txt", "a\n");
    let change = w.read(&owner, "w", "main", now_ms()).unwrap().change;
    // (The store stays open here, so a part of it still stands in the side files of SQLite.)
    let reader = Store::open(&w.dir.join("store"), true).unwrap();
    backup_store(&reader, &w.dir.join("copy")).unwrap();
    restore_store(&w.dir.join("copy"), &w.dir.join("again")).unwrap();
    let again = Store::open(&w.dir.join("again"), true).unwrap();
    assert!(again.change(&change).unwrap().is_some());
}

/// A code store in which ann and bob hold the code right, so every change waits for one of them.
struct Undos {
    w: World,
    ann: KeySigner,
    bob: KeySigner,
    folders: usize,
}

impl Undos {
    fn new(tag: &str) -> Self {
        let w = world(tag, "code");
        let (ann, bob) = (w.person("ann", &["code"]), w.person("bob", &["code"]));
        Self { w, ann, bob, folders: 0 }
    }

    fn head(&self, line: &str) -> String {
        head_of(&self.w.store, line).unwrap().unwrap()
    }

    /// Ann changes one file of a line, in a new folder; bob votes when the change waits.
    fn change(&mut self, file: &str, bytes: &str, line: &str) -> String {
        self.folders += 1;
        let at = format!("f{}", self.folders);
        let there = |l: &str| head_of(&self.w.store, l).unwrap().is_some();
        let from = if there(line) { line } else { "main" };
        if there(from) {
            checkout_folder(&self.w.store, &self.w.dir.join(&at), from, true).unwrap();
        }
        self.w.put(&at, file, bytes);
        self.w.read(&self.ann.clone(), &at, line, now_ms()).unwrap();
        self.approve();
        self.head(line)
    }

    fn approve(&mut self) {
        for p in proposal_list(&self.w.store, now_ms()).unwrap().proposals {
            vote(&mut self.w.store, &self.bob, &p.proposal, "yes", None, now_ms()).unwrap();
        }
    }

    fn undo(&mut self, change: &str, line: &str) -> String {
        revert_change(&mut self.w.store, &self.ann, change, line, Some("it was not right"), now_ms()).unwrap().state
    }

    fn allow(&self) {
        self.w.rule("land.machine_checked", texts(&["revert"]));
    }
}

#[test]
fn an_exact_undo_lands_at_once_when_the_owner_allows_it() {
    let mut u = Undos::new("exact");
    u.change("a.txt", "one\n", "main");
    let two = u.change("a.txt", "two\n", "main");
    let three = u.change("b.txt", "b\n", "main");
    assert_eq!(u.undo(&three, "main"), "held", "the setting is empty at first");
    u.approve();
    let four = u.change("b.txt", "b\n", "main");
    u.allow();
    assert_eq!(u.undo(&two, "main"), "held", "the state without this older change never was on the line");
    let waits = proposal_list(&u.w.store, now_ms()).unwrap().proposals[0].proposal.clone();
    withdraw(&u.w.store, &u.ann, &waits, now_ms()).unwrap();
    assert_eq!(u.undo(&four, "main"), "landed");
    assert_eq!(u.undo(&two, "main"), "landed", "one after the other, back to the first state");
    u.w.out("see");
    assert_eq!((u.w.get("see", "a.txt").as_deref(), u.w.get("see", "b.txt")), (Some("one\n"), None));
    u.w.rule("code.require_review", Value::Bool(true));
    let head = u.head("main");
    assert_eq!(u.undo(&head, "main"), "held", "here every change needs another person");
}

#[test]
fn an_undo_never_brings_back_a_state_that_nobody_looked_at() {
    let mut u = Undos::new("unseen");
    u.allow();
    u.change("a.txt", "a\n", "main");
    u.change("e.txt", "an emergency\n", "fix");
    offer_line(&mut u.w.store, &u.ann, "fix", "main", "the shop is down", Some("the shop is down since nine and nobody else is awake"), now_ms()).unwrap();
    let glass = u.head("main");
    let later = u.change("b.txt", "b\n", "main");
    assert_eq!(u.undo(&later, "main"), "held");
    review(&u.w.store, &u.bob, &glass, "ok", None, now_ms()).unwrap();
    assert_eq!(u.undo(&later, "main"), "landed", "bob looked at it now");
}

#[test]
fn the_mark_of_an_undo_alone_proves_nothing() {
    let mut u = Undos::new("mark");
    u.allow();
    u.w.rule("lines.guarded", texts(&["main", "release/*"]));
    u.change("s.txt", "one\n", "main");
    let one = u.change("s.txt", "never looked at\n", "side");
    u.change("s.txt", "two\n", "side");
    // On a side line ann marks her own change as an undo. It lands there without anybody.
    let c = u.w.store.change(&one).unwrap().unwrap();
    let mut offer = |line: &str| {
        let extra = BTreeMap::from([("k".to_string(), text("revert"))]);
        let base = head_of(&u.w.store, line).unwrap();
        let packet = Packet::new(&u.w.store.id, Offer { line, base: base.as_deref(), author: &u.ann.key_id, reason: &c.reason, entries: c.entries.clone(), extra, scheduled: false }).unwrap();
        propose(&mut u.w.store, &u.ann, &packet, None, now_ms()).map(|a| a.state).map_err(|e| e.code)
    };
    assert_eq!(offer("side"), Ok("landed".to_string()));
    assert_eq!(offer("main"), Err(ErrorCode::NotAllowed), "main never was in this state");
    let three = u.change("s.txt", "three\n", "side");
    offer_line(&mut u.w.store, &u.ann, "side", "release/1", "the first release", None, now_ms()).unwrap();
    u.approve();
    assert_eq!(u.undo(&three, "release/1"), "held", "the state before it was never looked at, whatever its mark says");
}
