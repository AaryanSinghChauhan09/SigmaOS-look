// SPDX-License-Identifier: GPL-3.0-or-later
//! look — display lines beginning with a given string.

use sigmaos_look::{default_dict, lookup_file, LookOpts};
use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "look [options] <string> [<file>...]

Display lines beginning with a specified string.

Options:
  -a, --alternative        use the alternative dictionary
  -d, --alphanum           compare only alphanumerics and blanks
  -f, --ignore-case        ignore case (default with no file)
  -t, --terminate CHAR     string termination character
  -h, --help               display this help
  -V, --version            display version
";

fn main() -> ExitCode {
    let mut opts = LookOpts::default();
    let mut args: Vec<String> = Vec::new();
    let argv: Vec<String> = env::args().skip(1).collect();
    let mut i = 0;
    while i < argv.len() {
        let a = argv[i].as_str();
        let val = |i: &mut usize| -> Option<String> {
            *i += 1;
            argv.get(*i).cloned()
        };
        match a {
            "-a" | "--alternative" => opts.alternative = true,
            "-d" | "--alphanum" => opts.alnum = true,
            "-f" | "--ignore-case" => opts.ignore_case = true,
            "-t" | "--terminate" => match val(&mut i).and_then(|v| v.chars().next()) {
                Some(c) => opts.terminate = Some(c),
                None => return ExitCode::from(1),
            },
            "-h" | "--help" => {
                print!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            "-V" | "--version" => {
                println!("look (sigmaos) 0.1.0");
                return ExitCode::SUCCESS;
            }
            _ if a.starts_with("--terminate=") => {
                opts.terminate = a[12..].chars().next();
            }
            _ if a.starts_with('-') && a.len() > 1 => {
                // clustered shorts; -t takes the rest or next arg
                let chars: Vec<char> = a[1..].chars().collect();
                let mut j = 0;
                let mut bad = false;
                while j < chars.len() {
                    match chars[j] {
                        'a' => opts.alternative = true,
                        'd' => opts.alnum = true,
                        'f' => opts.ignore_case = true,
                        'h' => {
                            print!("{USAGE}");
                            return ExitCode::SUCCESS;
                        }
                        'V' => {
                            println!("look (sigmaos) 0.1.0");
                            return ExitCode::SUCCESS;
                        }
                        't' => {
                            let rest: String = chars[j + 1..].iter().collect();
                            if !rest.is_empty() {
                                opts.terminate = rest.chars().next();
                            } else {
                                match val(&mut i).and_then(|v| v.chars().next()) {
                                    Some(c) => opts.terminate = Some(c),
                                    None => return ExitCode::from(1),
                                }
                            }
                            j = chars.len();
                            break;
                        }
                        _ => {
                            bad = true;
                            break;
                        }
                    }
                    j += 1;
                }
                if bad {
                    eprintln!("look: invalid option -- '{}'", chars[j]);
                    eprintln!("Try 'look --help' for more information.");
                    return ExitCode::from(1);
                }
            }
            _ => args.push(a.to_string()),
        }
        i += 1;
    }

    if args.is_empty() {
        eprintln!("look: missing string argument");
        eprintln!("Try 'look --help' for more information.");
        return ExitCode::from(1);
    }
    let needle = args.remove(0);

    // dictionary defaults when no file is given
    if args.is_empty() {
        opts.alnum = true;
        opts.ignore_case = true;
    }

    let files: Vec<PathBuf> = if args.is_empty() {
        vec![PathBuf::from(default_dict(opts.alternative))]
    } else {
        args.iter().map(PathBuf::from).collect()
    };

    let mut found = false;
    for f in &files {
        match lookup_file(f, &needle, &opts) {
            Ok(lines) => {
                for l in lines {
                    println!("{l}");
                    found = true;
                }
            }
            Err(e) => {
                eprintln!("look: {}: {}", f.display(), e);
                return ExitCode::from(1);
            }
        }
    }
    if found {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}
