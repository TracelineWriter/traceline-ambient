//! Checks how even pieces are in level: renders each one for several
//! seeds and says whether some stretch of it stands far above the rest.
//! Then it says where to listen in each: a held note that comes back,
//! the harmony of what is written, a track that comes round again, and
//! how long the piece rings after its last note.
//!
//! ```text
//! cargo run -p traceline-ambient --release --example check -- \
//!     crates/ambient/pieces/*.txt
//! ```
//!
//! With no file it checks the two styles the engine composes by itself.
//! `--seeds 5` renders more seeds than three, `--minutes 6` longer than
//! four, and `--surge 5` is stricter than six: a piece is marked when its
//! loudest stretch of five seconds stands more than that many decibels
//! above what the piece usually is, for any seed. The command then ends
//! with an error, so it can stand guard in a script.
//!
//! It also says whether a held note of one of the piece's lines comes
//! back: falls and rises again while it is held, which is heard as the
//! note played a second time. Two tones nearly alike do that, the
//! oscillators of a `detune` under a dark filter or on a pure tone, or a
//! note and the copy a chorus, an echo or a room gives of it. The engine
//! cannot prevent it, since it is what the sounds asked for do; this
//! finds it. For each line that holds a note of two seconds or more
//! (`--held 3` for longer ones only), its longest note is played alone
//! with the piece's sounds, for loudspeakers and for headphones, and the
//! line is marked when the note comes back by more than two decibels.
//! The cure is in the line's sound: no `detune`, no `chorus`, less
//! `echo` and `reverb`.
//!
//! A piece that asks for recorded instruments is checked as it is heard
//! only with the bank it is played with: `--soundfont FILE.sf2`, with
//! the `soundfont` feature, once for each bank as `play` and `render`
//! take them, and `--piano FILE` for a measured piano. Every render
//! here is then made with it, the held notes among them. Without one,
//! a sampled instrument is heard as what stands in for it, and what is
//! said of its line is said of that.
//!
//! A mark on a held note is something to listen for, not a fault: the
//! beating of a detune is also what gives a line its body, and pieces
//! were approved by ear with it. So it does not make the command fail,
//! unless `--back 2` says how many decibels are too many: then a piece
//! written to hold still is guarded against it.
//!
//! Last, it reads the harmony of what is written, which costs nothing:
//! nothing is rendered for it. It says where a chord starts over a bass
//! note it does not have, in the sections that write both chords and a
//! bass. And it says what the takes of a line played `varied` add a
//! semitone from a note another track plays with it, for a beat or more
//! (`--added 2` for two steps or more): the upper note a minor second or
//! a minor ninth above the lower. A take is the engine's, a passing note
//! of the piece's key slipped between the written ones, so this is where
//! a piece plays what nobody wrote.
//!
//! Neither is a fault. A bass under a chord that lacks it is how another
//! chord is written, and a passing note is meant to pass: both are
//! places to listen. A take is one pass among several, so stay on its
//! section to hear it, with `--loop NAME --solo lead,strings` on the
//! `play` example. With `--on-chord` a bass off its chord makes the
//! command fail, for a piece written to keep its bass on its chords.
//!
//! It reads how the tracks come round, too. A track shorter than its
//! section starts again until the section ends, which is how a pattern
//! of one bar is written. Two of the ways it does are said. One is a
//! track whose length does not divide its section's, so that its last
//! pass is cut short. The other is a track that comes round once every
//! other track of its section has started its last note, and plays:
//! from that bar on, nothing new is heard but what it says again. A kick
//! written four bars long in a section of eight did that under the last
//! chord of an album, and its three strokes were heard a second time as
//! the chord died. A hat of one bar that goes on through the last bar of
//! its section does it as well, and is written to: each row says how
//! long the track is beside its section, which is what tells one from
//! the other. The other tracks are counted where they start their last
//! note and not where it ends, since a chord held to the end hides
//! nothing of what comes back under it. Loops, the band and the drone
//! are cast and not written: they are not read.
//!
//! And it says how each piece ends. A written piece is played through
//! once, by the default seed, and a playlist that ends, named with
//! `--playlist FILE`, to its end. For each it says where the last thing
//! written starts, a note, a chord or a drum stroke, how long is left
//! from there to the end, and how long the sound rings: the seconds
//! until it is forty decibels under the loudness of the whole and stays
//! there (`--died 30` for thirty). A `-` is a sound that never is. A
//! piece alone is cut at its end, and with a wind or a bed of air under
//! it seldom falls that far by itself; a playlist that ends takes its
//! last piece down to silence, so that for an album the number is the
//! ending as it is heard, fade and all. It is a number and no mark, and
//! never fails the command: how long an ending should ring is for an
//! ear to say, of one piece at a time. Like the rest, it is heard on the
//! stand-ins of the sampled instruments.
//!
//! A piece with loops is cast again for every seed, which is why one
//! render says little: the stretch that swells may be in the next one.
//! Each row gives the piece at its worst seed, and where to listen:
//!
//! ```text
//! cargo run -p traceline-ambient --release --example render -- \
//!     --piece crates/ambient/pieces/cloister.txt --seed 2 --minutes 4
//! ```

