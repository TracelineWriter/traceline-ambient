use crate::{
    markers::{Identity, Marker, Store},
    session::Score,
};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
use traceline_ambient::{AmbientConfig, AmbientEngine, PlaybackPosition};

pub(crate) struct Scratch(pub PathBuf);
impl Scratch {
    pub(crate) fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "traceline-markers-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn score(name: &str) -> Score {
    Score::read(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../ambient/pieces")
            .join(name),
    )
    .unwrap()
}

pub(crate) fn capture(score: &Score) -> Marker {
    let mut engine = AmbientEngine::with_piece(AmbientConfig::default(), score.piece.clone());
    let mut audio = vec![0.; 12345 * 2];
    engine.render(&mut audio);
    Marker::capture(
        1,
        PlaybackPosition {
            frames: engine.frames_rendered(),
            place: engine.place(),
        },
        48000,
        35,
        &score.context(),
    )
}

#[test]
fn capture_keeps_the_unrounded_piece_clock_and_reproduction_context() {
    let score = score("nebula-7.txt");
    let marker = capture(&score);
    assert_eq!(marker.frames, 12345);
    assert_eq!(marker.rate, 48000);
    assert_eq!(marker.seed, 1);
    assert_eq!(marker.volume, 35);
    assert_eq!(marker.spatial, "stereo");
    assert_eq!(marker.title, "Nebula VII");
    assert_eq!(marker.identity, Identity::read(&score.path).unwrap());
    assert!(marker.section.is_some());
    // At tempo 80, one sixteenth takes 9,000 frames at 48 kHz; 12,345 is in step 1.
    assert_eq!(marker.step, Some(1));
    assert!(marker.label().starts_with("00:00.257"));
}

#[test]
fn saved_notes_are_separate_and_write_failure_keeps_the_comment_for_retry() {
    let scratch = Scratch::new();
    let store = Store::at(scratch.0.join("data"));
    let nebula = score("nebula-7.txt");
    let chapel = score("chapel.txt");
    let original = fs::read(&nebula.path).unwrap();
    let mut ledger = store.load(&nebula.path);
    let mut marker = capture(&nebula);
    marker.note = "m — même passage, écouter l’attaque".into();
    ledger.markers.push(marker);
    store.save(&nebula.path, &mut ledger);
    assert!(ledger.error.is_none());
    assert!(!ledger.retryable());
    assert_eq!(
        store
            .load(&nebula.path)
            .markers
            .first()
            .map(|marker| marker.note.clone()),
        Some("m — même passage, écouter l’attaque".into())
    );
    assert!(store.load(&chapel.path).markers.is_empty());
    assert_eq!(fs::read(&nebula.path).unwrap(), original);
    let blocked = scratch.0.join("blocked");
    fs::write(&blocked, b"not a directory").unwrap();
    let failing = Store::at(blocked.clone());
    ledger.markers[0].note = "m: keep this unsaved note".into();
    failing.save(&nebula.path, &mut ledger);
    assert!(
        ledger
            .error
            .as_deref()
            .unwrap()
            .starts_with("Notes not saved:")
    );
    assert_eq!(ledger.markers[0].note, "m: keep this unsaved note");
    assert!(ledger.retryable());
    assert!(ledger.warning(&nebula.path).unwrap().retryable);
    fs::remove_file(&blocked).unwrap();
    failing.save(&nebula.path, &mut ledger);
    assert!(ledger.error.is_none());
    assert!(!ledger.retryable());
    assert_eq!(
        failing
            .load(&nebula.path)
            .markers
            .first()
            .map(|marker| marker.note.clone()),
        Some("m: keep this unsaved note".into())
    );
}

#[test]
fn album_changes_warn_without_rewriting_old_positions_and_copy_retains_context() {
    let scratch = Scratch::new();
    let original = score("nebula-7.txt");
    for source in traceline_ambient::Piece::sources(&original.path) {
        fs::copy(&source, scratch.0.join(source.file_name().unwrap())).unwrap();
    }
    let path = scratch.0.join("nebula-7.txt");
    let before = Score::read(&path).unwrap();
    let mut marker = capture(&before);
    marker.note = "m: attack too strong?".into();
    let store = Store::at(scratch.0.join("notes"));
    let mut ledger = store.load(&path);
    ledger.markers.push(marker.clone());
    store.save(&path, &mut ledger);
    let album = scratch.0.join("nebula-album.txt");
    let mut text = fs::read_to_string(&album).unwrap();
    text.push_str("\n# Revision for the annotation identity check.\n");
    fs::write(&album, text).unwrap();
    let after = Score::read(&path).unwrap();
    let restored = store.load(&path);
    assert_ne!(restored.markers[0].identity, after.identity);
    assert_eq!(restored.markers[0].frames, 12345);
    let copied = marker.copied(&path);
    assert!(copied.contains("m: attack too strong?"));
    assert!(copied.contains("frames=12345 rate=48000 seed=1 placement=stereo volume=35%"));
    assert!(copied.contains("--from 0.000000000 --minutes 0.25"));
    assert!(copied.contains(&marker.identity.engine));
    assert!(copied.contains(&marker.identity.sources.join(",")));
    #[cfg(unix)]
    {
        let directory = scratch.0.join("linked");
        fs::create_dir(&directory).unwrap();
        let linked_path = directory.join("nebula-7.txt");
        std::os::unix::fs::symlink(&original.path, &linked_path).unwrap();
        fs::copy(&album, directory.join("nebula-album.txt")).unwrap();
        let linked = Score::read(&linked_path).unwrap();
        assert_eq!(linked.path, linked_path);
        assert_eq!(linked.identity, after.identity);
        let mut target_notes = store.load(&original.path);
        target_notes.markers.push(capture(&original));
        store.save(&original.path, &mut target_notes);
        assert!(store.load(&linked.path).markers.is_empty());
        assert!(
            capture(&linked)
                .copied(&linked.path)
                .contains(linked_path.to_str().unwrap())
        );
    }
}

