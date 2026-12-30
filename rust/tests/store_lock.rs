//! The lock of a store: writers that come at the same moment wait for each other.

use orchard_core::errors::ErrorCode;
use orchard_core::store::StoreWriteLock;

/// On Windows a lock file that is being deleted answers "access denied" for a moment. That is
/// a lock in the hand of another writer, and no fault.
#[test]
fn writers_that_meet_wait_and_get_no_fault() {
    let dir = std::env::temp_dir().join(format!("orchard-lock-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let writers: Vec<_> = (0..12)
        .map(|_| {
            let dir = dir.clone();
            std::thread::spawn(move || {
                for _ in 0..400 {
                    match StoreWriteLock::acquire_with_wait(&dir, 0) {
                        Ok(lock) => drop(lock),
                        Err(e) => assert_eq!(e.code, ErrorCode::Busy, "{}", e.message),
                    }
                }
            })
        })
        .collect();
    let ended: Vec<_> = writers.into_iter().map(|w| w.join()).collect();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(ended.iter().all(|w| w.is_ok()), "a writer got a fault");
}

/// Sets the time of the lock file back, as if its writer had been at work for that long.
fn make_older(file: &std::path::Path, seconds: u64) {
    let mut opts = std::fs::OpenOptions::new();
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        opts.access_mode(0x100); // only its times: the file itself is kept open by its writer
    }
    #[cfg(not(windows))]
    opts.write(true);
    let then = std::time::SystemTime::now() - std::time::Duration::from_secs(seconds);
    opts.open(file).unwrap().set_modified(then).unwrap();
}

/// A large folder can take longer than two minutes to read. An early build let a second writer
/// in then, while the first one was still at work.
#[test]
fn a_writer_that_lives_keeps_its_lock_however_long_it_takes() {
    let dir = std::env::temp_dir().join(format!("orchard-long-lock-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join(".orchard.lock");
    let held = StoreWriteLock::acquire_with_wait(&dir, 0).unwrap();
    for hours in [1, 100] {
        make_older(&file, hours * 3600);
        assert_eq!(StoreWriteLock::acquire_with_wait(&dir, 0).err().unwrap().code, ErrorCode::Busy);
        assert!(file.exists());
    }
    drop(held);
    assert!(!file.exists());
    // What a writer leaves behind when it crashes stops nobody, from this build or an early one.
    for left in ["pid=99999999 held\n", "pid=99999999\n", ""] {
        std::fs::write(&file, left).unwrap();
        if left.is_empty() && cfg!(windows) {
            make_older(&file, 130); // (Windows cannot tell an empty file from one just made.)
        }
        drop(StoreWriteLock::acquire_with_wait(&dir, 0).unwrap());
        assert!(!file.exists(), "{left:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Two writers are never inside at the same time.
#[test]
fn only_one_writer_is_inside() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static INSIDE: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!("orchard-one-lock-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let writers: Vec<_> = (0..8)
        .map(|_| {
            let dir = dir.clone();
            std::thread::spawn(move || {
                for _ in 0..300 {
                    if let Ok(lock) = StoreWriteLock::acquire_with_wait(&dir, 0) {
                        assert_eq!(INSIDE.fetch_add(1, Ordering::SeqCst), 0, "a second writer came in");
                        std::thread::yield_now();
                        INSIDE.fetch_sub(1, Ordering::SeqCst);
                        drop(lock);
                    }
                }
            })
        })
        .collect();
    let ended: Vec<_> = writers.into_iter().map(|w| w.join()).collect();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(ended.iter().all(|w| w.is_ok()));
}

/// A folder that cannot be written is still a fault, and not a lock that somebody holds.
#[test]
fn a_folder_that_is_not_there_is_a_fault() {
    let dir = std::env::temp_dir().join(format!("orchard-no-lock-{}", std::process::id()));
    assert_eq!(StoreWriteLock::acquire_with_wait(&dir, 0).err().unwrap().code, ErrorCode::Fault);
}