use std::process::ExitCode;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use traceline_ambient::finish::Meter;
use traceline_ambient::levels::Levels;
use traceline_ambient::levels::{comes_back, rings, RUNG_OUT};
use traceline_ambient::{
    AmbientConfig, AmbientEngine, Ending, Held, Piece, Playlist, PlaylistRun, Round, SoundBank,
    Spatial, Style,
};

/// An engine for a piece, or for a style left to it, with the bank of
/// recorded instruments if one was named.
fn engine(config: AmbientConfig, piece: Option<Piece>, bank: Option<&SoundBank>) -> AmbientEngine {
    match (piece, bank) {
        (piece, Some(bank)) => AmbientEngine::with_bank(config, piece, bank),
        (Some(piece), None) => AmbientEngine::with_piece(config, piece),
        (None, None) => AmbientEngine::new(config),
    }
}

/// What is checked: a written piece, or a style left to the engine.
struct Subject {
    name: String,
    piece: Option<Piece>,
    style: Style,
}

fn measure(subject: &Subject, seed: u64, minutes: f64, bank: Option<&SoundBank>) -> Option<Levels> {
    let config = AmbientConfig {
        seed,
        style: subject.style,
        ..AmbientConfig::default()
    };
    let mut engine = engine(config, subject.piece.clone(), bank);
    let rate = engine.sample_rate();
    let mut meter = Meter::new(f64::from(rate));
    let mut peak = 0.0f32;
    let mut left = (minutes * 60.0 * f64::from(rate)) as usize;
    let mut block = vec![0.0f32; 2 * 4096];
    while left > 0 {
        let frames = left.min(4096);
        let out = &mut block[..2 * frames];
        engine.render(out);
        meter.hear(out);
        peak = out.iter().fold(peak, |peak, sample| peak.max(sample.abs()));
        left -= frames;
    }
    Levels::of(&meter, peak)
}

/// How far a held note comes back, in decibels, heard as `spatial` says.
fn returning(held: &Held, spatial: Spatial, bank: Option<&SoundBank>) -> f64 {
    let config = AmbientConfig {
        spatial,
        ..AmbientConfig::default()
    };
    let mut engine = engine(config, Some(held.piece.clone()), bank);
    let rate = engine.sample_rate();
    let frames = ((held.starts + held.seconds + 0.5) * f64::from(rate)) as usize;
    let mut sound = vec![0.0f32; 2 * frames];
    for block in sound.chunks_mut(2 * 4096) {
        engine.render(block);
    }
    // Past its rise, and short of where it is let go.
    comes_back(
        &sound,
        rate,
        held.starts + 0.4,
        held.starts + held.seconds - 0.1,
    )
}

/// What fills a buffer with the next stretch of a render.
type Source<'a> = Box<dyn FnMut(&mut [f32]) + 'a>;

