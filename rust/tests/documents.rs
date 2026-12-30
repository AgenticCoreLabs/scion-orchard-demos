//! The pages of the Rust edition, run as a reader would: every command of a page goes through or
//! is refused as the page says, and what the page shows is what the program prints.
//!
//! A page guides this test with notes in HTML comments: `after PAGE`, `terminal NAME`,
//! `file PATH`, `edit PATH :: OLD :: NEW`, `folder PATH from SAMPLE`, `run COMMAND`, `help`
//! and `skip`. A command that ends in `# refused` must be refused.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

const SPLIT: &str = "other pages go on from here";
const PAGES: [&str; 18] = [
    "README.md",
    "AGENTS.md",
    ".agents/skills/scion-orchard-setup/SKILL.md",
    ".agents/skills/scion-orchard-setup/references/one-person.md",
    ".agents/skills/scion-orchard-setup/references/one-business.md",
    ".agents/skills/scion-orchard-setup/references/company.md",
    "docs/GETTING-STARTED.md",
    "docs/USE-WITH-AI.md",
    "docs/PLAYBOOKS.md",
    "docs/PLAYBOOK-FOR-AI.md",
    "docs/COMPANIES.md",
    "docs/SKILLS.md",
    "docs/GUIDE.md",
    "docs/COMMANDS.md",
    "docs/LIMITS.md",
    "docs/INSIDE.md",
    "CHANGELOG.md",
    "SECURITY.md",
];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scion-orchard-rs")
}

fn text(file: &str) -> String {
    fs::read_to_string(root().join(file)).unwrap_or_else(|e| panic!("{file}: {e}")).replace("\r\n", "\n")
}

enum Part {
    Note(String),
    Block { kind: String, body: String },
}

/// The notes and the blocks of a page, in order. A block may be indented inside a list.
fn parts(page: &str) -> Vec<Part> {
    let mut out = Vec::new();
    let mut lines = page.lines();
    while let Some(line) = lines.next() {
        let bare = line.trim_start();
        if let Some(note) = bare.strip_prefix("<!-- check: ").and_then(|n| n.strip_suffix(" -->")) {
            out.push(Part::Note(note.to_string()));
        } else if let Some(kind) = bare.strip_prefix("```").filter(|k| !k.is_empty()) {
            let indent = &line[..line.len() - bare.len()];
            let body: Vec<&str> = lines.by_ref().take_while(|l| l.trim() != "```").map(|l| l.strip_prefix(indent).unwrap_or(l)).collect();
            out.push(Part::Block { kind: kind.to_string(), body: body.join("\n") + "\n" });
        }
    }
    out
}

/// The words of a shell line: quotes hold a word together, and an open "#" ends the line.
fn words(line: &str, home: &str) -> Vec<String> {
    let (mut out, mut word, mut open, mut quote) = (Vec::new(), String::new(), false, None);
    for c in line.chars().chain([' ']) {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => word.push(c),
            None if c == '"' || c == '\'' => (quote, open) = (Some(c), true),
            None if c.is_whitespace() => {
                if open {
                    out.push(std::mem::take(&mut word));
                }
                open = false;
            }
            None if c == '#' && !open => break,
            None => {
                word.push(c);
                open = true;
            }
        }
    }
    let at_home = |w: String| match w.split_once("~/") {
        Some((before, rest)) if before.is_empty() || before.ends_with('=') => format!("{before}{home}/{rest}"),
        _ => w,
    };
    out.into_iter().map(at_home).collect()
}

fn is_hex(c: char) -> bool {
    c.is_ascii_digit() || ('a'..='f').contains(&c)
}

/// The first id of a kind, such as `c_` and 64 hex digits.
fn id_in(out: &str, kind: &str) -> Option<String> {
    out.match_indices(kind).find_map(|(i, _)| {
        let id: String = out[i + kind.len()..].chars().take_while(|c| is_hex(*c)).collect();
        (id.len() == 64).then(|| format!("{kind}{id}"))
    })
}

