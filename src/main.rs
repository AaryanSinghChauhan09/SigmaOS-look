#![forbid(unsafe_code)]

// SPDX-License-Identifier: GPL-3.0-or-later
//! look — display lines beginning with a given string.

use sigmaos_look::{dict_path, errno_str, lookup, read_dict, LookOpts};
use std::env;
use std::ffi::OsString;
use std::io::{self, Write};
use std::os::unix::ffi::OsStrExt;
use std::process::ExitCode;

const USAGE: &str = "\
\nUsage:\n \
{prog} [options] <string> [<file>...]\n\
\nDisplay lines beginning with a specified string.\n\
\nOptions:\n \
 -a, --alternative        use the alternative dictionary\n \
 -d, --alphanum           compare only blanks and alphanumeric characters\n \
 -f, --ignore-case        ignore case differences when comparing\n \
 -t, --terminate <char>   define the string-termination character\n\
\n \
 -h, --help               display this help\n \
 -V, --version            display version\n\
\nFor more details see look(1).\n";

/// (name, has_arg, val) in getopt_long table order.
const LONGOPTS: &[(&str, bool, u8)] = &[
    ("alternative", false, b'a'),
    ("alphanum", false, b'd'),
    ("ignore-case", false, b'f'),
    ("terminate", true, b't'),
    ("version", false, b'V'),
    ("help", false, b'h'),
];

fn arg_bytes(a: &OsString) -> &[u8] {
    a.as_os_str().as_bytes()
}

fn is_option(arg: &[u8]) -> bool {
    arg.len() > 1 && arg[0] == b'-'
}

fn is_long(arg: &[u8]) -> bool {
    arg.len() > 2 && arg[0] == b'-' && arg[1] == b'-'
}

fn eprint_raw(bytes: &[u8]) {
    let _ = io::stderr().write_all(bytes);
}

/// argv[0] verbatim, used by getopt diagnostics.
fn argv0_full() -> Vec<u8> {
    env::args_os()
        .next()
        .map(|a| a.as_os_str().as_bytes().to_vec())
        .unwrap_or_else(|| b"look".to_vec())
}

/// `program_invocation_short_name`: basename of argv[0].
fn prog_short() -> Vec<u8> {
    let a0 = argv0_full();
    let s = a0.iter().rposition(|&c| c == b'/').map_or(0, |i| i + 1);
    a0[s..].to_vec()
}

fn getopt_err(msg: &[u8]) {
    let mut out = argv0_full();
    out.extend_from_slice(b": ");
    out.extend_from_slice(msg);
    out.push(b'\n');
    eprint_raw(&out);
}

fn app_err(msg: &[u8]) {
    let mut out = prog_short();
    out.extend_from_slice(b": ");
    out.extend_from_slice(msg);
    out.push(b'\n');
    eprint_raw(&out);
}

fn try_help_fail() -> ExitCode {
    let mut msg = b"Try '".to_vec();
    msg.extend_from_slice(&prog_short());
    msg.extend_from_slice(b" --help' for more information.\n");
    eprint_raw(&msg);
    ExitCode::from(1)
}

/// glibc stdio emulation: stdout is fully buffered with a 4096-byte
/// buffer; overflow flushes mid-stream and the final flush runs at exit.
struct Out {
    buf: Vec<u8>,
    stdout: io::Stdout,
}

const OUT_CAP: usize = 4096;

enum OutErr {
    /// EPIPE: the reference dies of SIGPIPE (status 141).
    Pipe,
    /// Write failed; carries the `strerror` text.
    Io(String),
}

impl Out {
    fn new() -> Self {
        Out {
            buf: Vec::with_capacity(OUT_CAP),
            stdout: io::stdout(),
        }
    }

    fn flush_buf(&mut self) -> Result<(), OutErr> {
        if self.buf.is_empty() {
            return Ok(());
        }
        let data = std::mem::take(&mut self.buf);
        let mut lock = self.stdout.lock();
        let r = lock.write_all(&data).and_then(|_| lock.flush());
        drop(lock);
        match r {
            Ok(()) => Ok(()),
            Err(e) => {
                self.buf = data;
                if e.kind() == io::ErrorKind::BrokenPipe {
                    Err(OutErr::Pipe)
                } else {
                    Err(OutErr::Io(errno_str(&e)))
                }
            }
        }
    }