/// What is played to its end: a written piece, once through, or a
/// playlist that ends.
enum Through<'a> {
    Piece(&'a Piece),
    Playlist(&'a Playlist),
}

/// Where the last thing written starts in what is played through, and
/// how long it rings from there, in seconds: until the sound is `died`
/// decibels under the whole for good. The second is `None` when it is
/// still above that at its end, where a piece alone is cut. The render
/// is the one the renderer writes when it is told nothing: the default
/// seed, for loudspeakers. `None` for what has no end, or writes no note.
fn ringing(
    through: &Through,
    died: f64,
    bank: Option<&SoundBank>,
) -> Option<(Ending, Option<f64>)> {
    let config = AmbientConfig::default();
    let ending = match through {
        Through::Piece(piece) => piece.ending(1, config.seed),
        Through::Playlist(playlist) => playlist.ending(config),
    }?;
    let mut render: Source<'_> = match through {
        Through::Piece(piece) => {
            let mut engine = engine(config, Some((*piece).clone()), bank);
            Box::new(move |out| engine.render(out))
        }
        Through::Playlist(playlist) => {
            let mut run = PlaylistRun::new(playlist, config, bank);
            Box::new(move |out| run.render(out))
        }
    };
    let rate = f64::from(config.sample_rate);
    let mut meter = Meter::new(rate);
    let mut left = (ending.lasts * rate) as usize;
    let mut block = vec![0.0f32; 2 * 4096];
    while left > 0 {
        let frames = left.min(4096);
        let out = &mut block[..2 * frames];
        render(out);
        meter.hear(out);
        left -= frames;
    }
    // Nothing more is rendered: the meter is left on the last moment of
    // the piece, and what is still sounding there is not heard to die.
    let seconds = rings(&meter, ending.starts, died);
    Some((ending, seconds))
}

