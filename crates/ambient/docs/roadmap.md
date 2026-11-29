# Roadmap

What `traceline-ambient` is meant to do next. An entry says what is wanted
and why, not how. What is built is kept to a line or two, so that what is
left is read against it; how it was built is in the commits.

The gaps of the piece notation itself are not listed here: they are in
[`notation.md`](notation.md) § *What the format cannot do yet*.

Last gone through on 2026-11-28, against the commits of that day.

## Where things stand

- **Three kinds of piece in one notation**, written, generated and groove,
  and pieces that mix them. Twenty-two shipped pieces, an album of eight
  among them, and three playlists.
- **A player** that plays a piece or a playlist, reloads a file as it is
  saved, and places the sound for headphones or loudspeakers by itself.
- **A renderer** that writes a piece or a whole playlist to a file.
- **About two hundred tests**, run by hand: see the last entry.

What a day of listening settled, and should not be undone without an ear:

- A melody belongs near the middle, in stereo and on headphones; the
  width comes from the echo, the strings and the drums.
- Parts with a tempo are never heard together at full strength: one is
  left at its own end, over a section made to be left.
- A note is never said again faster than half a beat in a varied line.
- New melodies are proposed several at a time, as sketches, and chosen by
  ear; slides are used sparingly in them.
- What plays behind a melody must vary from piece to piece in what it
  plays, not only in its sound.

## A player for piece files, with playlists

Built: a playlist of pieces and styles, each with its mood and the fade
that brings it in, played by the clock or changed from the keyboard; an
entry counted in `passes` rather than minutes, left at the piece's own end
so that the next comes in over its last section; a playlist that ends
(`repeat no`) and goes down to silence; a piece's own `level` beside
others; the whole of it written to one 16-bit file by the renderer. See
[`playlist.md`](playlist.md).

What is left:

- **A change asked from the keyboard waits for nothing musical.** By the
  clock an entry can now be left at its end; `n` and `go` still start
  their fade at once, in the middle of a phrase.
- **Moving within a piece on demand.** Built, for whoever works on a
  piece: the player goes to a section, stays in one until it is let go,
  goes to a time, where the piece is then exactly what it is there, and
  leaves any of its sounds alone or out (`from`, `loop`, `solo`, `mute`).
  Left: a move to a section is taken on the next step, not at the next
  bar or the end of a phrase, and what was sounding is left to end; that
  wait for a musical moment is the same need as a live event, below.
  Going to a time is worked out at thirty times the speed of the music
  and no faster. The three drums are left alone or out together, and so
  is the band of a groove.
- Two pieces in different keys still overlap for the length of a fade.
  Leaving a piece at its end, over a quiet section, hides it; nothing
  makes the arriving piece take the key of the one that leaves.
- Coming back to an entry starts it again: a place is not taken up where
  it was left.
- **An album that also goes round.** The Nebula playlist ends, as an album
  does; to write to it for hours it needs a second playlist, or a setting
  that says how many times it is played before it stops.
- The end of a playlist is timed by the clock of the machine in the
  player, and to the frame only in the renderer.
- No random order; the playlist file is not reloaded while it plays.
- The renderer writes WAV only. The album was made an MP3 with a tool
  from outside; a compressed format of the renderer's own is not needed
  as long as that is one command.

## A somewhat graphical editor for piece files, built with GPUI

Today a piece is written in a text editor, and the only feedback is the
ear and the parser's error line.