/// A line without what changes from run to run: ids, days and the width of a column.
fn plain(line: &str) -> String {
    let one = |w: &str| {
        let chars: Vec<char> = w.chars().collect();
        let (mut out, mut i) = (String::new(), 0);
        while i < chars.len() {
            let rest = &chars[i..];
            let hex = rest.iter().skip(2).take_while(|c| is_hex(**c)).count();
            let is_day = rest.len() >= 10 && rest[..10].iter().enumerate().all(|(n, c)| if n == 4 || n == 7 { *c == '-' } else { c.is_ascii_digit() });
            if rest.len() > 2 && rest[0].is_ascii_lowercase() && rest[1] == '_' && hex >= 6 {
                out.push_str("ID");
                i += 2 + hex + usize::from(rest.get(2 + hex) == Some(&'…'));
            } else if is_day {
                out.push_str("DAY");
                i += 10;
            } else {
                out.push(chars[i]);
                i += 1;
            }
        }
        out
    };
    line.split_whitespace().map(one).collect::<Vec<_>>().join(" ")
}

fn assert_shown(shown: &str, real: &str, page: &str) {
    let lines: Vec<String> = real.lines().map(plain).collect();
    for line in shown.lines().map(plain).filter(|l| !l.is_empty() && l != "…") {
        let found = match line.strip_suffix('…') {
            Some(start) => lines.iter().any(|l| l.starts_with(start.trim_end())),
            None => lines.contains(&line),
        };
        assert!(found, "{page} shows a line that the program does not print:\n  {line}\nIt printed:\n{real}");
    }
}

struct Terminal {
    folder: PathBuf,
    env: BTreeMap<String, String>,
}

struct Reader {
    home: PathBuf,
    ids: BTreeMap<String, String>,
    terminals: BTreeMap<String, Terminal>,
    /// What the commands of the last block printed, and everything so far.
    last: String,
    all: String,
}

impl Drop for Reader {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.home);
    }
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let there = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy(&entry.path(), &there);
        } else {
            fs::copy(entry.path(), there).unwrap();
        }
    }
}

