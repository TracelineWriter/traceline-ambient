//! Checks how even pieces are in level: renders each one for several
//! seeds and says whether some stretch of it stands far above the rest.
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
//! `echo` and `reverb`. A sampled instrument is heard here as what
//! stands in for it without a bank.
//!
//! A mark on a held note is something to listen for, not a fault: the
//! beating of a detune is also what gives a line its body, and pieces
//! were approved by ear with it. So it does not make the command fail,
//! unless `--back 2` says how many decibels are too many: then a piece
//! written to hold still is guarded against it.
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
use traceline_ambient::levels::comes_back;
use traceline_ambient::levels::Levels;
use traceline_ambient::{AmbientConfig, AmbientEngine, Held, Piece, Spatial, Style};

/// What is checked: a written piece, or a style left to the engine.
struct Subject {
    name: String,
    piece: Option<Piece>,
    style: Style,
}

fn measure(subject: &Subject, seed: u64, minutes: f64) -> Option<Levels> {
    let config = AmbientConfig {
        seed,
        style: subject.style,
        ..AmbientConfig::default()
    };
    let mut engine = match subject.piece.clone() {
        Some(piece) => AmbientEngine::with_piece(config, piece),
        None => AmbientEngine::new(config),
    };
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
fn returning(held: &Held, spatial: Spatial) -> f64 {
    let config = AmbientConfig {
        spatial,
        ..AmbientConfig::default()
    };
    let mut engine = AmbientEngine::with_piece(config, held.piece.clone());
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

fn main() -> ExitCode {
    let (mut seeds, mut minutes, mut surge) = (3u64, 4.0f64, 6.0f64);
    // Whether a held note that comes back fails the command: only when
    // the caller says how much is too much.
    let (mut least, mut back, mut guarded) = (2.0f64, 2.0f64, false);
    let mut files = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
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
            flag if flag.starts_with("--") => {
                eprintln!(
                    "usage: check [--seeds N] [--minutes M] [--surge DB] [--held S] [--back DB] [PIECE ...]"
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
    if files.is_empty() {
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
                    if let Some(levels) = measure(&subjects[*subject], *seed, minutes) {
                        measured.lock().unwrap()[*subject].push((*seed, levels));
                    }
                }
            });
        }
    });
    let measured = measured.into_inner().unwrap();

    println!("{seeds} seeds, {minutes} minutes each; marked above {surge} dB. Loudness in LUFS.\n");
    println!(
        "{:<24} {:>8} {:>8} {:>8} {:>7} {:>6}  worst seed, where",
        "piece", "whole", "usual", "loudest", "surge", "peak"
    );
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
            let speakers = returning(&held, Spatial::Stereo);
            let headphones = returning(&held, Spatial::Binaural);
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
    if marked > 0 || (guarded && returned > 0) {
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
