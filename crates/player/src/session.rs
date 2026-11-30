use crate::markers::{CaptureContext, Identity, Ledger, SaveWarning};
use std::path::{Path, PathBuf};
use traceline_ambient::{Piece, Player, PositionReader};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Empty,
    Ready,
    Starting,
    Preparing,
    Playing,
    Paused,
    Stopping,
    Stopped,
}

impl State {
    pub fn label(self) -> &'static str {
        match self {
            Self::Empty => "No score loaded",
            Self::Ready => "Ready",
            Self::Starting => "Starting…",
            Self::Preparing => "Preparing replay…",
            Self::Playing => "Playing",
            Self::Paused => "Paused",
            Self::Stopping => "Stopping…",
            Self::Stopped => "Stopped",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Display {
    pub title: String,
    pub revision: u64,
    pub state: State,
    pub seconds: u64,
    pub section: Option<String>,
    pub volume: u8,
    pub error: Option<String>,
    pub glitches: u64,
    pub worst_load: f32,
    pub callbacks: u64,
    pub late: u64,
    pub path: Option<PathBuf>,
    pub ledger: std::sync::Arc<Ledger>,
    pub save_warnings: std::sync::Arc<Vec<SaveWarning>>,
    pub position: Option<PositionReader>,
    pub context: Option<CaptureContext>,
}

impl Default for Display {
    fn default() -> Self {
        Self {
            title: "Open a text score to begin".into(),
            revision: 0,
            state: State::Empty,
            seconds: 0,
            section: None,
            volume: 50,
            error: None,
            glitches: 0,
            worst_load: 0.0,
            callbacks: 0,
            late: 0,
            path: None,
            ledger: std::sync::Arc::new(Ledger::default()),
            save_warnings: std::sync::Arc::new(Vec::new()),
            position: None,
            context: None,
        }
    }
}

impl Display {
    pub fn refresh_if_current(&mut self, reading: Self, pending_revision: u64) -> bool {
        // A queued reading cannot end replay preparation or undo a newer control request.
        if reading.revision < pending_revision {
            return false;
        }
        self.refresh_playback(reading);
        true
    }

    pub fn refresh_playback(&mut self, reading: Self) {
        // A delayed worker reading must not undo volume keys already pressed in the window.
        let requested_volume = self.volume;
        *self = reading;
        self.volume = requested_volume;
    }
}

pub struct Score {
    pub piece: Piece,
    pub title: String,
    pub sections: Vec<String>,
    pub path: PathBuf,
    pub identity: Identity,
}

impl Score {
    pub fn context(&self) -> CaptureContext {
        CaptureContext {
            title: self.title.clone(),
            sections: self.sections.clone(),
            identity: self.identity.clone(),
        }
    }

    pub fn read(path: &Path) -> Result<Self, String> {
        let absolute = if path.is_absolute() {
            path.to_path_buf()
        } else {
            std::env::current_dir()
                .map_err(|error| error.to_string())?
                .join(path)
        };
        // Resolve the directory, not the score link: its adjacent album belongs to the opened filename.
        let parent = absolute
            .parent()
            .ok_or("The score needs a containing folder.")?
            .canonicalize()
            .map_err(|error| {
                format!("Could not read score folder: {error}. Choose a readable score.")
            })?;
        let path = parent.join(absolute.file_name().ok_or("Choose a score file.")?);
        // Keep the parser's line-numbered error ahead of a fingerprint failure.
        let identity = Identity::read(&path);
        let piece = Piece::open(&path).map_err(|error| {
            format!("{error}. Choose a readable score and keep its album file beside it.")
        })?;
        let identity = identity?;
        if identity != Identity::read(&path)? {
            return Err("The score or album changed while loading. Open it again to capture its current version.".into());
        }
        let mut score = Self::from_piece(
            piece,
            path.file_stem()
                .and_then(|name| name.to_str())
                .unwrap_or("Untitled"),
        );
        score.path = path;
        score.identity = identity;
        Ok(score)
    }

    fn from_piece(piece: Piece, fallback: &str) -> Self {
        let title = if piece.title().is_empty() {
            fallback
        } else {
            piece.title()
        }
        .to_owned();
        let sections = piece
            .sections()
            .into_iter()
            .map(|(name, _)| name.to_owned())
            .collect();
        Self {
            piece,
            title,
            sections,
            path: PathBuf::new(),
            identity: Identity {
                engine: env!("TRACELINE_ENGINE_ID").into(),
                sources: Vec::new(),
            },
        }
    }
}

pub struct Session {
    pub display: Display,
    pub score: Option<Score>,
}

impl Session {
    pub fn new() -> Self {
        Self {
            display: Display::default(),
            score: None,
        }
    }

    // The old score and stream remain usable until the replacement has parsed.
    pub fn accept(&mut self, result: Result<Score, String>) -> bool {
        match result {
            Ok(score) => {
                self.display.title = score.title.clone();
                self.display.path = Some(score.path.clone());
                self.display.context = Some(score.context());
                self.display.position = None;
                self.display.state = State::Ready;
                self.display.seconds = 0;
                self.display.section = None;
                self.display.error = None;
                self.display.glitches = 0;
                self.display.worst_load = 0.0;
                self.display.callbacks = 0;
                self.display.late = 0;
                self.score = Some(score);
                true
            }
            Err(error) => {
                self.display.error = Some(error);
                false
            }
        }
    }

    pub fn observe(&mut self, player: &Player) {
        self.display.seconds = player.piece_frames() / u64::from(player.sample_rate());
        self.display.section = player
            .place()
            .and_then(|(index, _)| self.score.as_ref()?.sections.get(index).cloned());
        self.display.glitches = player.glitches();
        let load = player.load();
        self.display.worst_load = load.worst;
        self.display.callbacks = load.callbacks;
        self.display.late = load.late;
    }
}

pub fn elapsed(seconds: u64) -> String {
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    const CHAPEL: &str = include_str!("../../ambient/pieces/chapel.txt");
    fn shipped(name: &str) -> Result<Score, String> {
        Score::read(
            &Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../ambient/pieces")
                .join(name),
        )
    }

    #[test]
    fn score_filenames_accept_tlambient_txt_and_unrestricted_paths() {
        // Approved naming convention: suffixes must not change a score's title or sections.
        struct Copies(PathBuf);
        impl Drop for Copies {
            fn drop(&mut self) {
                std::fs::remove_dir_all(&self.0).unwrap();
            }
        }
        let directory =
            std::env::temp_dir().join(format!("traceline-score-suffixes-{}", std::process::id()));
        std::fs::create_dir(&directory).unwrap();
        let copies = Copies(directory);
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ambient/pieces/attic.txt");
        for filename in ["attic.txt", "attic.tlambient", "attic.tla", "attic"] {
            let path = copies.0.join(filename);
            std::fs::copy(&source, &path).unwrap();
            let score = Score::read(&path).unwrap();
            assert_eq!(score.title, "Attic", "{filename}");
            assert_eq!(
                score.sections,
                ["alone", "join", "full", "air"],
                "{filename}"
            );
            assert_eq!(score.path.file_name(), path.file_name());
        }
    }

    #[test]
    fn failed_open_preserves_the_playable_score_and_position() {
        // Approved player scope: a bad file must not replace or stop the current piece.
        let mut session = Session::new();
        assert!(
            session.accept(shipped("nebula-7.txt")),
            "{:?}",
            session.display.error
        );
        session.display.state = State::Playing;
        session.display.seconds = 24;
        session.display.section = Some("Line".into());
        let bad = CHAPEL.replacen("format 1", "format 999", 1);
        assert!(
            !session.accept(
                Piece::parse(&bad)
                    .map(|piece| Score::from_piece(piece, "broken"))
                    .map_err(|error| error.to_string())
            )
        );
        assert_eq!(session.display.title, "Nebula VII");
        assert_eq!(session.score.as_ref().unwrap().piece.title(), "Nebula VII");
        assert_eq!(session.display.state, State::Playing);
        assert_eq!(session.display.seconds, 24);
        assert_eq!(session.display.section.as_deref(), Some("Line"));
        let error = session.display.error.as_ref().unwrap();
        assert!(error.contains("line"));
        assert!(error.contains("format"));
    }

    #[test]
    fn successful_open_is_ready_at_zero_and_keeps_volume() {
        // Approved player scope: opening a valid score stops, but never autoplays it.
        let mut session = Session::new();
        assert!(
            session.accept(shipped("nebula-7.txt")),
            "{:?}",
            session.display.error
        );
        session.display.state = State::Playing;
        session.display.seconds = 24;
        session.display.volume = 35;
        session.display.error = Some("Previous file was unreadable".into());
        assert!(
            session.accept(shipped("chapel.txt")),
            "{:?}",
            session.display.error
        );
        assert_eq!(session.display.title, "Chapel");
        assert_eq!(session.display.state, State::Ready);
        assert_eq!(session.display.seconds, 0);
        assert_eq!(session.display.section, None);
        assert_eq!(session.display.volume, 35);
        assert_eq!(session.display.error, None);
        assert_eq!(session.score.as_ref().unwrap().piece.title(), "Chapel");
    }

    #[test]
    fn elapsed_display_uses_audio_seconds_without_wrapping_minutes() {
        // Approved sketch: elapsed time is minutes and seconds, not a wall clock.
        assert_eq!(elapsed(0), "00:00");
        assert_eq!(elapsed(24), "00:24");
        assert_eq!(elapsed(65), "01:05");
        assert_eq!(elapsed(3600), "60:00");
    }
}
