# iPhone player prototype

The iOS 17 and later prototype plays the shipped scores from
`crates/ambient/pieces/` with the same Rust engine as the desktop player.
It opens stopped on Attic. Tap a bundled score to play it. Switching
scores fades out the old score before starting the new one at zero on
an output route that is still usable. If you tap again during the fade,
the latest score wins. Tapping the selected score starts it from zero
when stopped, resumes it when paused, and leaves it alone when playing.
Play still starts or resumes the selected score; Pause holds the position
and Stop clears it.

The parts of Blazing Rides, Nebula and Solstice play separately, not as
continuous playlists. Shared notation files are bundled beside the scores
that use them, but are not listed as scores. Sketches are not bundled.

The toolbar's Sample credits button shows the sources and licences for
the built-in sounds. There is no Files import, playlist, network account,
or external sound bank. Scores asking for sampled instruments use the
engine's built-in stand-ins, not the sound of the published recordings.

## Build on an Apple silicon Mac

Install Xcode with an iOS Simulator runtime, the repository's Rust toolchain,
and XcodeGen. From the repository root:

```sh
rustup target add aarch64-apple-ios aarch64-apple-ios-sim
apps/ios/build.sh
open apps/ios/TracelineAmbient.xcodeproj
```

The script makes an XCFramework with separate arm64 iPhone and Simulator
static libraries, the C header and a Clang module map. It generates the
project and credit text from tracked sources. When a score ships, add its
filename stem and title to the picker in `Player/Score.swift`. XcodeGen
adds the `.txt` and `.tlambient` files from the shipped pieces directory to
the bundle. Both layers target iOS 17.0.
Open the `TracelineAmbient` scheme on an iPhone Simulator. The project is
unsigned and does not change an Apple account. To link device code without
installing it, run:

```sh
xcodebuild -project apps/ios/TracelineAmbient.xcodeproj \
  -scheme TracelineAmbient -destination 'generic/platform=iOS' \
  -configuration Release -derivedDataPath target/ios-device \
  build CODE_SIGNING_ALLOWED=NO
```

Check that the linked bundle reports the release version, not a generator
or build-setting default:

```sh
bundle=target/ios-device/Build/Products/Release-iphoneos/TracelineAmbient.app
version=$(plutil -extract CFBundleShortVersionString raw "$bundle/Info.plist")
printf 'iPhone bundle version: %s\n' "$version"
test "$version" = 0.1.0
```

## Install on a paired iPhone

On the Mac that already has the signing assets and the paired iPhone, run
from the repository root:

```sh
apps/ios/install.sh --device '<iPhone hardware UDID>' \
  --profile '/path/to/existing-profile.mobileprovision'
```

Use the iPhone's hardware identifier from Xcode's Devices and Simulators
window, not its name. Connect and unlock the iPhone with Developer Mode
already enabled. Along with the build tools above, installation needs
Python 3 and Xcode's `devicectl`.

The profile must be an unexpired iOS development profile for
`org.traceline.ambient.prototype` (or a wildcard covering it) and already
include the iPhone. The installer uses a valid local Apple Development
identity whose certificate is in that profile. It builds Release, locally
signs and verifies a temporary copy, then installs only on the specified
phone. It does not launch the app, pair the phone, register it, create or
fetch a profile, or change the Apple account.

To verify that the device build works without a profile, keychain access,
or a connected phone, run:

```sh
apps/ios/install.sh --dry-run
```

This builds but does not sign or install. The unsigned app is left at
`target/ios-install/Build/Products/Release-iphoneos/TracelineAmbient.app`.

## App icon

`artwork/long-loop.svg` is the editable source for both appearances. Change
its root class from `light` to `dark` to preview the dark artwork on
transparency. Leave the 1024-unit canvas square: iOS supplies the corner
mask and the dark background.

To regenerate the two PNGs on macOS, use `rsvg-convert` from librsvg and
`sips` to attach the system sRGB profile. Run from the repository root:

```sh
art=apps/ios/artwork/long-loop.svg
icons=apps/ios/Player/Assets.xcassets/AppIcon.appiconset
profile='/System/Library/ColorSync/Profiles/sRGB Profile.icc'
rsvg-convert "$art" -o "$icons/LongLoop.png"
sed 's/class="light"/class="dark"/' "$art" | \
  rsvg-convert -o "$icons/LongLoop-dark.png"
sips --embedProfile "$profile" "$icons/LongLoop.png" "$icons/LongLoop-dark.png"
sips -g pixelWidth -g pixelHeight -g hasAlpha -g profile "$icons"/*.png
```

Both files must be 1024 × 1024 in sRGB. Any is opaque and is also the
fallback on iOS 17; Dark keeps its alpha channel. iOS generates Tinted
and Clear from the supplied artwork. Run `apps/ios/build.sh` to regenerate
the project; Xcode compiles `AppIcon` from the asset catalog.

## Audio boundary

The source node always requests two non-interleaved Float32 planes at 48 kHz.
The main mixer adapts them to the output route. The Objective-C block enters
an atomic gate and calls Rust with the caller's planes. Rust uses fixed-size
scratch space to split the engine's interleaved samples. The callback has
exclusive access to the active engine. Only command and position snapshots
cross threads. The control thread closes callback entry and drains the one
in-flight call before a graph can hand the engine back or destroy it.

Swift owns score loading, engine preparation, `.playback` session activation,
Now Playing, and remote Play and Pause. On Pause, Stop, or a score switch,
it lets the short fade drain through the source’s downstream path before closing the graph.
A Play request during that drain waits, then keeps the session if its route
can still be used.
After an interruption, automatic playback needs system permission and an
output that has not lost its external route. A removed output pauses playback;
a media-services reset discards the graph and waits for Play. Rust's
`playback` and `soundfont` features are not enabled.

## Checks and limits

- `cargo test -p traceline-ambient-ios -- --nocapture` compares every
  shipped score with direct Rust output at the same seed and sample rate.
  It checks both channels across changing block sizes and tests the short
  transport ramps.
- To run the transport, album-part and credits journeys, use Product > Test
  on an arm64 iPhone Simulator, or run the command below. The Debug test
  build observes real mixer PCM after a score tap or Play, and correlates
  quiet PCM with each source fade. The probe is not in the Release build.

  ```sh
  xcodebuild -project apps/ios/TracelineAmbient.xcodeproj \
    -scheme TracelineAmbient \
    -destination 'platform=iOS Simulator,id=<simulator-udid>' \
    -derivedDataPath target/ios-simulator -parallel-testing-enabled NO test
  ```

- A Simulator run and unsigned device link do not establish device readiness.
  A signed iPhone run must check offline playback, 30 minutes screen-locked,
  Lock Screen controls, interruption and route recovery, render timing and
  missed callbacks, and what the pieces sound like. A 256-frame block at
  48 kHz has a 5.3 ms render budget, not 5.3 ms of output latency. Measure
  the thinned download and install sizes only when an export is available.
