//! What the data means, handed on: the meaning of a table reaches the context of a piece with
//! whether a person checked it; a change says which checks it made out of date and what uses the
//! table; the person who checked it is told, and nobody else. The same cases as
//! `test/graph/schema-meanings.test.mjs` of the JavaScript version, run through the program.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use serde_json::{json, Value};

const VIEW: &str = "db/active_customers.sql";
const REPORT: &str = "reports/discount.js::discountReport";

fn view(says: u32, counts: u32) -> String {
    format!("-- @business-def An active customer bought something in the last {says} days.\nCREATE VIEW active_customers AS\n  SELECT customer_id FROM orders o -- the paid ones\n  WHERE o.ordered_at > CURRENT_DATE - INTERVAL '{counts} days'\n")
}

/// A shop: owner (writes, trusted), finance (checks the meanings), dev.
struct Shop {
    base: PathBuf,
}

impl Drop for Shop {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.base);
    }
}

impl Shop {
    fn new(name: &str) -> Shop {
        let base = std::env::temp_dir().join(format!("orchard-meanings-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let s = Shop { base };
        s.file("db/orders.sql", "-- @business-def One paid order of a customer.\nCREATE TABLE orders (\n  id INTEGER PRIMARY KEY,\n  customer_id INTEGER NOT NULL, -- @pii\n  ordered_at DATE NOT NULL\n);\n");
        s.file(VIEW, &view(90, 90));
        s.file("reports/discount.js", "export function discountReport(db) {\n  return db.query('SELECT customer_id FROM active_customers');\n}\n");
        s.run("owner", &["key", "make", "owner"]);
        s.run("owner", &["init", "--name", name, "--class", "code"]);
        s.run("owner", &["rules", "set", "trusted=owner"]);
        for who in ["finance", "dev"] {
            s.run(who, &["key", "make", who]);
            s.run("owner", &["key", "add", who, "--name", who, "--person", who]);
        }
        s.land("the first files of the shop");
        s
    }

    fn file(&self, rel: &str, body: &str) {
        let at = self.base.join("work").join(rel);
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        fs::write(at, body).unwrap();
    }

    fn try_run(&self, key: &str, args: &[&str]) -> (i32, String) {
        let out = Command::new(env!("CARGO_BIN_EXE_orchard"))
            .args(args)
            .env("ORCHARD_KEYS", self.base.join("keys"))
            .env("ORCHARD_KEY", key)
            .env("ORCHARD_STORE", self.base.join("store"))
            .env("ORCHARD_FOLDER", self.base.join("work"))
            .env("ORCHARD_KEY_PASSPHRASE", "")
            .output()
            .unwrap();
        (out.status.code().unwrap_or(-1), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
    }

    fn run(&self, key: &str, args: &[&str]) -> String {
        let (code, text) = self.try_run(key, args);
        assert!(code == 0 || code == 2, "{args:?}: {text}");
        text
    }

    fn json(&self, key: &str, args: &[&str]) -> Value {
        let text = self.run(key, &[args, &["--json"]].concat());
        let v: Value = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{args:?}: {e}: {text}"));
        v.get("result").cloned().unwrap_or(v)
    }

    /// Takes the folder in and gives the id of the change.
    fn land(&self, why: &str) -> String {
        self.run("owner", &["read", "--reason", why]);
        let text = self.run("owner", &["history"]);
        text[text.find("c_").unwrap()..].chars().take(66).collect()
    }

    fn check(&self, who: &str, why: &str) {
        self.run(who, &["schema", "certify", "active_customers", "--reason", why]);
    }

    fn mark(&self, table: &str) -> String {
        self.json("dev", &["schema", "show", table])["mark"].as_str().unwrap().to_string()
    }

    /// The changes a person is told about.
    fn told(&self, who: &str) -> Vec<String> {
        let board = self.json(who, &["board"]);
        let list = board["toKnow"].as_array().unwrap();
        list.iter().map(|n| n["name"].as_str().unwrap().split_once('@').unwrap().1.to_string()).collect()
    }
}

#[test]
fn the_fingerprint_of_a_view_holds_its_query_and_is_the_one_of_the_javascript_version() {
    let s = Shop::new("mark");
    let first = s.mark("active_customers");
    assert_eq!(first, "5aa04e6fa786dc2144aa78485721d684b0c2f72bf335f0a110d4d191d58b323e");
    // A plain table keeps the fingerprint it had before the query was part of it.
    assert_eq!(s.mark("orders"), "ac0ae589f1efa3cc11ae402a9abfce9f0047572825a79a821faddf88897dd19b");
    s.file(VIEW, &format!("-- one more comment\n\n{}", view(90, 90).replace("  SELECT", "\n      SELECT  /* a note */ ")));
    s.land("only a comment and spacing");
    assert_eq!(s.mark("active_customers"), first);
    s.file(VIEW, &view(90, 30));
    s.land("only the SQL counts otherwise");
    assert_ne!(s.mark("active_customers"), first);
}

#[test]
fn the_context_says_what_each_table_means_and_whether_a_person_checked_it() {
    let s = Shop::new("context");
    let text = |v: &Value| v["text"].as_str().unwrap().to_string();
    let c = text(&s.json("dev", &["context", REPORT]));
    let says = "== what the data means ==\nactive_customers (view, db/active_customers.sql:2): An active customer bought something in the last 90 days.\n    ";
    assert!(c.contains(&format!("{says}NOT CHECKED: no person has checked it yet.\n")), "{c}");
    assert!(c.contains("    column customer_id: personal data\n"), "{c}");
    s.check("finance", "Finance agreed on 90 days");
    let v = s.json("dev", &["context", REPORT]);
    assert!(text(&v).contains(&format!("{says}CHECKED by finance on ")), "{v}");
    let rows: Vec<Value> = v["meanings"].as_array().unwrap().iter().map(|m| json!([m["table"], m["checked"], m["by"]])).collect();
    assert_eq!(rows, [json!(["active_customers", "yes", "finance"]), json!(["orders", "no", null])]);
    s.file(VIEW, &view(60, 60));
    s.land("active is 60 days now");
    let c = text(&s.json("dev", &["context", REPORT]));
    assert!(c.contains("last 60 days.\n    OUT OF DATE: checked by finance on "), "{c}");

    for budget in [50usize, 60, 80, 100, 130, 170, 250, 400, 1000] {
        let v = s.json("dev", &["context", REPORT, "--budget", &budget.to_string()]);
        let c = text(&v);
        let lines: Vec<&str> = c.lines().collect();
        for (i, l) in lines.iter().enumerate() {
            if l.starts_with("active_customers (view") || l.starts_with("orders (table") {
                assert!(lines[i + 1].contains("CHECKED") || lines[i + 1].contains("OUT OF DATE"), "no meaning without its check: {c}");
            }
        }
        let shown = v["meanings"].as_array().unwrap().len();
        let part = c.find("== what the data means").map_or(0, |at| c.len() - at);
        assert!(part <= budget * 4 / 5, "the meanings take a fifth of the budget at most ({budget}): {part}");
        assert_eq!(shown + v["leftOut"]["meanings"].as_u64().unwrap() as usize, 2, "what did not fit is counted");
    }

    // A table with no words, and code with no table.
    s.file("db/raw.sql", "CREATE TABLE raw_import (id INT, blob_1 TEXT);\n");
    s.file("src/plain.js", "export function plain() {\n  return 1;\n}\n");
    let many: Vec<String> = (0..12).map(|i| format!("m{i}")).collect();
    let tables: String = many.iter().map(|m| format!("CREATE TABLE {m} (id INT);\n")).collect();
    s.file("db/many.sql", &format!("{tables}CREATE VIEW all_m AS SELECT * FROM {};\n", many.join(", ")));
    s.land("a table with no words");
    let c = text(&s.json("dev", &["context", "all_m"]));
    assert!(c.contains("No meaning is written for: all_m, m") && c.contains(" and 5 more. Do not guess it"), "{c}");
    assert!(text(&s.json("dev", &["context", "raw_import"])).contains("No meaning is written for: raw_import. Do not guess it: ask a person.\n"));
    assert!(!text(&s.json("dev", &["context", "src/plain.js::plain"])).contains("what the data means"));
}

#[test]
fn a_change_says_which_check_it_made_out_of_date_and_tells_the_checker_only() {
    let s = Shop::new("impact");
    s.check("finance", "Finance agreed on 90 days");
    s.file(VIEW, &view(60, 60));
    let change = s.land("active is 60 days now");
    let m = s.json("dev", &["impact", &change])["meanings"][0].clone();
    assert_eq!(json!([m["table"], m["made"], m["checked"], m["by"], m["reworded"], m["gone"]]), json!(["active_customers", true, "out of date", "finance", true, false]));
    assert!(m["before"].as_str().unwrap().contains("90 days") && m["after"].as_str().unwrap().contains("60 days"));
    assert_eq!(m["usedBy"], json!([REPORT]));
    let text = s.run("dev", &["impact", &change]);
    assert!(text.contains("NOW OUT OF DATE: finance had checked it"), "{text}");
    assert_eq!((s.told("finance"), s.told("dev"), s.told("owner")), (vec![change.clone()], vec![], vec![]));
    let board = s.run("finance", &["board"]);
    assert!(!board.contains("active_customers") && !board.contains("db/"), "a notice names no table and no path: {board}");

    // Checked again: the notice goes, and the old change says so.
    s.check("finance", "Finance agreed on 60 days");
    assert!(s.told("finance").is_empty());
    assert_eq!(s.json("dev", &["impact", &change])["meanings"][0]["checked"], "yes");

    // The words stay and the SQL changes: the quiet mistake.
    s.file(VIEW, &view(60, 30));
    let quiet = s.land("only the SQL counts otherwise");
    let q = s.json("dev", &["impact", &quiet])["meanings"][0].clone();
    assert_eq!(json!([q["made"], q["reworded"], q["checked"]]), json!([true, false, "out of date"]));
    assert_eq!(q["before"], q["after"]);
    let text = s.run("dev", &["impact", &quiet]);
    assert!(text.contains("CAREFUL: the words stayed the same, but what it holds or counts changed"), "{text}");
    assert_eq!(s.told("finance"), vec![quiet.clone()]);

    // A change of something else says nothing about meanings.
    s.file("reports/discount.js", "export function discountReport() {\n  return 2;\n}\n");
    let other = s.land("the report only");
    assert_eq!(s.json("dev", &["impact", &other])["meanings"], json!([]));
    assert_eq!(s.told("finance"), vec![quiet]);

    // The table goes away.
    fs::remove_file(s.base.join("work").join(VIEW)).unwrap();
    let gone = s.land("the view is taken out");
    let g = s.json("dev", &["impact", &gone])["meanings"][0].clone();
    assert_eq!(json!([g["gone"], g["after"], g["checked"]]), json!([true, null, "out of date"]));
    assert_eq!(s.try_run("owner", &["verify"]).0, 0);
}

#[test]
fn the_maker_of_the_change_is_not_told_about_it() {
    let s = Shop::new("maker");
    s.check("owner", "the owner checked it");
    s.file(VIEW, &view(60, 60));
    s.land("active is 60 days now");
    assert!(s.told("owner").is_empty());
}

#[test]
fn a_table_in_a_file_that_may_not_be_read_is_shown_nowhere() {
    let s = Shop::new("closed");
    s.check("finance", "Finance agreed on 90 days");
    s.file(VIEW, &view(60, 60));
    let change = s.land("active is 60 days now");
    assert_eq!(s.told("finance"), vec![change.clone()]);
    assert!(s.run("dev", &["brain", "context", REPORT, "--json"]).contains("An active customer"));
    s.run("owner", &["restricted", "add", "file", VIEW, "--reason", "closed for everybody"]);
    for who in ["dev", "finance"] {
        for args in [vec!["context", REPORT], vec!["brain", "context", REPORT], vec!["brain", "explain", REPORT]] {
            let text = s.run(who, &[args.as_slice(), &["--json"]].concat());
            assert!(!text.contains("An active customer") && !text.contains(VIEW), "{args:?}: {text}");
        }
        assert_ne!(s.try_run(who, &["brain", "explain", "active_customers"]).0, 0);
        assert_eq!(s.json(who, &["impact", &change])["meanings"], json!([]));
        assert!(s.told(who).is_empty());
    }
}
