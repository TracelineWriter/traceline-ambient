use super::*;

const ATTIC: &str = include_str!("../../ambient/pieces/attic.txt");
const FOUNDRY: &str = include_str!("../../ambient/pieces/foundry.txt");
const RATE: u32 = 48_000;
const SEED: u64 = 17;

struct Player(*mut TAPlayer);

impl Player {
    fn new(score: &str, fade: u32) -> Self {
        let player = unsafe { ta_player_create(score.as_ptr(), score.len(), RATE, SEED, fade) };
        assert!(!player.is_null());
        Self(player)
    }

    fn running(&self, running: bool) {
        unsafe { ta_player_set_running(self.0, running) }
    }

    fn frames(&self) -> u64 {
        unsafe { ta_player_frames(self.0) }
    }

    fn quiet(&self) -> bool {
        unsafe { ta_player_is_quiet(self.0) }
    }

    fn render(&mut self, frames: usize) -> [Vec<f32>; 2] {
        let mut left = vec![f32::NAN; frames];
        let mut right = vec![f32::NAN; frames];
        let count = frames.try_into().unwrap();
        assert!(unsafe {
            ta_player_render(self.0, left.as_mut_ptr(), right.as_mut_ptr(), count, count)
        });
        [left, right]
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        unsafe { ta_player_destroy(self.0) }
    }
}

fn direct(score: &str, count: usize) -> Vec<f32> {
    let mut engine = AmbientEngine::with_piece(
        AmbientConfig {
            sample_rate: RATE,
            seed: SEED,
            ..AmbientConfig::default()
        },
        Piece::parse(score).unwrap(),
    );
    let mut output = vec![0.0; count * 2];
    engine.render(&mut output);
    output
}

fn same_samples(output: &[Vec<f32>; 2], expected: &[f32]) {
    for (index, pair) in expected.as_chunks::<2>().0.iter().enumerate() {
        for channel in 0..2 {
            assert_eq!(
                output[channel][index].to_bits(),
                pair[channel].to_bits(),
                "frame {index}, channel {channel}"
            );
        }
    }
}

#[test]
fn bundled_scores_match_direct_rust_in_both_channels() {
    // TRA-45: reuse the existing sound, including the left/right mapping.
    let counts = [1, 64, 511, 256, 257, 2048, 41_999];
    let total: usize = counts.iter().sum();
    for (name, score) in [("Attic", ATTIC), ("Foundry", FOUNDRY)] {
        let expected = direct(score, total);
        assert!(expected
            .as_chunks::<2>()
            .0
            .iter()
            .any(|pair| pair[0] != pair[1]));
        let mut player = Player::new(score, 0);
        player.running(true);
        let mut offset = 0;
        for count in counts {
            same_samples(
                &player.render(count),
                &expected[offset * 2..(offset + count) * 2],
            );
            offset += count;
        }
        assert_eq!(player.frames(), total as u64);
        println!("{name}: {total} frames match bit for bit in L/R at {RATE} Hz, seed {SEED}; blocks {counts:?}");
    }
}

#[test]
fn transport_ramps_freeze_and_resume_the_score() {
    // TRA-45: Pause holds position; a fresh run after Stop starts at zero.
    let fade = RATE / 200;
    let length = fade as usize;
    let play = 4096;
    let mut player = Player::new(ATTIC, fade);
    let silent = [vec![0.0; length], vec![0.0; length]];
    assert_eq!(player.render(length), silent);
    assert_eq!(player.frames(), 0);
    let expected = direct(ATTIC, play + length);
    player.running(true);
    let first = player.render(play);
    for channel in 0..2 {
        for index in 0..length {
            let gain = (index + 1) as f32 / fade as f32;
            assert_eq!(first[channel][index], expected[2 * index + channel] * gain);
        }
    }
    assert_eq!(player.frames(), play as u64);
    player.running(false);
    assert!(!player.quiet());
    let head = player.render(1);
    assert!(!player.quiet());
    let rest = player.render(length - 1);
    assert!(player.quiet());
    for channel in 0..2 {
        let last = expected[2 * (play - 1) + channel];
        assert_ne!(last, 0.0);
        assert_eq!(head[channel][0], last * ((fade - 1) as f32 / fade as f32));
        assert_eq!(rest[channel][length - 2], 0.0);
    }
    assert_eq!(player.render(length), silent);
    assert_eq!(player.frames(), play as u64);
    player.running(true);
    let resumed = player.render(length);
    for channel in 0..2 {
        assert_eq!(
            resumed[channel][length - 1],
            expected[2 * (play + length - 1) + channel]
        );
    }
    assert_eq!(player.frames(), (play + length) as u64);
    drop(player);
    let mut restarted = Player::new(ATTIC, fade);
    assert_eq!(restarted.frames(), 0);
    restarted.running(true);
    assert_eq!(restarted.render(play), first);
    println!("Attic: {fade}-frame ramps, zero score frames consumed while paused, restart matches first {play} frames");
}

#[test]
fn rejects_invalid_rate_and_short_planes() {
    // TRA-45: a source buffer that cannot hold a stereo block is never written.
    assert!(unsafe { ta_player_create(ATTIC.as_ptr(), ATTIC.len(), 0, SEED, 0) }.is_null());
    let player = Player::new(FOUNDRY, 0);
    player.running(true);
    let mut left = [f32::NAN];
    let mut right = [f32::NAN];
    assert!(!unsafe { ta_player_render(player.0, left.as_mut_ptr(), right.as_mut_ptr(), 2, 1) });
    assert!(left[0].is_nan() && right[0].is_nan());
    assert_eq!(player.frames(), 0);
}
