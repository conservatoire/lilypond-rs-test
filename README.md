# lilypond-rs-test

[WIP] LilyPond, ABC, and MusicXML mutual conversion library in Rust.

The purpose is to avoid humanity's LilyPond dead end: LilyPond is a
powerful music engraving system, but its notation is locked inside a
single implementation. A library that parses LilyPond into a neutral
music representation and converts between LilyPond, ABC, and MusicXML
keeps scores portable.

## Current state

A core subset of LilyPond music notation is parsed into an AST,
printed back in canonical absolute-octave form, and converted to ABC
and MusicXML:

- Pitches with `is`/`es` accidentals (including double and the
  contracted `es`/`as`) and `'`/`,` octave marks
- Absolute, `\relative` (with or without start pitch), `\fixed`, and
  `\absolute` octave entry, including the relative chord rule and `q`
  chord repetition
- Durations as reciprocal numbers, `\breve`/`\longa`/`\maxima`, dots,
  repeated `*n/m` scaling (inherited with the duration), duration
  inheritance, rests, spacer rests, multi-measure rests, ties
  (including per-note chord ties), bar checks and bar lines
- Tuplets (`\tuplet`, `\times`), slurs, phrasing slurs, beams,
  articulations, dynamics, hairpins, fingerings, text scripts
- `\clef`, `\key`, `\time`, `\partial`, `\tempo`, `\repeat` with
  `\alternative`, grace notes, simultaneous branches, line/page
  breaks, `\version`, line and block comments
- ABC output (`print_abc`): unit length `L:1/4`, chords, ties, slurs,
  `(p:q:r` tuplets, grace notes, inline key/metre/tempo fields;
  unrepresentable events are an error, not silently dropped
- MusicXML 4.0 output (`print_musicxml`): one part, measures split at
  bar checks, integral divisions, tuplet time-modification, ties,
  slurs, articulations, dynamics, grace notes, simultaneous branches
  as voices with backup

Formal tests in `test/` take their expectations from the LilyPond
Notation Reference, the ABC standard, and the MusicXML
specification, not from implementation output.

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
- ABC and MusicXML parsing (input direction), and the full conversion
  scope and mapping rules beyond the output entry above (multiple
  staves/parts, lyrics, figured bass, chord symbols)
- Scheme embedding
- `\header`, `\score`, and `\layout` semantics
- Note-name languages other than the default (nederlands)
- Error recovery and reporting form
