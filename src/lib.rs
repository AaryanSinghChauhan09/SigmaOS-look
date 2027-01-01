// SPDX-License-Identifier: GPL-3.0-or-later
//! look — display lines beginning with a given string.
//!
//! Faithful port of the BSD-derived look(1) reference implementation:
//! binary search over a sorted file followed by a linear scan, with the
//! `-d` alnum/blank filter, `-f` case folding, `-t` string termination,
//! `-a` alternative dictionary, and `WORDLIST` environment override.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

use std::ffi::OsStr;
use std::fs;
use std::io::{self, Read};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

/// Default word list path.
pub const WORDS: &str = "/usr/share/dict/words";
/// Alternative word list path (`-a`).
pub const WORDS_ALT: &str = "/usr/share/dict/web2";

/// Runtime options.
#[derive(Clone, Debug, Default)]
pub struct LookOpts {
    /// `-d`/`--alphanum`: compare only blanks and alphanumerics.
    pub alnum: bool,
    /// `-f`/`--ignore-case`: ignore case when comparing.
    pub ignore_case: bool,
    /// `-a`/`--alternative`: use the alternative dictionary.
    pub alternative: bool,
    /// `-t`/`--terminate`: truncate the search string after the first
    /// occurrence of this byte (`None` or `0` disables).
    pub terminate: Option<u8>,
}

/// Select the dictionary path: `-a` wins over `WORDLIST`, which is used
/// only when set and readable; otherwise the default word list.
/// Returns the raw path bytes (the reference uses `getenv` verbatim).
pub fn dict_path(alternative: bool) -> Vec<u8> {
    if alternative {
        return WORDS_ALT.as_bytes().to_vec();
    }
    if let Some(w) = std::env::var_os("WORDLIST") {
        let p = Path::new(OsStr::from_bytes(w.as_os_str().as_bytes()));
        // access(file, R_OK): any successfully opened read handle counts.
        if fs::File::open(p).is_ok() {
            return w.as_os_str().as_bytes().to_vec();
        }
    }
    WORDS.as_bytes().to_vec()
}

/// C-locale `isalnum`: ASCII letters and digits only.
fn is_alnum(b: u8) -> bool {
    b.is_ascii_alphanumeric()
}

/// C-locale `isblank`: space and tab only.
fn is_blank(b: u8) -> bool {
    b == b' ' || b == b'\t'
}

/// C-locale `tolower` on a single byte.
fn lower(b: u8) -> u8 {
    if b.is_ascii_uppercase() {
        b + 32
    } else {
        b
    }
}

const EQUAL: i32 = 0;
const GREATER: i32 = 1;
const LESS: i32 = -1;

/// Search state mirroring the reference `compare()` globals.
struct Searcher<'a> {
    buf: &'a [u8],
    dflag: bool,
    fflag: bool,
    /// Filtered needle; `stringlen == string.len()`.
    string: &'a [u8],
    stringlen: usize,
    comparbuf: Vec<u8>,
}

impl<'a> Searcher<'a> {
    /// Port of `compare(s2, s2end)`.
    ///
    /// Copies up to `stringlen` comparable bytes from the line starting at
    /// `s2` (stopping at `'\n'` or `s2end`), then `strncmp`s against the
    /// needle. Returns LESS/GREATER/EQUAL with the reference's inverted
    /// sign convention: GREATER means the line sorts *before* the needle.
    fn compare(&mut self, s2: usize, s2end: usize) -> i32 {
        self.comparbuf.clear();
        let mut i = self.stringlen;
        let mut j = s2;
        while j < s2end && self.buf[j] != b'\n' && i > 0 {
            let ch = self.buf[j];
            if !self.dflag || is_alnum(ch) || is_blank(ch) {
                self.comparbuf.push(ch);
                i -= 1;
            }
            j += 1;
        }
        // strncmp(comparbuf, string, stringlen): the buffer is NUL
        // terminated at comparbuf.len(), so positions past it read as 0.
        for k in 0..self.stringlen {
            let a = if k < self.comparbuf.len() {
                self.comparbuf[k]
            } else {
                0
            };
            let b = self.string[k];
            let (a, b) = if self.fflag {
                (lower(a), lower(b))
            } else {
                (a, b)
            };
            if a != b {
                return if a > b { LESS } else { GREATER };
            }
        }
        EQUAL
    }

    /// `SKIP_PAST_NEWLINE`: advance `p` past the first `'\n'` at or after
    /// `p`, bounded by `back`.
    fn skip_past_newline(&self, p: &mut usize, back: usize) {
        while *p < back {
            let b = self.buf[*p];
            *p += 1;
            if b == b'\n' {
                break;
            }
        }
    }

