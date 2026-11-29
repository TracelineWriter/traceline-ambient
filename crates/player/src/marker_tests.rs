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
    assert!(!read_warning.blocks_close);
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
    assert!(warning.blocks_close);
    assert_eq!(warning.markers.len(), 1);
    assert_eq!(warning.markers[0].id, 2);
    let mut ledgers = std::collections::HashMap::from([(score.path.clone(), ledger)]);
    let recovery = scratch.0.join("recovery.txt");
    Store::recover(&recovery, &mut ledgers).unwrap();
    assert!(
        !ledgers[&score.path]
            .warning(&score.path)
            .unwrap()
            .blocks_close
    );
    let saved = fs::read(&recovery).unwrap();
    let text = String::from_utf8(saved.clone()).unwrap();
    assert!(text.contains("only this edit needs recovery"));
    assert!(!text.contains("unchanged saved comment"));
    assert!(!text.contains("another saved comment"));
    ledgers.get_mut(&score.path).unwrap().markers[1].note = "a later edit is not covered".into();
    Store::at(scratch.0.join("blocked")).save(&score.path, ledgers.get_mut(&score.path).unwrap());
    assert!(
        ledgers[&score.path]
            .warning(&score.path)
            .unwrap()
            .blocks_close
    );
    assert!(Store::recover(&recovery, &mut ledgers).is_err());
    let ledger = ledgers.get_mut(&score.path).unwrap();
    ledger.markers[1].note = "another saved comment".into();
    Store::at(scratch.0.join("blocked")).save(&score.path, ledger);
    assert!(!ledger.dirty);
    assert!(ledger.warning(&score.path).is_none());
    drop(ledgers);
    assert_eq!(fs::read(&recovery).unwrap(), saved);
}
