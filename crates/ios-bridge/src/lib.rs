//! The player owns the score from prepare to destroy. The render caller alone
//! can touch the DSP state; the control thread sees only atomic snapshots.

use std::{
    cell::UnsafeCell,
    slice,
    sync::atomic::{AtomicU64, Ordering},
};
use traceline_ambient::{AmbientConfig, AmbientEngine, Piece};

const CHUNK: usize = 256;

pub struct TAPlayer {
    render: UnsafeCell<Render>,
    command: AtomicU64,
    quiet: AtomicU64,
    frames: AtomicU64,
}

struct Render {
    engine: AmbientEngine,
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
            self.engine.render(scratch);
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
    }
}

/// # Safety
/// `score` must address `length` readable bytes until this call returns.
#[no_mangle]
pub unsafe extern "C" fn ta_player_create(
    score: *const u8,
    length: usize,
    rate: u32,
    seed: u64,
    fade_frames: u32,
) -> *mut TAPlayer {
    if score.is_null() || length > isize::MAX as usize || !(8_000..=384_000).contains(&rate) {
        return std::ptr::null_mut();
    }
    let Ok(text) = std::str::from_utf8(unsafe { slice::from_raw_parts(score, length) }) else {
        return std::ptr::null_mut();
    };
    let Ok(piece) = Piece::parse(text) else {
        return std::ptr::null_mut();
    };
    let config = AmbientConfig {
        sample_rate: rate,
        seed,
        ..AmbientConfig::default()
    };
    Box::into_raw(Box::new(TAPlayer {
        render: UnsafeCell::new(Render {
            engine: AmbientEngine::with_piece(config, piece),
            scratch: [0.0; CHUNK * 2],
            command: 0,
            fade: fade_frames,
            remaining: 0,
            last: [0.0; 2],
        }),
        command: AtomicU64::new(0),
        quiet: AtomicU64::new(0),
        frames: AtomicU64::new(0),
    }))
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
/// `player` must be live. Called by the control thread.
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
            .store(render.engine.frames_rendered(), Ordering::Release);
    } else if render.remaining == 0 {
        player.quiet.store(command, Ordering::Release);
    }
    true
}

/// # Safety
/// `player` must be null or a live handle from `ta_player_create`. No calls
/// may be in flight or start after entering this function.
#[no_mangle]
pub unsafe extern "C" fn ta_player_destroy(player: *mut TAPlayer) {
    if !player.is_null() {
        drop(unsafe { Box::from_raw(player) });
    }
}

#[cfg(test)]
mod tests;