    /// Port of `binary_search`: returns a line start at or before the
    /// first matching line.
    fn binary_search(&mut self, mut front: usize, mut back: usize) -> usize {
        let mut p = front + (back - front) / 2;
        self.skip_past_newline(&mut p, back);
        while p < back && back > front {
            if self.compare(p, back) == GREATER {
                front = p;
            } else {
                back = p;
            }
            p = front + (back - front) / 2;
            self.skip_past_newline(&mut p, back);
        }
        front
    }

    /// Port of `linear_search`: first EQUAL line at or after `front`,
    /// or `None` when a LESS line is reached first.
    fn linear_search(&mut self, mut front: usize, back: usize) -> Option<usize> {
        while front < back {
            match self.compare(front, back) {
                EQUAL => return Some(front),
                LESS => return None,
                _ => {}
            }
            self.skip_past_newline(&mut front, back);
        }
        None
    }

    /// Port of `print_from`: collect the byte ranges of every matching
    /// line starting at `front`. Ranges include the trailing `'\n'` when
    /// present; the final line of a file without one is emitted bare.
    fn print_from(&mut self, mut front: usize, back: usize, out: &mut Vec<(usize, usize)>) {
        while front < back && self.compare(front, back) == EQUAL {
            let start = front;
            let mut eol = false;
            while front < back && !eol {
                if self.buf[front] == b'\n' {
                    eol = true;
                }
                front += 1;
            }
            out.push((start, front));
        }
    }
}

/// Find all lines in `content` beginning with `needle` under `opts`.
///
/// Applies the reference ordering: `-t` truncation of the raw needle
/// (inclusive of the terminator), then the `-d` filter, then the
/// binary/linear search. Returns the matching line byte ranges, each
/// including its `'\n'` terminator when present.
pub fn lookup<'a>(content: &'a [u8], needle: &[u8], opts: &LookOpts) -> Vec<&'a [u8]> {
    // -t: keep everything up to and including the first terminator byte.
    let mut string: &[u8] = needle;
    if let Some(t) = opts.terminate {
        if t != 0 {
            if let Some(i) = string.iter().position(|&b| b == t) {
                string = &string[..=i];
            }
        }
    }
    // -d: reduce the needle to blanks and alphanumerics.
    let filtered;
    let string: &[u8] = if opts.alnum {
        filtered = string
            .iter()
            .copied()
            .filter(|&b| is_alnum(b) || is_blank(b))
            .collect::<Vec<u8>>();
        &filtered
    } else {
        string
    };
    let stringlen = string.len();

    let mut s = Searcher {
        buf: content,
        dflag: opts.alnum,
        fflag: opts.ignore_case,
        string,
        stringlen,
        comparbuf: Vec::with_capacity(stringlen + 1),
    };
    let back = content.len();
    let front = s.binary_search(0, back);
    let front = s.linear_search(front, back);
    let mut ranges = Vec::new();
    if let Some(f) = front {
        s.print_from(f, back, &mut ranges);
    }
    ranges.into_iter().map(|(a, b)| &content[a..b]).collect()
}

/// Extract the `strerror` text from an I/O error, dropping Rust's
/// `" (os error N)"` suffix to match C `errno` diagnostics.
pub fn errno_str(e: &io::Error) -> String {
    let s = e.to_string();
    if let Some(idx) = s.rfind(" (os error ") {
        if s.ends_with(')') {
            return s[..idx].to_string();
        }
    }
    s
}

/// Read a dictionary file the way the reference does: `open`, `fstat`,
/// then an `mmap` of the whole file. Emulates the observable failures:
/// directories fail with `ENODEV` ("No such device") and zero-length
/// files with `EINVAL` ("Invalid argument") because `mmap` rejects both.
///
/// On success returns the file's bytes. On failure returns the `strerror`
/// text the reference would print after `look: PATH:`.
pub fn read_dict(path: &Path) -> Result<Vec<u8>, String> {
    let f = fs::File::open(path).map_err(|e| errno_str(&e))?;
    let md = f.metadata().map_err(|e| errno_str(&e))?;
    if md.is_dir() {
        return Err("No such device".to_string());
    }
    if md.len() == 0 {
        return Err("Invalid argument".to_string());
    }
    let mut v = Vec::with_capacity(md.len() as usize);
    (&f).read_to_end(&mut v).map_err(|e| errno_str(&e))?;
    Ok(v)
}
