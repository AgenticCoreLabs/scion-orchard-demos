//! A link in a working folder leads to another place. A checkout writes nothing there, and
//! takes nothing away there.

use std::fs;
use std::path::{Path, PathBuf};

use orchard_core::errors::ErrorCode;
use orchard_core::keys::KeySigner;
use orchard_core::ledger::now_ms;
use orchard_core::store::Store;
use orchard_vcs::work::{checkout_folder, read_folder};

/// A folder link. On Windows it is a junction, which every user may make.
#[cfg(windows)]
fn link_folder(to: &Path, at: &Path) {
    let done = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(at).arg(to).output().unwrap();
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
}

#[cfg(unix)]
fn link_folder(to: &Path, at: &Path) {
    std::os::unix::fs::symlink(to, at).unwrap();
}

/// A file link, or `false` where this user may not make one (Windows without developer mode).
#[cfg(windows)]
fn link_file(to: &Path, at: &Path) -> bool {
    std::os::windows::fs::symlink_file(to, at).is_ok()
}

#[cfg(unix)]
fn link_file(to: &Path, at: &Path) -> bool {
    std::os::unix::fs::symlink(to, at).is_ok()
}

struct World {
    dir: PathBuf,
    store: Store,
    first: String,
    second: String,
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// Two versions. The second one has another plan and one more file in `docs`. The folder is at
/// the first one, and next to it is a place that is not of the project.
fn world(tag: &str) -> World {
    let dir = std::env::temp_dir().join(format!("orchard-links-{tag}-{}-{}", std::process::id(), now_ms()));
    let me = KeySigner::generate();
    let mut store = Store::init(&dir.join("store"), tag, "code", &me.public_key, now_ms()).unwrap();
    let work = dir.join("work");
    fs::create_dir_all(work.join("docs")).unwrap();
    fs::create_dir_all(dir.join("outside")).unwrap();
    let mut save = |files: &[(&str, &str)]| {
        for (path, text) in files {
            fs::write(work.join(path), text).unwrap();
        }
        read_folder(&mut store, &work, "try", "a change of the test", &me, now_ms()).unwrap().change
    };
    let first = save(&[("plan.md", "one\n"), ("docs/a.md", "one\n")]);
    let second = save(&[("plan.md", "two\n"), ("docs/new.md", "two\n")]);
    checkout_folder(&store, &work, &first, true).unwrap();
    World { dir, store, first, second }
}

#[test]
fn nothing_is_written_through_a_link_to_a_folder() {
    let w = world("folder");
    let (work, out) = (w.dir.join("work"), w.dir.join("outside"));
    fs::remove_dir_all(work.join("docs")).unwrap();
    // The same file as in the version, so that nothing else is in the way.
    fs::write(out.join("a.md"), "one\n").unwrap();
    link_folder(&out, &work.join("docs"));
    for force in [false, true] {
        let e = checkout_folder(&w.store, &work, &w.second, force).unwrap_err();
        assert_eq!(e.code, ErrorCode::Dirty, "{}", e.message);
        assert!(e.message.contains("a link, \"docs\""), "{}", e.message);
        assert!(!out.join("new.md").exists());
        assert_eq!(fs::read_to_string(work.join("plan.md")).unwrap(), "one\n", "nothing at all was written");
    }
}

#[test]
fn nothing_is_taken_away_through_a_link_to_a_folder() {
    let w = world("away");
    let (work, out) = (w.dir.join("work"), w.dir.join("outside"));
    // The folder is at a version with `docs`, and goes to one without it.
    let me = KeySigner::generate();
    let mut other = Store::init(&w.dir.join("other"), "other", "code", &me.public_key, now_ms()).unwrap();
    let there = w.dir.join("work-other");
    fs::create_dir_all(there.join("docs")).unwrap();
    fs::write(there.join("plan.md"), "one\n").unwrap();
    let plain = read_folder(&mut other, &there, "try", "only the plan", &me, now_ms()).unwrap().change;
    fs::write(there.join("docs/a.md"), "one\n").unwrap();
    read_folder(&mut other, &there, "try", "one more file", &me, now_ms()).unwrap();
    fs::remove_dir_all(there.join("docs")).unwrap();
    fs::write(out.join("a.md"), "one\n").unwrap();
    link_folder(&out, &there.join("docs"));
    checkout_folder(&other, &there, &plain, true).unwrap();
    assert_eq!(fs::read_to_string(out.join("a.md")).unwrap(), "one\n");
    assert_eq!(fs::read_to_string(work.join("docs/a.md")).unwrap(), "one\n");
}

#[test]
fn a_link_at_the_place_of_a_file_is_never_written_through() {
    let w = world("file");
    let (work, mine) = (w.dir.join("work"), w.dir.join("outside/mine.txt"));
    fs::write(&mine, "my own work\n").unwrap();
    fs::remove_file(work.join("plan.md")).unwrap();
    if !link_file(&mine, &work.join("plan.md")) {
        // (A junction at the place of the file is a link too, and everybody may make one.)
        link_folder(&w.dir.join("outside"), &work.join("plan.md"));
    }
    let e = checkout_folder(&w.store, &work, &w.second, false).unwrap_err();
    assert_eq!(e.code, ErrorCode::Dirty, "{}", e.message);
    assert!(e.message.contains("\"plan.md\" is a link here"), "{}", e.message);
    // With --force the link goes, and what it led to stays.
    checkout_folder(&w.store, &work, &w.second, true).unwrap();
    assert!(fs::symlink_metadata(work.join("plan.md")).unwrap().is_file());
    assert_eq!(fs::read_to_string(work.join("plan.md")).unwrap(), "two\n");
    assert_eq!(fs::read_to_string(&mine).unwrap(), "my own work\n");
    assert_eq!(checkout_folder(&w.store, &work, &w.first, false).unwrap().written, 2);
}
