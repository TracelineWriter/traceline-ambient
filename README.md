# Traceline Ambient

A tool for making ambient and lofi music in plain text, as a Rust library
and a few command-line tools.

A piece is a text file. It can be written note by note and played on
modelled synthesisers, generated as loops that never line up twice, or
played by a lofi band with a tempo, and one piece can mix the three. The
engine plays it as you edit it, places it for headphones or loudspeakers,
strings pieces into playlists, and renders an album ready to publish. With
no piece at all it composes by itself from a seed.

It began as an endless ambient generator in the manner of Brian Eno's
[*Music for Airports*](https://reverbmachine.com/blog/deconstructing-brian-eno-music-for-airports/):
a handful of voices, each on a loop of its own length, the lengths sharing
no common measure, so that the whole does not come round again within a
listening lifetime. That method is still how a generated piece works.

It was written for [Traceline](https://github.com/TracelineWriter), a
writing environment, to give an author music to write to, and stands on its
own.

## What it does

- **Three kinds of piece, in one notation.** A *written* piece is set down
  note by note and played on modelled synthesisers of the 1970s kind. A
  *generated* piece is loops in the manner of ambient music. A *groove* is a
  lofi band with a tempo. A piece can mix them.
- **Playlists** that go from one piece to the next without a seam.
- **The same seed always plays the same music**, whatever the size of the
  buffers asked for.
- **Real-time safe.** `AmbientEngine::render` fills a buffer the caller
  owns; it never allocates, locks or blocks.
- **No dependencies** unless asked: the engine alone is arithmetic on its
  own buffers. Two optional features add one each.
- **Headphones or loudspeakers**: a binaural placement around the head, or
  plain stereo.
- **Atmospheres**: neutral, noir, thriller, scifi, forest, cave, fireside,
  each with its modes, its shading and a place made of rain, air, fire,
  drips or birdsong.

## Listening

Rust 1.91 or later. Everything below is run from the root of this
repository.

Play what the engine composes by itself, and change the mood as it plays:

```bash
cargo run -p traceline-ambient --release --features playback --example play -- --seed 7 --atmosphere noir
```

Play a shipped piece, or a playlist:

```bash
cargo run -p traceline-ambient --release --features playback --example play -- --piece crates/ambient/pieces/nebula.txt
```

```bash
cargo run -p traceline-ambient --release --features playback --example play -- --playlist crates/ambient/playlists/evening.txt
```

A piece given with `--piece` is read again whenever its file is saved,
without a break in the sound: change a note, save, listen.

Render to a file instead of playing:

```bash
cargo run -p traceline-ambient --release --example render -- --piece crates/ambient/pieces/nebula.txt --minutes 5 --bits 16 --out target/ambient/nebula.wav
```

Each tool says what else it takes at the top of its source, under
`crates/ambient/examples/`.

## Writing a piece

A piece is a text file. The whole of the format is in
[`crates/ambient/docs/notation.md`](crates/ambient/docs/notation.md)
([en français](crates/ambient/docs/notation.fr.md)); it is meant to be
enough for a person, or a language model given that text, to write a piece
the engine accepts. Playlists are in
[`playlist.md`](crates/ambient/docs/playlist.md)
([en français](crates/ambient/docs/playlist.fr.md)).

The shipped pieces are in `crates/ambient/pieces/`, and sketches kept for
trying one thing at a time in `crates/ambient/pieces/sketches/`.

## Sampled instruments

With the `soundfont` feature a part can be played on a recorded instrument,
`instrument sampled cello`, read from a SoundFont (`.sf2`). The engine ships
no bank: it is handed one when it plays, and any General MIDI bank will do.
A piece that names a sampled instrument still plays without a bank, each
part then falling back on the nearest of the engine's own instruments.

A bank of our own is assembled from a recipe kept with the code, which
names its sources, their licences and what is taken from each:

```bash
crates/ambient/bank/fetch.sh
```

```bash
cargo run -p traceline-ambient --release --features playback,soundfont --example play -- --piece crates/ambient/pieces/chapel.txt --soundfont target/ambient/traceline-ambient.sf2
```

`--soundfont` can be given more than once: each bank after the first is
laid over those before it, and an instrument is played from the last that
holds it. This is how a piano recorded in more detail is added without
making the first bank heavier.

## As a library

```rust
use traceline_ambient::{AmbientConfig, AmbientEngine};

let config = AmbientConfig {
    seed: 7,
    sample_rate: 48_000,
    ..AmbientConfig::default()
};
let mut engine = AmbientEngine::new(config);

// Interleaved stereo: left, right, left, right.
let mut buffer = vec![0.0f32; 2 * 48_000];
engine.render(&mut buffer);
```

`Piece::open` reads a piece file and `AmbientEngine::with_piece` plays it.
The `playback` feature adds `Player`, which sends a piece to the default
sound output.

| Feature | Adds | Depends on |
| --- | --- | --- |
| `playback` | `Player`, and the `play` tool | `cpal` |
| `soundfont` | sampled instruments, and the `bank` tool | `rustysynth` |

The crate is not published on crates.io yet.

## The tools

| Tool | Does |
| --- | --- |
| `play` | plays a piece or a playlist, with the mood under your fingers |
| `render` | writes a piece or a whole playlist to a WAV file |
| `check` | says whether some stretch of a piece stands far above the rest |
| `analyze` | measures WAV files side by side |
| `bank` | builds a bank of sampled instruments from its recipe |

## Where things stand

The engine is young and judged by ear, one step at a time. What is built,
what was heard and what is left are in
[`crates/ambient/docs/roadmap.md`](crates/ambient/docs/roadmap.md). The
notation is at format 1 and still grows; the library's interface is not
stable.

## Licence

Apache License 2.0: see [`LICENSE`](LICENSE). The pieces and playlists are
under it too.

The recordings the engine ships, an electric piano and a drum kit for the
lofi style, keep their own licences (CC BY 4.0 and CC0). They are named in
[`NOTICE`](NOTICE), with their sources and the credit each asks for in
[`crates/ambient/assets/lofi/README.md`](crates/ambient/assets/lofi/README.md).
An application that ships the engine with those recordings must give that
credit.