impl Reader {
    fn new() -> Self {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let home = std::env::temp_dir().join(format!("orchard-docs-{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed)));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap();
        Self { home, ids: BTreeMap::new(), terminals: BTreeMap::new(), last: String::new(), all: String::new() }
    }

    fn home(&self) -> String {
        self.home.display().to_string().replace('\\', "/")
    }

    fn at(&self, path: &str) -> PathBuf {
        self.home.join(path.strip_prefix("~/").unwrap_or(path))
    }

    fn orchard(&mut self, terminal: &str, args: &[String], refused: bool, page: &str) {
        let is_name = |a: &str| a.contains('-') && a.chars().all(|c| c.is_ascii_uppercase() || c == '-') && !a.starts_with('-');
        let args: Vec<String> = args
            .iter()
            .map(|a| if is_name(a) { self.ids.get(a).unwrap_or_else(|| panic!("{page}: the page never says where {a} comes from")).clone() } else { a.clone() })
            .collect();
        let term = &self.terminals[terminal];
        let mut run = Command::new(env!("CARGO_BIN_EXE_orchard"));
        run.args(&args).current_dir(&term.folder);
        for (name, _) in std::env::vars().filter(|(n, _)| n.starts_with("ORCHARD")) {
            run.env_remove(name);
        }
        let done = run.env("HOME", &self.home).env("USERPROFILE", &self.home).envs(&term.env).output().unwrap();
        let out = String::from_utf8_lossy(&done.stdout).into_owned() + &String::from_utf8_lossy(&done.stderr);
        let said = format!("{page}: orchard {}", args.join(" "));
        if refused {
            assert!(out.lines().any(|l| l.starts_with("Refused (")), "{said}\nshould be refused, and it went through:\n{out}");
        } else {
            assert!(done.status.success(), "{said}\ndoes not go through:\n{out}");
        }
        self.learn(&args, &out);
        self.last += &out;
        self.all += &out;
    }

    /// The ids that a reader copies from one answer into the next command.
    fn learn(&mut self, args: &[String], out: &str) {
        let mut keep = |name: String, id: Option<String>| {
            if let Some(id) = id {
                self.ids.insert(name, id);
            }
        };
        match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
            ["key", "make" | "show", who, ..] => {
                let who = who.to_uppercase();
                keep(format!("KEY-ID-OF-{who}"), id_in(out, "y_"));
                keep(format!("PUBLIC-KEY-OF-{who}"), out.lines().find_map(|l| l.strip_prefix("Public key: ")).map(|k| k.trim().to_string()));
            }
            ["grant", "give", ..] => keep("GRANT-ID".into(), id_in(out, "r_")),
            ["run", "open", ..] => keep("RUN-ID".into(), id_in(out, "r_")),
            ["piece", "open", ..] => keep("PIECE-ID".into(), id_in(out, "r_")),
            _ => {}
        }
        if let Some((_, after)) = out.split_once("Landed as change ") {
            keep("CHANGE-ID".into(), id_in(after, "c_"));
        }
    }

    fn line(&mut self, terminal: &str, raw: &str, page: &str) {
        // (The program is built already, and the test calls it by its own path.)
        if raw.starts_with("cargo ") || raw == "export PATH=\"$PWD/target/release:$PATH\"" {
            return;
        }
        let refused = raw.ends_with("# refused");
        let home = self.home();
        for w in raw.split(" && ").map(|l| words(l, &home)).filter(|w| !w.is_empty()) {
            let term = self.terminals.get_mut(terminal).unwrap();
            let here = |p: &String| term.folder.join(p);
            match w.iter().map(String::as_str).collect::<Vec<_>>()[..] {
                ["orchard", ..] => self.orchard(terminal, &w[1..], refused, page),
                ["export", ..] => term.env.extend(w[1..].iter().filter_map(|x| x.split_once('=')).map(|(n, v)| (n.to_string(), v.to_string()))),
                ["unset", ..] => term.env.retain(|n, _| !w[1..].contains(n)),
                ["read", "-rs", name] => drop(term.env.insert(name.to_string(), "a passphrase of the test".into())),
                ["mkdir", "-p", _] => fs::create_dir_all(here(&w[2])).unwrap(),
                ["cp", "-r", from, _] => copy(&root().join(from), &here(&w[3])),
                ["cd", _] => term.folder = here(&w[1]),
                ["echo", words, ">>", _] => {
                    let old = fs::read_to_string(here(&w[3])).unwrap_or_default();
                    fs::write(here(&w[3]), format!("{old}{words}\n")).unwrap();
                }
                _ => panic!("{page}: this test does not know the command {raw:?}"),
            }
        }
    }

    fn page(&mut self, page: &str, until_split: bool) {
        let (mut terminal, mut next) = ("you".to_string(), None::<(String, String)>);
        for part in parts(&text(page)) {
            let home = self.home.clone();
            self.terminals.entry(terminal.clone()).or_insert_with(|| Terminal { folder: home, env: BTreeMap::new() });
            match part {
                Part::Note(note) if note == SPLIT => {
                    if until_split {
                        return;
                    }
                }
                Part::Note(note) => {
                    let (what, arg) = note.split_once(' ').unwrap_or((&note, ""));
                    match what {
                        "after" => self.page(&format!("docs/{arg}"), true),
                        "terminal" => terminal = arg.to_string(),
                        "run" => {
                            self.last.clear();
                            self.line(&terminal, arg, page);
                        }
                        "folder" => {
                            let (to, from) = arg.split_once(" from ").unwrap();
                            copy(&root().join(from), &self.at(to));
                        }
                        "edit" => {
                            let [file, old, new] = arg.split(" :: ").collect::<Vec<_>>()[..] else { panic!("{page}: {note}") };
                            let was = fs::read_to_string(self.at(file)).unwrap();
                            assert!(was.contains(old), "{page}: {file} does not hold {old:?}");
                            fs::write(self.at(file), was.replacen(old, new, 1)).unwrap();
                        }
                        "file" | "skip" | "help" => next = Some((what.to_string(), arg.to_string())),
                        _ => panic!("{page}: an unknown note {note:?}"),
                    }
                }
                Part::Block { kind, body } => match (next.take(), kind.as_str()) {
                    (Some((what, file)), _) if what == "file" => {
                        let file = self.at(&file);
                        fs::create_dir_all(file.parent().unwrap()).unwrap();
                        fs::write(file, body).unwrap();
                    }
                    (Some(_), _) => {}
                    (None, "sh") => {
                        self.last.clear();
                        body.lines().filter(|l| !l.trim().is_empty()).for_each(|l| self.line(&terminal, l, page));
                    }
                    (None, "text") if !self.last.is_empty() => assert_shown(&body, &std::mem::take(&mut self.last), page),
                    _ => {}
                },
            }
        }
    }
}

fn read_as_a_reader(page: &str) {
    let mut reader = Reader::new();
    reader.page(page, false);
    assert!(reader.all.lines().count() >= 5, "{page}: hardly a command was run");
}

#[test]
fn the_final_check_of_the_setup_skill_does_what_it_says() {
    read_as_a_reader(".agents/skills/scion-orchard-setup/SKILL.md");
}

#[test]
fn the_setup_skill_for_one_person_does_what_it_says() {
    read_as_a_reader(".agents/skills/scion-orchard-setup/references/one-person.md");
}

#[test]
fn the_setup_skill_for_one_business_does_what_it_says() {
    read_as_a_reader(".agents/skills/scion-orchard-setup/references/one-business.md");
}

#[test]
fn the_setup_skill_for_a_company_does_what_it_says() {
    read_as_a_reader(".agents/skills/scion-orchard-setup/references/company.md");
}

#[test]
fn getting_started_does_what_it_says() {
    read_as_a_reader("docs/GETTING-STARTED.md");
}

#[test]
fn an_ai_works_as_the_page_says() {
    read_as_a_reader("docs/USE-WITH-AI.md");
}

#[test]
fn a_store_fits_a_company_as_the_page_says() {
    read_as_a_reader("docs/COMPANIES.md");
}

#[test]
fn a_playbook_waits_as_the_page_says() {
    read_as_a_reader("docs/PLAYBOOKS.md");
}

fn help() -> String {
    let done = Command::new(env!("CARGO_BIN_EXE_orchard")).arg("--help").output().unwrap();
    String::from_utf8(done.stdout).unwrap().replace("\r\n", "\n")
}

#[test]
fn the_guide_lists_every_command_as_the_help_does() {
    let help = help();
    let guide = text("docs/GUIDE.md");
    let (_, listed) = guide.split_once("<!-- check: help -->\n```text\n").unwrap();
    let (listed, _) = listed.split_once("\n```").unwrap();
    let (_, real) = help.trim_end().split_once('\n').unwrap();
    assert_eq!(listed.trim(), real.trim());
}

#[test]
fn every_command_that_a_page_names_exists() {
    let mut names = BTreeSet::new();
    for page in PAGES {
        let page = text(page);
        for (i, _) in page.match_indices("orchard ") {
            let before = page[..i].chars().next_back();
            let after: Vec<&str> = page[i + 8..].split(|c: char| !(c.is_ascii_lowercase() || c == '-')).take(1).collect();
            if matches!(before, Some('`' | '\n' | ' ')) && !after[0].is_empty() && !after[0].starts_with('-') {
                let line = page[..i].rsplit('\n').next().unwrap_or_default();
                // (In running text only what stands between backticks is a command.)
                if before == Some('`') || line.trim().is_empty() {
                    names.insert(after[0].to_string());
                }
            }
        }
    }
    assert!(names.len() > 25, "{names:?}");
    for name in names {
        let done = Command::new(env!("CARGO_BIN_EXE_orchard")).arg(&name).env("ORCHARD_STORE", std::env::temp_dir().join("orchard-docs-no-store")).output().unwrap();
        let out = String::from_utf8_lossy(&done.stdout).into_owned() + &String::from_utf8_lossy(&done.stderr);
        assert!(!out.contains("unknown command"), "a page names \"orchard {name}\", and there is no such command");
    }
}

/// (That every word of the help is a command, the test `help_words` proves.)
#[test]
fn the_tables_of_the_readme_and_of_the_page_for_agents_name_only_commands_of_the_help() {
    let help = help();
    let known = |name: &str| {
        let (cmd, sub) = name.split_once(' ').unwrap_or((name, ""));
        help.lines().filter(|l| l.starts_with("  ")).flat_map(|l| l.trim().split(" | ")).any(|part| {
            let mut words = part.split_whitespace();
            words.next() == Some(cmd) && (sub.is_empty() || words.next().is_some_and(|w| w.split('|').any(|s| s == sub)))
        })
    };
    for (page, least) in [("README.md", 35), ("AGENTS.md", 55)] {
        let body = text(page);
        let named: Vec<&str> = body.lines().filter(|l| l.starts_with("| **")).flat_map(|l| l.split('|').nth(3).unwrap().split('`').skip(1).step_by(2)).collect();
        assert!(named.len() > least, "{page}: only {} commands", named.len());
        for name in named {
            assert!(known(name), "{page} names \"{name}\", and the help does not");
        }
    }
}

/// The command and its second word, such as "key make" or "blame", of a text such as
/// `key make NAME` (a second word in capitals is what the reader fills in).
fn command_of(text: &str) -> String {
    let word = |w: &&str| w.chars().all(|c| c.is_ascii_lowercase() || c == '-') && !w.starts_with('-');
    text.split_whitespace().take(2).take_while(word).collect::<Vec<_>>().join(" ")
}

/// What the program says to these words, in a store that is not there.
fn says(words: &[&str]) -> String {
    let done = Command::new(env!("CARGO_BIN_EXE_orchard")).args(words).env("ORCHARD_STORE", std::env::temp_dir().join("orchard-docs-no-store")).output().unwrap();
    String::from_utf8_lossy(&done.stdout).into_owned() + &String::from_utf8_lossy(&done.stderr)
}

#[test]
fn the_command_page_explains_each_command_of_the_help() {
    let page = text("docs/COMMANDS.md");
    let (_, tables) = page.split_once("\n## Start, keys and rules\n").unwrap();
    // (The first cell of a row that describes a command; the table of rules has other rows.)
    let rows = tables.lines().skip_while(|l| !l.starts_with("| Command |")).filter(|l| l.starts_with("| `") && !l.split('`').nth(1).unwrap().contains(['.', '_']));
    let listed: BTreeSet<String> = rows.map(|l| command_of(l.split('`').nth(1).unwrap())).filter(|c| !["trusted"].contains(&c.as_str())).collect();
    let mut real = BTreeSet::new();
    let help = help();
    for line in help.lines().filter(|l| l.starts_with("  ") && !l.contains("--store DIR")) {
        let mut last = String::new();
        // ("[--yes|--no]" and "start [--jwks FILE]|status" hold a "|" too: only words count.)
        for part in line.split("   (").next().unwrap().split(" | ") {
            let mut words = part.split_whitespace();
            let first = words.next().unwrap().to_string();
            let rest = words.collect::<Vec<_>>().join(" ");
            // A part such as "approve <id>" goes on with the command before it.
            let goes_on = !last.is_empty() && says(&[&first]).contains("unknown command");
            let (cmd, subs) = if goes_on { (last.clone(), format!("{first} {rest}")) } else { (first, rest) };
            let mut second = String::new();
            let mut depth = 0;
            let mut found = Vec::new();
            // ("[open|add]" holds commands that may be left out; "[--yes|--no]" holds options.)
            let subs = match subs.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                Some(inner) if inner.chars().all(|c| c.is_ascii_lowercase() || c == '|') => format!("|{inner}"),
                _ => subs,
            };
            for c in subs.chars().chain("|".chars()) {
                match c {
                    '[' | '<' => depth += 1,
                    ']' | '>' => depth -= 1,
                    '|' if depth == 0 => found.push(std::mem::take(&mut second)),
                    _ if depth == 0 => second.push(c),
                    _ => {}
                }
            }
            for alternative in found {
                let sub = command_of(alternative.split_whitespace().next().unwrap_or_default());
                // (The yes and no of a vote are answers, not commands.)
                let sub = if cmd == "vote" || cmd == "review" { String::new() } else { sub };
                real.insert(format!("{cmd} {sub}").trim().to_string());
                // After a longer part, such as "--class code", the "|" stands between values.
                if alternative.split_whitespace().count() > 1 {
                    break;
                }
            }
            last = cmd;
        }
    }
    assert!(real.len() > 200, "only {} commands in the help", real.len());
    let missing: Vec<_> = real.iter().filter(|c| !listed.contains(*c) && !listed.iter().any(|l| l.starts_with(&format!("{c} ")) && !c.contains(' '))).collect();
    assert!(missing.is_empty(), "docs/COMMANDS.md does not explain {missing:?}");
    let invented: Vec<_> = listed.iter().filter(|c| !real.contains(*c)).collect();
    assert!(invented.is_empty(), "docs/COMMANDS.md explains {invented:?}, and the help does not name them");
}