Wanted: an editor for piece files with some graphics to it, built with
[GPUI](https://www.gpui.rs/), the Rust interface toolkit of the Zed editor.
The text file stays the piece: the editor is another way to read and write
it, not a second format.

- A note to look into (2026-11-28): Moonlight (moonlightHQ) for the
  interface, instead of GPUI or beside it. Not looked at yet: what it is,
  what it costs to depend on, and whether it suits a crate meant to stand
  alone are all to be found out.
- Open questions: what is drawn and what stays text (the sections along a
  timeline, the drum grids, the curves, the parts and their levels per
  section are the obvious candidates); whether it plays the piece itself,
  with the hot reload the `play` example has, and shows where the playhead
  is; whether it lives in this crate or beside it, GPUI being a heavy
  dependency for a crate that has none.

## A format a musician composes in

The notation was built up feature by feature, and it reads like it: three
kinds of piece, a dozen kinds of line, and words that are the engine's
rather than a musician's.

Wanted: that a musician can sit down with the reference and compose, not
only tweak a shipped piece.

Built: named motifs, moved by degrees of any of twelve scales, slowed,
quickened, turned over, reversed, cut down or varied; an album file that
several pieces take their motifs and sounds from; sections that take
from one another, and backings written to be taken.

What is left:

- Chord names (`Dm7`, `F/A`) beside spelled chords, and degrees (`ii V I`)
  where a piece names its key.
- **A track is taken whole.** A section takes another with `like`, or
  one of its tracks with `as`, and an album holds backings its pieces
  take from: Nebula's four chords and its held bass are written once, in
  the album, and its renders did not change by a sample. What is not
  shared is what differs by a little: a bass taken cannot be moved onto
  other chords, so the walking bass is still written out for each
  progression, and three drum grids are no shorter taken than written.
- **What is chosen rather than measured is set once for the piece**: the
  kit, a wave, a vowel. A section cannot change kit, and a voice cannot
  go from one vowel to another.
- **Struck instruments play generated parts only.** A written line cannot
  be given to the kalimba or the vibraphone: the tune of a music box has
  to be left to the engine.
- A motif whose notes are not in the key cannot be moved onto a chord.
  Three pieces write out a figure for one chord for that reason: where
  the sequence sits on F in Mirage, on C and on A in the album.
- Triplets, other time signatures, ties across a bar.
- Errors that propose the fix, and a `check` command that reads a file
  and says what it will play (sections, lengths, who plays) without
  playing it. See also the entry on loudness, which wants the same
  command to say how loud.
- A short tutorial, from an empty file to a finished piece, beside the
  reference; and the vocabulary reviewed by a musician.

## A live side: the music follows events

Today a piece changes with time alone, section after section, and from
outside only through three dials: atmosphere, intensity and density.

Wanted: that a piece can react to named events while it plays, so that the
music follows what happens: a scene of a game, a chapter being written, a
timer running out.

- A piece declares the events it knows and what each does: go to a
  section, bring a player or a part in or out, move a setting.
- A change waits for a musical moment, the next bar or the end of the
  phrase, so that nothing is heard to switch.
- Whoever hosts the engine sends the events: the player's keys, a game,
  Traceline itself.
- Open question: whether an event names a section of the piece (« fight »)
  or a quality the piece then answers as it can (« tension up »), which is
  what the intensity dial already is.

## A bank of sampled instruments to ship

With the `soundfont` feature a part can be played on a recorded instrument,
but the engine ships no bank: the listener must bring a SoundFont.

**The aim (decided 2026-11-27): one file of our own, made for this use by
mixing several SoundFonts**, the best instrument of each, cut down to what
this music needs, and rebuildable from nothing.

What exists:

- A recipe, `bank/recipe.txt`, kept with the code: for each source, where
  it is fetched from, its size and SHA-256, its licence and credits, and
  the instruments taken from it and how.
- A tool, the `bank` example, that reads the recipe and the sources and
  writes one SF2 file with the notices that must travel with it. It refuses
  a source that is not the file the recipe means. An instrument taken
  whole plays sample for sample as in its source: Chapel renders
  identically from the general bank and from ours.
- A script, `bank/fetch.sh`, that fetches the sources that are missing and
  runs the tool. The sources are never committed.
- Two cuts: `loudest N` leaves out the recordings made for harder
  strengths, `keys LOW HIGH` those for notes outside a range.
- **The selection, settled by ear (2026-11-29).** Twenty-four instruments
  were each heard alone, recorded against the engine's own. Twenty are
  taken from the general bank: every bowed and blown one, the choir, the
  harp, the guitar, the pianos, the marimba and the tubular bells. The
  engine's own was preferred for the celesta and the glockenspiel, and
  neither was wanted for the music box. The vibraphone was not judged and
  stays because Chapel names it.
- **A second bank laid over the first.** The piano kept in our bank is the
  general bank's. The engine takes any number of banks, each laid over
  those before it: an instrument is played from the last that holds it.
  A detailed instrument therefore lives in a bank of its own,
  `bank/detailed.txt`, that a listener may or may not have, and no piece
  is written differently for it.

What is left:

- **What goes in the second bank.** For now one piano, Salamander. A
  measure made on 2026-11-27 said that, played softly, the general bank's
  piano has almost nothing above 2 kHz (-54 dB) where Salamander has
  -20 dB; by ear, heard alone, the general bank's was the one kept.
- **Cutting a detailed instrument down further.** Salamander is sixteen
  strengths of about 80 MB each; kept up to strength 80 it is still
  780 MB. To be
  measured before it is decided: keeping one strength in two, one channel
  where two bring nothing since the engine places sounds itself, a lower
  sample rate for dark instruments, shorter tails, and the range of notes
  the pieces use.
- **The licence texts.** The notices list each source's licence and
  credits; the text of a licence that must be reproduced whole, such as
  MIT's, is not yet carried.
- A source may disappear from where it is fetched: the recipe should name
  a second place for each, or a copy be kept somewhere of our own.
- How the bank reaches a listener: shipped with the application, or
  fetched once on first use.
- Open questions: which instruments are worth their weight, measured
  against our own synthesis (the struck ones hold up; the bowed and blown
  ones do not); whether the SF3 format, compressed, is worth reading.

## An album from one piece

Nebula is the piece that works best, and the aim was an album around it
in the manner of Oxygène: several parts that share a palette of sounds,
each with a melody of its own, and themes that come back changed.

Built, and heard through once, « rather good »: eight parts, about thirty
minutes with each played twice, in one playlist and in two files, plain
stereo and placed for headphones.

| Part | File | What it is |
| --- | --- | --- |
| I | `nebula.txt` | the first theme |
| II | `nebula-2.txt` | the answer: a question, a second theme that sinks, a line that climbs; the first theme is not in it |
| III | `nebula-3.txt` | the clearing: no drum, loops, the first theme in the relative major |
| IV | `nebula-4.txt` | the dance, in threes against four, and a solo |
| V | `nebula-5.txt` | the horizon: two chords going round, a sequence that breathes |
| VI | `nebula-6.txt` | the cradle and the arrival: a cradle song, then the one joyful passage |
| VII | `nebula-7.txt` | the long line: no sequence, no drum, a pipe over a choir |
| VIII | `nebula-8.txt` | the return: every melody over one arpeggio, the first theme last |

Its motifs and its sounds are in `nebula-album.txt`. What was written as
its second part, the first theme alone turned every way, is kept outside
it as `nebula-run.txt`.

What is left:

- **It is thirty minutes of fifteen.** Each part is played twice because
  each is short; the repeats are varied, not new. Sections to write, by
  sketches chosen by ear, in the shortest parts: I, VI and VII.
- **Generated parts that quote a motif**: loops that play fragments of a
  theme rather than notes of the scale. The loops of the clearing and of
  the long line know nothing of the album they are in.
- **Two voices.** A second lead and a second sequence exist now. A melody
  that answers itself between two registers was sketched for Mirage on
  one instrument and set aside; the album has no counter-melody at all.
- The joyful tune of part VI is not in the finale: it does not go into D
  minor. Whether the finale should turn major for it is open.
- The parts were each judged alone, then the album once through, before
  the last changes to its sounds. It is to be heard through again.
- Mirage, outside the album, was reworked the same way: a hand drum, a
  call ornamented each time, and three new passages. Two of the melodies
  sketched for it are not used.

## A loudness that does not depend on chance

Found on 2026-11-28, by measuring every shipped piece for the risk of an
overloaded result.

A piece that mixes loops with written sections is as loud as chance makes
it. Loops are cast with lengths that share no measure, so now and then
several sound together; and a drone's layers swell and fall. The last
section of Mirage, its quietest, measured ten decibels apart from one seed
to another. The pad loops of the album's seventh part reached -9.5 dB for
a few seconds, louder than anything else in the album and into the
limiter.

Built: a drone breathes a third as deep beside written sections, around
the same level. The loops of one part share its level: a note that starts
while others of its part sound is softer by the square root of how many
they then are, in every piece. And the parts that still surged were
turned down by hand: the strings of Cloister, the pad of Shore and of the
long line, the loops of Mirage's first and last sections. Mirage's two
busiest sections were thinned. With the default seed, no shipped piece is
now above -14 dB over its loudest five seconds; Cloister was at -10.

Built too: a finishing stage for a render that is to be published, in the
`finish` module and behind `render --finish`. It measures loudness as
streaming services do, brings the whole to -14 LUFS with one gain, leans
on the loudest passages with a slow compressor, and keeps peaks under
-1 dB with a limiter that sees them coming. `analyze` prints the same two
measures. The album finished as one file needed 2.2 dB and no limiting.
It is not in the engine: a piece played live is as loud as its `level`
makes it.

What is left:

- **The surges it found.** Built: the `check` example renders each piece
  for several seeds and marks the ones whose loudest five seconds stand
  more than six decibels above what the piece usually is, on the measure
  of the `levels` module. Run on every shipped piece with three seeds, it
  marks Chapel (10 dB, seed 2), Shore (7.5 dB, seed 2) and the default
  ambient style (8.5 dB, seed 2, up to -9.8 LUFS). It does not yet say
  which part brings a surge, nor check a playlist.
- **Where the surges came from.** Not from loops starting together: over
  six seeds they fell anywhere in a piece. Each came from one part of
  low held notes (Chapel's cellos, Shore's body), and from the
  reverberation, whose sixteen lines grew in length by an even step of
  about 12 ms: fifteen of them held a whole number of periods of E2,
  82 Hz, and the network rang on it. A held E2 came back up to 28 dB
  louder than it was sent, its neighbours 7 to 20. The lengths now grow
  by a ratio, and a test (`no_low_note_fits_most_of_the_lines`) refuses
  an even spacing. Through the whole chain, the return of a held note
  stood up to level with the note itself; its worst is now 3 dB under
  (`how_far_a_held_note_s_return_stands_above_it`, ignored, prints it
  for pad, strings and lead). Before that the return guard had been
  tightened (ceiling 28, one second to follow, floor 0.15), and a
  shorter decay under 220 Hz tried and dropped. Over six seeds only
  Chapel is still marked, at 6.3 dB; the ambient style is at 4.4, Shore
  5.3, Attic 5.4. Both changes alter the reverberation of every piece:
  measured, not yet heard. What is left of the unevenness, some 8 dB
  between one note and the next, is what any reverberation does to a
  note that does not move.
- **A surge is still a matter of the seed.** The same pieces rendered
  from three seeds differ by two to five decibels over their loudest five
  seconds; Chapel reaches -13.5 with one of them. The rule shares a
  part's level among its loops, it does not bound a piece.
- The rule changed the sound of every piece with loops, the default
  ambient style among them, by about a decibel at its loudest and half a
  decibel on average. Measured, not yet heard.
- One low note of a pad or of bowed strings is loud by itself: Shore's
  surge was a single note, which sharing a level among several does
  nothing for. The level of those instruments in their low register is
  worth a look.
- **The wind does not mean the same level everywhere.** In Mirage a wind
  of 0.5 measured about -43 dB alone, all but silent, where Nebula's
  windy opening is the loudest part of the piece. Not looked into: it may
  be how the level is curved, or a defect.
- The `level` of a piece is set by hand from a measure. The album's eight
  were; a piece added to a playlist is not, until someone does it.
- The loudest sections of the album sit within half a decibel of one
  another, which is level and not loudness: a bright part and a dark one
  at the same level are not heard as equally loud.

## Enveloping sound by default

The aim: breadth by default. Headphones and loudspeakers want different
things, so the default is whatever suits the output.

Built, each step judged by ear: for headphones every machine of a written
piece has a place of its own around the listener, the lead in front and a
shade to the right; for loudspeakers a piece narrower than records of this
music are is widened to their breadth; the player chooses between the two
from what the output is called, and can be overruled. The album exists in
both.

What is left is mostly for the day the engine is in the application:

- **Ask the system, not the name.** The application knows whether the
  output is a pair of headphones, and when it changes while a piece plays;
  the example guesses once, at the start.
- **Objects.** Dolby Atmos is a licensed format and is not something to
  generate here. But the engine already thinks in objects, each voice a
  sound with a place: if it can hand out its voices apart, with where they
  are, the application can give them to the system, which renders them
  for whatever is there. Nothing is built for this, on purpose: there is
  no one to hand them to yet.
- A written piece is about a decibel narrower in stereo since the lead
  came to the middle. If that is missed on loudspeakers, widen the strings
  and the echo, not the two voices.
- A piece cannot choose where its machines stand.
- The lofi band is placed as the stereo mix it makes, not player by
  player; a synthesiser of several voices is thick and not wide, being one
  sound in one place.
- The head is a model, not a measured one: left and right are convincing,
  front against back is a hint.
- The `analyze` example measures a spectrum on the sum of the two sides,
  which is wrong for a render placed for headphones: compare ear by ear.

## More atmospheres, and the textures they need

The engine ships seven atmospheres (`neutral`, `noir`, `thriller`, `scifi`,
`forest`, `cave`, `fireside`), made of five textures of place: rain, air,
fire, drips and birdsong. A writer wants more places to sit in, and a
game table wants one for every scene. This is the list to draw from; none
of it is built, and none of it has been judged by ear.

**With the five textures there are.** Each is a new setting of what
exists: modes, density, space, and the levels of the textures.

| Atmosphere | What it is made of |
| --- | --- |
| `rain` | rain at a window: strong rain, a little low air, soft minor, a close room |
| `storm` | a storm coming: rain and strong low air, tense; it wants thunder, below |
| `dawn` | birdsong, clear air, lydian and major, few voices |
| `night` | air alone, very low, dorian, a wide space |
| `mountain` | high whistling air, a great space, few notes |
| `desert` | dry middle air, phrygian, almost no reverberation |
| `crypt`, `dungeon` | rare drips, a rumble at 100 Hz, phrygian, a long reverberation |
| `temple`, `cathedral` | no texture at all, a very long reverberation, bright modes |
| `library`, `study` | a room tone barely heard, calm major: made for writing |
| `winter` | thin high air, bright and rare sounds, an open space |
| `swamp` | drips, rare birds, low air, a troubled minor |
| `camp` | fire and night air: `fireside` out of doors |

**Textures to write.** Each is a generator in `place.rs`, from noise like
the five others, with the places it opens:

- **Running water**: `river`, `stream`, `waterfall`, `fountain`.
- **Waves**, a slow swell: `shore`, `harbour`, and `ship` with the creak
  of its timbers. The most useful of the missing textures.
- **Thunder**: completes `storm`.
- **Insects and night animals**: `summer-night` (crickets), `jungle`
  (insects and dense birdsong), `marsh` (frogs).
- **Wind in a building**, whistling through a gap, a shutter knocking:
  `ruins`, `tower`, `attic`.
- **A machine's hum**, held, with slow beats: `spaceship`, `station`,
  `engine-room`, `server-room`. It would give `scifi`, and the Nebula
  album, a place to be heard in.
- **A journey**, a regular rolling: `train`, `carriage`.
- **Under water**, everything filtered very low, with bubbles:
  `underwater`, `abyss`.
- **Bells and chimes**: `monastery` (a far bell), `garden` (a wind chime).
  These are notes: they belong to an instrument rather than to a texture.

**Moods without a place.** Like `noir` and `thriller`, they set the
harmony and the density only:

- `mystery`, `dread` (slow horror), `melancholy`, `wonder`.
- `serene`, `hopeful`, `solemn` (mourning, ceremony), `tense` (the wait
  before a fight).
- `dream`, and `eerie` on the whole-tone scale.
- `focus`: neutral, steady, no surprise, for writing.

**For the game table.** Places a table asks for, nearly all of them made
of the above: `road` (travel by day), `night-watch`, `ruins`, `dungeon`,
`sanctuary` (a safe place), `throne-room`, `battle-aftermath`, `haunted`,
`faerie`, `underdark`.

In this order: the twelve atmospheres of the table first, which cost no
new texture and triple the choice; then waves and running water, which
open six or seven places between them; then the machine's hum.

Left aside: footsteps on snow, which filtered noise does not imitate.

**Crowds take recordings.** Filtered noise does not imitate a room full
of people either, but `tavern`, `market` and `throne-room` are asked for
at every table, and there are recordings in the public domain. A crowd
would be one more texture of place, played from a long take, looped and
filtered, rather than made from noise.

The source is Freesound, searched with its licence filter on CC0, which
asks for nothing and suits a crate under Apache 2.0. CC BY would do with
its credits joined. Not usable: the BBC archive (personal and educational
use only), Pixabay (its own licence, which does not let the files be
passed on by themselves), anything NC, and mixes made of other people's
sounds, whose licence covers the mix alone.

Candidates, found on 2026-11-28 and **not yet listened to**. The licence
was read on the page of the three marked ✓; the others come from the
filtered search and are to be checked before use. Downloading the
original files takes a Freesound account.

| Place | Take | Length | What its author says of it |
| --- | --- | --- | --- |
| tavern | [Small_Town_Bar_007](https://freesound.org/people/conleec/sounds/212094/) ✓ | 6:11 | a lively small-town bar, poker players; the best rated |
| tavern | [Small_Town_Bar_004](https://freesound.org/people/conleec/sounds/212096/) | 2:46 | the same bar |
| tavern | [Grill_Restaurant_001](https://freesound.org/people/conleec/sounds/212095/) | 8:20 | a calmer room, chatter |
| tavern | [Grill_Restaurant_002](https://freesound.org/people/conleec/sounds/212093/) | 3:38 | the same room |
| market | [Food mkt ambience](https://freesound.org/people/OutofPhaze/sounds/463900/) | 2:14 | a covered food market, indistinct European voices, a fixed take |
| market | [Farmer's market front](https://freesound.org/people/blaukreuz/sounds/212779/) | 1:06 | a great many people in a large hall |
| market | [Christmas Market Hamburg](https://freesound.org/people/Pfannkuchn/sounds/457618/) | 2:33 | people passing and talking, out of doors |
| market | [Street-Market-Gap-France](https://freesound.org/people/Astounded/sounds/483561/) | 14:54 | a street market walked through, at 96 kHz; in French |
| market | [Souq Al Bashorah, Ramallah](https://freesound.org/people/sounds_from_palestine/sounds/819223/) | 2:00 | an evening bazaar, for a market of the East |
| hall | [Crowd in Reverberant Space](https://freesound.org/people/craigsmith/sounds/480728/) ✓ | 1:17 | a very large group, very indistinct, reverberant |
| hall | [Indistinct Crowd in Noisy Environment](https://freesound.org/people/craigsmith/sounds/438367/) | | from the same old film library |
| hall | [Small Crowd Walla](https://freesound.org/people/IENBA/sounds/653920/) ✓ | 0:28 | a small mixed group, made to be indistinct; short, to be looped |

To judge by ear before anything is built: a recorded crowd speaks a
language, and a tavern where English is made out takes the table out of
the scene; a modern bar may give its century away (a till, music); the
two takes from the film library are old and may hiss. The most useful
would be one long fixed take per place.

## More ways to make a sound

Built since this entry was opened: a choice of
waves, a filter with a type, a rise and a keyboard, a slow oscillator, up
to seven voices, a vowel; drive, chorus, echo and reverberation set for
each synthesiser; a pad that plays chords; a second lead and a second
sequence; struck instruments made from their modes (`marimba`, `vibes`,
`kalimba`, `bowl`) and a hand drum; tape wear for a groove. Most of it was
set by measure. What has been heard in a piece and approved: the vowel,
the choir, the wall of voices, the vibraphone, the kalimba, the bowl and
the hand drum.

What is left, by what each would open:

| Source | What it gives | What it opens |
| --- | --- | --- |
| FM, one oscillator bending another | bells, electric pianos, metallic basses, glass | lofi keys without a recording, bells richer than two sines |
| Granular, a sound cut into grains played back as a cloud | frozen pads, textures that glitter | the most current ambient; it can take our own renders or the bank as its matter |
| Wavetable, a shape that changes in time | pads that move without a filter | held sounds less still, the weakness that was measured |

- **A shimmer reverberation.** Built, heard once and corrected, not
  heard since: `shimmer`, a setting of the piece, sends the
  reverberation's tail back through it an octave higher. The first
  version let what climbed reach 9 kHz and go round again: by ear, a
  thin held note in the very top, loud to the point of hurting. What
  climbs now stops near 3 kHz. Measured on a dark lead, it brings three
  quarters more energy above 700 Hz for a fifth more in all, and two
  and a half times above 4 kHz where the first brought six and a half.
  Left: it is one amount for the whole
  piece, no curve moves it and no machine has its own share of it; the
  octave is made of grains of 85 ms, whose flutter may be heard on a
  pure held note.
- **Pumping.** Built and found right by ear (2026-11-29): `pump` in `[sound drums]` brings the
  bass, the strings and the pad down under each kick, by up to 14 dB,
  and back in a sixth of a second. Left: the time it takes to come back
  is fixed and does not follow the tempo; the sequence and the lead do
  not give way; the band of a groove is not pumped.
- **Drums.** A rhythm box, a recorded kit and a hand drum. Two
  variants of the box were built, `kit deep`, long and low, and `kit
  dry`. Heard under the same groove (2026-11-29), the plain box was
  preferred to both: it stays the default, and the two others stay as
  they are, set by measure, until a piece wants one.
- Gamelan and the other tuned percussion are tables to add to the module
  of the struck instruments.
- A written piece with no band has no tape to be heard through, and the
  flutter of a tape, faster than its wow, is not made.
- A vowel cannot be moved by a curve.
- Our held sounds, flute, strings, reed and pad, measured eight to
  fourteen decibels duller above 2 kHz than a recorded bank, with half
  its movement. The new sources were not measured against it again.

In this order: FM, and granular last, the largest piece of work.

## Marking a moment while listening, to say what is wrong with it

The engine is judged by ear, and the ear's verdicts come back as a
sentence with no place in it: « some notes of the slide are held back »,
« a gap when the wind dies ». Whoever reads it, a person or an AI model,
has to guess where. The player should let the listener mark the moment
and say what is wrong there, and hand back something that can be pasted
as it is.

None of it is built.

- **A key marks the moment** without stopping the music, and opens a line
  to type the comment on. A second key marks « good here », so that what
  must not be touched is known too.
- **The mark holds what the listener cannot say**: the piece, the seed,
  the time, the section and the bar, the tracks and parts sounding and
  their levels, the key, headphones or loudspeakers, whether a playlist
  was fading, and the commit of the engine, since the same time is not
  the same sound after a change.
- **It aims a few seconds before the key**: one reacts after hearing.
- **An excerpt** of ten to fifteen seconds around it is written beside
  it, to be measured; its path is in the mark.
- **The mark is plain text that stands alone**, and is copied to the
  clipboard when the comment is entered. Several marks of one listening
  are copied together, in order. Each ends with the command that plays
  that passage again exactly:

  ```text
  Nebula, seed 1, 1:42 — section « theme », bar 5
  Sounding: lead (slide to a5), sequence, strings, bass
  Output: headphones, binaural
  Comment: the note the slide arrives on is held back
  Replay: play --piece pieces/nebula.txt --seed 1 --from 1:35
  ```

It asks two things of the engine. To say at any moment what is sounding:
`Playhead::sounding` does for written tracks, and the loops and the band
have nothing like it. And to start at a given time: built, as `--from`
of the player and of the renderer. A marker made while a piece is heard
in its own order now ends with the `--from` that plays the passage
again, from five seconds before it; one made after a move to a section,
or while staying in one, has no time that would find it again.

The command line is enough to begin with; the editor would read the same
marks later.

## Tests that run without being asked

The crate has about two hundred tests and none is run by the repository's
continuous integration: wiring them was put off on purpose while the crate
took shape. They run when someone runs them.

It has cost once already. A piece gained three sections and the test that
reads every shipped piece still expected five; only the piece's own test
had been run before the change was pushed, and the branch carried a
failing test until another session noticed.

Wanted: the crate's tests, with and without its features, and its lints,
run on every change. To be decided with it: whether the tests that render
several minutes of sound, which take a minute between them, run every
time or only before a release.
