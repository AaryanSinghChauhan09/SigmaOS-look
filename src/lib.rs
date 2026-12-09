// SPDX-License-Identifier: GPL-3.0-or-later
//! look — display lines beginning with a given string (BSD look).
//!
//! Binary-searches a sorted file for lines with a given prefix, then
//! expands in both directions to print every match. Supports the
//! dictionary-mode comparisons (`-d` alnum-only, `-f` ignore-case, both
//! default when no file is given), `-t` termination char, `-a`
//! alternative dictionary, and `WORDLIST` env override.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

use std::fs;
use std::io;
use std::path::Path;

/// Runtime options.
#[derive(Clone, Debug)]
#[derive(Default)]
pub struct LookOpts {
    /// `-d`: compare only blanks and alphanumerics.
    pub alnum: bool,
    /// `-f`: ignore case.
    pub ignore_case: bool,
    /// `-a`: use the alternative dictionary (/usr/share/dict/web2).
    pub alternative: bool,
    /// `-t CHAR`: truncate the search string at the first CHAR.
    pub terminate: Option<char>,
}


/// Default dictionary path, honouring `WORDLIST` then `-a`.
pub fn default_dict(alternative: bool) -> String {
    if let Ok(w) = std::env::var("WORDLIST") {
        if !w.is_empty() {
            return w;
        }
    }
    if alternative {
        "/usr/share/dict/web2".to_string()
    } else {
        "/usr/share/dict/words".to_string()
    }
}

/// Reduce a string to its comparison key under the given options.
/// `is_needle` applies the `-t` termination truncation (upstream applies
/// it to the search string only, never to file lines).
fn key_of(s: &str, opts: &LookOpts, is_needle: bool) -> Vec<u8> {
    let mut out = Vec::new();
    for c in s.chars() {
        // -t: compare up to and including the first occurrence of the char
        let term = is_needle && opts.terminate == Some(c);
        if opts.alnum && !(c.is_ascii_alphanumeric() || c == ' ' || c == '\t') {
            if term {
                break;
            }
            continue;
        }
        let mut b = c as u32;
        if opts.ignore_case && (0x41..=0x5a).contains(&b) {
            b += 32;
        }
        // emit UTF-8-ish: keep ASCII fast path, else encode the char
        if b < 0x80 {
            out.push(b as u8);
        } else {
            let mut buf = [0u8; 4];
            out.extend_from_slice(
                c.to_lowercase()
                    .next()
                    .unwrap_or(c)
                    .encode_utf8(&mut buf)
                    .as_bytes(),
            );
        }
        if term {
            break;
        }
    }
    out
}

/// Compare a line's leading bytes against the needle key.
/// Returns Ordering of line-prefix vs needle-prefix.
fn cmp_prefix(line_key: &[u8], needle: &[u8]) -> std::cmp::Ordering {
    use std::cmp::Ordering::*;
    let n = needle.len().min(line_key.len());
    for i in 0..n {
        if line_key[i] != needle[i] {
            return line_key[i].cmp(&needle[i]);
        }
    }
    // all compared equal: shorter is "less" unless needle exhausted
    if line_key.len() < needle.len() {
        Less
    } else {
        Equal
    }
}

/// `line` has `needle` as a prefix under the comparison rules.
fn has_prefix(line: &str, needle_key: &[u8], opts: &LookOpts) -> bool {
    let lk = key_of(line, opts, false);
    lk.len() >= needle_key.len() && &lk[..needle_key.len()] == needle_key
}

/// Find all lines in `content` starting with `needle`.
/// `content` must be sorted under the same comparison for binary search
/// to be meaningful; falls back correctly regardless.
pub fn lookup(content: &str, needle: &str, opts: &LookOpts) -> Vec<String> {
    let nkey = key_of(needle, opts, true);
    if nkey.is_empty() {
        return Vec::new();
    }
    let lines: Vec<&str> = content.lines().collect();
    if lines.is_empty() {
        return Vec::new();
    }
    // binary search: lower bound of first line whose prefix >= needle
    let mut lo = 0usize;
    let mut hi = lines.len();
    while lo < hi {
        let mid = (lo + hi) / 2;
        let lk = key_of(lines[mid], opts, false);
        if cmp_prefix(&lk, &nkey) == std::cmp::Ordering::Less {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    // scan backward to first match, forward collecting matches
    let mut start = lo;
    while start > 0 && has_prefix(lines[start - 1], &nkey, opts) {
        start -= 1;
    }
    let mut out = Vec::new();
    let mut i = start;
    while i < lines.len() && has_prefix(lines[i], &nkey, opts) {
        out.push(lines[i].to_string());
        i += 1;
    }
    out
}

/// Read `path` and return matching lines.
pub fn lookup_file(path: &Path, needle: &str, opts: &LookOpts) -> io::Result<Vec<String>> {
    let content = fs::read_to_string(path)?;
    Ok(lookup(&content, needle, opts))
}
