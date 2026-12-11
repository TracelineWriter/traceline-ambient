//! The player owns the score from prepare to destroy. The render caller alone
//! can touch the DSP state; the control thread sees only atomic snapshots.

use std::{
    cell::UnsafeCell,
    ffi::{c_char, CStr, CString},
    slice,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
};
use traceline_ambient::{AmbientConfig, AmbientEngine, Piece, Playlist};

mod sequence;
use sequence::{Sequence, Worker};

const CHUNK: usize = 256;

const STATUS_BITS: u32 = 2;
const STATUS_MASK: u64 = (1 << STATUS_BITS) - 1;
const PART_BITS: u32 = 14;
const FRAME_SHIFT: u32 = STATUS_BITS + PART_BITS;
const PART_LIMIT: usize = 1 << PART_BITS;

#[repr(C)]
pub struct TASequenceState {
    pub part: u32,
    pub status: u32,
    pub part_frames: u64,
}

pub struct TAPlayer {
    render: UnsafeCell<Render>,
    command: AtomicU64,
    quiet: AtomicU64,
    frames: AtomicU64,
    sequence: AtomicU64,
    _worker: Option<Worker>,
}

enum Source {
    Score(Box<AmbientEngine>),
    Playlist(Box<Sequence>),
}

impl Source {
    fn render(&mut self, out: &mut [f32]) {
        match self {
            Self::Score(engine) => engine.render(out),
            Self::Playlist(sequence) => sequence.render(out),
        }
    }

    fn frames(&self) -> u64 {
        match self {
            Self::Score(engine) => engine.frames_rendered(),
            Self::Playlist(sequence) => sequence.frames(),
        }
    }

    fn snapshot(&self) -> u64 {
        match self {
            Self::Score(_) => 0,
            Self::Playlist(sequence) => sequence.snapshot(),
        }
    }
}

struct Render {
    source: Source,
    scratch: [f32; CHUNK * 2],
    command: u64,
    fade: u32,
    remaining: u32,
    last: [f32; 2],
}

impl Render {
    fn fill(&mut self, command: u64, left: &mut [f32], right: &mut [f32]) {
        if command != self.command {
            self.remaining = self.fade;
            self.command = command;
        }
        if command & 1 == 0 {
            for (l, r) in left.iter_mut().zip(right) {
                // Decay the last output rather than spending score frames
                // after Pause, so the next Play resumes on the next sample.
                let gain = if self.remaining > 1 {
                    (self.remaining - 1) as f32 / self.fade as f32
                } else {
                    0.0
                };
                *l = self.last[0] * gain;
                *r = self.last[1] * gain;
                self.remaining = self.remaining.saturating_sub(1);
            }
            if self.remaining == 0 {
                self.last = [0.0; 2];
            }
            return;
        }
        for (left, right) in left.chunks_mut(CHUNK).zip(right.chunks_mut(CHUNK)) {
            let scratch = &mut self.scratch[..left.len() * 2];
            self.source.render(scratch);
            for ((l, r), pair) in left.iter_mut().zip(right).zip(scratch.as_chunks::<2>().0) {
                let gain = if self.remaining == 0 {
                    1.0
                } else {
                    self.remaining -= 1;
                    (self.fade - self.remaining) as f32 / self.fade as f32
                };
                self.last = [pair[0] * gain, pair[1] * gain];
                *l = self.last[0];
                *r = self.last[1];
            }
        }
        if self.source.snapshot() & STATUS_MASK != 0 {
            self.last = [0.0; 2];
        }
    }
}

impl TAPlayer {
    fn new(source: Source, fade: u32, worker: Option<Worker>) -> *mut Self {
        Box::into_raw(Box::new(Self {
            render: UnsafeCell::new(Render {
                source,
                scratch: [0.0; CHUNK * 2],
                command: 0,
                fade,
                remaining: 0,
                last: [0.0; 2],
            }),
            command: AtomicU64::new(0),
            quiet: AtomicU64::new(0),
            frames: AtomicU64::new(0),
            sequence: AtomicU64::new(0),
            _worker: worker,
        }))
    }
}

/// # Safety
/// A non-null `path` must point to a readable NUL-terminated string for this call.
#[no_mangle]
pub unsafe extern "C" fn ta_player_open(
    path: *const c_char,
    rate: u32,
    seed: u64,
    fade_frames: u32,
) -> *mut TAPlayer {
    if path.is_null() || !(8_000..=384_000).contains(&rate) {
        return std::ptr::null_mut();
    }
    let Ok(path) = (unsafe { CStr::from_ptr(path) }).to_str() else {
        return std::ptr::null_mut();
    };
    let Ok(piece) = Piece::open(path) else {
        return std::ptr::null_mut();
    };
    let config = AmbientConfig {
        sample_rate: rate,
        seed,
        ..AmbientConfig::default()
    };
    TAPlayer::new(
        Source::Score(Box::new(AmbientEngine::with_piece(config, piece))),
        fade_frames,
        None,
    )
}

pub struct TAPlaylist {
    playlist: Arc<Playlist>,
    paths: Vec<CString>,
}

