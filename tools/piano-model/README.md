# Piano model

A workbench, apart from the engine: it measures a recorded piano note by
note, looks for the few laws under what it measured, and plays the piano
back from them, to find out how much of a piano a small model can hold. It
also holds the test cards a piano is recorded from, and the tool that reads
such a recording.

Nothing here is part of the crate. What the engine takes from it is one
file, the table `table.py` writes: `play` and `render` are given it with
`--piano`, and then play a piano from it in place of the bank's.

**Where it stands.** Four things have been heard on the phrase, and three
more in a piece. The first version crackled in its short notes, and
`c-tables-blow` no longer does since the blow is measured between the
partials (see `knock.py`). And `d-laws`, the piano played from the laws
alone, holds beside the recording, though some of its notes die away
sooner than they do there: some four hundred numbers, where the tables it
is drawn from hold forty-seven thousand.

That last remark was then measured, on the notes of the phrase. As a note
rings on, `d-laws` strays from the recording by 4 to 8 dB from the first
second on: its bass rings too long, and from the middle of the keyboard up
its notes are gone too soon. Two sketches answer it. `f-laws-first` tells
the fall of a partial another way and gives each of the first partials a
curve of its own: 570 numbers, and 2 to 6 dB from the recording, still
under it late in a note. `g-laws-strings` adds what each recorded string
keeps to itself, 750 numbers more, and stays 2 dB from the recording all
along, 9 at worst. Heard one after the other, `g` is the one of the two
that follows the recording as its notes ring on: the third thing heard.
How one of the first partials falls belongs to its string far more than to
its place on the keyboard: a second after the blow it varies by 7 dB from
one string to another, and by 1 from one strength to another on the same
string. `d-laws` is kept as it was heard.

One thing the measure says against `g`, and that no ear has said: it is
too bright. Between 4 and 8 kHz it holds 4 dB too much at the blow and
10 dB too much once the note rings, some forty decibels under the note,
where the tables hold what the recording does. The laws took a faint
partial for a louder and a longer one: they heard only the partials the
measure found, which are the loud ones; they counted a partial for more
the louder it came out; and a partial that fell out of hearing was taken
to stop falling there. `h-laws-faint` is `g` with its laws fitted again
without those three (see `fit_faint` in `laws.py`), 1 340 numbers.
Measured, the excess is gone and it is now a little dull: 4 dB under
between 2 and 4 kHz at the blow, 2 to 4 dB under above 2 kHz once the note
rings. Its notes ring on nearer the recording than those of `g`, 1 dB from
it where `g` is 2. By the distance printed with the sketches it is no
nearer than `g`. Heard after `g`, `h` was the one kept: the fourth thing
heard.

In the engine it is a trial, measured and heard: on two minutes of
`sketches/piano.txt`, after the same piece on the bank's piano, the table
of `h` holds beside it (2026-11-30), which is the fifth thing heard. The
table now writes `i-laws-hammer` down for the 88 keys, and the engine
plays it note for note within 0.1 dB of what this workbench works out from
the same table, once a note has settled. Three things are not the sketch
that was heard: a note let go falls as fast as the bank lets it fall,
twice as fast as in the sketches; each key is tuned as the bank tunes it;
and the hammer's blow is the engine's own noise, as loud in each band. See
*Hearing it in a piece*.

Measured in the engine, the high partials of the low notes of `h` are too
faint at a firm blow: a piece is 9 dB under the bank's piano between 2 and
4 kHz. `i-laws-hammer` is `h` where the strength acts as a hammer does
(see `fit_hammer` in `laws.py`). It makes the whole note louder, and it
moves the corner above which the blow lets little through: 1 470 Hz at
middle C for a medium blow, a sixth higher for a step of strength firmer
and a third lower for a step softer. That is five numbers for the whole
piano, where each partial had a slope and a bend of its own, and 1 280 in
all. Its law is also moved to the level the partials above the first few
hold together, which is where the low notes were short. Measured in the
same piece it is 4 dB under the bank's piano between 2 and 4 kHz, and 3 dB
over it between 4 and 8 kHz where `h` is 2 dB under: every octave within
4 dB. Its notes ring on as those of `h` do, a decibel or two from the
recording. Heard after `h`, `i` is the one kept (2026-11-30): the sixth
thing heard, and the piano the engine is given.

Every sketch so far is one side of the piano, its left. `j-two-sides` is
`i` on both. The right side was not measured into tones of its own: a
microphone does not change how a string rings, so the right side is the
left's tones, each as much louder there and as far ahead in its swing as
the recording has it (see `sides.py`). That place is the same at every
strength, within 2 dB and three hundredths of a turn, and far from the
same from one partial to the next: from 13 dB softer on the right to 8 dB
louder, and turned any way. The first eight partials of each recorded key
have their place told one by one, as has their tone that lingers, which
does not sit where the first does; those above take the place of their
octave, a little off it, and a turn of their own: 950 numbers, which
makes 2 230 in all. On the phrase it has not been heard. Measured there,
its two sides share as little as the recording's: what they do not share
is 1.8 dB under what they do, for 2.2 dB there. A note sits within a
decibel of where the recording has it between the two sides, 3 at the
worst, and the right side follows the recording's 2 to 4 dB away as a note
rings on, where the left is 1 to 2 away. In the engine it has been heard:
on the same two minutes of `sketches/piano.txt`, after the bank's piano,
the table on two sides holds beside it (2026-11-30), the seventh thing
heard.

