// SPDX-License-Identifier: GPL-3.0-or-later
//! Integration tests for SigmaOS-look.

use sigmaos_look::{lookup, LookOpts};

fn l<'a>(content: &'a [u8], needle: &[u8]) -> Vec<&'a [u8]> {
    lookup(content, needle, &LookOpts::default())
}

#[test]
fn prefix_matches() {
    // Arrange
    let c = b"apple\napply\nbanana\ncherry\n";
    // Act & Assert
    assert_eq!(l(c, b"app"), vec![&b"apple\n"[..], &b"apply\n"[..]]);
    assert_eq!(l(c, b"banana"), vec![&b"banana\n"[..]]);
    assert!(l(c, b"zzz").is_empty());
}

#[test]
fn ignore_case() {
    // Arrange
    let o = LookOpts {
        ignore_case: true,
        ..Default::default()
    };
    let c = b"Apple\napply\nBANANA\n";
    // Act & Assert
    assert_eq!(
        lookup(c, b"app", &o),
        vec![&b"Apple\n"[..], &b"apply\n"[..]]
    );
}

#[test]
fn alnum_filter() {
    // Arrange
    let o = LookOpts {
        alnum: true,
        ..Default::default()
    };
    let c = b"foo-bar\nfoobar\nfooz\n";
    // Act & Assert: punctuation is ignored under -d comparison
    assert_eq!(
        lookup(c, b"foobar", &o),
        vec![&b"foo-bar\n"[..], &b"foobar\n"[..]]
    );
}

#[test]
fn terminate_char() {
    // Arrange
    let o = LookOpts {
        terminate: Some(b','),
        ..Default::default()
    };
    let c = b"foo,bar\nfooXbar\nfooy\n";
    // Act & Assert: -t compares "foo," (inclusive) — only foo,bar matches
    assert_eq!(lookup(c, b"foo,bar", &o), vec![&b"foo,bar\n"[..]]);
}

#[test]
fn empty_needle_matches_all() {
    // Arrange
    let c = b"a\nb\n";
    // Act & Assert: an empty key is a prefix of every line
    assert_eq!(l(c, b""), vec![&b"a\n"[..], &b"b\n"[..]]);
}

#[test]
fn missing_trailing_newline_preserved() {
    // Arrange
    let c = b"apple\napplication";
    // Act & Assert: the last line is emitted without an added newline
    assert_eq!(l(c, b"app"), vec![&b"apple\n"[..], &b"application"[..]]);
}

#[test]
fn invalid_utf8_bytes_match() {
    // Arrange
    let c = b"app\xffle\napplication\n";
    // Act & Assert: comparison is byte-oriented, not UTF-8
    assert_eq!(
        l(c, b"app"),
        vec![&b"app\xffle\n"[..], &b"application\n"[..]]
    );
}
