//! Business words and the playbook that waits: a word of the company ("active customer") has a
//! page with one owner, its tables and its code; only the owner checks it; the check ends by
//! itself when the page, a table or the code changes. A playbook phase that names the word waits
//! while it is not checked, and goes on when the owner checks it again. Off by default. The same
//! cases as `test/graph/business-terms.test.mjs` of the JavaScript version, run through the program.

use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use orchard_graph::terms::{read_term_page, TermPage};
use serde_json::{json, Value};

const PAGE: &str = "terms/active-customer.md";
const VIEW: &str = "db/active_customers.sql";
const CODE: &str = "reports/discount.js";
const REPORT: &str = "reports/discount.js::discountReport";
const WORD: &str = "active customer";
const QUERY: &str = "return db.query('SELECT customer_id FROM active_customers');";
const MARK: &str = "536897f04e053a6cea29be9c50a8426721f360db2c5f1630929e079f2936c79d";

fn page(days: u32) -> String {
    format!("---\nterm: active customer\nowner: finance\ntables: [active_customers]\ncode:\n  - {REPORT}\n---\n\n# Active customer\n\nA customer who bought something\nin the last {days} days.\n\n## Notes\n\nSales asked for this word.\n")
}

fn view(days: u32) -> String {
    format!("-- @business-def Customers with an order in the last {days} days.\nCREATE VIEW active_customers AS\n  SELECT customer_id FROM orders o\n  WHERE o.ordered_at > CURRENT_DATE - INTERVAL '{days} days';\n")
}

fn report(body: &str) -> String {
    format!("export function discountReport(db) {{\n  {body}\n}}\n\nexport function sendDiscounts(db) {{\n  return discountReport(db);\n}}\n")
}

/// A shop: owner (writes, trusted), finance (owns the word), dev.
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
        let base = std::env::temp_dir().join(format!("orchard-terms-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let s = Shop { base };
        s.file("db/orders.sql", "CREATE TABLE orders (\n  id INTEGER PRIMARY KEY,\n  customer_id INTEGER NOT NULL,\n  ordered_at DATE NOT NULL\n);\n");
        s.file(VIEW, &view(90));
        s.file(CODE, &report(QUERY));
        s.file(PAGE, &page(90));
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

    fn command(&self, key: &str, args: &[&str]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_orchard"));
        c.args(args)
            .env("ORCHARD_KEYS", self.base.join("keys"))
            .env("ORCHARD_KEY", key)
            .env("ORCHARD_STORE", self.base.join("store"))
            .env("ORCHARD_FOLDER", self.base.join("work"))
            .env("ORCHARD_KEY_PASSPHRASE", "");
        c
    }

    fn try_run(&self, key: &str, args: &[&str]) -> (i32, String) {
        let out = self.command(key, args).output().unwrap();
        (out.status.code().unwrap_or(-1), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
    }

    fn run(&self, key: &str, args: &[&str]) -> String {
        let (code, text) = self.try_run(key, args);
        assert!(code == 0 || code == 2, "{args:?}: {text}");
        text
    }

    /// Calls the table tool as an AI does: the server on its standard input, as the actor.
    fn as_ai(&self, args: Value) -> String {
        let mut child = self.command("helper", &["tools", "serve", "--inside", "--actor", "helper"]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let ask = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "orchard_schema", "arguments": args}});
        writeln!(child.stdin.take().unwrap(), "{ask}").unwrap();
        let out = child.wait_with_output().unwrap();
        let answer: Value = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stderr)));
        assert_eq!(answer["result"]["isError"], json!(false), "{answer}");
        answer["result"]["content"][0]["text"].as_str().unwrap().to_string()
    }

    /// A command that must be refused with this code; gives the whole text.
    fn no(&self, key: &str, code: &str, args: &[&str]) -> String {
        let (exit, text) = self.try_run(key, args);
        assert!(exit != 0 && exit != 2, "{args:?} went through: {text}");
        assert!(text.contains(code), "{args:?} is not refused with {code}: {text}");
        text
    }

    fn json(&self, key: &str, args: &[&str]) -> Value {
        let text = self.run(key, &[args, &["--json"]].concat());
        let v: Value = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{args:?}: {e}: {text}"));
        v.get("result").cloned().unwrap_or(v)
    }

    fn land(&self, why: &str) -> String {
        self.run("owner", &["read", "--reason", why]);
        let text = self.run("owner", &["history"]);
        text[text.find("c_").unwrap()..].chars().take(66).collect()
    }

    fn certify(&self, why: &str) {
        self.run("finance", &["term", "certify", WORD, "--reason", why]);
    }

    fn show(&self, term: &str) -> Value {
        self.json("dev", &["term", "show", term])
    }

    fn state(&self) -> String {
        self.show(WORD)["certified"]["state"].as_str().unwrap().to_string()
    }

    fn told(&self, who: &str) -> Vec<String> {
        let board = self.json(who, &["board"]);
        let list = board["toKnow"].as_array().unwrap();
        list.iter().map(|n| n["name"].as_str().unwrap().split_once('@').unwrap().1.to_string()).collect()
    }

    fn terms_of(&self, change: &str) -> Value {
        self.json("dev", &["impact", change])["terms"].clone()
    }
}

