#!/usr/bin/env bash
# Build Theorize.app, sign it with a Developer ID, notarize and staple it, and wrap it in
# a signed, notarized DMG.
#
#   scripts/macos-release.sh               # sign + notarize (needs a notarytool profile)
#   scripts/macos-release.sh --sign-only   # sign, skip notarization (for a local check)
#
# Needs: a "Developer ID Application" certificate in the login keychain, and (to
# notarize) a notarytool profile, made once with an App Store Connect API key
#   xcrun notarytool store-credentials theorize-notary --key AuthKey_<KEYID>.p8 --key-id <KEYID> --issuer <ISSUER>
# or with an Apple ID (it asks for an app-specific password from account.apple.com)
#   xcrun notarytool store-credentials theorize-notary --apple-id <you@…> --team-id <TEAMID>
# See RELEASING.md.
#
# Env: APPLE_SIGNING_IDENTITY (default: the first Developer ID Application identity),
#      NOTARY_PROFILE (default: theorize-notary).
set -euo pipefail

cd "$(git rev-parse --show-toplevel)"
SIGN_ONLY=0
[[ "${1:-}" == "--sign-only" ]] && SIGN_ONLY=1

IDENTITY="${APPLE_SIGNING_IDENTITY:-$(security find-identity -v -p codesigning \
  | sed -n 's/.*"\(Developer ID Application: [^"]*\)".*/\1/p' | head -1)}"
if [[ -z "$IDENTITY" ]]; then
  echo "No Developer ID Application certificate found in the keychain." >&2
  exit 1
fi
PROFILE="${NOTARY_PROFILE:-theorize-notary}"
VERSION="$(sed -n 's/.*"version": *"\([^"]*\)".*/\1/p' crates/theorize-app/tauri.conf.json | head -1)"
ARCH="$(uname -m)"
OUT="target/release/bundle"
APP="$OUT/macos/Theorize.app"
DMG="$OUT/dmg/Theorize_${VERSION}_${ARCH}.dmg"

echo "==> Building and signing Theorize $VERSION ($ARCH)"
(cd crates/theorize-app && APPLE_SIGNING_IDENTITY="$IDENTITY" cargo tauri build --bundles app)
codesign --verify --deep --strict --verbose=2 "$APP"

notarize() {
  echo "==> Notarizing $(basename "$1")"
  xcrun notarytool submit "$1" --keychain-profile "$PROFILE" --wait
}

if [[ $SIGN_ONLY == 0 ]]; then
  ZIP="$(mktemp -d)/Theorize.zip"
  ditto -c -k --keepParent "$APP" "$ZIP"
  notarize "$ZIP"
  xcrun stapler staple "$APP"
fi

echo "==> Making the DMG"
STAGE="$(mktemp -d)"
ditto "$APP" "$STAGE/Theorize.app"
ln -s /Applications "$STAGE/Applications"
mkdir -p "$(dirname "$DMG")"
rm -f "$DMG"
hdiutil create -volname "Theorize" -srcfolder "$STAGE" -ov -format UDZO "$DMG" >/dev/null
codesign --sign "$IDENTITY" --timestamp "$DMG"

if [[ $SIGN_ONLY == 0 ]]; then
  notarize "$DMG"
  xcrun stapler staple "$DMG"
  echo "==> Gatekeeper"
  spctl --assess --type execute --verbose=2 "$APP"
  spctl --assess --type open --context context:primary-signature --verbose=2 "$DMG"
fi
echo "==> $DMG"
