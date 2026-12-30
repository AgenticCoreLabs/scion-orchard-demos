//! What a stranger gets: the key of a model goes only to the host it belongs to, a list of
//! refused logins that is not there stops the server, and a key the store does not know
//! leaves no row in the outbound log. The same promises as
//! `test/door/no-key-no-answer.test.mjs` of the JavaScript version.

use std::collections::BTreeMap;
use std::fs;

use orchard_core::errors::ErrorCode;
use orchard_core::keys::KeySigner;
use orchard_core::ledger::now_ms;
use orchard_core::store::Store;
use orchard_net::auth::{company_login, JwksKeySet};
use orchard_net::ci::{ci_export_for_key, outbound_log};
use orchard_net::models::{detect_provider, key_for, provider_headers};

fn folder(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("orchard-stranger-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn the_key_of_a_model_goes_only_to_its_own_host() {
    let at = |address: &str, more: &[(&str, &str)]| {
        let vars: BTreeMap<&str, &str> = [("OPENAI_API_KEY", "key-o"), ("ANTHROPIC_API_KEY", "key-a"), ("GEMINI_API_KEY", "key-g")].into_iter().chain(more.iter().copied()).collect();
        key_for(address, None, &|name| vars.get(name).map(ToString::to_string))
    };
    let key = |address: &str| at(address, &[]).unwrap();
    assert_eq!(key("https://api.openai.com/v1/chat/completions").as_deref(), Some("key-o"));
    assert_eq!(key("https://API.anthropic.com/v1/messages").as_deref(), Some("key-a"));
    assert_eq!(key("https://generativelanguage.googleapis.com/v1beta/models/x:generateContent").as_deref(), Some("key-g"));
    for address in [
        "http://127.0.0.1:8080/v1/messages",
        "http://127.0.0.1:8080/v1/chat/completions",
        "https://models.example.com/v1/messages",
        "https://api.openai.com.example.com/v1/chat/completions",
        "https://example.com/api.openai.com",
        "https://xapi.anthropic.com/v1/messages",
        "https://example.com/v1/x:generateContent",
        "http://api.openai.com/v1/chat/completions",
        "https://api.openai.com:8443/v1/chat/completions",
        "https://api.openai.com@example.com/v1/chat/completions",
        "https://example.com\\api.openai.com/",
        "https://{api.openai.com,example.com}/v1/chat/completions",
        "not an address",
        "",
    ] {
        assert_eq!(key(address), None, "{address}");
    }
    // The shape is still found by the path, so such a server works, without a key.
    assert_eq!(detect_provider("https://models.example.com/v1/messages", None), "anthropic");
    assert_eq!(provider_headers("anthropic", None).len(), 1);
    // The one key for any other server needs the name of that server.
    let own = ("ORCHARD_LLM_API_KEY", "key-x");
    let err = at("https://models.example.com/v1/messages", &[own]).unwrap_err();
    assert!(err.code == ErrorCode::Usage && !err.message.contains("key-x"));
    let home = |address: &str, host: &'static str| at(address, &[own, ("ORCHARD_LLM_API_KEY_HOST", host)]).unwrap();
    assert_eq!(home("https://models.example.com/v1/messages", "models.example.com").as_deref(), Some("key-x"));
    assert_eq!(home("https://other.example.com/v1/messages", "models.example.com"), None);
    assert_eq!(home("https://api.openai.com/v1/chat/completions", "models.example.com").as_deref(), Some("key-o"));
    assert_eq!(home("http://127.0.0.1:8080/ask", "127.0.0.1:8080").as_deref(), Some("key-x"));
    assert_eq!(home("http://127.0.0.1:9090/ask", "127.0.0.1:8080"), None);
}

#[test]
fn a_named_list_of_refused_logins_that_is_missing_stops_the_server() {
    let dir = folder("login");
    let signer = KeySigner::generate();
    let mut keys = JwksKeySet::new();
    keys.insert(signer.key_id.clone(), signer.public_key);
    let jwks = dir.join("jwks.json");
    fs::write(&jwks, keys.to_jwks_json().unwrap()).unwrap();
    let list = dir.join("refused.txt");
    let login = |deny: Option<std::path::PathBuf>| company_login("https://login.example.test", "orchard", Some(jwks.clone()), deny);
    let err = login(Some(list.clone())).err().expect("the server started without its list");
    assert!(err.code == ErrorCode::Usage && err.message.contains("refused.txt"), "{}", err.message);
    fs::write(&list, "").unwrap();
    assert!(login(Some(list)).unwrap().is_some());
    assert!(login(None).unwrap().is_some(), "without a list the server starts as before");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_key_the_store_does_not_know_leaves_no_row() {
    let dir = folder("rows");
    let owner = KeySigner::generate();
    let store = Store::init(&dir.join("store"), "stranger", "internal", &owner.public_key, now_ms()).unwrap();
    let out = dir.join("out.json");
    let rows = || outbound_log(&store).unwrap().len();
    let start = rows();
    for _ in 0..5 {
        assert!(ci_export_for_key(&store, Some(&KeySigner::generate()), "main", &out, None).is_err());
    }
    assert_eq!(rows(), start, "a row was written for a stranger");
    assert!(ci_export_for_key(&store, Some(&owner), "main", &out, None).is_err());
    assert_eq!(rows(), start + 1, "the refusal of a key the store knows is written down");
    let _ = fs::remove_dir_all(&dir);
}
