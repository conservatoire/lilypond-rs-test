# AGENTS.md

- Formal tests live in `test/`; expectations come from the LilyPond
  Notation Reference and other format specifications, never from
  implementation output.
- Gate: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
  `cargo test`, `cargo build --release`. All must be green.
- Code comments: concise headlinese English per meaning unit.
- Undefined design points are recorded in README.md, not invented.
