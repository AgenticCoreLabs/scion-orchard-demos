//! The merge of two changes of one file keeps every line that either side added.
use orchard_vcs::merge3::{merge3, Merged};

fn merged(base: &str, ours: &str, theirs: &str) -> String {
    match merge3(Some(base.as_bytes()), ours.as_bytes(), theirs.as_bytes()) {
        Merged::Clean(bytes) => String::from_utf8(bytes).unwrap(),
        Merged::Conflict(kind, _) => panic!("{kind}: {base:?} {ours:?} {theirs:?}"),
    }
}

#[test]
fn a_line_added_after_a_last_line_without_a_line_ending_is_kept() {
    assert_eq!(merged("a\nb\nc", "a\nb\nc\nd", "x\na\nb\nc"), "x\na\nb\nc\nd");
    assert_eq!(merged("a\nb\nc", "a\nb\nc\nd\n", "x\na\nb\nc"), "x\na\nb\nc\nd\n");
    assert_eq!(merged("a\nb\nc", "x\na\nb\nc", "a\nb\nc\nd\ne"), "x\na\nb\nc\nd\ne");
}

#[test]
fn a_last_line_that_one_side_ends_or_takes_away_stays_so() {
    assert_eq!(merged("a\nb\nc", "a\nb\nc\n", "x\na\nb\nc"), "x\na\nb\nc\n");
    assert_eq!(merged("a\nb\nc\nd", "a\nb\nc", "x\na\nb\nc\nd"), "x\na\nb\nc");
}

#[test]
fn two_different_ends_of_one_file_are_a_conflict() {
    let m = merge3(Some(b"a\nb\nc"), b"a\nb\nc\nd", b"a\nb\nc\ne");
    assert!(matches!(m, Merged::Conflict("lines", _)));
}