fn problems(d: &Value) -> String {
    d["problems"].as_array().unwrap().iter().map(|p| p.as_str().unwrap()).collect::<Vec<_>>().join("\n")
}

#[test]
fn the_page_of_a_word_has_its_keys_at_the_top_and_its_meaning_up_to_the_next_heading() {
    let list = |x: &str| vec![x.to_string()];
    let want = TermPage {
        path: PAGE.into(),
        term: WORD.into(),
        owner: Some("finance".into()),
        tables: list("active_customers"),
        code: list(REPORT),
        meaning: Some("A customer who bought something in the last 90 days.".into()),
    };
    assert_eq!(read_term_page(PAGE, &page(90)), Some(want.clone()));
    assert_eq!(read_term_page(PAGE, &page(90).replace('\n', "\r\n")), Some(want), "a file made on Windows");
    assert_eq!(read_term_page(PAGE, "# Just a note\n"), None);
    assert_eq!(read_term_page(PAGE, "---\nowner: finance\n---\ntext\n"), None, "no key \"term\": no page of a word");
    assert_eq!(read_term_page("terms/c.md", "---\nterm: Churn\n---\n"), Some(TermPage { path: "terms/c.md".into(), term: "Churn".into(), ..TermPage::default() }));
}

#[test]
fn a_word_is_shown_with_its_owner_tables_and_code_and_only_its_owner_checks_it() {
    let s = Shop::new("owner");
    let d = s.show(WORD);
    assert_eq!(
        json!([d["term"], d["owner"], d["path"], d["meaning"], d["certified"]["state"], d["problems"]]),
        json!([WORD, "finance", PAGE, "A customer who bought something in the last 90 days.", "no", []])
    );
    let links: Vec<Value> = d["links"].as_array().unwrap().iter().map(|l| json!([l["kind"], l["name"], l["there"], l["path"], l["line"]])).collect();
    assert_eq!(links, [json!(["table", "active_customers", true, VIEW, 2]), json!(["code", REPORT, true, CODE, 1])]);
    assert_eq!(d["mark"], MARK, "the fingerprint is the one of the JavaScript version");
    for who in ["owner", "dev"] {
        let e = s.no(who, "NOT_ALLOWED", &["term", "certify", WORD, "--reason", "I think it is right"]);
        assert!(e.contains("checked by its owner, finance"), "{e}");
    }
    assert_eq!(s.state(), "no");
    s.certify("Finance agreed on 90 days");
    let d = s.show("  Active   CUSTOMER ");
    assert_eq!(json!([d["certified"]["state"], d["certified"]["by"]]), json!(["yes", "finance"]));
    let list = s.run("dev", &["term", "list"]);
    assert!(list.lines().any(|l| l.split_whitespace().collect::<Vec<_>>().join(" ").starts_with(&format!("{WORD} finance yes {PAGE}"))), "{list}");
    let back = ["term", "uncertify", WORD, "--reason", "I look at it again"];
    s.run("finance", &back);
    assert_eq!(s.state(), "no");
    s.no("finance", "UNKNOWN", &back);
    s.no("dev", "UNKNOWN", &["term", "show", "churned customer"]);
}