/// # Safety
/// A non-null `path` must point to a readable NUL-terminated string for this call.
#[no_mangle]
pub unsafe extern "C" fn ta_playlist_open(path: *const c_char) -> *mut TAPlaylist {
    fn open(path: &str) -> Option<TAPlaylist> {
        let playlist = Playlist::open(path).ok()?;
        let paths = (0..playlist.len())
            .map(|index| CString::new(playlist.score_path(index)?).ok())
            .collect::<Option<Vec<_>>>()?;
        Some(TAPlaylist {
            playlist: Arc::new(playlist),
            paths,
        })
    }
    if path.is_null() {
        return std::ptr::null_mut();
    }
    unsafe { CStr::from_ptr(path) }
        .to_str()
        .ok()
        .and_then(open)
        .map_or(std::ptr::null_mut(), |playlist| {
            Box::into_raw(Box::new(playlist))
        })
}

/// # Safety
/// `playlist` must be live.
#[no_mangle]
pub unsafe extern "C" fn ta_playlist_count(playlist: *const TAPlaylist) -> usize {
    unsafe { &*playlist }.paths.len()
}

/// # Safety
/// `playlist` must be live. The returned string is borrowed from it.
#[no_mangle]
pub unsafe extern "C" fn ta_playlist_part_path(
    playlist: *const TAPlaylist,
    index: usize,
) -> *const c_char {
    unsafe { &*playlist }
        .paths
        .get(index)
        .map_or(std::ptr::null(), |path| path.as_ptr())
}

/// # Safety
/// `playlist` must be live during this call. The player keeps independent ownership.
#[no_mangle]
pub unsafe extern "C" fn ta_player_open_playlist(
    playlist: *const TAPlaylist,
    rate: u32,
    seed: u64,
    fade_frames: u32,
) -> *mut TAPlayer {
    if playlist.is_null() || !(8_000..=384_000).contains(&rate) {
        return std::ptr::null_mut();
    }
    let base = AmbientConfig {
        sample_rate: rate,
        seed,
        ..AmbientConfig::default()
    };
    let playlist = Arc::clone(&unsafe { &*playlist }.playlist);
    Sequence::open(playlist, base).map_or(std::ptr::null_mut(), |(sequence, worker)| {
        TAPlayer::new(
            Source::Playlist(Box::new(sequence)),
            fade_frames,
            Some(worker),
        )
    })
}

/// # Safety
/// `playlist` must be null or a live metadata handle with no calls in flight.
#[no_mangle]
pub unsafe extern "C" fn ta_playlist_destroy(playlist: *mut TAPlaylist) {
    if !playlist.is_null() {
        drop(unsafe { Box::from_raw(playlist) });
    }
}

/// # Safety
/// `player` must be live.
#[no_mangle]
pub unsafe extern "C" fn ta_player_sequence_state(player: *const TAPlayer) -> TASequenceState {
    let state = unsafe { &*player }.sequence.load(Ordering::Acquire);
    TASequenceState {
        part: ((state >> STATUS_BITS) as u32) & (PART_LIMIT as u32 - 1),
        status: (state & STATUS_MASK) as u32,
        part_frames: state >> FRAME_SHIFT,
    }
}

/// # Safety
/// `player` must be live. Only one control caller may write commands.
#[no_mangle]
pub unsafe extern "C" fn ta_player_set_running(player: *mut TAPlayer, running: bool) {
    let player = unsafe { &*player };
    let old = player.command.load(Ordering::Relaxed);
    if (old & 1 != 0) != running {
        // A generation makes even a Pause/Play between callbacks restart
        // the ramp (for example after replacing a disconnected route).
        player.command.store(old.wrapping_add(1), Ordering::Release);
    }
}

/// # Safety
/// `player` must be live.
#[no_mangle]
pub unsafe extern "C" fn ta_player_frames(player: *const TAPlayer) -> u64 {
    unsafe { &*player }.frames.load(Ordering::Acquire)
}

/// # Safety
/// `player` must be live.
#[no_mangle]
pub unsafe extern "C" fn ta_player_is_quiet(player: *const TAPlayer) -> bool {
    let player = unsafe { &*player };
    let command = player.command.load(Ordering::Relaxed);
    command & 1 == 0 && player.quiet.load(Ordering::Acquire) == command
}

/// # Safety
/// `player` must be live and exclusively rendered by this call. Both planes
/// must be disjoint, aligned and writable for `capacity` samples.
#[no_mangle]
pub unsafe extern "C" fn ta_player_render(
    player: *mut TAPlayer,
    left: *mut f32,
    right: *mut f32,
    frames: u32,
    capacity: u32,
) -> bool {
    if player.is_null() || left.is_null() || right.is_null() || frames > capacity {
        return false;
    }
    let player = unsafe { &*player };
    let render = unsafe { &mut *player.render.get() };
    let left = unsafe { slice::from_raw_parts_mut(left, frames as usize) };
    let right = unsafe { slice::from_raw_parts_mut(right, frames as usize) };
    let command = player.command.load(Ordering::Acquire);
    render.fill(command, left, right);
    if command & 1 != 0 {
        player
            .frames
            .store(render.source.frames(), Ordering::Release);
        player
            .sequence
            .store(render.source.snapshot(), Ordering::Release);
    } else if render.remaining == 0 {
        player.quiet.store(command, Ordering::Release);
    }
    true
}

/// # Safety
/// `player` must be null or a live player handle. No calls
/// may be in flight or start after entering this function.
#[no_mangle]
pub unsafe extern "C" fn ta_player_destroy(player: *mut TAPlayer) {
    if !player.is_null() {
        drop(unsafe { Box::from_raw(player) });
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod playlist_tests;