    /// Buffer `data`, flushing each time the 4096-byte buffer fills.
    fn write(&mut self, mut data: &[u8]) -> Result<(), OutErr> {
        while !data.is_empty() {
            if self.buf.len() >= OUT_CAP {
                self.flush_buf()?;
            }
            let n = (OUT_CAP - self.buf.len()).min(data.len());
            self.buf.extend_from_slice(&data[..n]);
            data = &data[n..];
        }
        Ok(())
    }

    /// Final flush at exit.
    fn finish(mut self) -> ExitCode {
        match self.flush_buf() {
            Ok(()) => ExitCode::SUCCESS,
            Err(OutErr::Pipe) => ExitCode::from(141),
            Err(OutErr::Io(s)) => {
                let mut msg = b"write error: ".to_vec();
                msg.extend_from_slice(s.as_bytes());
                app_err(&msg);
                ExitCode::from(1)
            }
        }
    }
}

/// Resolve a long option name (already split from `=arg`) to its table
/// index: exact match, else unique prefix. Returns Err(possibilities)
/// for the ambiguous case.
fn resolve_long(name: &[u8]) -> Result<usize, Vec<usize>> {
    let mut matches = Vec::new();
    for (i, (n, _, _)) in LONGOPTS.iter().enumerate() {
        if n.as_bytes() == name {
            return Ok(i);
        }
        if !name.is_empty() && n.as_bytes().starts_with(name) {
            matches.push(i);
        }
    }
    match matches.len() {
        1 => Ok(matches[0]),
        0 => Err(Vec::new()),
        _ => Err(matches),
    }
}

fn main() -> ExitCode {
    let argv: Vec<OsString> = env::args_os().skip(1).collect();
    let posix =
        env::var_os("POSIXLY_CORRECT").is_some() || env::var_os("_POSIX_OPTION_ORDER").is_some();

    let mut opts = LookOpts::default();
    let mut operands: Vec<OsString> = Vec::new();
    let mut stop_opts = false;

    let mut i = 0usize;
    while i < argv.len() {
        let a = arg_bytes(&argv[i]);
        if !stop_opts {
            if a == b"--" {
                stop_opts = true;
                i += 1;
                continue;
            }
            if posix && !is_option(a) {
                stop_opts = true;
            } else if is_long(a) {
                i = match long_option(&argv, i, &mut opts) {
                    Ok(next) => next,
                    Err(code) => return code,
                };
                continue;
            } else if is_option(a) {
                i = match short_cluster(&argv, i, &mut opts) {
                    Ok(next) => next,
                    Err(code) => return code,
                };
                continue;
            }
        }
        operands.push(argv[i].clone());
        i += 1;
    }

    if operands.is_empty() || operands.len() > 2 {
        app_err(b"bad usage");
        return try_help_fail();
    }

    let needle = arg_bytes(&operands[0]).to_vec();
    let (alnum, ignore_case) = if operands.len() == 1 {
        // Dictionary mode defaults -d -f when no file is given.
        (true, true)
    } else {
        (opts.alnum, opts.ignore_case)
    };
    let run_opts = LookOpts {
        alnum,
        ignore_case,
        alternative: opts.alternative,
        terminate: opts.terminate,
    };

    let (file_path, file_bytes): (std::path::PathBuf, Vec<u8>) = if operands.len() == 2 {
        (
            std::path::PathBuf::from(&operands[1]),
            arg_bytes(&operands[1]).to_vec(),
        )
    } else {
        let p = dict_path(opts.alternative);
        (std::path::PathBuf::from(std::ffi::OsStr::from_bytes(&p)), p)
    };

    let content = match read_dict(&file_path) {
        Ok(c) => c,
        Err(e) => {
            let mut msg = file_bytes;
            msg.extend_from_slice(b": ");
            msg.extend_from_slice(e.as_bytes());
            app_err(&msg);
            return ExitCode::from(1);
        }
    };

    let matches = lookup(&content, &needle, &run_opts);
    if matches.is_empty() {
        return ExitCode::from(1);
    }
    let mut out = Out::new();
    for m in &matches {
        if let Err(e) = out.write(m) {
            return match e {
                OutErr::Pipe => ExitCode::from(141),
                OutErr::Io(s) => {
                    let mut first = prog_short();
                    first.extend_from_slice(b": stdout: ");
                    first.extend_from_slice(s.as_bytes());
                    first.push(b'\n');
                    eprint_raw(&first);
                    app_err(b"write error");
                    ExitCode::from(1)
                }
            };
        }
    }
    out.finish()
}

