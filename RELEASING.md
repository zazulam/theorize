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
| `APPLE_CERTIFICATE` | the Developer ID Application certificate with its private key, exported from Keychain Access as `.p12`, base64-encoded |
| `APPLE_CERTIFICATE_PASSWORD` | the password you gave the `.p12` |
| `APPLE_SIGNING_IDENTITY` | `Developer ID Application: Your Name (TEAMID)` |
| `APPLE_TEAM_ID` | your 10-character Team ID |
| `APPLE_ID` | your Apple ID email (for notarization) |
| `APPLE_PASSWORD` | an app-specific password for it, from [appleid.apple.com](https://appleid.apple.com) |

Instead of `APPLE_ID`/`APPLE_PASSWORD`, an App Store Connect API key works too:
`APPLE_API_ISSUER`, `APPLE_API_KEY` and `APPLE_API_KEY_P8` (the `.p8` file's contents).

Setting the certificate from a terminal (the value never touches the repository):

```sh
base64 -i ~/Desktop/DeveloperID.p12 | gh secret set APPLE_CERTIFICATE
gh secret set APPLE_CERTIFICATE_PASSWORD   # prompts for the value
gh secret set APPLE_ID
gh secret set APPLE_PASSWORD
```

**Actions → release → Run workflow** does a dry run (build, sign, notarize; the DMG is
kept as an artifact). Pushing a tag (`git tag v0.1.0 && git push origin v0.1.0`) makes the
draft release.

Delete the exported `.p12` and `.p8` files once they're stored as secrets. The repository
ignores those file types and scans for secrets, but they're best not left lying around.

## Checking a build

```sh
codesign --verify --deep --strict --verbose=2 target/release/bundle/macos/Theorize.app
spctl --assess --type execute --verbose=2 target/release/bundle/macos/Theorize.app
xcrun stapler validate target/release/bundle/macos/Theorize.app
```