#[test]
fn the_check_ends_when_the_page_a_table_or_the_code_changes_and_not_for_a_note_or_spacing() {
    let s = Shop::new("ends");
    s.certify("Finance agreed on 90 days");
    s.file(PAGE, &page(90).replace("Sales asked", "Marketing asked"));
    s.file(CODE, &report(&format!("  {QUERY}")).replace("sendDiscounts(db) {", "sendDiscounts(db, more) {"));
    s.land("a note, spacing, and code that the page does not name");
    assert_eq!(s.state(), "yes");
    s.file(CODE, &report(&format!("{}.slice(1);", &QUERY[..QUERY.len() - 1])));
    s.land("the code leaves one customer out");
    assert_eq!(s.state(), "out of date", "the code it names");
    s.certify("Finance agreed on the new code");
    s.file(VIEW, &view(60));
    s.land("the view counts 60 days");
    assert_eq!(s.state(), "out of date", "the table it names");
    s.certify("Finance agreed on the view");
    s.file(PAGE, &page(60));
    s.land("the page says 60 days");
    assert_eq!(s.state(), "out of date", "its own words");
    s.certify("Finance agreed on 60 days");
    assert_eq!(s.state(), "yes");
    s.file(PAGE, &page(60).replace("owner: finance", "owner: dev"));
    s.land("another owner");
    assert_eq!(s.state(), "out of date", "its owner");
    s.no("finance", "NOT_ALLOWED", &["term", "certify", WORD, "--reason", "I was the owner"]);
}

#[test]
fn a_check_covers_the_whole_piece_of_code_its_body_to_the_last_line_and_its_decorators() {
    let s = Shop::new("whole");
    // (what, file, name, code, from, to, how the check stands after the change)
    let all = [
        ("an arrow function with brackets in its parameters", "src/a.js", "arrow", "export const arrow = (a, o = {}) => {\n  const n = `${a ? '}' : '{'}`;\n  return 90;\n};\n", "return 90", "return 60", "out of date"),
        ("a call with types over several lines", "src/b.tsx", "Button", "export const Button = forwardRef<\n  HTMLButtonElement,\n  Props\n>((props, ref) => {\n  return days(90);\n});\n", "days(90)", "days(60)", "out of date"),
        ("a Python function with a long text", "src/c.py", "active", "@cached\ndef active(db):\n    q = \"\"\"\nSELECT 1\n\"\"\"\n    return db.run(q, 90)\n", "q, 90", "q, 60", "out of date"),
        ("a decorator of a Python function", "src/d.py", "daily", "@every(\n    days=90,\n)\ndef daily(db):\n    return db\n", "days=90", "days=60", "out of date"),
        ("a Rust function with a lifetime", "src/e.rs", "pick", "#[inline]\npub fn pick<'a>(s: &'a str) -> &'a str {\n    s.trim_start_matches('{')\n}\n\npub fn other() -> u8 {\n    1\n}\n", "'{'", "'}'", "out of date"),
        ("a style", "src/f.css", ".btn", ".btn {\n  color: red;\n  margin: 90px;\n}\n", "90px", "60px", "out of date"),
        // A change below a piece does not touch it.
        ("the code after a piece", "src/g.js", "quoted", "const quoted = (t) => `\"${t.replace(/\"/g, '')}\"`;\n\nexport function next() {\n  return 90;\n}\n", "return 90", "return 60", "yes"),
    ];
    for (i, (_, file, name, code, ..)) in all.iter().enumerate() {
        s.file(file, code);
        s.file(&format!("terms/w{i}.md"), &format!("---\nterm: word {i}\nowner: finance\ncode: {file}::{name}\n---\nA word.\n"));
    }
    s.land("one word for each piece");
    for i in 0..all.len() {
        s.run("finance", &["term", "certify", &format!("word {i}"), "--reason", "read and right"]);
    }
    for (_, file, _, code, from, to, _) in all {
        s.file(file, &code.replacen(from, to, 1));
    }
    s.land("90 becomes 60 everywhere");
    for (i, (what, .., state)) in all.iter().enumerate() {
        assert_eq!(s.show(&format!("word {i}"))["certified"]["state"], *state, "{what}");
    }
}

