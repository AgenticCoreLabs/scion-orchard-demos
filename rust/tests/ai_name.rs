//! What an AI does carries its own name, and a question goes to a model under its real name.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Command, Output};

use serde_json::Value;

struct Desk {
    base: PathBuf,
}

impl Desk {
    fn new(name: &str) -> Self {
        let base = std::env::temp_dir().join(format!("orchard-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        for who in ["me", "helper"] {
            fs::create_dir_all(base.join(who)).unwrap();
        }
        fs::write(base.join("me/tax.js"), "export function tax(p) {\n  return p * 2;\n}\n").unwrap();
        let d = Self { base };
        d.run("me", &["key", "make", "me"]);
        d.run("me", &["init", "--name", "shop", "--class", "code"]);
        d.run("me", &["rules", "set", "trusted=owner"]);
        d.run("me", &["read", "--reason", "the first files"]);
        d
    }

    fn out(&self, key: &str, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_orchard"))
            .args(args)
            .env("ORCHARD_KEYS", self.base.join("keys"))
            .env("ORCHARD_KEY", key)
            .env("ORCHARD_STORE", self.base.join("store"))
            .env("ORCHARD_FOLDER", self.base.join(key))
            .env("ORCHARD_KEY_PASSPHRASE", "")
            .output()
            .unwrap()
    }

    fn run(&self, key: &str, args: &[&str]) -> String {
        let out = self.out(key, args);
        let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert!(out.status.success(), "{args:?}: {text}");
        text
    }

    fn json(&self, args: &[&str]) -> Value {
        let text = self.run("me", &[args, &["--json"]].concat());
        let v: Value = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{e}: {text}"));
        if v["result"].is_object() { v["result"].clone() } else { v }
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.base);
    }
}

fn id_in(text: &str, mark: &str) -> String {
    let at = text.find(mark).unwrap_or_else(|| panic!("no {mark} in {text}"));
    text[at..].chars().take(66).collect()
}

#[test]
fn a_change_of_an_ai_carries_the_name_of_the_ai() {
    let d = Desk::new("ai-name");
    let id = id_in(&d.run("me", &["key", "make", "helper"]), "y_");
    d.run("me", &["key", "add", "helper", "--name", "helper", "--kind", "actor", "--person", "owner"]);
    d.run("me", &["actor", "define", "helper", "--reason", "helps with code"]);
    d.run("me", &["actor", "add", &id, "--as", "helper", "--reason", "my AI helper"]);
    d.run("me", &["access", "set", "write", "--person", "owner", "--reason", "only I use it"]);
    d.run("me", &["grant", "give", &id, "--minutes", "30"]);
    let line = "actor/owner/helper";
    d.run("helper", &["checkout", "main"]);
    fs::write(d.base.join("helper/tax.js"), "export function tax(p) {\n  return p * 3;\n}\n").unwrap();
    d.run("helper", &["read", "--line", line, "--reason", "tax by three"]);
    d.run("helper", &["propose", "--from", line, "--reason", "please take it"]);

    let history = d.run("me", &["history", "--line", line]);
    let row = |why: &str| history.lines().find(|l| l.contains(why)).unwrap_or_else(|| panic!("{history}")).to_string();
    assert!(row("tax by three").contains("  helper (AI of owner)  "), "{history}");
    assert!(row("the first files").contains("  owner  "), "a person keeps their own name: {history}");

    let list = d.run("me", &["proposal", "list"]);
    assert!(list.contains("on \"main\" by helper (AI of owner)  "), "{list}");
    let proposal = id_in(&list, "p_");
    let shown = d.run("me", &["proposal", "show", &proposal]);
    assert!(shown.contains("\"main\" by helper (AI of owner), version 1"), "{shown}");

    // For a program: the person stays where it was, and the AI is named beside it.
    let changes = d.json(&["history", "--line", line])["changes"].clone();
    assert_eq!((&changes[0]["person"], &changes[0]["actor"]), (&"owner".into(), &"helper".into()), "{changes}");
    assert_eq!((&changes[1]["person"], &changes[1]["actor"]), (&"owner".into(), &Value::Null), "{changes}");
    let p = d.json(&["proposal", "show", &proposal]);
    assert_eq!((&p["by"], &p["actor"]), (&"owner".into(), &"helper".into()), "{p}");

    // The vote of an AI counts nothing, and the answer says so.
    let vote = d.run("helper", &["vote", &proposal, "yes"]);
    assert!(vote.contains("The vote of an AI is kept as advice and does not count.\nYes: (none); no: (none)"), "{vote}");
    // The person cannot vote for the own AI. Who is on the list "trusted" is told the way that is open.
    let refused = || {
        let out = d.out("me", &["vote", &proposal, "yes"]);
        assert!(!out.status.success());
        String::from_utf8_lossy(&out.stderr).to_string()
    };
    let way = format!("another person must approve it. You are on the list \"trusted\" of this store, so you can also bring its work in under your own name: orchard propose --from {line} --to main --reason \"...\"");
    let text = refused();
    assert!(text.contains(&way), "{text}");
    let landed = d.run("me", &["propose", "--from", line, "--to", "main", "--reason", "I read it and it is right"]);
    assert!(landed.contains("Landed as change c_"), "{landed}");
    d.run("me", &["rules", "set", "trusted="]);
    let text = refused();
    assert!(text.contains("another person must approve it") && !text.contains("trusted"), "{text}");
}

