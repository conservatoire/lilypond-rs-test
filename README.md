# lilypond-rs-test

[WIP] LilyPond, ABC, and MusicXML mutual conversion library in Rust.

The purpose is to avoid humanity's LilyPond dead end: LilyPond is a
powerful music engraving system, but its notation is locked inside a
single implementation. A library that parses LilyPond into a neutral
music representation and converts between LilyPond, ABC, and MusicXML
keeps scores portable.

## Current state

A core subset of LilyPond music notation is parsed into an AST,
printed back in canonical absolute-octave form, and converted to and
from ABC and MusicXML:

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
  `(p:q:r` tuplets, grace notes with explicit durations, fingerings,
  inline key/metre/tempo fields; unrepresentable events are an
  error, not silently dropped
- ABC input (`parse_abc`): header and inline fields (metre, unit
  length with metre-based default, tempo, key with clef), key
  signature and within-bar accidental state resolved into pitch
  alterations, chords, rests/spacers/multi-measure rests, ties,
  slurs, tuplets, grace notes, decorations, dynamics/hairpins,
  annotations, broken rhythm, bar lines, and volta repeats with
  endings (including implicit repeat starts). The last ending is
  bounded by the first ending's duration, as ABC gives it no
  explicit end marker. Header metadata other than metre, unit
  length, tempo, and key is read but not represented
- MusicXML 4.0 output (`print_musicxml`): one part, measures split at
  bar checks, integral divisions, tuplet time-modification, ties,
  slurs, articulations with placement, dynamics, grace notes,
  simultaneous branches as voices with backup, repeat count as
  `times`
- MusicXML input (`parse_musicxml`): score-partwise, one part,
  divisions and tuplet time-modification resolved into nominal
  durations, tie starts as tie flags, chord notes, grace notes,
  voices with backup/forward as simultaneous branches, key/time/
  clef attributes, dynamics/wedge/words/metronome directions,
  notations, beams, repeat/ending barlines, implicit measures as
  pickup length, and print breaks. Measures are separated by bar
  checks unless an explicit barline or repeat marker separates them
- Round trips LilyPond -> ABC -> neutral, LilyPond -> MusicXML ->
  neutral, and both mutual paths are exact for the mapped subset
  and pinned by formal tests. Known losses outside that subset:
  phrasing slurs and beams in ABC, articulation direction in ABC,
  grace kind distinctions beyond slash in MusicXML, chord-symbol
  versus annotation text in ABC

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
- Full conversion scope beyond the mapped subset above: multiple
  staves/parts/voices, lyrics, figured bass, chord symbols,
  transpose/chordmode/lyrics modes, explicit ABC key signatures,
  ABC multi-voice layout, MusicXML score-timewise and opus
- Scheme embedding
- `\header`, `\score`, and `\layout` semantics
- Note-name languages other than the default (nederlands)
- Error recovery and reporting form