#[test]
fn the_command_page_gives_each_error_code_its_exit_value() {
    let page = text("docs/COMMANDS.md");
    let listed: BTreeSet<(String, String)> =
        page.split("\n## Error codes\n").nth(1).unwrap().split("\n## ").next().unwrap().lines().filter(|l| l.starts_with("| `")).map(|l| (l.split('`').nth(1).unwrap().to_string(), l.split('|').nth(2).unwrap().trim().to_string())).collect();
    let source = text("crates/orchard-core/src/errors.rs");
    let real: BTreeSet<(String, String)> = source
        .split("code: \"")
        .skip(1)
        .map(|part| (part.split('"').next().unwrap().to_string(), part.split("exit: ").nth(1).unwrap().split(',').next().unwrap().to_string()))
        .collect();
    assert!(real.len() > 25);
    assert_eq!(listed, real);
}

fn anchors(page: &str) -> BTreeSet<String> {
    let slug = |h: &str| h.trim().to_lowercase().chars().filter(|c| c.is_alphanumeric() || *c == ' ' || *c == '-').map(|c| if c == ' ' { '-' } else { c }).collect();
    page.lines().filter(|l| l.starts_with('#')).map(|l| slug(l.trim_start_matches('#'))).collect()
}

#[test]
fn every_link_leads_somewhere() {
    let mut count = 0;
    for page in PAGES {
        let body = text(page);
        let folder = root().join(page).parent().unwrap().to_path_buf();
        let links = body.split("](").skip(1).filter_map(|l| l.split_once(')')).map(|(l, _)| l);
        let pictures = body.split("src=\"").skip(1).chain(body.split("srcset=\"").skip(1)).filter_map(|l| l.split_once('"')).map(|(l, _)| l);
        for link in links.chain(pictures).filter(|l| !l.starts_with("http")) {
            let (file, anchor) = link.split_once('#').unwrap_or((link, ""));
            let there = if file.is_empty() { root().join(page) } else { folder.join(file) };
            assert!(there.exists(), "{page}: the link {link} leads nowhere");
            assert!(anchor.is_empty() || anchors(&fs::read_to_string(&there).unwrap()).contains(anchor), "{page}: {link} has no such heading");
            count += 1;
        }
    }
    assert!(count > 20);
}

#[test]
fn the_pages_keep_to_the_style() {
    for page in PAGES {
        let body = text(page);
        for bad in ["\u{2014}", "\u{2013}", "Scion-orchard", "Scion Orchard", "ontology", "C:\\Users", "/home/"] {
            assert!(!body.contains(bad), "{page} holds {bad:?}");
        }
    }
}
