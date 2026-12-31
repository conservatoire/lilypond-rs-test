# lilypond-rs-test

[WIP] LilyPond, ABC, and MusicXML mutual conversion library in Rust.

The purpose is to avoid humanity's LilyPond dead end: LilyPond is a
powerful music engraving system, but its notation is locked inside a
single implementation. A library that parses LilyPond into a neutral
music representation and converts between LilyPond, ABC, and MusicXML
keeps scores portable.

## Current state

A core subset of LilyPond music notation is parsed into an AST and
printed back in canonical absolute-octave form:

- Pitches with `is`/`es` accidentals (including double) and `'`/`,`
  octave marks
- Absolute and `\relative` octave entry, including the relative
  chord rule and `q` chord repetition
- Durations as reciprocal numbers with dots and `*n/m` scaling,
  duration inheritance, rests, ties, bar checks
- `\version` line and `%` line comments

Formal tests in `test/` take their expectations from the LilyPond
Notation Reference, not from implementation output.

## Gate

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
```

## Undefined

Not yet defined, and deliberately not invented here:

- Packaging form and crate name/exports
- ABC and MusicXML conversion scope and mapping rules
- Scheme embedding
- `\header`, `\score`, and `\layout` semantics
- Note-name languages other than the default (nederlands)
- Tuplets, slurs, articulations, and other notation in the AST
- Error recovery and reporting form
