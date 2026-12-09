// SPDX-License-Identifier: GPL-3.0-or-later
//! Integration tests for SigmaOS-look.

use sigmaos_look::{lookup, LookOpts};

fn l(content: &str, needle: &str) -> Vec<String> {
    lookup(content, needle, &LookOpts::default())
}

#[test]
fn prefix_matches() {
    let c = "apple\napply\nbanana\ncherry\n";
    assert_eq!(l(c, "app"), vec!["apple", "apply"]);
    assert_eq!(l(c, "banana"), vec!["banana"]);
    assert!(l(c, "zzz").is_empty());
}

#[test]
fn ignore_case() {
    let o = LookOpts {
        ignore_case: true,
        ..Default::default()
    };
    let c = "Apple\napply\nBANANA\n";
    assert_eq!(lookup(c, "app", &o), vec!["Apple", "apply"]);
}

#[test]
fn alnum_filter() {
    let o = LookOpts {
        alnum: true,
        ..Default::default()
    };
    // punctuation is ignored under -d comparison
    let c = "foo-bar\nfoobar\nfooz\n";
    assert_eq!(lookup(c, "foobar", &o), vec!["foo-bar", "foobar"]);
}

#[test]
fn terminate_char() {
    let o = LookOpts {
        terminate: Some(','),
        ..Default::default()
    };
    let c = "foo,bar\nfooXbar\nfooy\n";
    // -t, compares "foo," (inclusive) — only foo,bar matches
    assert_eq!(lookup(c, "foo,bar", &o), vec!["foo,bar"]);
}

#[test]
fn empty_needle() {
    assert!(l("a\nb\n", "").is_empty());
}