#[test]
fn an_unreadable_notes_file_is_not_overwritten_by_a_new_marker() {
    let scratch = Scratch::new();
    let root = scratch.0.join("notes");
    let store = Store::at(root.clone());
    let score = score("nebula-7.txt");
    let mut ledger = store.load(&score.path);
    ledger.markers.push(capture(&score));
    store.save(&score.path, &mut ledger);
    let file = fs::read_dir(root)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| {
            path.extension()
                .is_some_and(|extension| extension == "json")
        })
        .unwrap();
    let mut truncated = fs::read(&file).unwrap();
    truncated.truncate(truncated.len() / 2);
    fs::write(&file, &truncated).unwrap();
    let mut damaged = store.load(&score.path);
    assert!(
        damaged
            .error
            .as_deref()
            .unwrap()
            .contains("Existing file left untouched")
    );
    assert!(!damaged.dirty);
    let read_warning = damaged.warning(&score.path).unwrap();
    assert!(read_warning.markers.is_empty());
    damaged.markers.push(capture(&score));
    damaged.markers[0].note = "keep this new comment in memory".into();
    store.save(&score.path, &mut damaged);
    assert_eq!(damaged.markers[0].note, "keep this new comment in memory");
    assert!(damaged.error.is_some());
    assert!(!damaged.retryable());
    assert!(!damaged.warning(&score.path).unwrap().retryable);
    assert_eq!(fs::read(file).unwrap(), truncated);
}

#[test]
fn another_player_cannot_silently_overwrite_a_saved_comment() {
    let scratch = Scratch::new();
    let root = scratch.0.join("notes");
    let first = Store::at(root.clone());
    let second = Store::at(root);
    let score = score("nebula-7.txt");
    let mut original = first.load(&score.path);
    original.markers.push(capture(&score));
    first.save(&score.path, &mut original);
    let mut concurrent = second.load(&score.path);
    original.markers[0].note = "first player comment".into();
    first.save(&score.path, &mut original);
    concurrent.markers[0].note = "second player comment".into();
    second.save(&score.path, &mut concurrent);
    assert!(
        concurrent
            .error
            .as_deref()
            .unwrap()
            .contains("changed outside this player")
    );
    assert_eq!(concurrent.markers[0].note, "second player comment");
    assert!(!concurrent.retryable());
    assert_eq!(
        first.load(&score.path).markers[0].note,
        "first player comment"
    );
}

#[test]
fn recovery_saves_only_changed_notes_without_overwriting() {
    let scratch = Scratch::new();
    let path = scratch.0.join("notes");
    let store = Store::at(path);
    let score = score("nebula-7.txt");
    let mut ledger = store.load(&score.path);
    let mut first = capture(&score);
    first.note = "unchanged saved comment".into();
    let mut second = first.clone();
    second.id = 2;
    second.note = "another saved comment".into();
    ledger.markers = vec![first, second];
    store.save(&score.path, &mut ledger);
    assert!(ledger.unsaved().is_empty());
    ledger.markers[1].note = "only this edit needs recovery".into();
    let blocked = scratch.0.join("blocked");
    fs::write(&blocked, b"not a directory").unwrap();
    Store::at(blocked).save(&score.path, &mut ledger);
    let warning = ledger.warning(&score.path).unwrap();
    assert_eq!(warning.markers.len(), 1);
    assert_eq!(warning.markers[0].id, 2);
    let recovery = scratch.0.join("recovery.txt");
    let recovered: super::markers::Notes = ledger
        .unsaved()
        .into_iter()
        .map(|marker| ((score.path.clone(), marker.id), marker))
        .collect();
    Store::recover(&recovery, &recovered).unwrap();
    let saved = fs::read(&recovery).unwrap();
    let text = String::from_utf8(saved.clone()).unwrap();
    assert!(text.contains("only this edit needs recovery"));
    assert!(!text.contains("unchanged saved comment"));
    assert!(!text.contains("another saved comment"));
    ledger.markers[1].note = "a later edit is not covered".into();
    Store::at(scratch.0.join("blocked")).save(&score.path, &mut ledger);
    let newer = ledger
        .unsaved()
        .into_iter()
        .map(|marker| ((score.path.clone(), marker.id), marker))
        .collect();
    assert!(Store::recover(&recovery, &newer).is_err());
    ledger.markers[1].note = "another saved comment".into();
    Store::at(scratch.0.join("blocked")).save(&score.path, &mut ledger);
    assert!(!ledger.dirty);
    assert!(ledger.warning(&score.path).is_none());
    drop(ledger);
    assert_eq!(fs::read(&recovery).unwrap(), saved);
}