#[test]
fn a_page_with_a_problem_cannot_be_checked_and_says_why() {
    let s = Shop::new("problem");
    s.certify("Finance agreed on 90 days");
    s.file("terms/sales/active-customer.md", &page(30));
    s.land("Sales writes its own page");
    let d = s.show(WORD);
    assert_eq!(json!([d["certified"]["state"], d["mark"]]), json!(["out of date", null]));
    assert!(problems(&d).contains("more than one page"), "{d}");
    let e = s.no("finance", "NOT_ALLOWED", &["term", "certify", WORD, "--reason", "which one is it"]);
    assert!(e.contains("cannot be checked: more than one page"), "{e}");
    fs::remove_dir_all(s.base.join("work/terms/sales")).unwrap();
    s.land("one page again");
    assert_eq!(s.state(), "yes");
    s.file("terms/loyal.md", "---\nterm: loyal customer\ntables: loyal_customers\ncode: [reports/loyal.js]\n---\n");
    s.land("a page with no owner, no meaning and links to nothing");
    let d = s.show("loyal customer");
    let p = problems(&d);
    let lines: Vec<&str> = p.lines().collect();
    assert_eq!(lines.len(), 4, "{p}");
    for (line, says) in lines.iter().zip(["names no owner", "says no meaning", "table \"loyal_customers\" is not there", "code \"reports/loyal.js\" is not there"]) {
        assert!(line.contains(says), "{line}");
    }
}

#[test]
fn the_context_of_the_code_and_of_the_table_says_what_the_word_means_checked_or_not() {
    let s = Shop::new("context");
    s.certify("Finance agreed on 90 days");
    let text = |v: &Value| v["text"].as_str().unwrap().to_string();
    let head = "== what the business words mean ==\nactive customer (terms/active-customer.md, owner: finance): A customer who bought something in the last 90 days.\n    CHECKED by finance on ";
    for piece in [REPORT, "active_customers"] {
        let v = s.json("dev", &["context", piece]);
        let c = text(&v);
        assert!(c.contains(head) && c.contains("    held in: active_customers; worked out by: reports/discount.js::discountReport\n"), "{c}");
        let rows: Vec<Value> = v["terms"].as_array().unwrap().iter().map(|t| json!([t["term"], t["owner"], t["checked"], t["by"], t["tables"], t["code"]])).collect();
        assert_eq!(rows, [json!([WORD, "finance", "yes", "finance", ["active_customers"], [REPORT]])]);
    }
    s.file(VIEW, &view(60));
    s.land("the view counts 60 days");
    let c = text(&s.json("dev", &["context", "active_customers"]));
    let after = c.split("last 90 days.\n    OUT OF DATE: checked by finance on ").nth(1).unwrap_or_else(|| panic!("{c}"));
    assert!(after.lines().next().unwrap().ends_with("Ask a person before you rely on it."), "{c}");
    for budget in [50usize, 80, 130, 200, 400, 1000] {
        let v = s.json("dev", &["context", "active_customers", "--budget", &budget.to_string()]);
        let (c, shown) = (text(&v), v["terms"].as_array().unwrap().len());
        assert_eq!(c.contains("A customer who bought"), shown == 1);
        assert_eq!(shown as u64 + v["leftOut"]["terms"].as_u64().unwrap(), 1, "what did not fit is counted");
        assert!(shown == 0 || c.contains("last 90 days.\n    OUT OF DATE"), "no meaning without its check: {c}");
        let part = c.find("== what the business words").map_or(0, |at| c.len() - at);
        assert!(part <= budget * 4 / 5, "words and meanings take a fifth of the budget at most ({budget}): {part}");
    }
}