/// A length in bars as it is said: `4`, or `1.5`.
fn bars(bars: f64) -> String {
    let said = format!("{bars:.2}");
    said.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn main() -> ExitCode {
    let (mut seeds, mut minutes, mut surge) = (3u64, 4.0f64, 6.0f64);
    // Whether a held note that comes back fails the command: only when
    // the caller says how much is too much.
    let (mut least, mut back, mut guarded) = (2.0f64, 2.0f64, false);
    // How long a note a take adds must sound against another to be
    // said, in steps: a beat. And whether a bass off its chord fails the
    // command.
    let (mut added, mut on_chord) = (4usize, false);
    // How far under the whole a sound is taken to have died.
    let mut died = RUNG_OUT;
    let mut files = Vec::new();
    let mut lists = Vec::new();
    // The recorded instruments the pieces ask for, if a bank is named:
    // without one, each is heard as what stands in for it.
    let mut bank: Option<SoundBank> = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--soundfont" || arg == "--piano" {
            let Some(file) = args.next() else {
                eprintln!("{arg} wants a file");
                return ExitCode::from(2);
            };
            let read = if arg == "--piano" {
                SoundBank::open_measured_piano(&file)
            } else {
                SoundBank::open(&file).map_err(|error| error.to_string())
            };
            match read {
                // A second bank is laid over the first, as the player
                // and the renderer lay it: its instruments are played in
                // place of the first's.
                Ok(read) => {
                    bank = Some(match bank.take() {
                        Some(under) => under.improved_by(read),
                        None => read,
                    });
                }
                Err(error) => {
                    eprintln!("{error}");
                    return ExitCode::from(2);
                }
            }
            continue;
        }
        if arg == "--playlist" {
            let Some(file) = args.next() else {
                eprintln!("--playlist wants a playlist file");
                return ExitCode::from(2);
            };
            match Playlist::open(&file) {
                Ok(playlist) => lists.push((file, playlist)),
                Err(error) => {
                    eprintln!("{error}");
                    return ExitCode::from(2);
                }
            }
            continue;
        }
        let mut number = |what: &str| -> Option<f64> {
            let value = args.next().and_then(|value| value.parse().ok());
            if value.is_none() {
                eprintln!("{arg} wants {what}");
            }
            value
        };
        let read = match arg.as_str() {
            "--seeds" => number("a number of seeds").map(|n| seeds = n.max(1.0) as u64),
            "--minutes" => number("minutes").map(|n| minutes = n),
            "--surge" => number("decibels").map(|n| surge = n),
            "--held" => number("seconds").map(|n| least = n),
            "--back" => number("decibels").map(|n| {
                back = n;
                guarded = true;
            }),
            "--added" => number("steps").map(|n| added = n.max(1.0) as usize),
            "--died" => number("decibels").map(|n| died = n),
            "--on-chord" => {
                on_chord = true;
                Some(())
            }
            flag if flag.starts_with("--") => {
                eprintln!(
                    "usage: check [--seeds N] [--minutes M] [--surge DB] [--held S] [--back DB] [--added STEPS] [--on-chord] [--died DB] [--soundfont FILE.sf2]... [--piano FILE] [--playlist FILE]... [PIECE ...]"
                );
                None
            }
            _ => {
                files.push(arg.clone());
                Some(())
            }
        };
        if read.is_none() {
            return ExitCode::from(2);
        }
    }

    let mut subjects = Vec::new();
    for file in &files {
        match Piece::open(file) {
            Ok(piece) => subjects.push(Subject {
                name: piece.title().to_string(),
                piece: Some(piece),
                style: Style::Ambient,
            }),
            // What an album's parts share has motifs and sounds and no
            // section: it is not a piece, and `pieces/*.txt` names it
            // with the rest. It is passed over; any other fault stops.
            Err(error) if error.line == 0 && error.message.contains("has no section") => {
                eprintln!("{file}: not a piece, passed over");
            }
            Err(error) => {
                eprintln!("{file}: {error}");
                return ExitCode::from(2);
            }
        }
    }
    if files.is_empty() && lists.is_empty() {
        for (name, style) in [("ambient", Style::Ambient), ("lofi", Style::Lofi)] {
            subjects.push(Subject {
                name: format!("the {name} style"),
                piece: None,
                style,
            });
        }
    }

    // Every render is its own job, taken in turn by as many threads as
    // the machine has cores.
    let jobs: Vec<(usize, u64)> = (0..subjects.len())
        .flat_map(|subject| (1..=seeds).map(move |seed| (subject, seed)))
        .collect();
    let next = AtomicUsize::new(0);
    let measured = Mutex::new(vec![Vec::<(u64, Levels)>::new(); subjects.len()]);
    let threads = std::thread::available_parallelism().map_or(4, usize::from);
    std::thread::scope(|scope| {
        for _ in 0..threads.min(jobs.len()) {
            scope.spawn(|| {
                while let Some((subject, seed)) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
                    if let Some(levels) =
                        measure(&subjects[*subject], *seed, minutes, bank.as_ref())
                    {
                        measured.lock().unwrap()[*subject].push((*seed, levels));
                    }
                }
            });
        }
    });
    let measured = measured.into_inner().unwrap();

    if !subjects.is_empty() {
        println!(
            "{seeds} seeds, {minutes} minutes each; marked above {surge} dB. Loudness in LUFS.\n"
        );
        println!(
            "{:<24} {:>8} {:>8} {:>8} {:>7} {:>6}  worst seed, where",
            "piece", "whole", "usual", "loudest", "surge", "peak"
        );
    }
    let mut marked = 0;
    for (subject, mut renders) in subjects.iter().zip(measured) {
        if renders.is_empty() {
            println!("{:<24} silent", subject.name);
            continue;
        }
        renders.sort_by_key(|(seed, _)| *seed);
        let mean = |of: fn(&Levels) -> f64| {
            renders.iter().map(|(_, levels)| of(levels)).sum::<f64>() / renders.len() as f64
        };
        let (seed, worst) = renders
            .iter()
            .max_by(|a, b| a.1.surge().total_cmp(&b.1.surge()))
            .expect("a render");
        let peak = renders.iter().map(|(_, l)| l.peak).fold(f64::MIN, f64::max);
        let mark = if worst.surge() > surge {
            marked += 1;
            "  <<"
        } else {
            ""
        };
        println!(
            "{:<24} {:>8.1} {:>8.1} {:>8.1} {:>7.1} {:>6.1}  seed {seed} at {}:{:02}{mark}",
            subject.name,
            mean(|levels| levels.loudness),
            mean(|levels| levels.usual),
            worst.loudest,
            worst.surge(),
            peak,
            worst.at as u64 / 60,
            worst.at as u64 % 60,
        );
    }
    if marked > 0 {
        println!("\n{marked} marked: a stretch stands more than {surge} dB above the piece.");
    }

    // The held notes: the longest of each line, alone, heard both ways.
    let mut returned = 0;
    let mut said = false;
    for subject in &subjects {
        let Some(piece) = &subject.piece else {
            continue;
        };
        for held in piece.held(least) {
            if !said {
                said = true;
                println!(
                    "\nHeld notes of {least} s or more, alone; marked when one comes back by more than {back} dB.\n"
                );
                println!(
                    "{:<24} {:<10} {:>6} {:>9} {:>11}",
                    "piece", "line", "held", "speakers", "headphones"
                );
            }
            let speakers = returning(&held, Spatial::Stereo, bank.as_ref());
            let headphones = returning(&held, Spatial::Binaural, bank.as_ref());
            let mark = if speakers.max(headphones) > back {
                returned += 1;
                "  <<"
            } else {
                ""
            };
            println!(
                "{:<24} {:<10} {:>5.1}s {:>8.1}  {:>10.1}{mark}",
                subject.name, held.line, held.seconds, speakers, headphones
            );
        }
    }
    if returned > 0 {
        println!(
            "\n{returned} marked: a held note falls and comes back, as if played again. Listen for it; see the top of this tool."
        );
    }

    // The harmony, read from what is written: nothing is rendered.
    let (mut off, mut starts, mut adds) = (Vec::new(), 0, Vec::new());
    for subject in &subjects {
        let Some(piece) = &subject.piece else {
            continue;
        };
        let (found, looked) = piece.bass_off_chord();
        starts += looked;
        off.extend(found.into_iter().map(|found| (&subject.name, found)));
        let found = piece.added_by_takes(added);
        adds.extend(found.into_iter().map(|found| (&subject.name, found)));
    }
    if starts > 0 && off.is_empty() {
        println!(
            "\nThe bass is on the chord at each of the {starts} places a chord starts over it."
        );
    }
    if !off.is_empty() {
        println!("\nThe bass off its chord, of {starts} places a chord starts over it:\n");
        println!(
            "{:<24} {:<12} {:>4}  {:<5} {:<24} {:>5}",
            "piece", "section", "bar", "bass", "chord", "times"
        );
        for (name, found) in &off {
            println!(
                "{:<24} {:<12} {:>4}  {:<5} {:<24} {:>5}",
                name, found.section, found.bar, found.bass, found.chord, found.times
            );
        }
        println!(
            "\n{} marked: a chord starts over a bass note it does not have. It may be meant, as another chord: listen for it.",
            off.len()
        );
    }
    if !adds.is_empty() {
        println!(
            "\nNotes a take adds a semitone from a note that sounds with it, for {added} steps or more:\n"
        );
        println!(
            "{:<24} {:<12} {:>4}  {:<10} {:<24} {:>7}  takes",
            "piece", "section", "bar", "line", "adds", "for"
        );
        for (name, found) in &adds {
            let side = if found.above { "over" } else { "under" };
            println!(
                "{:<24} {:<12} {:>4}  {:<10} {:<24} {:>6.2}s  {} of {}",
                name,
                found.section,
                found.bar,
                found.line,
                format!(
                    "{} {side} {} {}",
                    found.note, found.against.0, found.against.1
                ),
                found.seconds,
                found.takes.0,
                found.takes.1
            );
        }
        println!(
            "\n{} marked: a take plays what the line does not write. It is one pass among several: stay on the section to hear it.",
            adds.len()
        );
    }

    // The tracks that come round again, read from what is written too.
    let rounds: Vec<_> = subjects
        .iter()
        .filter_map(|subject| Some((&subject.name, subject.piece.as_ref()?.comes_round())))
        .flat_map(|(name, found)| found.into_iter().map(move |found| (name, found)))
        .collect();
    let cut = |how: &Round| matches!(how, Round::Cut { .. });
    if rounds.iter().any(|(_, found)| cut(&found.how)) {
        println!("\nTracks whose length does not divide their section's:\n");
        println!(
            "{:<24} {:<12} {:<10} {:>6} {:>4}  {:<16} {:>5}",
            "piece", "section", "track", "bars", "of", "last pass", "plays"
        );
        for (name, found) in &rounds {
            let Round::Cut { bars: kept } = found.how else {
                continue;
            };
            println!(
                "{:<24} {:<12} {:<10} {:>6} {:>4}  {:<16} {:>5}",
                name,
                found.section,
                found.track,
                bars(found.bars),
                found.of,
                format!("bar {}, for {}", found.bar, bars(kept)),
                found.plays
            );
        }
        println!(
            "\n{} marked: the last pass of a track is cut short by the end of its section. It may be meant, as a figure that turns against the bar: listen to that bar.",
            rounds.iter().filter(|(_, found)| cut(&found.how)).count()
        );
    }
    if rounds.iter().any(|(_, found)| !cut(&found.how)) {
        println!(
            "\nTracks that come round once every other track of their section has started its last note:\n"
        );
        println!(
            "{:<24} {:<12} {:<10} {:>6} {:>4}  {:<16} {:>5}",
            "piece", "section", "track", "bars", "of", "comes round", "plays"
        );
        for (name, found) in rounds.iter().filter(|(_, found)| !cut(&found.how)) {
            println!(
                "{:<24} {:<12} {:<10} {:>6} {:>4}  {:<16} {:>5}",
                name,
                found.section,
                found.track,
                bars(found.bars),
                found.of,
                format!("on bar {}", found.bar),
                found.plays
            );
        }
        println!(
            "\n{} marked: from that bar on, nothing new is heard but what the track says again. A pattern of a bar is written to; a track written short of its section by mistake is heard a second time. Listen to the end of the section.",
            rounds.iter().filter(|(_, found)| !cut(&found.how)).count()
        );
    }

    // How each ends: played through, and followed until it has died.
    let through: Vec<(&str, Through)> = subjects
        .iter()
        .filter_map(|subject| {
            Some((
                subject.name.as_str(),
                Through::Piece(subject.piece.as_ref()?),
            ))
        })
        .chain(lists.iter().map(|(file, playlist)| {
            let name = match playlist.title() {
                "" => file.as_str(),
                title => title,
            };
            (name, Through::Playlist(playlist))
        }))
        .collect();
    let next = AtomicUsize::new(0);
    let rung = Mutex::new(vec![None; through.len()]);
    std::thread::scope(|scope| {
        for _ in 0..threads.min(through.len()) {
            scope.spawn(|| loop {
                let at = next.fetch_add(1, Ordering::Relaxed);
                let Some((_, played)) = through.get(at) else {
                    break;
                };
                let found = ringing(played, died, bank.as_ref());
                rung.lock().unwrap()[at] = found;
            });
        }
    });
    let rung = rung.into_inner().unwrap();
    if rung.iter().any(Option::is_some) {
        println!(
            "\nPlayed through once, and a playlist to its end: from the last thing each writes, how long to its end, and how long it rings, until the sound is {died} dB under the whole for good.\n"
        );
        println!(
            "{:<24} {:>7}  {:<30} {:>10} {:>7}",
            "piece", "lasts", "last note", "to its end", "rings"
        );
        for ((name, played), found) in through.iter().zip(&rung) {
            let Some((ending, seconds)) = found else {
                continue;
            };
            println!(
                "{:<24} {:>4}:{:02}  {:<30} {:>9.1}s {:>7}{}",
                name,
                ending.lasts as u64 / 60,
                ending.lasts as u64 % 60,
                format!("{}, bar {} of {}", ending.track, ending.bar, ending.section),
                ending.lasts - ending.starts,
                seconds.map_or("-".to_string(), |seconds| format!("{seconds:.1}s")),
                if matches!(played, Through::Playlist(_)) {
                    "  (playlist)"
                } else {
                    ""
                },
            );
        }
        println!(
            "\nA « - » is a sound still above that at its end: a piece alone is cut there, where a playlist that ends takes its last piece down to silence. These are numbers and no marks: how long an ending should ring is for an ear to say."
        );
    }
    if marked > 0 || (guarded && returned > 0) || (on_chord && !off.is_empty()) {
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
