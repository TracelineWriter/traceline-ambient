# A notation after format 1: Shore written three ways

Three proposals for how a piece could be written once the notation has
general rules. They are not a format and not an approved change. Nothing
reads these files: there is no parser for them, and the engine does not
know them. They were neither heard nor measured, only written and read.
The piece that plays is still `pieces/shore.txt`.

Each file says the music of Shore as it ships, with its comments, but for
two lines at the end of `drift`, marked « not in Shore today ». Those two
show what format 1 cannot say, and replace its `drone 0.6`.

Two more files try one of the three, *definitions*, on pieces that ask
more of it: `notation-mirage-definitions.txt` and
`notation-tide-definitions.txt`. What they showed is further down, under
[Mirage](#definitions-tried-on-mirage) and
[Tide](#definitions-tried-on-tide).

A last one, `notation-solstice-sounds.txt`, tries a sound that has a name,
on the first part of Solstice, and `notation-instruments.txt` writes out
what an instrument says of itself. Both are under
[Solstice](#sounds-with-a-name-tried-on-solstice).
`notation-solstice-forms.txt` is that sketch again with the writing brought
to one form, as a rule: see
[one form](#one-form-as-a-rule-tried-on-solstice).
`notation-mirage-degrees.txt` is Mirage in that form, with a word of its
own for a block of degrees: see
[the word of a block](#the-word-of-a-block-says-its-alphabet-tried-on-mirage).

What a piece is made of, whatever the writing, is in two notes beside this
one. `notation-kinds.md` has the kinds of thing a piece holds, what each
instrument takes and what may be done to a line. `notation-settings.md`
has its settings: what each is, where it may be written and whether it may
move. Both were passed over the 25 shipped pieces, to see what their rules
would refuse.

The sketches of Shore, Mirage and Tide, and what was measured of them
below, are of commit `b0e91b6`. The main branch has moved since: Tide now
has a `wind-profile gusts` line and Mirage a `tuning just` line that the
sketches do not have, and the two were not measured again.
`notation-mirage-degrees.txt`, written after, is of the main branch at
`860d885` and has that line.

The two sketches of Solstice were written of the main branch at `2c593ea`,
and brought to it as it is at `c14d1ca`, after the piece had changed: its
lead has `detune 0` where it had 7, and `still 1`, a setting that was not
there. What is measured of them below is of that state. The two notes and
`notation-instruments.txt` are of `2c593ea` still, and count nothing the
engine has gained since, `still` among it.

They answer the roadmap's entry « How a piece is played has no way of its
own to be said », and two kinds of gap among those `notation.md` lists
under *What the format cannot do yet*: a progression or a way of playing
cannot be named, and a piece has one bass and one kit.

## What all three say

The rules are the same in the three files. Only the way they are written
differs.

- **A part is declared, whoever plays it.** The bass and the kit are parts
  as `body` is: what format 1 writes `[sound bass]` is a part played on
  the bass synthesiser. A piece that wants a second bass declares one and
  writes a line for it in a section.
- **How it is played has a name.** The four `late` and `loose` lines are a
  feel called `hands`, written once and taken by the piece.
- **A progression has a name.** The four chords are `round`, and `walk`
  and `drift` take them without writing them again.
- **A setting holds where it is written, and may follow a curve.** At the
  end of `drift`, a line of the feel is written again for that section
  alone, and moves through it; so does the level of the drone.
- **A line of notes and a drum grid are as they are today.** Three signs
  on a note, one character a step.

## The three

| File | The idea | What it asks of the writer |
| --- | --- | --- |
| `notation-shore-lines.txt` | Format 1 with its rules made general: blocks in brackets, one setting a line | Nothing new to learn; a block and a section still look alike, and a section stays flat |
| `notation-shore-outline.txt` | No brackets: a block opens with a word, and what belongs to it stands under it, further in | Spaces at the start of a line mean something, and a slip there changes what a line belongs to |
| `notation-shore-definitions.txt` | One form for everything named: `let`, a kind, braces; a figure may take a note | Braces and brackets to close, and one name for one thing: a section and a motif cannot share theirs |

Written lines, comments and blank lines not counted: 77 in the shipped
piece, 84 in *lines*, 90 in *outline*, 96 in *definitions*. This is a
count, and says nothing of which reads best.

## Where to look

- **The top of the file.** How the piece's own settings and the names it
  takes are brought in: lines before the first block, a `piece` block, or
  lines before the first `let`.
- **`walk`.** The three drums and their kit: named alone, standing under
  the kit, or written `drums.kick`. And the bass: eight bars written out,
  or `tread(a1)*2 tread(f1)*2 tread(d2)*2 tread(e2)*2`.
- **The end of `drift`.** The two lines that are not in Shore: a curve
  after a colon, a feel opened again under the section, or a feel named
  again with what changes of it between braces.

## Where they differ in what they can say

Less than it looks. Only *definitions* writes a figure that takes a note,
`tread(root)`, and says a figure twice with `*2`, which is why its bass is
one short line. The other two write the bass out. `*2` could be given to
either of them, since the `play` line has it already.

But format 1 has that figure already, under another spelling: a motif
written in degrees and moved with `up` and `down`. With `tread` written
`1,,,:10? -:6 |` and `held` written `1,,,:14? -:2 | -:16 |`, the two bass
lines of Shore are:

```text
bass: tread tread tread down 2 tread down 2 tread up 3 tread up 3 tread up 4 tread up 4
bass: held held down 2 held up 3 held up 4
```

Measured on 2026-11-29, not heard: two minutes of `walk` and `drift` with
the bass written this way and with the bass written out, seed 1, 48 kHz,
16 bits, are the same file to the bit. So `tread(a1)` names the note where
the motif says how far to move. What it adds is a note that belongs to no
key, and a slot that is seen where the figure is written.

An editor with graphics can show such a figure and the places that take
it, as it would a clip and its copies, for as long as a figure is a shape
with a slot: something written is put in, and nothing is worked out. Past
that, a
condition, a count or a sum, a notation is a program, and an editor no longer
knows what to draw. None of the three goes there.

## What none of them settles

- In a section, `parts body:0.8 phrase` now names only the parts that
  loop, since the bass is a part too and plays when it has a line. The
  word no longer says what the line does.
- `body:0.8` is a share of the part's own level, and `drone 0.35` a share
  of the drone's; `bass.cutoff` in a section is the cutoff itself. One
  rule for where a setting holds must say which of the two a section
  writes.
- Whether a feel changed in a section is the named feel with a line
  replaced, as *outline* and *definitions* write it, or a line laid over
  whatever feel the piece has, as *lines* writes it.
- With one kit, whether `hat` alone is still understood in `late hat` and
  `loose hat`, as all three assume.
- What becomes of the pieces written in format 1: read as they are for
  ever, or rewritten by a tool.

## Definitions, tried on Mirage

`notation-mirage-definitions.txt` is Mirage written in *definitions*, with
two rules changed since Shore was first written in it. A name may be used
above the place it is given, so the piece opens on its order and no longer
reads from the bottom up. And a `let` stands at the start of a line and
nowhere else, so that a block left open is found at the next `let`, with
the line it was opened on. `notation-shore-definitions.txt` was brought in
line with both.

Measured on 2026-11-29, not heard. A script unfolded the sketch into
format 1: the result has the 198 written lines of the shipped piece, in
the same order, and five minutes of each, seed 1, 48 kHz, 16 bits, are the
same file to the bit. The script read this one sketch and is not kept: it
was a check, not a converter.

What held:

- **The words that change a motif are written as today.** `up 1`,
  `faster`, `mirror`, `reversed`, `varied 0.3 busy 0.7`: nothing in Mirage
  asked for a slot that takes a note.
- **Three sections on one backing are short.** `road`, `melisma` and
  `solo` each wrote fifteen lines of chords, sequence, bass and drums,
  the same but for one line of the sequence. They write four:
  `chords: turn`, `sequence: run(…)`, `bass: stride`, `drums: strokes`.
  The three sections go from 66 written lines to 33.
- **What format 1 cannot name has a name.** A progression, `turn`, which
  five sections are in; a figure made of a figure, `stride`; a kit's bar
  with its other versions, `strokes`.
- **A section sets a setting.** `lead.level 1.2`, where format 1 writes
  `lead.level: 1.2 > 1.2`, a curve that goes nowhere.

What it cost, or showed is not settled:

- **The whole file is not shorter.** 205 written lines against 198: what
  the sections lose, the closing braces and an `instrument` line for each
  sound take back. It is shorter where the music is and longer where
  things are declared. This is a count.
- **One name for one thing.** Mirage has a motif and a section both called
  `call`. With one form for every name they cannot be, and the section is
  `statement` in the sketch.
- **A name is not only a name.** The takes of a varied motif are drawn
  from the names of its section and of its track. A part called `pipe`
  rather than `lead`, or another name for a section that varies
  something, is another piece to the ear. The sketch keeps the names of
  the tracks, and `statement` varies nothing. Rewriting the shipped
  pieces must keep their names, or the takes must be drawn from something
  that is kept.
- **The slot took a figure, not a note.** `run(second)` is given
  `ostinato up 1` on the road and `ostinato-f` under a melody. Nothing is
  worked out, but « a slot takes a note » did not last one piece. What a
  slot may take is to be said: a note, or anything a line of notes holds.
- **`varied` inside a named figure.** `run` holds `varied`. Its takes
  must be drawn where the figure is played, not where it is written:
  that is what gives the shipped piece, and it is a rule to state.
- **`*2` after words.** The four `ostinato faster` of `crossing` are
  written out: `ostinato faster*4` does not say what is said four times.
  It wants brackets around what is repeated, or no `*` after such words.
- **A kind more.** `beat`, the three grids of a kit under one name, was
  not in Shore. The kinds are now `feel`, `chords`, `notes`, `beat`,
  `part` and `section`, and the drone. Each thing a piece wants to name
  is a word more, and the list needs an owner.
- **Two units under one word.** Once a sound is a part, `vibrato 9`, the
  ney's, in cents, and `vibrato 0.007`, the lead's, a ratio, are settings
  of the same kind of block. So are `level 0.1`, a loop's, from 0 to 1,
  and `level 0.9`, a synthesiser's, where 1 is its usual. In format 1
  they never meet, a `[part]` and a `[sound]` being two kinds of block.

Mirage has no arpeggiator: its `contour arpeggio` is the shape of a loop.
Tide has one, and is tried next.

## Definitions, tried on Tide

`notation-tide-definitions.txt` is Tide written the same way, for what
neither Shore nor Mirage has: the arpeggiator, a track with several
versions of several lines each, and the string machine.

Measured on 2026-11-29, not heard, as for Mirage: unfolded by a script,
the sketch has the 63 written lines of the shipped piece, in the same
order, and five minutes of each, seed 1, 48 kHz, 16 bits, are the same
file to the bit.

What held:

- **The arpeggio has an owner.** It is written `sequence.arp:`, as a drum
  is written `drums.kick:`: a part, and what that part does. Format 1 has
  one arpeggiator, the sequence's by rule; here the line says whose it
  is, and a second part could have its own.
- **A setting is said once, where it holds.** Tide writes `arp.octave 1`
  in each of its three sections. The sketch writes it in the sequence's
  part, and no section says it again.
- **A version has a name.** The voice of `flow` has three versions, two
  of four lines each. In format 1 an `or:` line ends one version and
  begins the next, whose other lines go back to `lead:`. Here it is
  `lead: voice`, `or: voice-higher`, `or: -:16`.
- **A figure on a note sits inside a bar.** The bass is
  `pull(e1)*2 | pull(c2)*2 | pull(g1)*2 | pull(d2)*2 |`, its bar lines
  checked as they are today.

What it cost, or showed is not settled:

- **It is longer.** 81 written lines against 63. Tide says little twice:
  four chords in two sections, one arpeggio in two. Where a piece does
  not repeat itself, *definitions* only adds its braces, its `let` lines
  and an `instrument` line for each sound.
- **Ranks and degrees are written alike.** `1! 3 4 5` is ranks of a chord
  for the arpeggiator and degrees of a scale in a motif. With a name, the
  kind says which: `ranks`, a kind more. Written in place, as in `ebb`,
  only the `.arp` of the line says so.
- **Three names joined by dots.** `sequence.arp.vary 0.18` is a part,
  what it does, and a setting of that.
- **The same chords, softer, are written again.** `rise` plays the four
  chords of `current` with `?` on each. Nothing says « current, softly »,
  as nothing in format 1 plays a motif softer than it is written.
- **Two words that each mean two things.** A track called `strings` is
  the string machine, which as an instrument is `ensemble`; the
  instrument `strings` is bowed strings, another sound. The same goes for
  `pad`, a synthesiser of chords as a track and a soft tone as an
  instrument, the synthesiser being `polysynth`. Format 1 keeps the two
  apart by where they are written. Once a sound is a part with an
  `instrument` line, a writer who means the string machine writes
  `instrument strings` and gets the other.

Not tried in any of the three: `like` and a backing, which the parts of
Nebula use; an album; a groove; `arp.turn` and `arp.fill`; a tempo of a
section's own.

## Sounds with a name, tried on Solstice

`notation-solstice-sounds.txt` is the first part of Solstice, in
*definitions* as `notation-kinds.md` asks for it: a value is given with
`let`, and a part or a section is written under its own word. It was
chosen for its voice. One viola sings both sisters, and in four sections
it is heard from far off, which format 1 says with two curves that do not
move.

**Measured, on 2026-12-01.** Unfolded into format 1 by a script, the
sketch gives 216 lines for the 219 written lines of
`pieces/solstice-1.txt`, in the same order. The case of a note's letter
apart, 214 are the piece's own. Two are the theme, which the sketch has in
notes and the piece in degrees: see *Notes in capitals* below. The three
it does not give are the piece's `[sound lead2]` block, which sets
`detune 0` and `still 1` on the second lead. The reader starts a second
lead from the first, which has both, so the block sets what is set
already.

Three renders say the same: the shipped piece, the piece without that
block, and the sketch unfolded. Eighteen minutes of each, in which the
piece is played through and most of the way round again, with seed 1 at
48 kHz and 16 bits, are identical to the bit. They were rendered without a
bank, so the stand-ins played. Nothing was heard. The script is a check
and is not kept. The sketch was first measured on 2026-11-29, of the piece
as it was at `2c593ea`: 215 lines for 215, and five minutes identical.

**What held.**

- *A sound is a value.* `let voice = sound { … }` is given once and two
  parts take it: `part lead { sound voice }`, `part lead2 { sound voice
  }`. Format 1 says the same by a rule, that a second lead starts from
  the first.
- *The piece moved, and the sketch moved in one place.* Between the two
  measures the voice lost its second oscillator and gained `still 1`. In
  the piece that is two lines of `[sound lead]`, and a block of three for
  the second lead that says them again. In the sketch it is two lines of
  `voice`, and the parts are as they were.
- *A sound taken with what changes of it is a sound.* `let far = voice {
  reverb 2 / level 0.44 }`, and a section says `lead.sound far`. Eight
  curves that do not move become four lines, and the far voice has a
  name. The prayer, less deep, is `lead.sound far { reverb 1.8 }`.
- *A lot.* The backing is `let march = lot { … }`, and four sections take
  it with `like`. What is left out is named by its part: `without bass
  drums`, where format 1 names the kick and the snare.
- *A figure that waits for a figure*, a second time after Mirage:
  `close(theme mirror)` is the plain close of either voice.
- *Values and instances apart.* Six things are given with `let`: a theme,
  two figures, two sounds, a lot. Parts, sections and the drone have their
  own word.

**What it cost.**

- *It is longer again*: 248 lines against 219. The braces that close 11
  parts and 12 sections are most of it.
- *A part has its sound in two ways*, by a name or written in the part.
  The sketch keeps the name for what is taken twice; nothing in the
  writing says so.
- *A value and a section took one name without meaning to.* `voice` is
  the sound and a section of the piece. The two lists of names allow it,
  as they allow `call` in Mirage, and it was done here without noticing.
- *Which lines of a sound the viola takes is not on the page.* `voice`
  names a viola and then sets a filter, which only the synthesiser that
  stands in for it has. The reader has to know that a recorded instrument
  takes the level, the reverberation and the vibrato, and no more.
- *A section may only give a part a sound that differs by what can move.*
  `far` changes two numbers. One that changed a `wave` would have to be
  refused, with a sentence, and the reader cannot tell which without a
  table.

The last two are why `notation-instruments.txt` is there. It writes out,
for the drums, the string machine and a recorded instrument, what each
takes, what can be set on it, what it is when left out and whether a curve
may move it; and for the recorded one, what it needs and who plays without
it. With that table the two costs are a sentence from the reader. It says
nothing of how a sound is made: an instrument added to the engine, or
brought from outside it, would say that much and no more.

**Not tried.** A sound shared by the pieces of an album, as Nebula's are;
a sound whose making is written in the piece, wired from oscillators and
filters; the declaration of a synthesiser, which was 34 numbers and 4
words at `2c593ea`.

## One form, as a rule, tried on Solstice

`notation-solstice-forms.txt` is the sketch above again, with the same
names in the same order, and the writing brought to one form. A reader of
it knows five things and not one word:

1. An instruction is a word and what it is given, on one line: `bars 16`.
2. A block is an instruction that ends on `{`, and holds what comes until
   its `}`: `section vigil {`.
3. A word may say whose it is, with a dot: `lead.sound`, `drums.kick`.
4. What a block holds is said by its word: instructions, or, in a line of
   music, music.
5. In a line of music a thing is an event, a name, or a name and what it
   waits for between parentheses; the words after it change it.

The words are in tables beside the reader, not in it.

| The sketch before | This one | The rule behind it |
| --- | --- | --- |
| `let theme = notes { … }` | `notes theme { … }` | a block is a word, a name, and what it holds |
| `let far = voice { reverb 2 }` | `sound far { like voice / reverb 2 }` | no braces after a name: `like` takes a sound as it takes a lot |
| `lead: theme first 3` | `lead theme first 3` | a part that plays is a word like another |
| `lead.sound far { reverb 1.8 }` | `lead.sound far`, then `lead.reverb 1.8` | a setting is written where it holds, and the nearer wins |

**Measured, on 2026-12-01.** A script of some thirty lines that knows the
five rules, and no word, reads the whole sketch into a tree. With the
tables of words beside it, the sketch unfolds into the same text as the
sketch before it, and what is said there of the theme and of the second
lead's block holds here. Eighteen minutes rendered without a bank, with
seed 1 at 48 kHz and 16 bits, are identical to the bit. Nothing was heard.
The script is a check and is not kept.

What that reader makes of a section, printed as lists, which is what a tool
would hand an editor:

```text
(section vigil
  (bars 16)
  (echo 6)
  (wind 0.25)
  (parts cellos:0.8 body reed bell:0.8 flame:0.6)
  (chords [A2 E3 A3 C4]:128 [F2 C3 F3 A3]:128)
  (lead.sound far)
  (lead -:96 theme first 3 -:145)
  (or -:16))
```

**What the rule gave.**

- *A word the engine gains is a row in a table.* Nothing in the reader
  names `bars`, `section` or `lead`.
- *Three writings are gone*: `let` and its `=`, the colon after a part,
  and braces after a name. Each was a second way to say something.
- *A value and an instance are told apart by their word*, `notes`, `sound`
  and `lot` on one side, `part`, `section` and `drone` on the other. It is
  what `notation-kinds.md` asked, without `let`.
- *The file is a tree to a tool*, and each line of it a list.
- *It is no longer than the sketch before it*: 250 lines for 248, and
  4,377 characters of writing for 4,438. The shipped piece is 219 lines
  and 4,259 characters.

**Where the rule strains.**

- *A line of music is not an instruction.* Inside `notes theme { … }` a
  line begins on an event, not on a word. The reader takes `E5:7` for a
  word and no harm comes of it, since the block's own word says what it
  holds, but the fourth rule is an exception: the one that keeps notes
  written as notes.
- *`or` leans on the line above it.* What it means is in the instruction
  before it, and the tree does not show that it belongs to the lead. An
  editor that moves lines has to know.
- *A part cannot take a section's word for its name.* With no colon,
  `wind`, `drone`, `echo`, `parts`, `bars`, `chords`, `like` and `or` are
  taken. And nothing marks, to the eye, the lines that hold music: whether
  that reads worse is for the eye to say. With its notes in capitals, as
  the sketch now has them, a line that holds notes shows; one that holds
  names alone, `lead2 theme mirror`, does not.
- *What a word is given has writings of its own*: `parts cellos:0.8 body`,
  `layer -12 2 0.07`, `instrument sampled viola or lead`, a curve
  `0.7 > 0.35`. The form stops at the word, and each of these is a small
  notation that the table of its word has to describe.
- *The dot does two jobs.* `lead.sound` is a setting of a part and
  `drums.kick` an entry of one. Only the tables tell them apart.
- *`voice` is still a sound and a section.* It now shows at a glance, each
  standing after its word.

**Not tried.** The tree written back to a file; a part opened again inside
a section, `lead { … }`, in place of the dot; names for what a word is
given, as `layer` would need.

## Notes in capitals, and a theme in notes

Both sketches of Solstice write a note with a capital, `E5` and `Bb2`, and
the theme in notes where the piece has it in degrees. Neither is new to
the engine: format 1 reads a note's letter in either case, and a motif in
notes is turned over and cut as one in degrees is.

**Measured, on 2026-12-01.** The theme written in notes in a copy of the
piece renders as the shipped piece does, identical to the bit over the
eighteen minutes above, where it is played `mirror`, cut with `first` and
closed. So do the sketches unfolded. Nothing was heard.

**Why a theme in notes.**

- *`5:7` is two numbers*, a degree and a length, and nothing tells the eye
  which is which. `E5:7` does. Ranks and degrees were found to be written
  alike on Tide; these are the same digits a third time.
- *The piece has to say its notes in a comment*, « E F E and a fall to
  C », since its digits do not show them.
- *A theme in degrees is spelt again in another key.* The lion is
  `3:6 1:2 5:6 4:2` in the second part, in C mixolydian, and
  `5:6 3:2 7:6 6:2` in the third, in A phrygian. In notes both are E C G
  F, an octave apart.

Degrees keep what they are for: a figure known by its place in the scale,
as a pulse played `down 2` on another chord, or one that takes the colour
of whatever key it is played in. A theme in degrees follows the `key`
line; in notes it stays where it is written.

**Why a capital.**

- *The flat.* The shipped pieces write 111 flats, and every one is `bb`.
  `Bb2` reads at once.
- *A note stands out* from the names and the words of a line, which are in
  small letters. Were the capital a rule, a name could not be taken for a
  note.
- *`key A phrygian`* does not read as an article.

It costs a key held down for every note, and a second meaning for the
case of a letter: a capital is a hard hit in a drum grid, and says nothing
in a note.

**Tried after.** A word of its own for a block of degrees, `degrees pulse
{ … }` beside `notes theme { … }`: the sketches of Solstice have no figure
in degrees left, and it is tried on Mirage, below.

## The word of a block says its alphabet, tried on Mirage

`notation-mirage-degrees.txt` is Mirage in the one form, its notes in
capitals, with a word for a block of degrees. Ranks have had theirs since
the sketch of Tide, `ranks { … }`. With `degrees` beside `notes`, the word
of a block of music says which alphabet it holds, whatever the alphabet.

The rule it tries:

- `degrees` holds degrees of the scale, and `notes` holds notes of the
  keyboard.
- The line a part plays in a section is in notes.
- Either may hold the name of a figure. A figure in degrees may stand
  among notes, where the key makes notes of it. A figure in notes may not
  stand among degrees.
- What a block of degrees waits for, between parentheses, is in degrees.

So `degrees` is a promise: the block belongs to no key, and the reader can
hold it to that.

```text
degrees ground { 1,,:6 1,,:2 -:2 5,,,:2 1,,:4 | }

degrees stride {
    ground ground
    ground up 1 ground up 1
    ground ground
    ground down 1 ground down 1
}

section night {
    bars 8
    wind 0.3 > 0.5
    parts bed:0.6 ney:0.7 glass:0.7
    bass E2:12? -:4 | -:16 | -:16 | -:16 |
}
```

**Measured, on 2026-12-01.** Unfolded into format 1 by a script, the
sketch gives the 199 written lines of `pieces/mirage.txt` as it is at
`860d885`, in the same order, the case of a note's letter apart. Ten
minutes of each, in which the piece is played through and round again,
rendered with seed 1 at 48 kHz and 16 bits, are identical to the bit.
Nothing was heard.

The script holds every line of music to its alphabet. It finds no fault in
the sketch. In three copies made wrong on purpose it names the note among
degrees, the degree on a part's line, and the figure in notes among
degrees. It is a check and is not kept.

**What held.**

- *The word names what the pieces already do.* Of the 80 motifs of the
  shipped pieces, 34 are in degrees and 46 in notes, and none has both.
  The reader of today takes a motif that mixes them, and refuses a degree
  written on a track.
- *In Mirage the two never meet.* Its seven named figures are in degrees
  and hold 33 of them; the 67 pitches its sections write out are notes.
  What comes back is in degrees, and what is said once is in notes.
- *A number is a pitch under one word only.* In a section `first 3` and
  `up 2` cannot be read as degrees, and `5:6` cannot be written there.
- *`ground up 1` reads as it plays* under `degrees stride`: a degree up.

**Where it strains.**

- *A block of names has no alphabet to show.* `stride` and `run(second)`
  hold figures and words, and not one degree. They are under `degrees`
  because what they are made of is: the rule decides it, and the eye does
  not see it.
- *Among degrees a bare number is a degree or what a word is given.*
  `ground up 1 ground up 1`: there are seven such numbers in the sketch,
  and only the table of words tells which they are. Among notes there is
  no doubt. Format 1 does not meet it, since a motif holds no name and no
  word.
- *`up` counts degrees wherever it is written.* `lead call up 7` is on a
  line of notes, and its 7 is seven degrees. The count belongs to the
  word, not to the block.
- *Two words where format 1 has one.* A figure that changes alphabet, as
  the theme of Solstice did, changes word. And a motif that mixes notes
  and degrees, which the reader takes today, has no word here; no shipped
  piece has one.

**Not tried.** A block of `notes` in this piece, which names nothing in
notes: that half of the rule is in the sketches of Solstice. A figure in
degrees that waits for a pitch, as `step(root)` waits for a note there.
The figures of an album, where the promise would matter most: Nebula's
pieces are in five keys and share the motifs of one file.

## The trials, counted

Written lines, comments and blank lines not counted. A count, which says
nothing of which reads best.

| Piece | Shipped | *Definitions* | Where it is shorter |
| --- | --- | --- | --- |
| Shore | 77 | 96 | the two bass lines |
| Mirage | 198 | 205 | three sections on one backing, 66 lines to 33 |
| Mirage, in one form | 199 | 206 | the same; 177 characters fewer than the line above |
| Tide | 63 | 81 | the versions of the voice, in their section |
| Solstice | 219 | 248 | the far voice, eight curves to four lines |
| Solstice, in one form | 219 | 250 | the same; 61 characters fewer than the line above |

*Definitions* is shorter where a piece says something twice and longer
everywhere else. Most of what the trials found is not about the way of
writing: a name that feeds the takes, two units under one word, two
meanings for `strings` and for `pad`, ranks beside degrees, whose
arpeggio it is, a level that is a share here and a value there. Any
notation with the rules at the top of this note meets them, and they are
settled in the table of settings and the model the notation is read
into, before a word of it is chosen.

## To hear the pieces

There is nothing to play among the sketches. The pieces they are written
from:

```bash
cargo run -p traceline-ambient --release --features playback --example play -- --piece crates/ambient/pieces/shore.txt
```

```bash
cargo run -p traceline-ambient --release --features playback --example play -- --piece crates/ambient/pieces/mirage.txt
```
