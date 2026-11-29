# Traceline Ambient player

An old-school desktop window for playing local Traceline Ambient scores.
The charcoal panel, green display and square controls have no animation or
flicker. This is a player, not an editor.

## Run

The app needs Rust 1.100 or later. The engine still needs only Rust 1.91;
its default dependencies have not changed. GPUI and its platform crates
come from one pinned upstream revision in `Cargo.toml`. They are a large
first build. The workspace's default member remains the engine.

On Debian or Ubuntu, install the native build dependencies first:

```sh
sudo apt install build-essential pkg-config libasound2-dev \
  libfontconfig1-dev libwayland-dev libxkbcommon-dev libxkbcommon-x11-dev
```

Linux also needs a working Vulkan driver and a desktop file chooser portal
(for example, `xdg-desktop-portal` and `xdg-desktop-portal-gtk`). The portal
must be running in the same desktop session. The app reports a failed
picker without changing the loaded score.

From the project root:

```sh
cargo run -p traceline-player
```

1. Choose **Open…** and select a text score, for example
   `crates/ambient/pieces/nebula-7.txt`. Opening never starts playback.
2. Choose **Play** to start at the beginning on the default sound output.
   The engine's built-in sounds need no SoundFont bank.
3. Click or drag the segmented **Volume** control. It starts at 50% and
   changes in 5% steps; the engine smooths changes.
4. Choose **Stop** to fade out. **Play** then starts from the beginning.

Opening a valid replacement fades out the old score and leaves the new
one ready. A cancelled picker, unreadable file or parser error leaves the
old score and any playback intact. Parser errors retain their line
numbers. A device error leaves the score loaded so Play can try again.
File reading, parsing, device startup and the stop fade run on a worker,
not the window thread or the audio callback. The display follows audio
frames, not a window timer. A generated score has no section to show.

Use **Tab** or **Shift+Tab** to move the outlined focus between Open,
Play, Stop and Volume; **Enter** or **Space** activates the focused button.
At Volume, **Left/Down** and **Right/Up** adjust it; **Home/End** choose 0%
and 100%. **Ctrl+O** (or **Cmd+O**) opens a score.

This prototype does not edit, reload on save, play playlists, seek,
export or install itself. macOS, Windows and Linux need separate native
checks before claiming support. A source backend is not a tested port.

## Check

```sh
cargo test -p traceline-player
cargo clippy -p traceline-player --all-targets --no-deps -- -D warnings
```

The unit tests use shipped scores. They pin failed-open preservation,
successful replacement without autoplay, and elapsed-time formatting.
The ignored playback probe requires a usable default output:

```sh
cargo test -p traceline-player real_output_controls -- --ignored --nocapture
```

For a native window check, open Nebula VII, play, cancel the picker, open
an invalid score, adjust volume, resize the window, stop and play again.
Check that errors do not replace the playing score, elapsed time and
section follow the music, and focus and error text remain readable at the
minimum window size. Check the unavailable-output error and retry after
restoring the output. Close the window while playing to check shutdown.

For callback readings during the same journey:

```sh
TRACELINE_PLAYER_DIAGNOSTICS=1 cargo run -p traceline-player
```

Readings on standard error give callback count, callbacks over budget,
device glitch count and worst callback load. Compare an idle window with
resizing and volume changes. These readings do not establish that the
sound is right: listen for interruptions too. An isolated null output can
check timing and controls but proves nothing about physical speakers.
