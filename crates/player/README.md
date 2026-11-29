# Traceline Ambient player

An old-school desktop window for playing local Traceline Ambient scores.
The charcoal panel, green display and square controls have no animation or
flicker. This is a player, not an editor.

## Install on macOS

From the project root, run:

```sh
crates/player/install-macos.sh
```

This builds a release application and installs it as
`~/Applications/Traceline Ambient.app`. Open it in Finder, or from any
folder with:

```sh
open "$HOME/Applications/Traceline Ambient.app"
```

The app embeds its sounds and needs neither the source folder nor Rust
once installed. Scores remain separate: keep the scores you want to open,
including their album files where applicable. No SoundFont bank is needed.

The command requires Xcode and an installed Rust 1.100.0 through rustup.
It does not install or update either. To use another installed Rust 1.100
or later, prefix it with `RUSTUP_TOOLCHAIN=stable` (or a toolchain name).
It compiles shaders at launch, so Xcode's optional Metal Toolchain
component is not required. The first release build can take several
minutes. Build output stays in `target/player-install/`.

Run the command again to rebuild and replace this app; quit it first.
An unsuccessful build leaves the installed app untouched. The command
refuses to replace an unrelated application or a symbolic link at that
name. It uses no sudo, adds no dependencies and installs nothing
system-wide. To uninstall, move this app to the Trash. This is a local
build, not a signed and notarized distribution for other Macs.

## Run from source

The app needs Rust 1.100 or later. The engine still needs only Rust 1.91;
its default dependencies have not changed. GPUI and its platform crates
come from one pinned upstream revision in `Cargo.toml`. They are a large
first build. The workspace's default member remains the engine.

The workspace selects the installed `stable` toolchain. If that is older
than Rust 1.100, install a current toolchain or select an already installed
one explicitly, for example `cargo +1.100.0 run -p traceline-player`.

On macOS, install Xcode and its Metal Toolchain component for the default
build. If shader compilation reports that the component is missing, it
can be installed with `xcodebuild -downloadComponent MetalToolchain`.
Alternatively, compile the shaders at launch without that component:

```sh
cargo +1.100.0 run -p traceline-player --locked \
  --features gpui_platform/runtime_shaders
```

Use an installed Rust 1.100 or later in place of `+1.100.0`. The native
Mac prototype check used this runtime-shader debug build. The installer
also builds with runtime shaders; its release bundle has been launched
outside the source folder on macOS. The default precompiled-shader build
has not been checked there.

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

Keep the system output low before pressing Play. The existing audio
player starts its stream at full gain, then applies the window's volume
with a short glide. A score with an immediate attack can therefore begin
above the displayed volume, even at 0%. The window's Volume control is
not a startup mute.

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
or export. The macOS install command above packages the player separately.
Running the unbundled app on macOS can leave
`traceline-player.plist` in `~/Library/Preferences`; the app does not save
scores there. The system title bar follows the Mac's appearance, so it
can stay light above the charcoal panel.

Native Linux and macOS prototype journeys have been checked. The Mac
check opened Nebula VII without autoplay, played, stopped, restarted,
changed volume by click, key and drag, kept playing after an invalid
file, and closed cleanly. Events were posted inside the app; selecting a
file by hand in the system dialog and its appearance were not checked.
Mac resizing, output-error recovery and physical listening remain
unchecked. Windows is unverified. A source backend is not a tested port.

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