#[test]
fn a_change_says_which_word_it_ended_and_by_what_and_tells_the_owner_of_the_word_only() {
    let s = Shop::new("impact");
    s.certify("Finance agreed on 90 days");
    s.file(VIEW, &view(60));
    let change = s.land("the view counts 60 days");
    let t = s.terms_of(&change)[0].clone();
    assert_eq!(
        json!([t["term"], t["made"], t["checked"], t["by"], t["owner"], t["gone"], t["because"]]),
        json!([WORD, true, "out of date", "finance", "finance", false, ["the table active_customers"]])
    );
    let text = s.run("dev", &["impact", &change]);
    assert!(text.contains("active customer  (terms/active-customer.md, owner: finance)  NOW OUT OF DATE: finance had checked it"), "{text}");
    assert!(text.contains("because of: the table active_customers"), "{text}");
    assert_eq!((s.told("finance"), s.told("dev"), s.told("owner")), (vec![change.clone()], vec![], vec![]));
    let board = s.run("finance", &["board"]);
    assert!(!board.contains("active") && !board.contains("terms/") && !board.contains("db/"), "a notice names no word and no path: {board}");
    s.file(PAGE, &page(60));
    let second = s.land("the page says 60 days");
    let u = s.terms_of(&second)[0].clone();
    assert_eq!(json!([u["made"], u["because"]]), json!([false, ["its meaning"]]), "the check had ended before");
    assert!(u["before"].as_str().unwrap().contains("90 days") && u["after"].as_str().unwrap().contains("60 days"));
    s.certify("Finance agreed on 60 days");
    assert!(s.told("finance").is_empty());
    assert_eq!(s.terms_of(&change)[0]["checked"], "yes");
    s.file("readme.md", "# The shop\n");
    assert_eq!(s.terms_of(&s.land("something else")), json!([]));
    assert_eq!(s.try_run("owner", &["verify"]).0, 0);
}

fn id_in(text: &str, mark: &str) -> String {
    let at = text.find(mark).unwrap_or_else(|| panic!("no {mark} in {text}"));
    text[at..].chars().take(66).collect()
}

#[test]
fn an_ai_asks_for_the_words_one_word_and_a_table_with_its_tool_and_cannot_check_a_word() {
    let s = Shop::new("ai");
    let ids = ["ana", "ben", "helper"].map(|k| id_in(&s.run(k, &["key", "make", k]), "y_"));
    for (k, id) in ["ana", "ben"].iter().zip(&ids) {
        s.run("owner", &["key", "add", k, "--name", k, "--person", k]);
        s.run("owner", &["register", "reviewer-give", id]);
    }
    s.run("owner", &["key", "add", "helper", "--name", "helper", "--kind", "actor", "--person", "owner"]);
    s.run("owner", &["actor", "define", "helper", "--reason", "helps with code"]);
    s.run("owner", &["actor", "add", &ids[2], "--as", "helper", "--reason", "my AI helper"]);
    s.run("owner", &["grant", "give", &ids[2], "--minutes", "30"]);
    let folder = s.base.join("orchard");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("CONNECTOR.md"), "---\nname: orchard\nversion: 1.0.0\ntools:\n  - orchard_schema: reads\n---\n").unwrap();
    let entry = id_in(&s.run("owner", &["register", "add", folder.to_str().unwrap(), "--type", "connector"]), "r_");
    for who in ["ana", "ben"] {
        s.run(who, &["register", "review", &entry]);
    }
    s.run("owner", &["register", "allow", &entry, "--person", "owner"]);

    let has = |text: String, want: &str| assert!(text.replace("\": \"", "\":\"").contains(want), "no {want} in {text}");
    s.certify("Finance agreed on 90 days");
    has(s.as_ai(json!({})), WORD);
    has(s.as_ai(json!({})), "active_customers");
    has(s.as_ai(json!({"term": WORD})), "in the last 90 days");
    has(s.as_ai(json!({"term": WORD})), "\"state\":\"yes\"");
    has(s.as_ai(json!({"table": "active_customers"})), "Customers with an order in the last 90 days");

    s.file(PAGE, &page(60));
    s.land("Finance wants 60 days now");
    has(s.as_ai(json!({"term": WORD})), "in the last 60 days");
    has(s.as_ai(json!({"term": WORD})), "\"state\":\"out of date\"");
    s.no("helper", "NOT_ALLOWED", &["term", "certify", WORD, "--reason", "I am sure of it"]);
    assert_eq!(s.state(), "out of date");
}

