# Releasing Theorize (macOS)

Releases are signed with a **Developer ID Application** certificate and **notarized** by
Apple, so they open without Gatekeeper warnings.

## Once per machine

1. The Developer ID Application certificate is in your login keychain
   (`security find-identity -v -p codesigning` lists it).
2. Store notarization credentials in the keychain (asks for an app-specific password,
   made at [appleid.apple.com](https://appleid.apple.com) → Sign-In and Security →
   App-Specific Passwords):

   ```sh
   xcrun notarytool store-credentials theorize-notary \
     --apple-id <your Apple ID> --team-id <your Team ID>
   ```

## A local release

```sh
just sign       # build and sign only: a quick check that signing works
just release    # build, sign, notarize and staple the app, then a signed, notarized DMG
```

The DMG lands in `target/release/bundle/dmg/`. `APPLE_SIGNING_IDENTITY` and
`NOTARY_PROFILE` override the defaults (the first Developer ID identity, and
`theorize-notary`).

## Releases from GitHub Actions

Pushing a tag like `v0.1.0` runs `.github/workflows/release.yml`: it builds on macOS,
signs and notarizes, and attaches the DMG to a draft release. It needs these repository
secrets (Settings → Secrets and variables → Actions):

| Secret | What |
|---|---|
| `APPLE_CERTIFICATE` | the Developer ID Application certificate exported from Keychain Access as `.p12`, base64-encoded: `base64 -i cert.p12 \| pbcopy` |
| `APPLE_CERTIFICATE_PASSWORD` | the password you gave the `.p12` |
| `APPLE_SIGNING_IDENTITY` | `Developer ID Application: Your Name (TEAMID)` |
| `APPLE_API_ISSUER` | App Store Connect → Users and Access → Integrations → Team Keys: the issuer ID |
| `APPLE_API_KEY` | the key ID of an API key with the Developer role |
| `APPLE_API_KEY_P8` | the contents of that key's `.p8` file |

Delete the exported `.p12` and `.p8` files once they're stored as secrets. The repository
ignores those file types and scans for secrets, but they're best not left lying around.

## Checking a build

```sh
codesign --verify --deep --strict --verbose=2 target/release/bundle/macos/Theorize.app
spctl --assess --type execute --verbose=2 target/release/bundle/macos/Theorize.app
xcrun stapler validate target/release/bundle/macos/Theorize.app
```