What the phrase lets an ear judge is narrow: one side of the piano, from A1
to E5, at strengths from 40 to 76, without the pedal, each note let go by
the same fall whatever plays it. Nothing else has been heard there: not the
notes alone, not `e-laws-drawn`, not `j-two-sides`, and no ear has ranked
the sketches, which a distance to the recording does without saying how
they sound. The cards have been played by the piano of the bank only, never
by a player piano nor by a generator.

## What it needs

`python3` with `numpy`, and nothing else. To measure the piano of the
bank, the source of the detailed bank, which `crates/ambient/bank/fetch.sh`
fetches with `detailed.txt` (see `AGENTS.md`). A worktree has no source of
its own: name the one to read with `AMBIENT_PIANO_SOURCE`.

Everything made goes under `target/ambient/piano-model/`. Only the cards
are kept here, in `cards/`.

## Measuring the piano of the bank

Run from the root of the repository, in this order. The top of each file
says what it does and why.

| Script | Makes | Takes |
| --- | --- | --- |
| `grid.py` | `measures/`: the partials of 30 keys at 6 strengths, each as tones that die away | two minutes |
| `knock.py` | `knocks.json`: the hammer's blow, which the partials do not tell | seconds |
| `sides.py` | `sides.json`: the right side against the left, tone by tone | ten seconds |
| `laws.py` | `laws.json`: stiffness, levels, how partials fall, the blow, as curves along the keyboard, and what each string keeps to itself | two minutes |
| `piano.py` | `listen/`: the recording and nine sketches, as notes alone and as a phrase, and the recording and a tenth on two sides | two minutes |
| `table.py` | `piano.txt`: the piano as the table the engine plays from, key by key | ten seconds |

`measure.py` measures the notes it is given, and holds what the others
share. `sf2.py` reads the recordings out of the SoundFont, and `reduce.py`
brings a partial down to a few numbers.

The piano is the Salamander Grand Piano by Alexander Holm (CC BY 3.0). Only
one side of it is measured, the left, and nothing made from it is kept in
the repository.

## Hearing it in a piece

`table.py` writes `target/ambient/piano-model/piano.txt`: for each key,
each partial as one tone or two, how its level answers to the strength,
and the hammer's blow. It is some ten times as long as the laws it is read
out of, so that the engine has nothing to work out when a key is struck.
It carries the credit of the piano it was measured on, which goes where
the table goes. The piano it writes down is `i-laws-hammer`, the sketch
kept by ear.

The same piece on the bank's piano and on the table, from the root of the
repository:

```bash
cargo run -p traceline-ambient --release --features playback,soundfont --example play -- --piece crates/ambient/pieces/sketches/piano.txt --soundfont target/ambient/traceline-ambient.sf2 --soundfont target/ambient/traceline-ambient-detailed.sf2
```

```bash
cargo run -p traceline-ambient --release --features playback,soundfont --example play -- --piece crates/ambient/pieces/sketches/piano.txt --piano target/ambient/piano-model/piano.txt
```

As it starts, `play` says that a piano is played from the measured one.
The table holds the piano's two sides, as `j-two-sides` plays them: the
tones of the left side, and for each its place on the right. It was
measured up to a firm blow, and a harder one is that blow made louder.

Measured in that piece against the bank's piano, the table is as loud in
the middle of its moments, which is what the engine's level was set for,
and each of its sides within half a decibel of the bank's same side. Its
two sides share as little as the bank's: what they do not share is 1.4 dB
under what they do, for 0.9 dB there, and 4.1 dB for the same piano played
in the middle, which is what the engine's own widening made of it. Octave
by octave each side is within 5 dB of the bank's: 4 over under 125 Hz, 2
to 3 under between 2 and 4 kHz. An octave of the keyboard at a time it is
within 4 dB, and leans as the bank's does: the low notes louder on the
left, the high ones on the right.

## The test cards

A card is every situation the measure needs, played in one take: notes
alone at several strengths, left to ring and then let go. One instrument,
one room, microphones that do not move: everything is fixed but the note.

| Card | Lasts | Holds | For |
| --- | --- | --- | --- |
| `cards/full.mid` | 80 min | all 88 keys at six strengths, then the pedal, the letting go, keys struck again, chords, a phrase | a player piano |
| `cards/thirds.mid` | 34 min | one key in three, the same otherwise | a player piano, a shorter sitting |
| `cards/short.mid` | 3 min 20 | ten keys at three strengths, and the phrase | a generator |

Each opens with three short high notes, a clap that says where the card
starts in a recording. A card is its MIDI file and nothing else: what the
piano plays is what the reader reads. `card.py` is the recipe of the three,
and checks each file by reading it back. **A card that has been played is
not changed**: a recording is read with the card it was made from, so a new
card is given a new name.

`card.py` also writes `card/short-guide.wav`, the short card as plain
tones: what to play, and nothing of how a piano sounds. It is what a
generator is given to play again as a piano. With `--bank` it writes
`card/short-bank.wav`, the same card as the piano of the bank plays it.

**Recording one.** One take, the recorder started before the card; 48 kHz
and 24-bit WAV; nothing moved and no level touched between the first note
and the last; no note brought to a common level afterwards. The softest
strength a given player piano can play at all is to be tried on it: the
cards ask for 28.

**Reading one.**

```bash
python3 tools/piano-model/card_measure.py take.wav tools/piano-model/cards/thirds.mid
```

It finds the card in the recording, then each note near where it is due,
and measures the notes played alone. A real string is known by two things
together: its stiffness sits on a curve along the keyboard, and each of its
partials is told as dying tones to some twenty decibels. Plain tones give
themselves away on both: their stiffness lands anywhere, and they are told
to sixty. The pedal, the letting go, the keys struck again and the chords
are in the cards for later: nothing reads them yet.