#[test]
fn a_page_that_may_not_be_read_is_not_there_and_a_link_that_may_not_be_read_is_not_named() {
    let s = Shop::new("closed");
    s.certify("Finance agreed on 90 days");
    s.file(VIEW, &view(60));
    let change = s.land("the view counts 60 days");
    s.run("owner", &["restricted", "add", "file", VIEW, "--reason", "closed for everybody"]);
    let d = s.show(WORD);
    let link = &d["links"][0];
    assert_eq!(json!([link["there"], link["path"], d["mark"]]), json!([false, null, null]));
    assert_eq!(s.terms_of(&change)[0]["because"], json!(["something you may not read"]));
    let e = s.no("finance", "NOT_ALLOWED", &["term", "certify", WORD, "--reason", "I cannot see it all"]);
    assert!(e.contains("not there, or not yours to read"), "{e}");
    s.run("owner", &["restricted", "add", "file", PAGE, "--reason", "closed for everybody"]);
    s.no("dev", "UNKNOWN", &["term", "show", WORD]);
    assert_eq!(s.json("dev", &["term", "list"])["terms"], json!([]));
    assert_eq!(s.terms_of(&change), json!([]));
    let c = s.run("dev", &["context", REPORT, "--json"]);
    assert!(!c.contains("business words") && !c.contains("bought something"), "{c}");
    assert!(s.told("finance").is_empty());
}

// ── the playbook that waits ──────────────────────────────────────────────────

struct Run<'a> {
    s: &'a Shop,
    id: String,
}

fn with_playbook(s: &Shop) -> Run<'_> {
    let at = s.base.join("discounts");
    fs::create_dir_all(at.join("phases")).unwrap();
    fs::write(at.join("PLAYBOOK.md"), "---\ntitle: The discount report\n---\n\n# Discounts\n\n## Goal\n\nThe right customers get a discount.\n").unwrap();
    fs::write(at.join("phases/build.md"), "---\nphase: build\naccountable: dev\nneeds-checked: [active customer]\n---\n\n# Build\n").unwrap();
    s.run("owner", &["playbook", "publish", "discounts", "--path", at.to_str().unwrap(), "--reason", "the first version"]);
    let id = s.json("dev", &["run", "open", "discounts", "the discount report"])["id"].as_str().unwrap().to_string();
    Run { s, id }
}

impl Run<'_> {
    fn rule(&self, on: bool) {
        self.s.run("owner", &["rules", "set", &format!("playbooks.needs_checked={on}")]);
    }
    fn open(&self, piece: &str) -> String {
        self.s.json("dev", &["piece", "open", &self.id, piece])["id"].as_str().unwrap().to_string()
    }
    fn state(&self, piece: &str) -> String {
        self.s.json("dev", &["piece", "show", piece])["state"].as_str().unwrap().to_string()
    }
    fn pieces(&self) -> usize {
        self.s.json("dev", &["run", "show", &self.id])["pieces"].as_array().unwrap().len()
    }
    fn waits(&self) -> bool {
        self.s.json("dev", &["run", "show", &self.id])["phases"][0]["waits"].as_bool().unwrap()
    }
    fn text(&self) -> String {
        self.s.run("dev", &["run", "show", &self.id])
    }
}

