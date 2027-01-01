# AGENTS.md — SigmaOS-look

## Build & Test

```sh
cargo build
cargo test
cargo clippy -- -D warnings
cargo fmt --check
```

## Rules

- No unsafe code (`#![forbid(unsafe_code)]`).
- No hardcoded secrets — env vars or secret manager only.
- GPL-3.0-or-later. SigmaOS identity only.
- Single `main` branch; tests follow AAA pattern.
- Component manifest: `COMPONENT.toml`. Interconnect: `tools-sigmaos.sh`.
- NO DEMO & NO STUB — real working code only.
- Fidelity target: byte-identical observable behaviour vs BSD `look(1)`
  where applicable.

## Component notes

- Faithful port of the BSD-derived look(1) reference (`look.c`):
  `binary_search`/`linear_search`/`print_from`/`compare` over the raw
  file bytes with the inverted LESS/GREATER/EQUAL convention, `-d`
  isalnum/isblank filtering, `-f` ASCII case folding, `-t` inclusive
  terminator truncation, `WORDLIST` gated on readability with `-a`
  taking precedence, and dictionary-mode `-d -f` defaults only when no
  file operand is given.
- `src/lib.rs` holds the byte-oriented search engine plus the
  open/fstat/mmap failure emulation (directory → "No such device",
  zero-length → "Invalid argument") and `strerror` text extraction;
  `src/main.rs` is the getopt_long replica (permutation, `--`, unique
  prefixes, POSIXLY_CORRECT) with glibc 4096-byte stdout buffering,
  `/dev/full` and SIGPIPE diagnostics.
- Differential contract: stdout/stderr/exit byte-identical to
  util-linux look 2.41.3 across the CLI matrix, a 600-case randomized
  fuzz, and edge suites (CRLF, NUL bytes, invalid UTF-8, missing
  trailing newline, WORDLIST, `/dev/full`, SIGPIPE, POSIXLY_CORRECT).

## Repository Skill

- Read `.agents/skills/sigmaos-look-maintenance/SKILL.md` before changing code, tests, manifests, or documentation.
- Also load `~/.agents/skills/sigmaos-universal-component-maintenance/SKILL.md` (universal rules for all SigmaOS repos).
- Also load `~/.agents/skills/sigmaos-engineering-principles-extended/SKILL.md` (domain-specific rules).
- Also load `.agents/skills/sigmaos-debian-mint-parity/SKILL.md`, `.agents/skills/sigmaos-testing-and-verification/SKILL.md`, and `.agents/skills/sigmaos-docs-wiki-and-security/SKILL.md`.
