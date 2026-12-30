use std::collections::BTreeMap;
use std::fs;
use std::time::Duration;

use orchard_core::enc::Value;
use orchard_core::errors::ErrorCode;
use orchard_core::keys::KeySigner;
use orchard_core::ledger::now_ms;
use orchard_core::registry::{append_key_event, load_checked_register};
use orchard_core::rulebook::set_rules;
use orchard_core::store::{Store, StoreWriteLock};
use orchard_governance::actors::{actor_add, actor_define, actor_off, grant_give};
use orchard_governance::hidden::{hide_content, hold_set, purge_agree, purge_ask};
use orchard_governance::rights::access_set;
use orchard_net::server::{http_request, start_server_background_with_token};
use orchard_vcs::advanced::{
    bisect_reset, bisect_start, bisect_step, blame_file, repair_plan, shelf_apply, shelf_drop,
    shelf_list, shelf_save,
};
use orchard_vcs::door::vote;
use orchard_vcs::offer::offer_line;
use orchard_vcs::work::read_folder;

fn make_store(tag: &str) -> (std::path::PathBuf, std::path::PathBuf, std::path::PathBuf, KeySigner) {
    let base = std::env::temp_dir().join(format!("orchard-ent-{tag}-{}", now_ms()));
    let _ = fs::remove_dir_all(&base);
    let store_dir = base.join("store");
    let work_dir = base.join("work");
    fs::create_dir_all(&work_dir).unwrap();
    let owner = KeySigner::generate();
    Store::init(&store_dir, "EnterpriseAudit", "code", &owner.public_key, now_ms()).unwrap();
    trust(&store_dir, &owner);
    (base, store_dir, work_dir, owner)
}

/// The rule book names the owner as trusted, so that the owner's changes land at once.
fn trust(store_dir: &std::path::Path, owner: &KeySigner) {
    let store = Store::open(store_dir, false).unwrap();
    let reg = load_checked_register(&store.records, &store.id, &store.genesis.owner).unwrap();
    let me = Value::Text(reg.person_of(&owner.key_id).unwrap().to_string());
    let rules = BTreeMap::from([("trusted".to_string(), Value::List(vec![me]))]);
    set_rules(&store.records, &store.id, &reg, owner, rules, 1000).unwrap();
}

fn register_key(store: &Store, owner: &KeySigner, k: &KeySigner, name: &str, roles: &[&str]) {
    let mut body = BTreeMap::new();
    body.insert("key".to_string(), Value::Bytes(k.public_key.to_vec()));
    body.insert("name".to_string(), Value::Text(name.to_string()));
    body.insert("kind".to_string(), Value::Text("person".to_string()));
    body.insert("person".to_string(), Value::Text(name.to_string()));
    body.insert(
        "roles".to_string(),
        Value::List(roles.iter().map(|r| Value::Text((*r).to_string())).collect()),
    );
    body.insert("rights".to_string(), Value::List(vec![]));
    let (_, vault) = orchard_core::seal::generate_vault_key();
    body.insert("vault".to_string(), Value::Bytes(vault.to_vec()));
    append_key_event(&store.records, &store.id, owner, "add", body, now_ms()).unwrap();
}

#[test]
fn test_negative_sod_legal_hold_and_authority_guards() {
    let (base, store_dir, work_dir, owner) = make_store("gov");
    let mut store = Store::open(&store_dir, false).unwrap();

    let admin2 = KeySigner::generate();
    let bob = KeySigner::generate();
    register_key(&store, &owner, &admin2, "admin2", &["admin"]);
    register_key(&store, &owner, &bob, "bob", &[]);

    fs::write(work_dir.join("secret.txt"), "confidential payload\n").unwrap();
    read_folder(&mut store, &work_dir, "main", "add file for hide", &owner, now_ms()).unwrap();

    let objs = store.files.list().unwrap();
    let cid = objs[0].0.clone();

    // 1. Non-admin access_set rejected with NotAllowed
    let reg = load_checked_register(&store.records, &store.id, &store.genesis.owner).unwrap();
    let err = access_set(&mut store, &reg, &[&bob], "all", None, None, "read", "try bypass").unwrap_err();
    assert_eq!(err.code, ErrorCode::NotAllowed);

    // 2. Non-admin hide_content rejected with NotAllowed
    let err = hide_content(&mut store, &reg, &bob, &cid, "non-admin attempt").unwrap_err();
    assert_eq!(err.code, ErrorCode::NotAllowed);

    // 3. Admin hides content, then active legal hold blocks purge_ask with ErrorCode::OnHold!
    hide_content(&mut store, &reg, &admin2, &cid, "incident 101").unwrap();
    hold_set(&mut store, &admin2, "store", "litigation hold 2026", None).unwrap();
    let err = purge_ask(&mut store, &reg, &admin2, &cid, "try purge under hold").unwrap_err();
    assert_eq!(err.code, ErrorCode::OnHold);

    // 4. Disabled AI actor grant rejected with NotAllowed
    let bot = KeySigner::generate();
    // The key of an AI actor is registered as one, in the person word of the builder behind it.
    let body = BTreeMap::from([
        ("key".to_string(), Value::Bytes(bot.public_key.to_vec())),
        ("name".to_string(), Value::Text("bot-1".to_string())),
        ("person".to_string(), Value::Text("owner".to_string())),
        ("kind".to_string(), Value::Text("actor".to_string())),
        ("roles".to_string(), Value::List(vec![])),
        ("rights".to_string(), Value::List(vec![])),
    ]);
    append_key_event(&store.records, &store.id, &owner, "add", body, now_ms()).unwrap();
    let reg_bot = load_checked_register(&store.records, &store.id, &store.genesis.owner).unwrap();
    actor_define(&mut store, &owner, "triage-bot", Some("bot")).unwrap();
    actor_add(&mut store, &reg_bot, &owner, &bot.key_id, "triage-bot", Some("bot-1")).unwrap();
    actor_off(&mut store, &owner, &bot.key_id, Some("maintenance")).unwrap();
    let err = grant_give(&store, &owner, &bot.key_id, 30, None, vec!["read".to_string()], Some("test".to_string())).unwrap_err();
    assert_eq!(err.code, ErrorCode::NotAllowed);

    // 5. Same-admin SoD violation in a clean store without hold -> ErrorCode::NotAllowed
    let (base2, sdir2, wdir2, own2) = make_store("sod");
    let mut store2 = Store::open(&sdir2, false).unwrap();
    fs::write(wdir2.join("a.txt"), "hello sod\n").unwrap();
    read_folder(&mut store2, &wdir2, "main", "commit for sod", &own2, now_ms()).unwrap();
    let cid2 = store2.files.list().unwrap()[0].0.clone();
    let adm_sod = KeySigner::generate();
    register_key(&store2, &own2, &adm_sod, "adm_sod", &["admin"]);
    let reg2 = load_checked_register(&store2.records, &store2.id, &store2.genesis.owner).unwrap();
    hide_content(&mut store2, &reg2, &adm_sod, &cid2, "hide for sod").unwrap();
    purge_ask(&mut store2, &reg2, &adm_sod, &cid2, "ask purge").unwrap();
    let err = purge_agree(&mut store2, &reg2, &adm_sod, &cid2).unwrap_err();
    assert_eq!(err.code, ErrorCode::NotAllowed);

    let _ = fs::remove_dir_all(&base);
    let _ = fs::remove_dir_all(&base2);
}

#[test]
fn test_negative_cas_lock_secret_block_and_review_gate() {
    let (base, store_dir, work_dir, owner) = make_store("cas");
    let mut store = Store::open(&store_dir, false).unwrap();
    let reg = load_checked_register(&store.records, &store.id, &store.genesis.owner).unwrap();

    // 1. SQLite CAS mismatch -> ErrorCode::Cas
    let v1 = store.records.set("meta", "k1", b"v1", Some(0)).unwrap();
    assert!(v1 > 0);
    let err = store.records.set("meta", "k1", b"v2", Some(0)).unwrap_err();
    assert_eq!(err.code, ErrorCode::Cas);

    // 2. Exclusive StoreWriteLock contention -> ErrorCode::Busy
    {
        let _guard = StoreWriteLock::acquire(&store_dir).unwrap();
        let err = StoreWriteLock::acquire(&store_dir).unwrap_err();
        assert_eq!(err.code, ErrorCode::Busy);
    }
    assert!(StoreWriteLock::acquire(&store_dir).is_ok());

    // 3. Secret block mode -> ErrorCode::Secret
    let mut patch = BTreeMap::new();
    patch.insert("secrets.mode".to_string(), Value::Text("hold".to_string()));
    set_rules(&store.records, &store.id, &reg, &owner, patch, now_ms()).unwrap();
    fs::write(work_dir.join("leak.env"), "AWS_KEY=AKIAIOSFODNN7EXAMPLE\n").unwrap();
    let err = read_folder(&mut store, &work_dir, "main", "commit with secret", &owner, now_ms()).unwrap_err();
    assert_eq!(err.code, ErrorCode::Secret);

    // 4. Guarded code.require_review: the change waits for the vote of another person
    fs::remove_file(work_dir.join("leak.env")).unwrap();
    fs::write(work_dir.join("clean.js"), "export const x = 1;\n").unwrap();
    let mut patch2 = BTreeMap::new();
    patch2.insert("code.require_review".to_string(), Value::Bool(true));
    set_rules(&store.records, &store.id, &reg, &owner, patch2, now_ms()).unwrap();
    let waits = read_folder(&mut store, &work_dir, "main", "direct push blocked", &owner, now_ms()).unwrap();
    assert_eq!((waits.state.as_str(), waits.change.as_str()), ("held", ""));
    assert!(store.records.last("refs", "main").unwrap().is_none(), "nothing may land before the vote");

    let _ = fs::remove_dir_all(&base);
}

#[test]
fn test_negative_http_auth_methods_and_pagination() {
    let (base, store_dir, work_dir, owner) = make_store("http");
    let mut store = Store::open(&store_dir, false).unwrap();
    fs::write(work_dir.join("f.txt"), "v1\n").unwrap();
    read_folder(&mut store, &work_dir, "main", "commit 1 for http", &owner, now_ms()).unwrap();
    fs::write(work_dir.join("f.txt"), "v2\n").unwrap();
    read_folder(&mut store, &work_dir, "main", "commit 2 for http", &owner, now_ms()).unwrap();

    let (addr, _handle) =
        start_server_background_with_token(&store_dir, "127.0.0.1", 0, Some("topsecret".to_string()))
            .unwrap();
    std::thread::sleep(Duration::from_millis(50));

    let (code, _) = http_request("GET", &format!("http://{addr}/health"), None).unwrap();
    assert_eq!(code, 200);

    let (code, _) = http_request("GET", &format!("http://{addr}/logs"), None).unwrap();
    assert_eq!(code, 401);

    let (code, _) = http_request("GET", &format!("http://{addr}/logs"), Some("wrong")).unwrap();
    assert_eq!(code, 401);

    let (code, _) = http_request("POST", &format!("http://{addr}/logs"), Some("topsecret")).unwrap();
    assert_eq!(code, 405);

    let (code, _) = http_request("GET", &format!("http://{addr}/nope"), Some("topsecret")).unwrap();
    assert_eq!(code, 404);

    let (code, body) = http_request(
        "GET",
        &format!("http://{addr}/log/changes?after=0&limit=1"),
        Some("topsecret"),
    )
    .unwrap();
    assert_eq!(code, 200);
    let j: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(j["rows"].as_array().unwrap().len(), 1);
    assert_eq!(j["has_more"].as_bool(), Some(true));

    let _ = fs::remove_dir_all(&base);
}