#[test]
fn finance_goes_from_90_to_60_days_and_the_playbook_waits_at_every_step_until_finance_checks_again() {
    let s = Shop::new("waits");
    let p = with_playbook(&s);
    assert!(s.run("dev", &["playbook", "show", "discounts"]).contains("needs checked first: active customer"));

    // Off until the company turns it on: the phase says what it asks for, and nothing waits.
    let text = p.text();
    assert!(text.contains("(not enforced: the rule playbooks.needs_checked is off): active customer: NOT CHECKED"), "{text}");
    assert!(!p.waits());

    // On: the first piece does not open while nobody has checked the word.
    p.rule(true);
    let e = s.no("dev", "WAITS", &["piece", "open", &p.id, "build/report"]);
    assert!(e.contains("\"active customer\" is NOT CHECKED; its owner finance checks it: orchard term certify \"active customer\""), "{e}");
    assert_eq!((p.pieces(), p.waits()), (0, true));

    // Checked at 90 days: the work goes on.
    s.certify("Finance agreed on 90 days");
    let report = p.open("build/report");
    assert_eq!((p.state(&report).as_str(), p.waits()), ("open", false));

    // Finance changes 90 to 60 days: the open piece cannot be handed in, the next one not opened.
    s.file(VIEW, &view(60));
    s.file(PAGE, &page(60));
    s.land("active is 60 days now");
    let e = s.no("dev", "WAITS", &["piece", "check", &report]);
    assert!(e.contains("handing in the piece \"build/report\" waits") && e.contains("\"active customer\" is OUT OF DATE (checked by finance on "), "{e}");
    s.no("dev", "WAITS", &["piece", "open", &p.id, "build/letter"]);
    s.no("dev", "WAITS", &["piece", "open", &p.id, "another/name"]);
    assert_eq!((p.state(&report).as_str(), p.pieces()), ("open", 1), "nothing moved");
    let text = p.text();
    assert!(text.contains("WAITS for these meanings: active customer: OUT OF DATE (its owner: finance)"), "{text}");
    s.run("dev", &["piece", "check", &report, "--not-met"]);

    // Finance checks it again: the same step goes through.
    s.certify("Finance agreed on 60 days");
    s.run("dev", &["piece", "check", &report]);
    assert_eq!(p.state(&report), "checked");

    // It changes once more before the judgment: no "yes", but a "no" is always possible.
    s.file(VIEW, &view(30));
    s.land("active is 30 days now");
    s.no("owner", "WAITS", &["judge", &report, "--yes", "--reason", "the report is right"]);
    assert_eq!(p.state(&report), "checked");
    s.certify("Finance agreed on 30 days");
    s.run("owner", &["judge", &report, "--yes", "--reason", "the report is right"]);
    assert_eq!(p.state(&report), "approved");
}

#[test]
fn a_meaning_that_is_not_found_counts_as_not_checked_and_turning_the_rule_off_lets_the_work_go_on() {
    let s = Shop::new("missing");
    let p = with_playbook(&s);
    p.rule(true);
    s.certify("Finance agreed on 90 days");
    fs::remove_file(s.base.join("work").join(PAGE)).unwrap();
    s.land("the page is taken out");
    let e = s.no("dev", "WAITS", &["piece", "open", &p.id, "build/report"]);
    assert!(e.contains("\"active customer\" is not found"), "{e}");
    // A version published later without the wish does not free a run that is under way.
    let bare = s.base.join("bare");
    fs::create_dir_all(&bare).unwrap();
    fs::write(bare.join("PLAYBOOK.md"), "---\ntitle: The discount report\n---\n").unwrap();
    s.run("owner", &["playbook", "publish", "discounts", "--path", bare.to_str().unwrap(), "--reason", "a version with no phases"]);
    s.no("dev", "WAITS", &["piece", "open", &p.id, "build/report"]);
    s.file(PAGE, &page(90));
    s.land("the page is back");
    p.open("build/report");
    s.file(PAGE, &page(60));
    s.land("60 days now");
    s.no("dev", "WAITS", &["piece", "open", &p.id, "build/letter"]);
    p.rule(false);
    p.open("build/letter");
}
