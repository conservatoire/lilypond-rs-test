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
- Tuplets (`\tuplet`, `\times`, nested), slurs, phrasing slurs, beams,
  articulations, dynamics, hairpins, fingerings, text scripts
- `\clef`, `\key`, `\time`, `\partial`, `\tempo`, `\repeat` with
  `\alternative`, grace notes, simultaneous branches, line/page
  breaks, `\version`, line and block comments
- ABC output (`print_abc`): unit length `L:1/4`, chords, ties, slurs,
  `(p:q:r` tuplets (nested tuplets count as one slot of the outer
  group; the ABC standard does not define nesting, so this is the
  documented extension here), grace notes with explicit durations,
  fingerings, inline key/metre/tempo fields; unrepresentable events
  are an error, not silently dropped
- Extended trill spans in all three formats: LilyPond
  `\startTrillSpan` / `\stopTrillSpan`, ABC `!trill(!` ..
  `!trill)!`, MusicXML `trill-mark` with `wavy-line` start/stop
  (`continue` is a span interior marker, no event)
- ABC input (`parse_abc`): header and inline fields (metre, unit
  length with metre-based default, tempo, key with clef), key
  signature and within-bar accidental state resolved into pitch
  alterations, chords, rests/spacers/multi-measure rests (count in
  whole notes) and the `y` spacing spacer, ties,
  slurs, tuplets including nested, grace notes, decorations
  (shorthand `~` roll, `H`/`L`/`M`/`O`/`P`/`S`/`T`/`u`/`v`, the
  common non-standard `R` roll and `J` slide, and `!...!` names),
  dynamics/hairpins,
  annotations, broken rhythm, bar lines, `m:` macros (pattern
  replacement in the body, later definitions replace earlier),
  `&` voice overlay as simultaneous branches over the current
  bar, `I:linebreak` symbol as a line break, `U:` symbol
  redefinition (symbols `H-W`, `h-w`, `~`, to a decoration or
  annotation, `!nil!` de-assigns), symbol lines `s:` aligned
  like lyrics on previous notes/chords (`*` skips, `|` advances
  a bar, adjacent lines stack), and volta repeats with
  endings (including implicit repeat starts). The last ending is
  bounded by the first ending's duration, as ABC gives it no
  explicit end marker. Header metadata other than metre, unit
  length, tempo, and key is read but not represented
- MusicXML 4.0 output (`print_musicxml`): one part, measures split at
  bar checks, integral divisions, tuplet time-modification carrying
  the combined ratio with numbered bracket notation
  (`tuplet-actual`/`tuplet-normal`) per nesting level, ties,
  slurs, articulations with placement (segno/coda as direction
  types, names without a dedicated element as
  `other-articulation`), dynamics, dashes/bracket spans,
  grace notes,
  simultaneous branches as voices with backup, repeat count as
  `times`
- Sustain pedal (`\sustainOn` / `\sustainOff`, MusicXML pedal
  start/stop) and octave shift (`\ottava #n`, MusicXML
  octave-shift) in the neutral form; ABC has neither, so ABC
  output is a conversion error for both. Dashes and bracket
  spans (MusicXML `dashes`/`bracket` directions, number and
  bracket line-end preserved, `continue` an interior marker)
  are neutral span attachments; LilyPond has no such notation,
  so canonical printing writes them literally
  (`\dashesStart`, `\bracketStart#"down"`), and ABC output is
  a conversion error
- MusicXML input (`parse_musicxml`): score-partwise, one part,
  divisions and tuplet time-modification resolved into nominal
  durations, nested tuplets by bracket number and ratio (a
  bracketless ratio change beyond the open levels infers a nested
  level), tie starts as tie flags, chord notes, grace notes,
  voices with backup/forward as simultaneous branches, key/time/
  clef attributes, dynamics/wedge/words/metronome directions
  (words in a direction carrying a metronome in any of its
  direction-type elements, or a sound tempo, are tempo text;
  words alone are a text attachment), segno/coda and rehearsal
  directions, notations including `other-*` names, beams,
  repeat/ending barlines, implicit measures as
  pickup length, and print breaks. Cue notes, harmony, lyrics,
  pedal change/discontinue/resume, and unsupported direction
  types are errors, not
  silently dropped: harmony needs a chord-symbol form distinct
  from annotation text, lyrics a syllable alignment form, and
  cue notes a flag with a sounding part, none defined yet Measures are separated
  by bar checks unless an explicit barline or repeat marker
  separates them
- Round trips LilyPond -> ABC -> neutral, LilyPond -> MusicXML ->
  neutral, and both mutual paths are exact for the mapped subset
  and pinned by formal tests. Zero MusicXML transposition is
  accepted as no transposition; a real transposition needs a
  written/sounding pitch distinction and stays an error, as
  does figured bass, which needs a figure form aligned with
  the bass line. Known losses outside that subset:
  phrasing slurs and beams in ABC, articulation direction in ABC,
  grace kind distinctions beyond slash in MusicXML, chord-symbol
  versus annotation text in ABC

Formal tests in `test/` take their expectations from the LilyPond
Notation Reference, the ABC standard, and the MusicXML
specification, not from implementation output. A deterministic
fixed-seed generator (`test/property.rs`, no dependency) also
builds neutral music inside the mutually representable subset and
pins exact round trips through all three formats and both mutual
paths (240 cases), plus extended features (simultaneous
branches, beams, phrasing slurs, directed articulations, bar
line kinds, partial, extended trill, breaks, sustain pedal,
octave shift, dashes/bracket spans; 220 cases) exact in
LilyPond and exact up to the known losses above in ABC and
MusicXML (simultaneous branches, pedal, ottava, and spans
are ABC conversion errors), plus
generated ABC symbol-line alignment against independently
built neutral music (120 cases). The articulation names `roll`, `slide`, `breath`, `snap`,
and `invertedfermata` come from ABC/MusicXML and have no LilyPond
script; canonical printing writes them literally so the neutral
form round-trips, but they are not valid LilyPond scripts.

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
  ABC multi-voice layout, MusicXML score-timewise and opus,
  MusicXML cue notes (no cue flag in the neutral form), pedal
  change/sostenuto, real transposition (written/sounding
  pitch distinction), figured bass (figure form)
- Scheme embedding
- `\header`, `\score`, and `\layout` semantics
- Note-name languages other than the default (nederlands)
- Error recovery and reporting form