#[test]
fn test_advanced_vcs_blame_shelf_bisect_propose_repair() {
    let (base, store_dir, work_dir, owner) = make_store("vcsadv");
    let mut store = Store::open(&store_dir, false).unwrap();

    fs::write(work_dir.join("app.txt"), "line1\n").unwrap();
    let r1 = read_folder(&mut store, &work_dir, "main", "first commit", &owner, now_ms()).unwrap();
    fs::write(work_dir.join("app.txt"), "line1\nline2\n").unwrap();
    let _r2 = read_folder(&mut store, &work_dir, "main", "second commit", &owner, now_ms()).unwrap();
    fs::write(work_dir.join("app.txt"), "line1\nline2\nline3\n").unwrap();
    let r3 = read_folder(&mut store, &work_dir, "main", "third commit", &owner, now_ms()).unwrap();

    let bl = blame_file(&store, "main", "app.txt").unwrap();
    assert_eq!(bl.len(), 3);
    assert_eq!(bl[0].change, r1.change);
    assert_eq!(bl[2].change, r3.change);

    let sh = shelf_save(&work_dir, "wip1").unwrap();
    assert_eq!(sh.files, 1);
    assert_eq!(shelf_list(&work_dir).unwrap().len(), 1);
    fs::write(work_dir.join("app.txt"), "dirty\n").unwrap();
    shelf_apply(&work_dir, "wip1").unwrap();
    assert!(fs::read_to_string(work_dir.join("app.txt")).unwrap().contains("line3"));
    shelf_drop(&work_dir, "wip1").unwrap();
    assert!(shelf_list(&work_dir).unwrap().is_empty());

    let bs = bisect_start(&store, &work_dir, "main", &r1.change, &r3.change).unwrap();
    assert!(!bs.done);
    let bs2 = bisect_step(&work_dir, false).unwrap();
    assert!(bs2.done);
    assert!(bs2.culprit.is_some());
    assert!(bisect_reset(&work_dir).unwrap());

    // A side line is offered to main. Nobody votes on their own change, one person counts
    // once, and two are needed.
    let bob = KeySigner::generate();
    register_key(&store, &owner, &bob, "bob", &[]);
    fs::write(work_dir.join("app.txt"), "line1\nline2\nline3\nline4\n").unwrap();
    read_folder(&mut store, &work_dir, "side", "the fourth line", &bob, now_ms()).unwrap();
    let id = offer_line(&mut store, &bob, "side", "main", "release v2 changes", None, now_ms()).unwrap().proposal;
    assert_eq!(vote(&mut store, &bob, &id, "yes", Some("ship it"), now_ms()).unwrap_err().code, ErrorCode::NotAllowed);
    let (ann, ben) = (KeySigner::generate(), KeySigner::generate());
    assert_eq!(vote(&mut store, &ann, &id, "yes", None, now_ms()).unwrap_err().code, ErrorCode::NotAllowed);
    register_key(&store, &owner, &ann, "ann", &[]);
    register_key(&store, &owner, &ben, "ben", &[]);
    assert_eq!(vote(&mut store, &ann, &id, "yes", None, now_ms()).unwrap().state, "held");
    assert_eq!(vote(&mut store, &ann, &id, "yes", None, now_ms()).unwrap_err().code, ErrorCode::NotAllowed);
    assert_eq!(vote(&mut store, &ben, &id, "yes", Some("ship it"), now_ms()).unwrap().state, "landed");

    let rp = repair_plan(&store).unwrap();
    assert!(rp.ok);
    assert!(rp.problems.is_empty());

    let _ = fs::remove_dir_all(&base);
}