/// Process `--long` at `argv[i]`; returns the next index or an exit code.
fn long_option(argv: &[OsString], i: usize, opts: &mut LookOpts) -> Result<usize, ExitCode> {
    let a = arg_bytes(&argv[i]);
    let body = &a[2..];
    let eq = body.iter().position(|&b| b == b'=');
    let (name, inline) = match eq {
        Some(p) => (&body[..p], Some(body[p + 1..].to_vec())),
        None => (body, None),
    };
    let idx = match resolve_long(name) {
        Ok(i) => i,
        Err(matches) if matches.is_empty() => {
            let mut msg = b"unrecognized option '--".to_vec();
            msg.extend_from_slice(name);
            msg.push(b'\'');
            getopt_err(&msg);
            return Err(try_help_fail());
        }
        Err(matches) => {
            let mut msg = b"option '--".to_vec();
            msg.extend_from_slice(name);
            msg.extend_from_slice(b"' is ambiguous; possibilities:");
            for &m in &matches {
                msg.extend_from_slice(b" '--");
                msg.extend_from_slice(LONGOPTS[m].0.as_bytes());
                msg.push(b'\'');
            }
            msg.push(b'\n');
            getopt_err(&msg[..msg.len() - 1]);
            return Err(try_help_fail());
        }
    };
    let (lname, has_arg, val) = LONGOPTS[idx];
    let optarg = if let Some(v) = inline {
        if !has_arg {
            let mut msg = b"option '--".to_vec();
            msg.extend_from_slice(lname.as_bytes());
            msg.extend_from_slice(b"' doesn't allow an argument");
            getopt_err(&msg);
            return Err(try_help_fail());
        }
        Some(v)
    } else if has_arg {
        if i + 1 < argv.len() {
            let v = arg_bytes(&argv[i + 1]).to_vec();
            return apply_long(val, Some(v), opts).map(|_| i + 2);
        }
        let mut msg = b"option '--".to_vec();
        msg.extend_from_slice(lname.as_bytes());
        msg.extend_from_slice(b"' requires an argument");
        getopt_err(&msg);
        return Err(try_help_fail());
    } else {
        None
    };
    apply_long(val, optarg, opts).map(|_| i + 1)
}

fn apply_long(val: u8, arg: Option<Vec<u8>>, opts: &mut LookOpts) -> Result<(), ExitCode> {
    match val {
        b'a' => opts.alternative = true,
        b'd' => opts.alnum = true,
        b'f' => opts.ignore_case = true,
        b't' => opts.terminate = arg.and_then(|v| v.first().copied()),
        b'V' => {
            println!("look (sigmaos) 0.1.0");
            return Err(ExitCode::SUCCESS);
        }
        b'h' => {
            let usage = USAGE.replace("{prog}", &String::from_utf8_lossy(&prog_short()));
            print!("{usage}");
            return Err(ExitCode::SUCCESS);
        }
        _ => unreachable!(),
    }
    Ok(())
}

/// Process a short-option cluster at `argv[i]`; returns next index.
fn short_cluster(argv: &[OsString], i: usize, opts: &mut LookOpts) -> Result<usize, ExitCode> {
    let a = arg_bytes(&argv[i]);
    let mut j = 1usize;
    while j < a.len() {
        let c = a[j];
        j += 1;
        match c {
            b'a' | b'd' | b'f' => {
                apply_short(c, opts)?;
            }
            b't' => {
                let optarg = if j < a.len() {
                    Some(a[j..].to_vec())
                } else if i + 1 < argv.len() {
                    let v = arg_bytes(&argv[i + 1]).to_vec();
                    // -t consumes the next argv element entirely.
                    return apply_long(b't', Some(v), opts).map(|_| i + 2);
                } else {
                    let mut msg = b"option requires an argument -- '".to_vec();
                    msg.push(c);
                    msg.push(b'\'');
                    getopt_err(&msg);
                    return Err(try_help_fail());
                };
                apply_long(b't', optarg, opts)?;
                return Ok(i + 1);
            }
            b'V' | b'h' => {
                apply_short(c, opts)?;
                return Ok(i + 1);
            }
            _ => {
                let mut msg = b"invalid option -- '".to_vec();
                msg.push(c);
                msg.push(b'\'');
                getopt_err(&msg);
                return Err(try_help_fail());
            }
        }
    }
    Ok(i + 1)
}

fn apply_short(c: u8, opts: &mut LookOpts) -> Result<(), ExitCode> {
    apply_long(c, None, opts)
}
