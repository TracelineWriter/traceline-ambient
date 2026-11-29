use crate::session::{Display, Score, Session, State};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::Duration;
use traceline_ambient::{AmbientConfig, Player};

pub enum Command {
    Open(PathBuf),
    Play,
    Stop,
    Volume(u8),
    Quit,
}

pub struct Worker {
    commands: Sender<Command>,
    pub updates: Receiver<Display>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Worker {
    pub fn start() -> std::io::Result<Self> {
        let (commands, receive) = mpsc::channel();
        let (updates, snapshots) = mpsc::sync_channel(1);
        let thread = std::thread::Builder::new().name("ambient-player".into()).spawn(move || {
            let mut session = Session::new();
            let mut player: Option<Player> = None;
            let diagnostics = std::env::var_os("TRACELINE_PLAYER_DIAGNOSTICS").is_some();
            let mut last_reading = None;
            loop {
                match receive.recv_timeout(Duration::from_millis(100)) {
                    Ok(Command::Open(path)) => {
                        let result = Score::read(&path);
                        if result.is_ok() {
                            session.display.state = State::Stopping;
                            let _ = updates.try_send(session.display.clone());
                            if let Some(old) = player.take() { old.stop(); }
                        }
                        session.accept(result);
                    }
                    Ok(Command::Play) => {
                        if player.is_none() && let Some(score) = &session.score {
                                session.display.state = State::Starting;
                                let _ = updates.try_send(session.display.clone());
                                match Player::start_piece(AmbientConfig::default(), score.piece.clone()) {
                                    Ok(started) => {
                                        started.set_volume(f32::from(session.display.volume) / 100.0);
                                        player = Some(started);
                                        session.display.error = None;
                                        session.display.state = State::Playing;
                                    }
                                    Err(error) => {
                                        session.display.error = Some(format!("Could not play: {error}. Check the default sound output, then try Play again."));
                                        session.display.state = State::Stopped;
                                    }
                                }
                        }
                    }
                    Ok(Command::Stop) => {
                        session.display.state = State::Stopping;
                        let _ = updates.try_send(session.display.clone());
                        if let Some(old) = player.take() {
                            session.observe(&old);
                            old.stop();
                        }
                        session.display.state = if session.score.is_some() { State::Stopped } else { State::Empty };
                    }
                    Ok(Command::Volume(volume)) => {
                        session.display.volume = volume.min(100);
                        if let Some(player) = &player {
                            player.set_volume(f32::from(session.display.volume) / 100.0);
                        }
                    }
                    Ok(Command::Quit) | Err(RecvTimeoutError::Disconnected) => {
                        if let Some(old) = player.take() { old.stop(); }
                        break;
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                }
                if let Some(playing) = &player {
                    session.observe(playing);
                    if playing.has_failed() {
                        session.display.error = Some("The sound output stopped. Check the default output, then try Play again.".into());
                        session.display.state = State::Stopped;
                        if let Some(old) = player.take() { old.stop(); }
                    }
                }
                let reading = (session.display.state, session.display.seconds, session.display.volume);
                if diagnostics && last_reading != Some(reading) {
                    let display = &session.display;
                    eprintln!("player state={:?} elapsed={} volume={} callbacks={} late={} glitches={} worst={:.3}", display.state, display.seconds, display.volume, display.callbacks, display.late, display.glitches, display.worst_load);
                    last_reading = Some(reading);
                }
                // Only the latest available reading matters; a stalled window must not grow a queue.
                let _ = updates.try_send(session.display.clone());
            }
        })?;
        Ok(Self {
            commands,
            updates: snapshots,
            thread: Some(thread),
        })
    }

    pub fn finish_on_quit(&mut self, cx: &mut gpui::App) {
        let commands = self.commands.clone();
        let mut thread = self.thread.take();
        cx.on_app_quit(move |cx| {
            let _ = commands.send(Command::Quit);
            let thread = thread.take();
            cx.background_executor().spawn(async move {
                if let Some(thread) = thread {
                    let _ = thread.join();
                }
            })
        })
        .detach();
    }

    pub fn send(&self, command: Command) -> Result<(), String> {
        self.commands
            .send(command)
            .map_err(|_| "Playback worker stopped. Close and reopen the player.".into())
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.commands.send(Command::Quit);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn until(worker: &Worker, matches: impl Fn(&Display) -> bool) -> Display {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let display = worker
                .updates
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .expect("the playback worker did not reach the requested state");
            if matches(&display) {
                return display;
            }
        }
    }

    #[test]
    #[ignore = "needs a real default output, or an isolated clocked null sink"]
    fn real_output_controls() {
        // Approved player checks: controls use the existing Player, and file errors keep it playing.
        let worker = Worker::start().unwrap();
        let pieces = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../ambient/pieces");
        worker
            .send(Command::Open(pieces.join("nebula-7.txt")))
            .unwrap();
        let ready = until(&worker, |display| display.state == State::Ready);
        assert_eq!(ready.title, "Nebula VII");
        assert_eq!(ready.seconds, 0);
        worker.send(Command::Play).unwrap();
        let playing = until(&worker, |display| {
            display.state == State::Playing && display.seconds >= 1
        });
        assert!(playing.callbacks > 0);
        assert!(playing.section.is_some());
        worker.send(Command::Volume(35)).unwrap();
        let changed = until(&worker, |display| display.volume == 35);
        assert_eq!(changed.state, State::Playing);
        assert!(changed.seconds >= playing.seconds);
        // Delayed readings must not undo the newer volume request.
        let mut window = changed.clone();
        window.refresh_playback(playing.clone());
        assert_eq!(window.volume, 35);
        worker
            .send(Command::Open(pieces.join("nebula-7.txt/missing.txt")))
            .unwrap();
        let failed = until(&worker, |display| display.error.is_some());
        assert_eq!(failed.title, "Nebula VII");
        assert_eq!(failed.state, State::Playing);
        worker.send(Command::Stop).unwrap();
        let stopped = until(&worker, |display| display.state == State::Stopped);
        assert!(stopped.seconds >= playing.seconds);
        worker.send(Command::Play).unwrap();
        let restarted = until(&worker, |display| display.state == State::Playing);
        assert_eq!(restarted.seconds, 0);
        assert_eq!(restarted.volume, 35);
        worker
            .send(Command::Open(pieces.join("chapel.txt")))
            .unwrap();
        let replaced = until(&worker, |display| display.title == "Chapel");
        assert_eq!(replaced.state, State::Ready);
        assert_eq!(replaced.seconds, 0);
        assert_eq!(replaced.volume, 35);
        assert_eq!(replaced.error, None);
        println!(
            "Real Player: {} callbacks, {} late, {} glitches, worst {:.3}; volume, bad-file preservation, stop, restart and replacement passed",
            stopped.callbacks, stopped.late, stopped.glitches, stopped.worst_load
        );
    }
}