/// What a shell makes of a line of a mark that is only there to be read:
/// the text it hands to `:`, which does nothing with it. `None` for any
/// other line, and so for one a shell would act on.
fn read_as_text(line: &str) -> Option<String> {
    let mut rest = line.strip_prefix(": ")?;
    let mut text = String::new();
    loop {
        rest = rest.strip_prefix('\'')?;
        let end = rest.find('\'')?;
        text.push_str(&rest[..end]);
        rest = &rest[end + 1..];
        if rest.is_empty() {
            return Some(text);
        }
        rest = rest.strip_prefix("\\'")?;
        text.push('\'');
    }
}

#[test]
fn a_copied_mark_pasted_whole_into_a_shell_runs_only_its_command() {
    // What a piece from somewhere else, a typed note or a notes file changed
    // by hand could hold. A terminal acts on a control character as it is
    // pasted, before any quote is read: the escape here ends a paste.
    let hostile = "it's $(touch x) `touch y`; touch z \"q\" !!\r\ntouch w\u{1b}[201~";
    let readable = "it's $(touch x) `touch y`; touch z \"q\" !!  touch w [201~";
    let marker = Marker {
        id: 1,
        frames: 12345,
        rate: 48000,
        section: Some(hostile.into()),
        step: Some(16),
        seed: 1,
        spatial: hostile.into(),
        volume: 35,
        title: hostile.into(),
        identity: Identity {
            engine: hostile.into(),
            sources: vec![hostile.into()],
        },
        note: hostile.into(),
    };
    let copied = marker.copied(Path::new("/scores/it's $(touch v).txt"));
    assert!(copied.chars().all(|c| c == '\n' || !c.is_control()));
    let lines: Vec<&str> = copied.lines().collect();
    let (command, context) = lines.split_last().unwrap();
    assert!(command.starts_with("mkdir -p target/ambient && "));
    assert!(command.contains(r"--piece '/scores/it'\''s $(touch v).txt' --seed 1 "));
    let read: Vec<String> = context
        .iter()
        .filter(|line| !line.is_empty())
        .map(|line| read_as_text(line).unwrap_or_else(|| panic!("a shell would run: {line}")))
        .collect();
    assert_eq!(
        read,
        [
            readable.to_owned(),
            format!("00:00.257 · {readable} · bar 2"),
            readable.to_owned(),
            format!("frames=12345 rate=48000 seed=1 placement={readable} volume=35%"),
            format!("engine={readable}"),
            format!("sources={readable}"),
        ]
    );
    #[cfg(unix)]
    {
        use std::{
            io::Write,
            process::{Command, Stdio},
        };
        // The same mark given whole to a shell in which `cargo` only writes
        // down what it was asked: nothing else may be left behind.
        let scratch = Scratch::new();
        let mut shell = Command::new("sh")
            .current_dir(&scratch.0)
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        let mut input = shell.stdin.take().unwrap();
        input
            .write_all(b"cargo() { printf '%s\\n' \"$@\" > asked; }\n")
            .unwrap();
        input.write_all(copied.as_bytes()).unwrap();
        drop(input);
        assert!(shell.wait().unwrap().success());
        let mut left: Vec<String> = fs::read_dir(&scratch.0)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort();
        assert_eq!(left, ["asked", "target"]);
        let asked = fs::read_to_string(scratch.0.join("asked")).unwrap();
        assert!(asked.contains("--piece\n/scores/it's $(touch v).txt\n--seed\n1\n"));
    }
}

#[test]
fn a_score_path_a_terminal_would_act_on_gets_no_command() {
    let marker = capture(&score("nebula-7.txt"));
    let copied = marker.copied(Path::new("/scores/a\u{1b}[201~\ntouch x\n.txt"));
    assert!(copied.chars().all(|c| c == '\n' || !c.is_control()));
    assert!(
        copied
            .lines()
            .all(|line| line.is_empty() || read_as_text(line).is_some())
    );
    let last = read_as_text(copied.lines().last().unwrap()).unwrap();
    assert!(last.starts_with("No command: "));
    assert!(last.ends_with("/scores/a [201~ touch x .txt"));
}