/// Answers one question as Ollama does. Gives back what it was sent.
fn small_model() -> (u16, std::thread::JoinHandle<Value>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let asked = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut from = BufReader::new(stream.try_clone().unwrap());
        let mut length = 0;
        loop {
            let mut line = String::new();
            from.read_line(&mut line).unwrap();
            if let Some(n) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                length = n.trim().parse().unwrap();
            }
            if line.trim().is_empty() {
                break;
            }
        }
        let mut body = vec![0; length];
        from.read_exact(&mut body).unwrap();
        let answer = r#"{"message":{"content":"It doubles the price."}}"#;
        write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}", answer.len()).unwrap();
        serde_json::from_slice(&body).unwrap()
    });
    (port, asked)
}

#[test]
fn a_model_keeps_its_real_name() {
    let d = Desk::new("model-name");
    let (port, asked) = small_model();
    d.run("me", &["model", "add", "qwen2.5:1.5b", "--inside", "--address", &format!("http://127.0.0.1:{port}/api/chat")]);
    assert!(d.run("me", &["model", "list"]).contains("  qwen2.5:1.5b  inside  "));
    let answer = d.run("me", &["ask", "what does tax do?"]);
    assert!(answer.contains("It doubles the price."), "{answer}");
    assert_eq!(asked.join().unwrap()["model"], "qwen2.5:1.5b", "the name goes out as it was given");

    d.run("me", &["model", "add", "team/llama3.1:8b-q4_K_M", "--inside", "--address", "http://127.0.0.1:1/api/chat"]);
    for bad in ["two words", "name?", "a\\b", "a\"b", ""] {
        let out = d.out("me", &["model", "add", bad, "--inside", "--address", "http://127.0.0.1:1/api/chat"]);
        assert!(!out.status.success(), "the name {bad:?} was taken");
    }
}

#[test]
fn a_model_that_is_not_there_is_named_and_the_advice_is_about_it() {
    let d = Desk::new("model-away");
    // A port that was free a moment ago: nobody answers there.
    let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    d.run("me", &["model", "add", "small", "--inside", "--address", &format!("http://127.0.0.1:{port}/api/chat")]);
    let out = d.out("me", &["ask", "what does tax do?"]);
    let said = String::from_utf8_lossy(&out.stderr).to_string() + &String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert!(said.contains("OFFLINE") && said.contains("the model \"small\""), "{said}");
    assert!(said.contains("orchard model list") && said.contains("--budget"), "{said}");
    assert!(!said.contains("server status") && !said.contains("remote list"), "{said}");
}
