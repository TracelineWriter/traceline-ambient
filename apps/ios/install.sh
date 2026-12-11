#!/usr/bin/env bash
set -euo pipefail

usage() {
    cat <<'EOF'
Usage: apps/ios/install.sh --device UDID --profile FILE
       apps/ios/install.sh --dry-run

Build the Release player and install it on the specified paired iPhone.
Use its hardware UDID and an existing iOS development provisioning profile.
The profile must cover the app and iPhone and match a local Apple Development
identity. The script does not pair devices or change Apple provisioning.

--dry-run builds the unsigned iPhone app without signing or using a phone.
EOF
}

fail() {
    printf 'install.sh: %s\n' "$1" >&2
    exit 1
}

if [[ $# -eq 1 && $1 == --help ]]; then
    usage
    exit 0
fi

dry_run=false
device=
profile=
if [[ $# -eq 1 && $1 == --dry-run ]]; then
    dry_run=true
else
    while (( $# )); do
        case $1 in
            --device|--profile)
                [[ $# -ge 2 && -n $2 && $2 != --* ]] || fail "$1 needs a value. See --help."
                if [[ $1 == --device ]]; then
                    [[ -z $device ]] || fail 'Specify --device once.'
                    device=$2
                else
                    [[ -z $profile ]] || fail 'Specify --profile once.'
                    profile=$2
                fi
                shift 2
                ;;
            *) fail 'Unexpected argument. See --help.' ;;
        esac
    done
    [[ -n $device && -n $profile ]] || fail 'Provide --device and --profile, or use --dry-run. See --help.'
    [[ -f $profile && -r $profile ]] || fail 'Provide a readable, existing provisioning profile file.'
    [[ $profile == /* ]] || profile="$PWD/$profile"
    command -v python3 >/dev/null || fail 'Install Python 3 to read the provisioning profile.'
    xcrun --find devicectl >/dev/null || fail 'Select an Xcode installation with devicectl.'
fi

app=$(cd -- "$(dirname -- "$0")" && pwd)
root=$(cd -- "$app/../.." && pwd)
output="$root/target/ios-install"
bundle="$output/Build/Products/Release-iphoneos/TracelineAmbient.app"

# Sign outside Xcode so an existing Xcode-managed profile can be used without
# asking Xcode to manage provisioning for this build.
"$app/build.sh"
xcodebuild -project "$app/TracelineAmbient.xcodeproj" -scheme TracelineAmbient \
    -configuration Release -destination 'generic/platform=iOS' \
    -derivedDataPath "$output" build CODE_SIGNING_ALLOWED=NO
[[ -x $bundle/TracelineAmbient ]] || fail 'The Release build did not produce the iPhone app.'
printf '\nBuilt unsigned iPhone app: %s\n' "$bundle"

if $dry_run; then
    printf '%s\n' 'Dry run: skipped profile and keychain access, signing, and device installation.'
    exit 0
fi

# Keep signing artifacts separate from the reusable unsigned build and remove
# them even when signing or installation fails.
work=$(mktemp -d "$output/sign.XXXXXX")
trap 'rm -rf -- "$work"' EXIT
signed="$work/TracelineAmbient.app"
cp -R "$bundle" "$signed"
cp "$profile" "$signed/embedded.mobileprovision"
security cms -D -i "$signed/embedded.mobileprovision" -o "$work/profile.plist" \
    || fail 'Could not decode the existing provisioning profile.'
security find-identity -v -p codesigning > "$work/identities" \
    || fail 'Could not read the local code signing identities.'

identity=$(python3 - "$work" "$bundle/Info.plist" "$device" <<'PY'
import datetime
import hashlib
import pathlib
import plistlib
import re
import sys

work = pathlib.Path(sys.argv[1])
profile = plistlib.loads((work / 'profile.plist').read_bytes())
bundle_id = plistlib.loads(pathlib.Path(sys.argv[2]).read_bytes())['CFBundleIdentifier']
device = sys.argv[3].casefold()
entitlements = profile.get('Entitlements', {})
if ('iOS' not in profile.get('Platform', []) or
        entitlements.get('get-task-allow') is not True):
    sys.exit('install.sh: Use an existing iOS development provisioning profile.')
if profile.get('ExpirationDate', datetime.datetime.min) <= datetime.datetime.utcnow():
    sys.exit('install.sh: The provisioning profile has expired.')
if device not in {udid.casefold() for udid in profile.get('ProvisionedDevices', [])}:
    sys.exit('install.sh: Use the hardware UDID of an iPhone already in the profile.')

allowed_id = entitlements.get('application-identifier', '')
app_id = f"{allowed_id.partition('.')[0]}.{bundle_id}"
if not allowed_id or (allowed_id != app_id and
        not (allowed_id.endswith('.*') and app_id.startswith(allowed_id[:-1]))):
    sys.exit('install.sh: The provisioning profile does not cover this app bundle ID.')
team = entitlements.get('com.apple.developer.team-identifier')
if not team:
    sys.exit('install.sh: The provisioning profile does not name a signing team.')

fingerprints = {hashlib.sha1(cert).hexdigest().upper()
                for cert in profile.get('DeveloperCertificates', [])}
local = re.findall(r'^\s*\d+\)\s+([0-9A-Fa-f]{40})\s+"Apple Development: ',
                   (work / 'identities').read_text(), re.MULTILINE)
identity = next((fingerprint for fingerprint in local if fingerprint.upper() in fingerprints), None)
if not identity:
    sys.exit('install.sh: No valid local Apple Development identity matches the profile.')

# A wildcard profile authorizes a concrete app identifier, not a wildcard
# in the app's signature. The player uses no additional capabilities.
(work / 'entitlements.plist').write_bytes(plistlib.dumps({
    'application-identifier': app_id,
    'com.apple.developer.team-identifier': team,
    'get-task-allow': True,
}))
print(identity)
PY
)

codesign --force --sign "$identity" --entitlements "$work/entitlements.plist" "$signed" \
    || fail 'Signing failed. Check that the matching Apple Development identity is usable.'
codesign --verify --strict "$signed" || fail 'The app signature did not verify; nothing was installed.'
xcrun devicectl device install app --device "$device" "$signed" \
    || fail 'Installation failed. Check that the paired iPhone is connected, unlocked, and in Developer Mode.'