#[test]
fn test_loop1_path_traversal_stale_lock_and_http_input_validation() {
    let (base, store_dir, work_dir, owner) = make_store("loop1");
    let mut store = Store::open(&store_dir, false).unwrap();

    // 1. Path traversal in myfiles_add rejected with BadPath
    let local_f = base.join("ok.txt");
    fs::write(&local_f, "safe
").unwrap();
    let err = orchard_net::brain_myfiles::myfiles_add(
        &mut store,
        &owner,
        &local_f,
        Some("../../escape.txt"),
        "main",
        None,
    )
    .unwrap_err();
    assert_eq!(err.code, ErrorCode::BadPath);

    // 2. Stale lockfile with dead PID is recovered automatically
    let lock_path = store_dir.join(".orchard.lock");
    fs::write(&lock_path, "pid=99999999
").unwrap();
    {
        let _guard = StoreWriteLock::acquire(&store_dir).unwrap();
    }
    assert!(!lock_path.exists());

    // 3. HTTP server rejects invalid log_name and invalid content_id with 400
    fs::write(work_dir.join("a.txt"), "hello
").unwrap();
    read_folder(&mut store, &work_dir, "main", "loop1 commit", &owner, now_ms()).unwrap();
    let (addr, _h) = start_server_background_with_token(&store_dir, "127.0.0.1", 0, None).unwrap();
    std::thread::sleep(Duration::from_millis(50));

    let (code, _) = http_request("GET", &format!("http://{addr}/log/../../etc"), None).unwrap();
    assert_eq!(code, 400);
    let (code, _) = http_request("GET", &format!("http://{addr}/content/not_a_valid_id"), None).unwrap();
    assert_eq!(code, 400);

    let _ = fs::remove_dir_all(&base);
}

#[test]
fn test_loop2_governance_authority_and_state_machines() {
    use orchard_vcs::offers::sign_decide;
    use orchard_governance::hidden::hold_end;
    use orchard_governance::people::{builder_add, tree_set_manager};
    use orchard_work::runs::{piece_judge, piece_open, run_open, run_set_state, RUNS_LOG};

    let (base, store_dir, _work_dir, owner) = make_store("loop2-gov-sm");
    let mut store = Store::open(&store_dir, false).unwrap();

    let admin2 = KeySigner::generate();
    let member = KeySigner::generate();
    register_key(&store, &owner, &admin2, "admin2-p", &["admin"]);
    register_key(&store, &owner, &member, "member-p", &["member"]);
    let reg = load_checked_register(&store.records, &store.id, &store.genesis.owner).unwrap();

    // 1. Non-admin cannot set legal hold
    let err = hold_set(&mut store, &member, "store", "rogue hold", None).unwrap_err();
    assert_eq!(err.code, ErrorCode::NotAllowed);

    // 2. Store-wide hold blocks hide_content with ErrorCode::OnHold
    let cid = orchard_core::content::put_bytes(&mut store.files, b"evidence-1").unwrap();
    store.files.flush().unwrap();
    let hold = hold_set(&mut store, &owner, "store", "litigation-2026", None).unwrap();
    let err = hide_content(&mut store, &reg, &owner, &cid, "try hide under hold").unwrap_err();
    assert_eq!(err.code, ErrorCode::OnHold);

    // 3. Non-admin cannot end legal hold
    let err = hold_end(&mut store, &member, &hold.id, None).unwrap_err();
    assert_eq!(err.code, ErrorCode::NotAllowed);

    // 4. Same admin cannot end own hold (two-admin SoD); second admin clears it
    let err = hold_end(&mut store, &owner, &hold.id, Some("self clear")).unwrap_err();
    assert_eq!(err.code, ErrorCode::NotAllowed);
    hold_end(&mut store, &admin2, &hold.id, Some("cleared")).unwrap();
    hide_content(&mut store, &reg, &owner, &cid, "valid hide").unwrap();
    purge_ask(&mut store, &reg, &owner, &cid, "purge req").unwrap();
    purge_agree(&mut store, &reg, &admin2, &cid).unwrap();
    let err = purge_agree(&mut store, &reg, &admin2, &cid).unwrap_err();
    assert_eq!(err.code, ErrorCode::Exists);

    // 5. Only an offer that exists is signed (see the rules tests for one that is signed twice)
    let none = format!("p_{}", "0".repeat(64));
    let err = sign_decide(&mut store, &owner, &none, true, Some("ok"), false, now_ms()).unwrap_err();
    assert_eq!(err.code, ErrorCode::Unknown);

    // 6. Org-tree self-manager and 2-node cycle rejected
    builder_add(&mut store, &reg, &owner, &owner.key_id, Some("Owner"), None, None, None, None).unwrap();
    builder_add(&mut store, &reg, &owner, &admin2.key_id, Some("Admin2"), None, None, None, None).unwrap();
    let owner_p = reg.get(&owner.key_id).unwrap().person.clone();
    let admin2_p = reg.get(&admin2.key_id).unwrap().person.clone();
    assert_eq!(
        tree_set_manager(&store, &owner, &owner_p, Some(&owner_p)).unwrap_err().code,
        ErrorCode::Usage
    );
    tree_set_manager(&store, &owner, &admin2_p, Some(&owner_p)).unwrap();
    assert_eq!(
        tree_set_manager(&store, &owner, &owner_p, Some(&admin2_p)).unwrap_err().code,
        ErrorCode::Usage
    );

    // 7. Run & piece state-machine terminal guards + zero ledger pollution on unknown piece
    assert_eq!(run_open(&store, &owner, "pb-release", "v1.0", None).unwrap_err().code, ErrorCode::Unknown, "no such Playbook yet");
    orchard_work::playbooks::playbook_publish(&mut store, &owner, "pb-release", None, None, None, None).unwrap();
    let run = run_open(&store, &owner, "pb-release", "v1.0", None).unwrap();
    let piece = piece_open(&store, &owner, &run.id, "lint", None).unwrap();
    piece_judge(&mut store, &owner, &piece.id, true, Some("pass")).unwrap();
    assert_eq!(
        piece_judge(&mut store, &owner, &piece.id, false, Some("rejudge")).unwrap_err().code,
        ErrorCode::Exists
    );
    let rows_before = store.records.range(RUNS_LOG, 0, 1000).unwrap().len();
    assert_eq!(
        piece_judge(&mut store, &owner, "r_0000000000000000000000000000000000000000000000000000000000000000", true, None)
            .unwrap_err()
            .code,
        ErrorCode::Unknown
    );
    let rows_after = store.records.range(RUNS_LOG, 0, 1000).unwrap().len();
    assert_eq!(rows_before, rows_after, "unknown piece must not pollute RUNS_LOG");

    run_set_state(&store, &owner, &run.id, "run-close", false).unwrap();
    assert_eq!(
        run_set_state(&store, &owner, &run.id, "run-resume", false).unwrap_err().code,
        ErrorCode::NotAllowed
    );
    assert_eq!(
        piece_open(&store, &owner, &run.id, "late-piece", None).unwrap_err().code,
        ErrorCode::NotAllowed
    );

    let _ = fs::remove_dir_all(&base);
}

#[test]
fn test_loop3_vcs_backup_git_and_symlink_safety() {
    use orchard_net::git::{git_bundle, git_compare};
    use orchard_vcs::backup::backup_store;
    use orchard_vcs::work::{redo_line, undo_line};

    let (base, store_dir, work_dir, owner) = make_store("loop3-vcs");
    let mut store = Store::open(&store_dir, false).unwrap();

    // 1. Symlink inside working folder is NOT read/exfiltrated into store
    fs::write(work_dir.join("real.txt"), "safe content
").unwrap();
    #[cfg(unix)]
    {
        let secret_outside = base.join("outside_secret.txt");
        fs::write(&secret_outside, "TOP_SECRET_HOST_FILE
").unwrap();
        std::os::unix::fs::symlink(&secret_outside, work_dir.join("leak.txt")).unwrap();
    }
    let r1 = read_folder(&mut store, &work_dir, "main", "initial commit safe", &owner, now_ms()).unwrap();
    assert_eq!(r1.added, 1, "symlink must be skipped so host file is never exfiltrated");

    // 2. Git argument injection rejected in git_compare and git_bundle
    let err = git_compare(&store, &work_dir, "main", Some("--upload-pack=evil")).unwrap_err();
    assert_eq!(err.code, ErrorCode::Usage);
    let err = git_bundle(&store, "--exec=evil", &base.join("out.bundle")).unwrap_err();
    assert!(matches!(err.code, ErrorCode::Usage | ErrorCode::BadPath));

    // 3. Backup destination inside store directory is rejected (prevents infinite recursion)
    let nested_bk = store_dir.join("nested-backup");
    let err = backup_store(&store, &nested_bk).unwrap_err();
    assert_eq!(err.code, ErrorCode::BadPath);

    // 4. undo_line and redo_line respect StoreWriteLock (fail with Busy when lock held)
    fs::write(work_dir.join("real.txt"), "second version
").unwrap();
    read_folder(&mut store, &work_dir, "main", "second commit for undo", &owner, now_ms()).unwrap();
    let held = StoreWriteLock::acquire(&store_dir).unwrap();
    assert_eq!(undo_line(&store, "main", &owner, now_ms()).unwrap_err().code, ErrorCode::Busy);
    drop(held);
    let u = undo_line(&store, "main", &owner, now_ms()).unwrap();
    assert_eq!(u.kind, "undo");
    // What was taken back from a guarded line comes back only through its rules.
    assert_eq!(redo_line(&store, "main", &owner, now_ms()).unwrap_err().code, ErrorCode::NotAllowed);
    for text in ["one\n", "two\n"] {
        fs::write(work_dir.join("side.txt"), text).unwrap();
        read_folder(&mut store, &work_dir, "side", "a change of the side line", &owner, now_ms()).unwrap();
    }
    undo_line(&store, "side", &owner, now_ms()).unwrap();
    let held2 = StoreWriteLock::acquire(&store_dir).unwrap();
    assert_eq!(redo_line(&store, "side", &owner, now_ms()).unwrap_err().code, ErrorCode::Busy);
    drop(held2);
    let rd = redo_line(&store, "side", &owner, now_ms()).unwrap();
    assert_eq!(rd.kind, "redo");

    let _ = fs::remove_dir_all(&base);
}

#[test]
fn test_loop4_http_sync_store_id_guard_and_mcp_bounds() {
    use orchard_net::mcp::call_tool;
    use orchard_net::server::remote_add;
    use orchard_net::sync::sync_from_remote;

    // 1. Two DISTINCT stores: HTTP sync from Store A into Store B MUST be rejected (no cross-store corruption!)
    let (base_a, store_a, work_a, owner_a) = make_store("loop4-a");
    let (base_b, store_b, _work_b, owner_b) = make_store("loop4-b");
    {
        let mut sa = Store::open(&store_a, false).unwrap();
        fs::write(work_a.join("a.txt"), "from store A
").unwrap();
        read_folder(&mut sa, &work_a, "main", "commit on store A", &owner_a, now_ms()).unwrap();
    }
    let (srv_url, _srv_handle) = start_server_background_with_token(&store_a, "127.0.0.1", 0, None).unwrap();
    let http_url = if srv_url.starts_with("http://") { srv_url.clone() } else { format!("http://{srv_url}") };
    remote_add(&store_b, "foreign", &http_url, None).unwrap();
    let err = sync_from_remote(&store_b, Some("foreign"), Some(&owner_b)).unwrap_err();
    assert_eq!(err.code, ErrorCode::Usage, "HTTP sync from different store_id must fail");
    // Verify Store B still has 0 changes and passes deep verify!
    let sb = Store::open(&store_b, true).unwrap();
    assert_eq!(sb.records.range("changes", 0, 100).unwrap().len(), 0);
    assert!(orchard_vcs::verify::verify_store(&sb, true).unwrap().ok);

    // 2. MCP write tools reject missing required arguments and missing signer key
    let err = call_tool(&store_b, "orchard_offer", &serde_json::json!({}), None).unwrap_err();
    assert_eq!(err.code, ErrorCode::NotAllowed);
    let err = call_tool(&store_b, "orchard_offer", &serde_json::json!({}), Some(&owner_b)).unwrap_err();
    assert_eq!(err.code, ErrorCode::Usage);
    let err = call_tool(&store_b, "orchard_keep", &serde_json::json!({"text": "   "}), Some(&owner_b)).unwrap_err();
    assert_eq!(err.code, ErrorCode::Usage);

    let _ = fs::remove_dir_all(&base_a);
    let _ = fs::remove_dir_all(&base_b);
}

#[test]
fn test_loop5_chaos_tamper_detection_and_recovery() {
    use orchard_vcs::backup::{backup_store, restore_store};
    use orchard_vcs::verify::verify_store;

    let (base, store_dir, work_dir, owner) = make_store("loop5-chaos");
    {
        let mut store = Store::open(&store_dir, false).unwrap();
        fs::write(work_dir.join("ledger.txt"), "immutable audit record 2026
").unwrap();
        read_folder(&mut store, &work_dir, "main", "commit immutable ledger", &owner, now_ms()).unwrap();
    }

    // Take a clean backup before tampering
    let bk_dir = base.join("clean-backup");
    {
        let store = Store::open(&store_dir, true).unwrap();
        backup_store(&store, &bk_dir).unwrap();
    }

    // 1. Tamper with a pack file inside the backup and prove restore_store rejects AND cleans up dest!
    let tampered_bk = base.join("tampered-backup");
    {
        let store = Store::open(&store_dir, true).unwrap();
        backup_store(&store, &tampered_bk).unwrap();
    }
    let packs_dir = tampered_bk.join("files").join("packs");
    let mut flipped = false;
    for entry in fs::read_dir(&packs_dir).unwrap().flatten() {
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) == Some("pack") {
            let mut data = fs::read(&p).unwrap();
            if let Some(last) = data.last_mut() {
                *last ^= 0xFF;
                fs::write(&p, &data).unwrap();
                flipped = true;
                break;
            }
        }
    }
    assert!(flipped, "expected at least one .pack file to tamper with");

    let restore_bad = base.join("restore-should-fail");
    let err = restore_store(&tampered_bk, &restore_bad).unwrap_err();
    assert_eq!(err.code, ErrorCode::Damaged, "tampered pack must fail restore verify");
    assert!(!restore_bad.exists(), "failed restore must clean up partial destination dir");

    // 2. Tamper directly with a live store's pack file and prove verify_store(deep) + repair_plan catch it
    let live_packs = store_dir.join("files").join("packs");
    for entry in fs::read_dir(&live_packs).unwrap().flatten() {
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) == Some("pack") {
            let mut data = fs::read(&p).unwrap();
            if let Some(last) = data.last_mut() {
                *last ^= 0xAA;
                fs::write(&p, &data).unwrap();
                break;
            }
        }
    }
    let corrupted_store = Store::open(&store_dir, true).unwrap();
    let vrep = verify_store(&corrupted_store, true).unwrap();
    assert!(!vrep.ok, "deep verify must catch bit-flipped pack");
    assert!(!vrep.problems.is_empty());
    let plan = repair_plan(&corrupted_store).unwrap();
    assert!(!plan.ok, "repair_plan must report unhealthy store");

    // 3. Clean backup still restores and verifies 100% healthy!
    let restore_ok = base.join("restore-clean");
    restore_store(&bk_dir, &restore_ok).unwrap();
    let healthy_store = Store::open(&restore_ok, true).unwrap();
    assert!(verify_store(&healthy_store, true).unwrap().ok);

    let _ = fs::remove_dir_all(&base);
}

#[test]
fn test_loop6_production_perimeter_origin_ratelimit_anchors_and_keys() {
    use orchard_core::keys::{load_key_file, save_key_file};
    use orchard_net::server::start_server_background_with_limit;
    use orchard_vcs::verify::{export_anchors, verify_against_anchors};
    use std::io::{Read, Write};
    use std::net::TcpStream;

    let (base, store_dir, work_dir, owner) = make_store("loop6-perim");
    {
        let mut store = Store::open(&store_dir, false).unwrap();
        fs::write(work_dir.join("prod.rs"), "pub fn prod() -> bool { true }
").unwrap();
        read_folder(&mut store, &work_dir, "main", "initial prod commit", &owner, now_ms()).unwrap();
    }

    // 1. Non-loopback bind without bearer token is refused with ErrorCode::NotAllowed
    let err = start_server_background_with_token(&store_dir, "0.0.0.0", 0, None).unwrap_err();
    assert_eq!(err.code, ErrorCode::NotAllowed, "non-loopback bind without token must fail");

    // 2. Origin header validation (evil cross-origin -> 403, localhost origin -> 200) + Per-IP rate limiter (-> 429)
    let (addr, _handle) = start_server_background_with_limit(&store_dir, "127.0.0.1", 0, None, 3).unwrap();
    let send_raw = |origin: Option<&str>| -> String {
        let mut s = TcpStream::connect(&addr).unwrap();
        let mut req = format!("GET /status HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n");
        if let Some(o) = origin {
            req.push_str(&format!("Origin: {o}\r\n"));
        }
        req.push_str("\r\n");
        s.write_all(req.as_bytes()).unwrap();
        let mut resp = String::new();
        let _ = s.read_to_string(&mut resp);
        resp
    };
    let r_evil = send_raw(Some("https://evil.example"));
    assert!(r_evil.starts_with("HTTP/1.1 403"), "cross-origin must be 403, got: {r_evil}");
    let r_local = send_raw(Some("http://127.0.0.1:5173"));
    assert!(r_local.starts_with("HTTP/1.1 200"), "localhost origin must be 200, got: {r_local}");
    let r_ok3 = send_raw(None);
    assert!(r_ok3.starts_with("HTTP/1.1 200"), "3rd req within limit must be 200, got: {r_ok3}");
    let r_429 = send_raw(None);
    assert!(r_429.starts_with("HTTP/1.1 429"), "4th req exceeding limit=3 must be 429, got: {r_429}");

    // 3. External Witness Anchors: export -> verify passes -> split-view store rewrite caught!
    let store = Store::open(&store_dir, true).unwrap();
    let anchors = export_anchors(&store).unwrap();
    assert!(verify_against_anchors(&store, &anchors).unwrap().is_empty());

    // Simulate a split-view / rewritten store with a different history from scratch
    let (base2, store_dir2, work_dir2, owner2) = make_store("loop6-split");
    {
        let mut store2 = Store::open(&store_dir2, false).unwrap();
        fs::write(work_dir2.join("prod.rs"), "pub fn prod() -> bool { false }
").unwrap();
        read_folder(&mut store2, &work_dir2, "main", "rewritten history", &owner2, now_ms()).unwrap();
    }
    let store2 = Store::open(&store_dir2, true).unwrap();
    let probs_split = verify_against_anchors(&store2, &anchors).unwrap();
    assert!(!probs_split.is_empty(), "split-view rewritten store must fail external anchor verify");

    // Also test same store_id with tampered anchored chain hash
    let mut tampered_anchors = anchors.clone();
    if let Some(entry) = tampered_anchors.logs.get_mut("changes") {
        entry.chain = "0".repeat(64);
    }
    let probs_chain = verify_against_anchors(&store, &tampered_anchors).unwrap();
    assert!(!probs_chain.is_empty(), "mismatched chain hash must fail external anchor verify");

    // 4. Keyring safety: saved key has 0o600 permissions and chmod 644 is rejected with KeyUnsafe
    let kdir = base.join("keys");
    let kfile = save_key_file(&kdir, "prod-key", &owner, Some("s3cr3t-pass")).unwrap();
    let loaded = load_key_file(&kfile, Some("s3cr3t-pass"), &[store_dir.as_path()]).unwrap();
    assert_eq!(loaded.key_id, owner.key_id);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(&kfile).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "private key must be 0o600");
        fs::set_permissions(&kfile, fs::Permissions::from_mode(0o644)).unwrap();
        let err = load_key_file(&kfile, Some("s3cr3t-pass"), &[]).err().expect("world-readable key must fail");
        assert_eq!(err.code, ErrorCode::KeyUnsafe, "world-readable key must be rejected");
    }

    let _ = fs::remove_dir_all(&base);
    let _ = fs::remove_dir_all(&base2);
}

#[test]
fn test_loop7_jwt_oauth_tls_guard_mcp_sandbox_and_write_queue() {
    use orchard_core::keyring::{os_keyring_available, KeyBackend};
    use orchard_net::auth::{mint_eddsa_jwt, verify_eddsa_jwt, JwtVerifierConfig};
    use orchard_net::mcp::call_tool;
    use orchard_net::server::start_server_background_with_jwt;
    use std::io::{Read, Write};
    use std::net::TcpStream;

    let (base, store_dir, work_dir, owner) = make_store("loop7-prod");
    {
        let mut store = Store::open(&store_dir, false).unwrap();
        fs::write(work_dir.join("app.rs"), "pub fn ok() -> i32 { 1 }
").unwrap();
        read_folder(&mut store, &work_dir, "main", "loop 7 init commit", &owner, now_ms()).unwrap();
    }

    // 1. OAuth 2.1 / RFC 8037 EdDSA JWT minting & verification (audience, issuer, scope, expiry)
    let now_s = now_ms() / 1000;
    let jwt_cfg = JwtVerifierConfig {
        public_key: owner.public_key,
        issuer: "https://idp.example".to_string(),
        audience: "orchard-sync".to_string(),
        required_scope: Some("orchard:read".to_string()),
    };
    let good_jwt = mint_eddsa_jwt(&owner, "https://idp.example", "alice", "orchard-sync", "orchard:read", 300, now_s).unwrap();
    let claims = verify_eddsa_jwt(&good_jwt, &jwt_cfg, now_s).unwrap();
    assert_eq!(claims.sub, "alice");
    // Expired JWT rejected
    assert_eq!(verify_eddsa_jwt(&good_jwt, &jwt_cfg, now_s + 301).unwrap_err().code, ErrorCode::NotAllowed);
    // Wrong audience rejected
    let bad_aud = mint_eddsa_jwt(&owner, "https://idp.example", "alice", "wrong-aud", "orchard:read", 300, now_s).unwrap();
    assert_eq!(verify_eddsa_jwt(&bad_aud, &jwt_cfg, now_s).unwrap_err().code, ErrorCode::NotAllowed);
    // Missing scope rejected
    let bad_scope = mint_eddsa_jwt(&owner, "https://idp.example", "alice", "orchard-sync", "other:scope", 300, now_s).unwrap();
    assert_eq!(verify_eddsa_jwt(&bad_scope, &jwt_cfg, now_s).unwrap_err().code, ErrorCode::NotAllowed);

    // 2. HTTP Server with EdDSA JWT + require_tls_header (426 without X-Forwarded-Proto: https, 401 without JWT, 200 with both)
    let (addr, _h) = start_server_background_with_jwt(&store_dir, "127.0.0.1", 0, None, Some(jwt_cfg), 100, true).unwrap();
    let send = |headers: &str| -> String {
        let mut s = TcpStream::connect(&addr).unwrap();
        let req = format!("GET /status HTTP/1.1\r\nHost: {addr}\r\n{headers}Connection: close\r\n\r\n");
        s.write_all(req.as_bytes()).unwrap();
        let mut resp = String::new();
        let _ = s.read_to_string(&mut resp);
        resp
    };
    assert!(send("").starts_with("HTTP/1.1 426"), "plaintext without X-Forwarded-Proto: https must be 426");
    assert!(send("X-Forwarded-Proto: https\r\n").starts_with("HTTP/1.1 401"), "missing JWT must be 401");
    let ok_resp = send(&format!("X-Forwarded-Proto: https\r\nAuthorization: Bearer {good_jwt}\r\n"));
    assert!(ok_resp.starts_with("HTTP/1.1 200"), "valid JWT + https header must be 200, got: {ok_resp}");

    // 3. MCP path traversal in arguments rejected by sandbox guard
    let err = call_tool(&store_dir, "orchard_note_links", &serde_json::json!({"path": "../../etc/passwd"}), None).unwrap_err();
    assert_eq!(err.code, ErrorCode::BadPath);

    // 4. Concurrent write-queue backoff: 2nd writer waits for 1st writer to release lock and succeeds!
    let lock1 = StoreWriteLock::acquire_with_wait(&store_dir, 0).unwrap();
    let sd_clone = store_dir.clone();
    let waiter = std::thread::spawn(move || {
        StoreWriteLock::acquire_with_wait(&sd_clone, 2000).is_ok()
    });
    std::thread::sleep(Duration::from_millis(60));
    drop(lock1);
    assert!(waiter.join().unwrap(), "queued 2nd writer must acquire lock after 1st releases");

    // 5. OS keyring detection API is callable & returns deterministic backend
    let _ = os_keyring_available();
    assert_eq!(KeyBackend::from_env(), KeyBackend::Auto);

    let _ = fs::remove_dir_all(&base);
}

/// Loop 8: RFC 7517 JWKS key rotation + jti revocation, Prometheus /metrics + SIEM JSONL log +
/// graceful shutdown drain, monotonic anti-rollback witness mirroring, 10,000-iteration parser
/// fuzz harness, and 16-thread concurrent writer stress test.
#[test]
fn test_loop8_jwks_jti_revocation_metrics_siem_graceful_shutdown_witness_mirror_fuzz_and_stress() {
    use orchard_core::delta::apply_delta;
    use orchard_core::enc::decode;
    use orchard_core::keyring::sign_via_external_hook;
    use orchard_core::keys::KeySigner;
    use orchard_core::paths::split_path;
    use orchard_net::auth::{
        mint_eddsa_jwt_with_jti, verify_eddsa_jwt, verify_eddsa_jwt_with_jwks, JtiRevocationList,
        JwksKeySet, JwtVerifierConfig,
    };
    use orchard_net::server::start_server_managed;
    use orchard_vcs::verify::{replicate_anchors_to_path, verify_store};
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    let base = std::env::temp_dir().join(format!("orchard-ent-loop8-{}", orchard_core::ledger::now_ms()));
    std::fs::create_dir_all(&base).unwrap();
    let store_dir = base.join("store");
    let work_dir = base.join("work");
    std::fs::create_dir_all(&work_dir).unwrap();
    let owner = KeySigner::generate();
    let mut store = Store::init(&store_dir, "loop8-store", "code", &owner.public_key, 1_700_000_000_000).unwrap();
    std::fs::write(work_dir.join("seed.txt"), b"seed\n").unwrap();
    read_folder(&mut store, &work_dir, "main", "initial loop8 seed", &owner, 1_700_000_000_100).unwrap();

    // 1. RFC 7517 JWKS multi-key rotation & jti revocation denylist
    let k1 = KeySigner::generate();
    let k2 = KeySigner::generate();
    let mut jwks = JwksKeySet::new();
    jwks.insert(k1.key_id.clone(), k1.public_key);
    jwks.insert(k2.key_id.clone(), k2.public_key);
    let jwks_json = jwks.to_jwks_json().unwrap();
    let parsed_jwks = JwksKeySet::parse_json(&jwks_json).unwrap();
    assert_eq!(parsed_jwks.len(), 2);

    let now_s = orchard_core::ledger::now_ms() / 1000;
    let tok1 = mint_eddsa_jwt_with_jti(
        &k1,
        "https://idp.example",
        "alice",
        "orchard-sync",
        "orchard:read",
        300,
        now_s,
        Some("jti-001"),
    )
    .unwrap();
    let tok2 = mint_eddsa_jwt_with_jti(
        &k2,
        "https://idp.example",
        "bob",
        "orchard-sync",
        "orchard:read",
        300,
        now_s,
        Some("jti-002"),
    )
    .unwrap();
    let mut denylist = JtiRevocationList::new();
    assert_eq!(
        verify_eddsa_jwt_with_jwks(
            &tok1,
            &parsed_jwks,
            "https://idp.example",
            "orchard-sync",
            Some("orchard:read"),
            Some(&denylist),
            now_s,
        )
        .unwrap()
        .sub,
        "alice"
    );
    assert_eq!(
        verify_eddsa_jwt_with_jwks(
            &tok2,
            &parsed_jwks,
            "https://idp.example",
            "orchard-sync",
            Some("orchard:read"),
            Some(&denylist),
            now_s,
        )
        .unwrap()
        .sub,
        "bob"
    );
    // Revoke jti-001 -> must be rejected immediately while jti-002 still works
    denylist.revoke("jti-001");
    let rev_err = verify_eddsa_jwt_with_jwks(
        &tok1,
        &parsed_jwks,
        "https://idp.example",
        "orchard-sync",
        Some("orchard:read"),
        Some(&denylist),
        now_s,
    )
    .unwrap_err();
    assert_eq!(rev_err.code, ErrorCode::NotAllowed);
    assert!(rev_err.message.contains("revoked"));

    // 2. Managed HTTP server: Prometheus /metrics, SIEM JSONL access log, and graceful shutdown
    let access_log = base.join("siem-access.jsonl");
    let handle = start_server_managed(
        &store_dir,
        "127.0.0.1",
        0,
        Some("loop8-secret".into()),
        None,
        100,
        false,
        Some(access_log.clone()),
    )
    .unwrap();
    let addr = handle.addr.clone();

    let send_raw = |req: &str| -> String {
        let mut s = TcpStream::connect(&addr).unwrap();
        s.write_all(req.as_bytes()).unwrap();
        let mut buf = String::new();
        let _ = s.read_to_string(&mut buf);
        buf
    };
    // Unauthenticated /status -> 401 (increments denied_total + SIEM log)
    let r401 = send_raw("GET /status HTTP/1.1\r\nHost: localhost\r\n\r\n");
    assert!(r401.starts_with("HTTP/1.1 401"));
    // Authenticated /metrics -> 200 Prometheus text
    let r_met = send_raw(
        "GET /metrics HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer loop8-secret\r\n\r\n",
    );
    assert!(r_met.starts_with("HTTP/1.1 200"));
    assert!(r_met.contains("orchard_http_requests_total"));
    assert!(r_met.contains("orchard_http_denied_total 1"));

    // Graceful shutdown & drain
    handle.stop_and_drain(Duration::from_secs(2));
    assert!(TcpStream::connect(&addr).is_err(), "server must stop accepting after drain");

    // Verify SIEM JSONL log wrote valid JSON lines. The server answers first and writes the line
    // after, so the log is only complete once the drain above has waited for every request.
    let siem_raw = std::fs::read_to_string(&access_log).unwrap();
    let siem_lines: Vec<&str> = siem_raw.lines().collect();
    assert!(siem_lines.len() >= 2);
    let parsed_first: serde_json::Value = serde_json::from_str(siem_lines[0]).unwrap();
    assert_eq!(parsed_first["status"], 401);
    assert_eq!(parsed_first["denied_reason"], "unauthorized");

    // 3. Monotonic Anti-Rollback Witness Mirroring
    let inside_mirror = store_dir.join("bad-mirror.json");
    assert_eq!(
        replicate_anchors_to_path(&store, &inside_mirror).unwrap_err().code,
        ErrorCode::NotAllowed
    );
    let outside_mirror = base.join("witness-mirror/anchors.json");
    let snap1 = replicate_anchors_to_path(&store, &outside_mirror).unwrap();
    assert!(!snap1.logs.is_empty());
    // Corrupt the mirrored chain hash to simulate a rollback/equivocation mismatch -> must refuse!
    let mut bad_snap = snap1.clone();
    if let Some((_, entry)) = bad_snap.logs.iter_mut().next() {
        entry.chain = "00".repeat(32);
    }
    std::fs::write(&outside_mirror, serde_json::to_string(&bad_snap).unwrap()).unwrap();
    assert_eq!(
        replicate_anchors_to_path(&store, &outside_mirror).unwrap_err().code,
        ErrorCode::Damaged
    );

    // 4. External hardware signer hook validation
    assert_eq!(
        sign_via_external_hook("bad\ncmd", b"hello").unwrap_err().code,
        ErrorCode::Usage
    );

    // 5. 10,000-iteration deterministic fuzz harness (zero panics across all binary/text parsers)
    let mut rng: u64 = 0x9E37_79B9_7F4A_7C15;
    let next_u64 = |state: &mut u64| -> u64 {
        let mut x = *state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        *state = x;
        x
    };
    let dummy_cfg = JwtVerifierConfig {
        public_key: k1.public_key,
        issuer: "https://idp.example".into(),
        audience: "orchard-sync".into(),
        required_scope: None,
    };
    for i in 0..10_000usize {
        let len = (next_u64(&mut rng) % 64) as usize;
        let mut buf = vec![0u8; len];
        for b in &mut buf {
            *b = (next_u64(&mut rng) & 0xFF) as u8;
        }
        let _ = decode(&buf);
        let _ = apply_delta(b"base payload for delta fuzzing", &buf, None);
        if i % 4 == 0 {
            let s = String::from_utf8_lossy(&buf);
            let _ = verify_eddsa_jwt(&s, &dummy_cfg, now_s);
            let _ = split_path(&s);
        }
    }

    // 6. 16-thread concurrent writer stress test with bounded lock queueing
    let stress_store_dir = base.join("stress-store");
    let stress_owner = KeySigner::generate();
    let _ = Store::init(&stress_store_dir, "stress-store", "code", &stress_owner.public_key, 1_700_000_000_000).unwrap();
    std::env::set_var("ORCHARD_LOCK_WAIT_MS", "15000");
    let successes = Arc::new(Mutex::new(0usize));
    let mut handles = Vec::new();
    for tid in 0..16usize {
        let sdir = stress_store_dir.clone();
        let wdir = base.join(format!("stress-work-{tid}"));
        std::fs::create_dir_all(&wdir).unwrap();
        let signer = stress_owner.clone();
        let ok_cnt = Arc::clone(&successes);
        handles.push(std::thread::spawn(move || {
            let mut st = Store::open(&sdir, false).unwrap();
            std::fs::write(wdir.join(format!("f{tid}.txt")), format!("thread {tid}\n")).unwrap();
            read_folder(&mut st, &wdir, "main", &format!("stress-commit-{tid}"), &signer, 1_700_000_001_000 + (tid as i64)).unwrap();
            *ok_cnt.lock().unwrap() += 1;
        }));
    }
    for h in handles {
        h.join().unwrap();
    }
    std::env::remove_var("ORCHARD_LOCK_WAIT_MS");
    assert_eq!(*successes.lock().unwrap(), 16, "all 16 concurrent writers must succeed");
    let verified = Store::open(&stress_store_dir, true).unwrap();
    let report = verify_store(&verified, true).unwrap();
    assert!(report.ok, "stress store must pass deep verify: {:?}", report.problems);

    let _ = std::fs::remove_dir_all(&base);
}

/// Loop 9: Hierarchical Multi-Store Node Router (Hands-only, never-Legs isolation),
/// zero-restart mtime JWKS key rotation + jti revocation cut-off, and shell-free external
/// witness anchor hook (`push_anchors_via_hook`).
#[test]
fn test_loop9_hierarchical_node_router_hot_reload_jwks_jti_and_witness_hook() {
    use orchard_core::keys::KeySigner;
    use orchard_net::auth::{mint_eddsa_jwt_with_jti, HotReloadAuthState, JwksKeySet};
    use orchard_net::server::{start_node_router_managed, NodeRouterConfig};
    use orchard_vcs::verify::{export_anchors, push_anchors_via_hook};
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::sync::Arc;
    use std::time::Duration;

    let base = std::env::temp_dir().join(format!(
        "orchard-ent-loop9-{}",
        orchard_core::ledger::now_ms()
    ));
    let nodes_root = base.join("nodes");
    let hands_store = nodes_root.join("acme/hands/video-project");
    let legs_store = nodes_root.join("acme/legs/finance-project");
    std::fs::create_dir_all(&hands_store).unwrap();
    std::fs::create_dir_all(&legs_store).unwrap();

    let owner = KeySigner::generate();
    let st_hands = Store::init(
        &hands_store,
        "acme-hands-video",
        "code",
        &owner.public_key,
        1_700_000_000_000,
    )
    .unwrap();
    let _st_legs = Store::init(
        &legs_store,
        "acme-legs-finance",
        "code",
        &owner.public_key,
        1_700_000_000_000,
    )
    .unwrap();

    // Setup initial JWKS with k1 + empty jti denylist
    let k1 = KeySigner::generate();
    let k2 = KeySigner::generate();
    let jwks_file = base.join("jwks.json");
    let jti_file = base.join("jti-denylist.txt");
    let mut jwks1 = JwksKeySet::new();
    jwks1.insert(k1.key_id.clone(), k1.public_key);
    std::fs::write(&jwks_file, jwks1.to_jwks_json().unwrap()).unwrap();
    std::fs::write(&jti_file, "# revoked token ids\n").unwrap();

    let auth_state = Arc::new(HotReloadAuthState::load(jwks_file.clone(), Some(jti_file.clone())).unwrap());
    let handle = start_node_router_managed(
        "127.0.0.1",
        0,
        NodeRouterConfig {
            nodes_root: nodes_root.clone(),
            issuer: "https://idp.acme.example".into(),
            audience: "orchard-nervous-system".into(),
            auth: auth_state,
            rate_limit_per_min: 100,
            require_tls_header: false,
            access_log_path: None,
        },
    )
    .unwrap();
    let addr = handle.addr.clone();

    let send_get = |path: &str, tok: &str| -> String {
        let mut s = TcpStream::connect(&addr).unwrap();
        let req = format!(
            "GET {path} HTTP/1.1\r\nHost: localhost\r\nAuthorization: Bearer {tok}\r\n\r\n"
        );
        s.write_all(req.as_bytes()).unwrap();
        let mut buf = String::new();
        let _ = s.read_to_string(&mut buf);
        buf
    };

    let now_s = orchard_core::ledger::now_ms() / 1000;
    let hands_tok = mint_eddsa_jwt_with_jti(
        &k1,
        "https://idp.acme.example",
        "designer-1",
        "orchard-nervous-system",
        "node:acme/hands/video-project",
        300,
        now_s,
        Some("jti-hands-1"),
    )
    .unwrap();

    // 1. Hands JWT reaches Hands store -> 200 OK
    let ok_resp = send_get("/node/acme/hands/video-project/status", &hands_tok);
    assert!(ok_resp.starts_with("HTTP/1.1 200"), "got: {ok_resp}");
    assert!(ok_resp.contains("acme-hands-video"));

    // 2. Hands JWT tries to reach Legs store -> 403 Forbidden (zero cross-team bleed!)
    let bleed_resp = send_get("/node/acme/legs/finance-project/status", &hands_tok);
    assert!(bleed_resp.starts_with("HTTP/1.1 403"), "got: {bleed_resp}");

    // 3. Path traversal rejected -> 400 Bad Request
    let trav_resp = send_get("/node/acme/hands/../../etc/status", &hands_tok);
    assert!(trav_resp.starts_with("HTTP/1.1 400"), "got: {trav_resp}");

    // 4. Zero-restart JWKS key rotation: sleep briefly so mtime advances, rotate to k2
    std::thread::sleep(Duration::from_millis(20));
    let mut jwks2 = JwksKeySet::new();
    jwks2.insert(k2.key_id.clone(), k2.public_key);
    std::fs::write(&jwks_file, jwks2.to_jwks_json().unwrap()).unwrap();
    let k2_tok = mint_eddsa_jwt_with_jti(
        &k2,
        "https://idp.acme.example",
        "designer-2",
        "orchard-nervous-system",
        "node:acme/hands/*",
        300,
        now_s,
        Some("jti-kill-99"),
    )
    .unwrap();
    let rot_resp = send_get("/node/acme/hands/video-project/status", &k2_tok);
    assert!(rot_resp.starts_with("HTTP/1.1 200"), "rotated key should pass: {rot_resp}");

    // 5. Zero-restart jti revocation cut-off: append jti-kill-99 -> immediate 401!
    std::thread::sleep(Duration::from_millis(20));
    std::fs::write(&jti_file, "jti-kill-99\n").unwrap();
    let kill_resp = send_get("/node/acme/hands/video-project/status", &k2_tok);
    assert!(kill_resp.starts_with("HTTP/1.1 401"), "revoked jti must fail: {kill_resp}");

    handle.stop_and_drain(Duration::from_secs(2));

    // 6. Shell-free external witness anchor hook (`push_anchors_via_hook`)
    let snap = export_anchors(&st_hands).unwrap();
    assert_eq!(
        push_anchors_via_hook("bad\nhook", &snap).unwrap_err().code,
        ErrorCode::Usage
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let out_file = base.join("witness-received.json");
        let script = base.join("witness-hook.sh");
        std::fs::write(&script, format!("#!/bin/sh\ncat > \"{}\"\n", out_file.display())).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
        push_anchors_via_hook(script.to_str().unwrap(), &snap).unwrap();
        let received = std::fs::read_to_string(&out_file).unwrap();
        assert!(received.contains(&snap.store_id));
    }

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn test_loop10_multi_agent_isolation_fixes() {
    let (base, store_dir, work_dir, director) = make_store("loop10-isolation");
    let mut store = Store::open(&store_dir, false).unwrap();

    let manager = KeySigner::generate();
    let lead = KeySigner::generate();
    let employee = KeySigner::generate();

    let add_key = |store: &Store,
                   signer: &KeySigner,
                   key: &KeySigner,
                   name: &str,
                   person: &str,
                   kind: &str,
                   role: &str| {
        let mut body = BTreeMap::new();
        body.insert("key".into(), Value::Bytes(key.public_key.to_vec()));
        body.insert("name".into(), Value::Text(name.into()));
        body.insert("person".into(), Value::Text(person.into()));
        body.insert("kind".into(), Value::Text(kind.into()));
        body.insert("roles".into(), Value::List(vec![Value::Text(role.into())]));
        body.insert("rights".into(), Value::List(vec![]));
        let (_, vault) = orchard_core::seal::generate_vault_key();
        body.insert("vault".into(), if role == "admin" { Value::Bytes(vault.to_vec()) } else { Value::Null });
        append_key_event(&store.records, &store.id, signer, "add", body, 1000).unwrap()
    };
    add_key(&store, &director, &manager, "Manager", "p-manager", "person", "admin");
    add_key(&store, &director, &lead, "Lead", "p-lead", "person", "reviewer");
    add_key(&store, &director, &employee, "Employee", "p-emp", "actor", "contributor");

    // Seed main as Director (owner)
    fs::write(work_dir.join("README.md"), b"# Scion-orchard\n").unwrap();
    read_folder(&mut store, &work_dir, "main", "initial seed commit by director", &director, 1010).unwrap();

    // Gap 2: Employee (actor/contributor) AND Lead (reviewer, non-owner) cannot land directly on guarded `main`
    fs::write(work_dir.join("README.md"), b"# Hijacked\n").unwrap();
    let err = read_folder(&mut store, &work_dir, "main", "employee bypass guarded main", &employee, 1020).unwrap_err();
    assert_eq!(err.code, ErrorCode::NotAllowed);
    let offered = read_folder(&mut store, &work_dir, "main", "lead bypass guarded main", &lead, 1021).unwrap();
    assert_eq!((offered.state.as_str(), offered.change.as_str()), ("held", ""), "the change of the lead waits for votes");

    // An AI actor has no access of its own: nothing lands without a live grant of its builder.
    let err = read_folder(&mut store, &work_dir, "emp-feat", "no grant yet", &employee, 1022).unwrap_err();
    assert_eq!(err.code, ErrorCode::NotAllowed);
    let human = KeySigner::generate();
    add_key(&store, &director, &human, "Human", "p-emp", "person", "contributor");
    let reg = load_checked_register(&store.records, &store.id, &store.genesis.owner).unwrap();
    actor_define(&mut store, &director, "coder", Some("writes code")).unwrap();
    actor_add(&mut store, &reg, &human, &employee.key_id, "coder", None).unwrap();
    grant_give(&store, &human, &employee.key_id, 30, None, vec![], None).unwrap();

    // With the grant it lands on an unguarded side line
    read_folder(&mut store, &work_dir, "emp-feat", "employee feature on side line", &employee, now_ms()).unwrap();

    // Gap 3: HIDDEN_CONTENT cannot be re-committed on any line
    let sensitive_bytes = b"TOP-SECRET-CUSTOMER-TOKEN-9999999999\n";
    let cid = orchard_core::content::put_bytes(&mut store.files, sensitive_bytes).unwrap();
    store.files.flush().unwrap();
    let reg = load_checked_register(&store.records, &store.id, &store.genesis.owner).unwrap();
    hide_content(&mut store, &reg, &manager, &cid, "remove leaked token").unwrap();

    fs::write(work_dir.join("recommit.txt"), sensitive_bytes).unwrap();
    let err = read_folder(&mut store, &work_dir, "emp-hidden", "recommit hidden content bytes", &employee, now_ms()).unwrap_err();
    assert_eq!(err.code, ErrorCode::HiddenContent);
    fs::remove_file(work_dir.join("recommit.txt")).unwrap();

    // Gap 4: Legal hold cannot be ended by the same admin who set it, but CAN be ended by a second admin
    let hold = hold_set(&mut store, &manager, "store", "", Some("litigation hold")).unwrap();
    let err = orchard_governance::hidden::hold_end(&mut store, &manager, &hold.id, Some("self lift")).unwrap_err();
    assert_eq!(err.code, ErrorCode::NotAllowed);
    orchard_governance::hidden::hold_end(&mut store, &director, &hold.id, Some("second admin lift")).unwrap();

    // Gap 1: Unauthorized non-owner key-event mutation is rejected by load_checked_register AND verify_store(deep=true)
    let mut bad_body = BTreeMap::new();
    bad_body.insert(
        "id".into(),
        Value::Bytes(orchard_core::hash::id_to_bytes(&lead.key_id, Some(orchard_core::hash::Domain::Key)).unwrap()),
    );
    bad_body.insert("roles".into(), Value::List(vec![Value::Text("admin".into())]));
    bad_body.insert("rights".into(), Value::List(vec![]));
    append_key_event(&store.records, &store.id, &employee, "set", bad_body, 1040).unwrap();

    let reg_err = load_checked_register(&store.records, &store.id, &store.genesis.owner).unwrap_err();
    assert_eq!(reg_err.code, ErrorCode::Damaged);

    let report = orchard_vcs::verify::verify_store(&store, true).unwrap();
    assert!(!report.ok, "verify --deep must fail on unauthorized key mutation");

    let _ = fs::remove_dir_all(&base);
}

#[test]
fn test_loop11_rs_js_security_and_cli_parity() {
    use orchard_core::enc::Value;
    use orchard_core::registry::append_key_event;
    use orchard_core::registry::load_checked_register;
    use orchard_governance::people::{builder_add, builder_set_off};
    use orchard_governance::rights::{access_set, restricted_add};
    use orchard_net::ci::{ci_export_for_key, outbound_log};
    use orchard_net::git::git_bundle_for_key;

    let (base, store_dir, work_dir, director) = make_store("loop11-parity");
    let mut store = Store::open(&store_dir, false).unwrap();

    // Register an eng_lead (maintainer) and hr_lead (admin)
    let eng_lead = KeySigner::generate();
    let hr_lead = KeySigner::generate();
    let add_key = |store: &Store, owner: &KeySigner, target: &KeySigner, name: &str, person: &str, role: &str| {
        let mut body = BTreeMap::new();
        body.insert("key".into(), Value::Bytes(target.public_key.to_vec()));
        body.insert("name".into(), Value::Text(name.into()));
        body.insert("person".into(), Value::Text(person.into()));
        body.insert("kind".into(), Value::Text("person".into()));
        body.insert("roles".into(), Value::List(vec![Value::Text(role.into())]));
        body.insert("rights".into(), Value::List(vec![]));
        body.insert("vault".into(), Value::Null);
        append_key_event(&store.records, &store.id, owner, "add", body, 1000).unwrap();
    };
    add_key(&store, &director, &eng_lead, "EngLead", "eng-lead", "maintainer");
    add_key(&store, &director, &hr_lead, "HrLead", "hr-lead", "admin");
    let reg = load_checked_register(&store.records, &store.id, &store.genesis.owner).unwrap();
    builder_add(&mut store, &reg, &director, &eng_lead.key_id, Some("Eng Lead"), None, None, None, None).unwrap();
    builder_add(&mut store, &reg, &director, &hr_lead.key_id, Some("HR Lead"), None, None, None, None).unwrap();

    // Commit eng/app.rs, hr/README.md, and hr/payroll.csv
    fs::create_dir_all(work_dir.join("eng")).unwrap();
    fs::create_dir_all(work_dir.join("hr")).unwrap();
    fs::write(work_dir.join("eng/app.rs"), b"fn main() {}\n").unwrap();
    fs::write(work_dir.join("hr/README.md"), b"# HR Policies\n").unwrap();
    fs::write(work_dir.join("hr/payroll.csv"), b"emp,salary\nalice,200000\n").unwrap();
    read_folder(&mut store, &work_dir, "main", "seed eng and hr files", &director, 1010).unwrap();

    // Grant eng-lead read/write ONLY on eng/, and mark hr/payroll.csv restricted
    let reg = load_checked_register(&store.records, &store.id, &store.genesis.owner).unwrap();
    access_set(&mut store, &reg, &[&director], "person", Some("eng-lead"), Some("eng"), "write", "eng access").unwrap();
    access_set(&mut store, &reg, &[&director], "person", Some("hr-lead"), Some("hr"), "write", "hr access").unwrap();
    restricted_add(&mut store, &director, "file", "hr/payroll.csv", "payroll").unwrap();

    // 1. Per-user access set filtering on ci_export_for_key: eng_lead gets ONLY eng/app.rs (2 withheld: hr/README.md + hr/payroll.csv)
    let ci_out = base.join("ci-eng.json");
    let (_, _, exported, withheld) = ci_export_for_key(&store, Some(&eng_lead), "main", &ci_out, None).unwrap();
    assert_eq!(exported, 1, "eng_lead should only export eng/app.rs");
    assert_eq!(withheld, 2, "hr/README.md (access set) and hr/payroll.csv (restricted) must be withheld");
    let manifest: serde_json::Value = serde_json::from_str(&fs::read_to_string(&ci_out).unwrap()).unwrap();
    let paths: Vec<&str> = manifest["files"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|v| v["path"].as_str())
        .collect();
    assert_eq!(paths, vec!["eng/app.rs"]);

    // 2. Per-user access set filtering on git_bundle_for_key: eng_lead gets ONLY eng/app.rs (2 withheld)
    let git_out = base.join("eng.bundle");
    let (_, written, g_withheld) = git_bundle_for_key(&store, Some(&eng_lead), "main", &git_out).unwrap();
    assert_eq!(written, 1);
    assert_eq!(g_withheld, 2);

    // 3. builder off blocks eng_lead from both ci_export_for_key and git_bundle_for_key (NOT_ALLOWED)
    builder_set_off(&mut store, &director, "eng-lead", true, Some("offboarded")).unwrap();
    let err = ci_export_for_key(&store, Some(&eng_lead), "main", &base.join("ci-off.json"), None).unwrap_err();
    assert_eq!(err.code, ErrorCode::NotAllowed);
    let err = git_bundle_for_key(&store, Some(&eng_lead), "main", &base.join("off.bundle")).unwrap_err();
    assert_eq!(err.code, ErrorCode::NotAllowed);

    // 4. Outbound log recorded 2 ok exports + 2 refused attempts
    let logs = outbound_log(&store).unwrap();
    assert_eq!(logs.len(), 4);
    assert_eq!(logs.iter().filter(|e| e.status == "ok").count(), 2);
    assert_eq!(logs.iter().filter(|e| e.status == "refused").count(), 2);

    // 5. Store still passes deep cryptographic verification
    let rep = orchard_vcs::verify::verify_store(&store, true).unwrap();
    assert!(rep.ok, "verify --deep failed: {:?}", rep.problems);

    let _ = fs::remove_dir_all(&base);
}

#[test]
fn test_loop12_playbooks_and_ai_sessions_hardening() {
    use orchard_core::enc::Value;
    use orchard_core::registry::append_key_event;
    use orchard_core::rulebook::set_rules;
    use orchard_work::playbooks::playbook_publish;
    use orchard_core::registry::load_checked_register;
    use orchard_work::runs::{piece_open, run_open};
    use orchard_work::sessions::{check_own_tool_allowed, session_event};

    let (base, store_dir, _work_dir, owner) = make_store("loop12-");
    let mut store = Store::open(&store_dir, false).unwrap();

    // 1. actors.own_tools default-deny when empty
    let err = check_own_tool_allowed(&store, "shell").unwrap_err();
    assert_eq!(err.code, ErrorCode::NotAllowed);
    assert!(err.message.contains("own-not-allowed"));

    let sess = session_event(&mut store, &owner, "start", None, None, Some("ai-session")).unwrap();
    let ev_err = session_event(&mut store, &owner, "own-tool", Some(&sess.id), None, Some("shell"))
        .unwrap_err();
    assert_eq!(ev_err.code, ErrorCode::NotAllowed);

    // Explicitly allowlisting "shell" permits "shell" while still denying "curl"
    let mut updates = BTreeMap::new();
    updates.insert(
        "actors.own_tools".to_string(),
        Value::List(vec![Value::Text("shell".to_string())]),
    );
    let reg = load_checked_register(&store.records, &store.id, &store.genesis.owner).unwrap();
    set_rules(&store.records, &store.id, &reg, &owner, updates, 1005).unwrap();
    check_own_tool_allowed(&store, "shell").unwrap();
    session_event(&mut store, &owner, "own-tool", Some(&sess.id), None, Some("shell")).unwrap();
    assert_eq!(
        check_own_tool_allowed(&store, "curl").unwrap_err().code,
        ErrorCode::NotAllowed
    );

    // 2. playbook_publish register check: unregistered key & actor key refused; unknown change refused
    let outsider = KeySigner::generate();
    assert_eq!(
        playbook_publish(&mut store, &outsider, "release-flow", None, None, None, Some("unregistered"))
            .unwrap_err()
            .code,
        ErrorCode::NotAllowed
    );

    let bot = KeySigner::generate();
    let mut bot_body = BTreeMap::new();
    bot_body.insert("key".into(), Value::Bytes(bot.public_key.to_vec()));
    bot_body.insert("name".into(), Value::Text("Bot".into()));
    bot_body.insert("person".into(), Value::Text("p-bot".into()));
    bot_body.insert("kind".into(), Value::Text("actor".into()));
    bot_body.insert("roles".into(), Value::List(vec![Value::Text("contributor".into())]));
    bot_body.insert("rights".into(), Value::List(vec![]));
    bot_body.insert("vault".into(), Value::Null);
    append_key_event(&store.records, &store.id, &owner, "add", bot_body, 1010).unwrap();

    assert_eq!(
        playbook_publish(&mut store, &bot, "release-flow", None, None, None, Some("actor attempt"))
            .unwrap_err()
            .code,
        ErrorCode::NotAllowed
    );
    assert_eq!(
        playbook_publish(
            &mut store,
            &owner,
            "release-flow",
            Some("chg_nonexistent"),
            None,
            None,
            Some("bad change"),
        )
        .unwrap_err()
        .code,
        ErrorCode::Unknown
    );
    // Registered active person key succeeds
    let pb = playbook_publish(&mut store, &owner, "release-flow", None, None, None, Some("valid")).unwrap();
    assert_eq!(pb.name, "release-flow");

    // 3. piece_open duplicate guard refuses second open of same piece on same run
    let run = run_open(&store, &owner, "release-flow", "the first release", None).unwrap();
    piece_open(&store, &owner, &run.id, "build", Some("itm-1")).unwrap();
    let dup_err = piece_open(&store, &owner, &run.id, "build", Some("itm-2")).unwrap_err();
    assert_eq!(dup_err.code, ErrorCode::Exists);

    let _ = fs::remove_dir_all(&base);
}


#[test]
fn test_loop13_deep_enterprise_hardening() {
    use orchard_governance::rights::{access_check, access_set, restricted_add};
    use orchard_net::ci::{ci_export_for_key, ci_fetch};
    use orchard_net::git::git_bundle_for_key;
    use orchard_work::playbooks::playbook_publish;
    use orchard_work::runs::{piece_open, run_open};

    let (base, store_dir, work_dir, ceo) = make_store("loop13-deep");
    let mut store = Store::open(&store_dir, false).unwrap();

    let cto = KeySigner::generate();
    let hr_head = KeySigner::generate();
    let fin_head = KeySigner::generate();
    let ai_actor = KeySigner::generate();
    let outsider = KeySigner::generate();

    register_key(&store, &ceo, &cto, "CTO", &["maintainer"]);
    register_key(&store, &ceo, &hr_head, "HR", &["maintainer"]);
    register_key(&store, &ceo, &fin_head, "Finance", &["maintainer"]);
    // Register AI actor key
    {
        let mut body = BTreeMap::new();
        body.insert("key".into(), Value::Bytes(ai_actor.public_key.to_vec()));
        body.insert("name".into(), Value::Text("AI-Bot".into()));
        body.insert("person".into(), Value::Text("p-cto".into()));
        body.insert("kind".into(), Value::Text("actor".into()));
        body.insert("roles".into(), Value::List(vec![Value::Text("contributor".into())]));
        body.insert("rights".into(), Value::List(vec![]));
        body.insert("vault".into(), Value::Null);
        append_key_event(&store.records, &store.id, &ceo, "add", body, 1005).unwrap();
    }

    // Seed CEO / Eng / HR / Finance folders
    fs::create_dir_all(work_dir.join("eng")).unwrap();
    fs::create_dir_all(work_dir.join("hr")).unwrap();
    fs::create_dir_all(work_dir.join("finance")).unwrap();
    fs::write(work_dir.join("eng/app.rs"), b"pub fn launch() -> bool { true }\n").unwrap();
    fs::write(work_dir.join("hr/salaries.csv"), b"ceo,450000\nhr_secret_row\n").unwrap();
    fs::write(work_dir.join("finance/q4-model.csv"), b"q4_arr,18500000\nfin_secret_row\n").unwrap();
    read_folder(&mut store, &work_dir, "main", "seed 4-dept org", &ceo, 1010).unwrap();

    let reg = load_checked_register(&store.records, &store.id, &store.genesis.owner).unwrap();
    let p_cto = reg.get(&cto.key_id).unwrap().person.clone();
    let p_hr = reg.get(&hr_head.key_id).unwrap().person.clone();
    let p_fin = reg.get(&fin_head.key_id).unwrap().person.clone();

    access_set(&mut store, &reg, &[&ceo], "person", Some(&p_cto), Some("eng"), "write", "eng").unwrap();
    access_set(&mut store, &reg, &[&ceo], "person", Some(&p_hr), Some("hr"), "write", "hr access").unwrap();
    access_set(&mut store, &reg, &[&ceo], "person", Some(&p_fin), Some("finance"), "write", "fin").unwrap();
    restricted_add(&mut store, &ceo, "file", "hr/salaries.csv", "payroll").unwrap();
    restricted_add(&mut store, &ceo, "file", "finance/q4-model.csv", "board model").unwrap();

    // 1. Multi-department access_check isolation
    assert!(!access_check(&store, &reg, &p_cto, Some("hr/salaries.csv")).unwrap().read);
    assert!(!access_check(&store, &reg, &p_cto, Some("finance/q4-model.csv")).unwrap().read);
    assert!(!access_check(&store, &reg, &p_hr, Some("finance/q4-model.csv")).unwrap().read);
    assert!(!access_check(&store, &reg, &p_fin, Some("hr/salaries.csv")).unwrap().read);

    // 2. Outbound ci_export_for_key & git_bundle_for_key withhold HR + Finance from CTO
    let ci_out = base.join("cto-ci.json");
    let (_, _, exported, withheld) = ci_export_for_key(&store, Some(&cto), "main", &ci_out, None).unwrap();
    assert_eq!(exported, 1);
    assert_eq!(withheld, 2);
    let git_out = base.join("cto.bundle");
    let (_, g_written, g_withheld) = git_bundle_for_key(&store, Some(&cto), "main", &git_out).unwrap();
    assert_eq!(g_written, 1);
    assert_eq!(g_withheld, 2);

    // 3. Hardened ci_fetch refuses a known restricted blob hash (STAYS_INSIDE), allows eng/app.rs
    let (_, head_map) = orchard_net::util::head_files(&store, "main").unwrap();
    let hr_hash = &head_map.get("hr/salaries.csv").unwrap().hash;
    let eng_hash = &head_map.get("eng/app.rs").unwrap().hash;
    let fetch_err = ci_fetch(&store, &base.join("stolen_hr.csv"), hr_hash).unwrap_err();
    assert_eq!(fetch_err.code, ErrorCode::StaysInside);
    assert!(ci_fetch(&store, &base.join("ok_app.rs"), eng_hash).unwrap() > 0);

    // 4. Hardened piece_open refuses unregistered outsider & AI actor keys (NOT_ALLOWED)
    playbook_publish(&mut store, &ceo, "q4-launch", None, None, None, Some("org launch")).unwrap();
    let run = run_open(&store, &ceo, "q4-launch", "ship Q4", None).unwrap();
    assert_eq!(
        piece_open(&store, &outsider, &run.id, "rogue-piece", None).unwrap_err().code,
        ErrorCode::NotAllowed
    );
    assert_eq!(
        piece_open(&store, &ai_actor, &run.id, "ai-piece", None).unwrap_err().code,
        ErrorCode::NotAllowed
    );
    piece_open(&store, &cto, &run.id, "eng-spec", Some("itm-1")).unwrap();

    let _ = fs::remove_dir_all(&base);
}

#[test]
fn test_loop13_fractal_work_playbooks_and_hr_parity() {
    use orchard_core::enc::Value;
    use orchard_core::registry::{append_key_event, append_key_event_multi, load_checked_register};
    use orchard_core::rulebook::set_rules;
    use orchard_governance::register::{
        check_connector_tool_in_phase, register_add_folder, register_review, register_reviewer_set,
    };
    use orchard_work::items::{
        board_for, cycles_report, goal_set, item_agree, item_ask, item_chain, item_give,
        item_transition,
    };
    use orchard_work::playbooks::{check_playbook_folder, playbook_publish};
    use orchard_work::runs::{piece_judge, piece_open, run_open};

    let (base, store_dir, _work_dir, ceo) = make_store("loop13-");
    let mut store = Store::open(&store_dir, false).unwrap();

    // Register two admins (HR Lead + IT Security Admin) and verify Fix #5: two-admin `key add`
    let hr_admin = KeySigner::generate();
    let it_admin = KeySigner::generate();
    let emp = KeySigner::generate();
    let add_by_owner = |store: &Store, target: &KeySigner, name: &str, person: &str, role: &str| {
        let mut body = BTreeMap::new();
        body.insert("key".into(), Value::Bytes(target.public_key.to_vec()));
        body.insert("name".into(), Value::Text(name.into()));
        body.insert("person".into(), Value::Text(person.into()));
        body.insert("kind".into(), Value::Text("person".into()));
        body.insert("roles".into(), Value::List(vec![Value::Text(role.into())]));
        body.insert("rights".into(), Value::List(vec![]));
        body.insert("vault".into(), Value::Null);
        append_key_event(&store.records, &store.id, &ceo, "add", body, 1000).unwrap();
    };
    add_by_owner(&store, &hr_admin, "HR-Admin", "p-hr", "admin");
    add_by_owner(&store, &it_admin, "IT-Admin", "p-it", "admin");

    // Two admins co-sign adding new employee key (no CEO needed!)
    let mut emp_body = BTreeMap::new();
    emp_body.insert("key".into(), Value::Bytes(emp.public_key.to_vec()));
    emp_body.insert("name".into(), Value::Text("Employee".into()));
    emp_body.insert("person".into(), Value::Text("p-emp".into()));
    emp_body.insert("kind".into(), Value::Text("person".into()));
    emp_body.insert("roles".into(), Value::List(vec![Value::Text("contributor".into())]));
    emp_body.insert("rights".into(), Value::List(vec![]));
    emp_body.insert("vault".into(), Value::Null);
    append_key_event_multi(
        &store.records,
        &store.id,
        &[&hr_admin, &it_admin],
        "add",
        emp_body,
        1010,
    )
    .unwrap();
    let reg = load_checked_register(&store.records, &store.id, &store.genesis.owner).unwrap();
    assert!(reg.get(&emp.key_id).is_some(), "two-admin key add must register employee");

    // Fix #1: Fractal L0 CEO Goal -> L1 Dept Item -> L2 Employee Item + item_chain + board + cycles
    let g0 = goal_set(&mut store, &ceo, Some("Ship v0.1.0"), "Ship v0.1.0 across all teams").unwrap();
    let ceo_p = reg.person_of(&ceo.key_id).unwrap().to_string();
    for (k, manager) in [(&hr_admin, ceo_p.as_str()), (&it_admin, ceo_p.as_str()), (&emp, "p-hr")] {
        orchard_governance::people::builder_add(&mut store, &reg, &ceo, &k.key_id, None, None, None, None, Some(manager)).unwrap();
    }
    assert_eq!(item_give(&mut store, &ceo, "p-emp", None, "past the manager", None).unwrap_err().code, ErrorCode::NotAllowed);
    let i1 = item_give(&mut store, &ceo, "p-hr", Some("Hire Rust Eng"), "Run hiring pipeline", Some(&g0.id)).unwrap();
    let i2 = item_give(&mut store, &hr_admin, "p-emp", Some("Draft JD"), "Draft Rust JD", Some(&i1.id)).unwrap();
    let chain = item_chain(&store, &i2.id).unwrap();
    assert_eq!(chain.len(), 3, "L2 -> L1 -> L0 chain must have 3 links");
    assert_eq!(chain[0].id, i2.id);
    assert_eq!(chain[1].id, i1.id);
    assert_eq!(chain[2].id, g0.id);

    // Cross-team ask + agree + hand + accept + board + cycles
    let mut r_upd = BTreeMap::new();
    r_upd.insert("items.cross_team_ask".into(), Value::Text("directors".into()));
    set_rules(&store.records, &store.id, &reg, &ceo, r_upd, 1020).unwrap();
    let ask = item_ask(&mut store, &emp, "p-it", Some("Laptop access"), "Need SSH key", None).unwrap();
    assert_eq!(ask.state, "asked");
    let agreed = item_agree(&store, &it_admin, &ask.id, "yes").unwrap();
    assert_eq!(agreed.state, "given");
    item_transition(&mut store, &it_admin, &ask.id, "start", None).unwrap();
    item_transition(&mut store, &it_admin, &ask.id, "hand", Some("SSH provisioned")).unwrap();
    let board_emp = board_for(&store, "p-emp").unwrap();
    assert_eq!(board_emp.in_review.len(), 1);
    item_transition(&mut store, &emp, &ask.id, "accept", None).unwrap();
    let cyc = cycles_report(&store).unwrap();
    assert_eq!(cyc.goals_open, 1);
    assert_eq!(cyc.items_done, 1);

    // Fix #2 & Fix #3: Playbook phase YAML parsing, PLAYBOOK_NESTED detection, and WAITS gate
    let pb_dir = base.join("ship-pb");
    fs::create_dir_all(pb_dir.join("phases")).unwrap();
    fs::write(
        pb_dir.join("PLAYBOOK.md"),
        "---
name: ship-pb
title: Ship Playbook
---

# Ship Playbook

## Overview
Steps.
",
    )
    .unwrap();
    fs::write(
        pb_dir.join("phases/01-research.md"),
        "---
phase: research
accountable: p-hr
read-only: true
---
# Research
",
    )
    .unwrap();
    fs::write(
        pb_dir.join("phases/02-build.md"),
        "---
phase: build
accountable: p-it
after: [research]
read-only: false
---
# Build
",
    )
    .unwrap();

    // Nested playbook inside ship-pb/sub MUST fail check with PLAYBOOK_NESTED
    let nested_dir = pb_dir.join("nested-sub");
    fs::create_dir_all(&nested_dir).unwrap();
    fs::write(nested_dir.join("PLAYBOOK.md"), "# Nested
## Bad
").unwrap();
    let bad_chk = check_playbook_folder(&pb_dir).unwrap();
    assert!(!bad_chk.ok);
    assert!(bad_chk.issues.iter().any(|i| i.contains("PLAYBOOK_NESTED")));
    fs::remove_dir_all(&nested_dir).unwrap();

    // Clean playbook parses phases & frontmatter properly
    let ok_chk = check_playbook_folder(&pb_dir).unwrap();
    assert!(ok_chk.ok, "issues: {:?}", ok_chk.issues);
    assert_eq!(ok_chk.phases, vec!["research", "build"]);
    assert!(ok_chk.phase_specs[0].read_only);
    assert_eq!(ok_chk.phase_specs[1].after, vec!["research"]);

    // Publish with folder path -> WAITS gate blocks Phase 2 ("build/code") until Phase 1 ("research/audit") is done
    playbook_publish(
        &mut store,
        &ceo,
        "ship-pb",
        None,
        Some(pb_dir.to_str().unwrap()),
        None,
        Some("publish v0.1.0"),
    )
    .unwrap();
    let run = run_open(&store, &ceo, "ship-pb", &g0.id, None).unwrap();
    let skip_err = piece_open(&store, &ceo, &run.id, "build/code", None).unwrap_err();
    assert_eq!(skip_err.code, ErrorCode::Waits, "Phase 2 must wait on Phase 1");

    // Complete Phase 1 -> now Phase 2 opens cleanly!
    let p1 = piece_open(&store, &ceo, &run.id, "research/audit", None).unwrap();
    // Live MCP call_tool MUST hard-block changes-marked `orchard_keep` while read-only `research` piece is open
    let mcp_ro_err = orchard_net::mcp::call_tool(
        &store_dir,
        "orchard_keep",
        &serde_json::json!({ "name": "blocked-note", "text": "must fail during read-only phase" }),
        Some(&ceo),
    )
    .unwrap_err();
    assert_eq!(mcp_ro_err.code, ErrorCode::NotAllowed);
    assert!(mcp_ro_err.message.contains("read-only-phase"));
    piece_judge(&mut store, &ceo, &p1.id, true, Some("research complete")).unwrap();
    piece_open(&store, &ceo, &run.id, "build/code", None).unwrap();

    // Fix #4: Connector tool reads/changes parsing & read-only phase enforcement
    let bad_conn = base.join("bad-conn");
    fs::create_dir_all(&bad_conn).unwrap();
    fs::write(bad_conn.join("CONNECTOR.md"), "---
name: bad-conn
version: 1.0.0
tools:
  - unmarked_tool
---
").unwrap();
    assert_eq!(
        register_add_folder(&mut store, &ceo, &bad_conn, "connector", "1.0.0", false, &[])
            .unwrap_err()
            .code,
        ErrorCode::Usage
    );

    let good_conn = base.join("orchard");
    fs::create_dir_all(&good_conn).unwrap();
    fs::write(
        good_conn.join("CONNECTOR.md"),
        "---
name: orchard
version: 1.0.0
tools:
  - orchard_search: reads
  - orchard_offer: changes
---
",
    )
    .unwrap();
    for r in [&hr_admin, &it_admin] {
        register_reviewer_set(&mut store, &[&ceo], &r.key_id, true, Some("reads connectors well")).unwrap();
    }
    let entry = register_add_folder(&mut store, &ceo, &good_conn, "connector", "1.0.0", false, &[]).unwrap();
    assert_eq!(entry.tool_marks.get("orchard_search").map(String::as_str), Some("reads"));
    assert_eq!(entry.tool_marks.get("orchard_offer").map(String::as_str), Some("changes"));
    register_review(&mut store, &hr_admin, &entry.id, true, Some("approved")).unwrap();
    assert!(check_connector_tool_in_phase(&store, "orchard", "orchard_search", true).is_err(), "one review is not enough");
    register_review(&mut store, &it_admin, &entry.id, true, Some("approved")).unwrap();

    // In read-only phase: reads tool passes, changes tool is blocked!
    assert_eq!(check_connector_tool_in_phase(&store, "orchard", "orchard_search", true).unwrap(), "reads");
    assert_eq!(
        check_connector_tool_in_phase(&store, "orchard", "orchard_offer", true)
            .unwrap_err()
            .code,
        ErrorCode::NotAllowed
    );
    // In non-read-only phase: changes tool passes!
    assert_eq!(check_connector_tool_in_phase(&store, "orchard", "orchard_offer", false).unwrap(), "changes");

    let _ = fs::remove_dir_all(&base);
}

#[test]
fn test_loop14_https_client_and_authenticated_http_push() {
    use orchard_net::server::{http_request_with_body, remote_add};
    use orchard_net::sync::{clone_store, push_to_remote_with_token};

    let (base, local_dir, local_work, owner) = make_store("loop14");
    let mut local = Store::open(&local_dir, false).unwrap();
    fs::write(local_work.join("v1.txt"), "initial\n").unwrap();
    read_folder(&mut local, &local_work, "main", "initial commit", &owner, now_ms()).unwrap();

    // Clone into remote store so both share the exact same store_id
    let remote_dir = base.join("remote_store");
    clone_store(&local_dir.to_string_lossy(), &remote_dir).unwrap();

    // 1. Unauthenticated server MUST refuse POST write endpoints with 401
    let (unauth_addr, _h0) =
        start_server_background_with_token(&remote_dir, "127.0.0.1", 0, None).unwrap();
    std::thread::sleep(Duration::from_millis(50));
    let (code, _) = http_request_with_body(
        "POST",
        &format!("http://{unauth_addr}/refs"),
        None,
        Some("application/json"),
        Some(br#"{"refs":[]}"#),
    )
    .unwrap();
    assert_eq!(code, 401);

    // 2. Authenticated server enforces token, rejects tampered content, preserves 405 on /logs
    let (auth_addr, _h1) = start_server_background_with_token(
        &remote_dir,
        "127.0.0.1",
        0,
        Some("push-secret-token".to_string()),
    )
    .unwrap();
    std::thread::sleep(Duration::from_millis(50));

    let (code, _) = http_request_with_body(
        "POST",
        &format!("http://{auth_addr}/refs"),
        None,
        Some("application/json"),
        Some(br#"{"refs":[]}"#),
    )
    .unwrap();
    assert_eq!(code, 401);

    let (code, _) = http_request_with_body(
        "POST",
        &format!("http://{auth_addr}/refs"),
        Some("wrong-token"),
        Some("application/json"),
        Some(br#"{"refs":[]}"#),
    )
    .unwrap();
    assert_eq!(code, 401);

    let (code, _) = http_request("POST", &format!("http://{auth_addr}/logs"), Some("push-secret-token")).unwrap();
    assert_eq!(code, 405);

    // Tampered content hash must be rejected with 400
    let fake_cid = orchard_core::hash::id_of(orchard_core::hash::Domain::Content, b"expected");
    let (code, _) = http_request_with_body(
        "POST",
        &format!("http://{auth_addr}/content/{fake_cid}"),
        Some("push-secret-token"),
        Some("application/octet-stream"),
        Some(b"tampered"),
    )
    .unwrap();
    assert_eq!(code, 400);

    // 3. Make a new commit locally and push over authenticated HTTP to remote_dir
    fs::write(local_work.join("v2.txt"), "pushed over authenticated HTTP!\n").unwrap();
    read_folder(&mut local, &local_work, "main", "commit to push", &owner, now_ms()).unwrap();
    remote_add(&local_dir, "origin", &format!("http://{auth_addr}"), None).unwrap();

    let push_res = push_to_remote_with_token(&local_dir, Some("origin"), Some("push-secret-token")).unwrap();
    assert!(push_res.objects_pulled >= 1, "expected at least 1 pushed object");
    assert!(push_res.rows_pulled >= 1, "expected at least 1 pushed row");
    assert!(push_res.refs_updated >= 1, "expected refs updated");

    // Verify remote store integrity & presence of pushed file
    let remote_store = Store::open(&remote_dir, true).unwrap();
    let v = orchard_vcs::verify::verify_store(&remote_store, true).unwrap();
    assert!(v.ok, "remote store failed deep verification after HTTP push: {:?}", v.problems);
    let remote_work = base.join("remote_work");
    fs::create_dir_all(&remote_work).unwrap();
    orchard_vcs::work::checkout_folder(&remote_store, &remote_work, "main", true).unwrap();
    assert_eq!(
        fs::read_to_string(remote_work.join("v2.txt")).unwrap(),
        "pushed over authenticated HTTP!\n"
    );

    // 4. Verify https:// URLs route through TLS client (ErrorCode::Offline on closed port, NOT Usage)
    let err = http_request("GET", "https://127.0.0.1:1/health", None).unwrap_err();
    assert_eq!(err.code, ErrorCode::Offline);

    let _ = fs::remove_dir_all(&base);
}

#[test]
fn test_loop15_direct_llm_model_register_firewall_and_adapters() {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use orchard_net::models::{
        ask_model, detect_provider, list_models, model_set, AskOptions,
    };

    let (base, store_dir, work_dir, owner) = make_store("loop15_llm");
    let mut store = Store::open(&store_dir, false).unwrap();

    fs::create_dir_all(work_dir.join("src")).unwrap();
    fs::create_dir_all(work_dir.join("hr")).unwrap();
    fs::write(work_dir.join("src/app.rs"), "pub fn add(a: i32, b: i32) -> i32 { a + b }\n").unwrap();
    fs::write(work_dir.join("src/leaked.env"), "AWS_KEY=AKIAIOSFODNN7EXAMPLE\n").unwrap();
    fs::write(work_dir.join("hr/payroll.csv"), "alice,250000\n").unwrap();
    read_folder(&mut store, &work_dir, "main", "seed files for llm test", &owner, now_ms()).unwrap();

    orchard_governance::rights::restricted_add(
        &mut store,
        &owner,
        "file",
        "hr/payroll.csv",
        "confidential payroll",
    )
    .unwrap();

    assert_eq!(detect_provider("https://api.openai.com/v1/chat/completions", None), "openai");
    assert_eq!(detect_provider("https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:generateContent", None), "gemini");
    assert_eq!(detect_provider("https://api.anthropic.com/v1/messages", None), "anthropic");
    assert_eq!(detect_provider("http://127.0.0.1:11434/api/chat", None), "ollama");
    assert_eq!(detect_provider("http://127.0.0.1:8080/ask", None), "orchard");

    let err = model_set(
        &store,
        &owner,
        "bad-remote",
        "outside",
        "http://api.openai.com/v1/chat/completions",
        "should fail",
    )
    .unwrap_err();
    assert_eq!(err.code, ErrorCode::NotAllowed);

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming().take(6).flatten() {
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut req_line = String::new();
            let _ = reader.read_line(&mut req_line);
            let path = req_line.split_whitespace().nth(1).unwrap_or("/");
            let mut cl = 0usize;
            loop {
                let mut h = String::new();
                if reader.read_line(&mut h).unwrap_or(0) == 0 || h.trim().is_empty() {
                    break;
                }
                if let Some((k, v)) = h.split_once(':') {
                    if k.trim().eq_ignore_ascii_case("content-length") {
                        cl = v.trim().parse().unwrap_or(0);
                    }
                }
            }
            let mut body = vec![0u8; cl];
            if cl > 0 {
                let _ = reader.read_exact(&mut body);
            }
            let resp_json = match path {
                "/v1/chat/completions" => r#"{"choices":[{"message":{"content":"rust-openai-ok"}}]}"#,
                "/v1beta/models/gemini-2.5:generateContent" => r#"{"candidates":[{"content":{"parts":[{"text":"rust-gemini-ok"}]}}]}"#,
                "/v1/messages" => r#"{"content":[{"type":"text","text":"rust-anthropic-ok"}]}"#,
                "/api/chat" => r#"{"message":{"content":"rust-ollama-ok"}}"#,
                _ => r#"{"answer":"rust-orchard-ok"}"#,
            };
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                resp_json.len(),
                resp_json
            );
            let mut s = stream;
            let _ = s.write_all(resp.as_bytes());
        }
    });

    model_set(&store, &owner, "gpt-4o", "outside", &format!("http://127.0.0.1:{port}/v1/chat/completions"), "openai").unwrap();
    model_set(&store, &owner, "gemini-2.5", "inside", &format!("http://127.0.0.1:{port}/v1beta/models/gemini-2.5:generateContent"), "gemini").unwrap();
    model_set(&store, &owner, "claude-sonnet", "inside", &format!("http://127.0.0.1:{port}/v1/messages"), "anthropic").unwrap();
    model_set(&store, &owner, "llama3", "inside", &format!("http://127.0.0.1:{port}/api/chat"), "ollama").unwrap();
    model_set(&store, &owner, "local-llm", "inside", &format!("http://127.0.0.1:{port}/ask"), "orchard").unwrap();
    assert_eq!(list_models(&store).unwrap().len(), 5);

    // 0. The door to outside models is closed until the owner opens it
    let ask = |question: &str| AskOptions {
        question: question.to_string(),
        line: "main".to_string(),
        model: Some("gpt-4o".to_string()),
        sources: vec!["src/app.rs".to_string()],
        ..Default::default()
    };
    assert_eq!(ask_model(&store, &owner, &ask("What does the app do?")).unwrap_err().code, ErrorCode::StaysInside);
    let reg = load_checked_register(&store.records, &store.id, &store.genesis.owner).unwrap();
    let open = Value::List(["ai", "ci", "git"].map(|d| Value::Text(d.into())).to_vec());
    set_rules(&store.records, &store.id, &reg, &owner, BTreeMap::from([("doors.on".to_string(), open)]), now_ms()).unwrap();

    // 1. Outside model MUST block unmasked secret in the question (fail-closed)
    let sec_err = ask_model(
        &store,
        &owner,
        &AskOptions {
            question: "Review key AKIAIOSFODNN7EXAMPLE in config".to_string(),
            line: "main".to_string(),
            model: Some("gpt-4o".to_string()),
            sources: vec!["src/app.rs".to_string()],
            ..Default::default()
        },
    )
    .unwrap_err();
    assert_eq!(sec_err.code, ErrorCode::NotAllowed);

    // 2. Dry-run reports held-back restricted file without sending
    let dry = ask_model(
        &store,
        &owner,
        &AskOptions {
            question: "Summarize".to_string(),
            line: "main".to_string(),
            model: Some("gpt-4o".to_string()),
            sources: vec!["src/app.rs".to_string(), "hr/payroll.csv".to_string()],
            dry_run: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(dry.dry_run);
    assert!(!dry.answered);
    assert_eq!(dry.sources, vec!["src/app.rs".to_string()]);
    assert!(dry.held_back.iter().any(|h| h.path.as_deref() == Some("hr/payroll.csv") && h.guard == "restricted"));

    // 3. Live calls succeed across all 5 provider wire formats
    for (m_name, expected_ans) in [
        ("gpt-4o", "rust-openai-ok"),
        ("gemini-2.5", "rust-gemini-ok"),
        ("claude-sonnet", "rust-anthropic-ok"),
        ("llama3", "rust-ollama-ok"),
        ("local-llm", "rust-orchard-ok"),
    ] {
        let r = ask_model(
            &store,
            &owner,
            &AskOptions {
                question: "What does add do?".to_string(),
                line: "main".to_string(),
                model: Some(m_name.to_string()),
                sources: vec!["src/app.rs".to_string()],
                api_key: Some("test-key".to_string()),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(r.answered, "model {m_name} did not answer");
        assert_eq!(r.answer.as_deref(), Some(expected_ans));
    }

    // 4. Removing a model takes it out of list_models
    model_set(&store, &owner, "local-llm", "off", "", "retired").unwrap();
    assert_eq!(list_models(&store).unwrap().len(), 4);

    let _ = fs::remove_dir_all(&base);
}
