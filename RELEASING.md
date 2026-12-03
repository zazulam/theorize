# Releasing Theorize (macOS)

Releases are signed with a **Developer ID Application** certificate and **notarized** by
Apple, so they open without Gatekeeper warnings.

## Once per machine

1. The tools from [Build from source](README.md#build-from-source) (Xcode command line
   tools, Rust, Node, `just` and the WebAssembly tools), plus the GitHub CLI for the
   secrets and releases:

   ```sh
   brew install gh && gh auth login
   ```

2. The Developer ID Application certificate is in your login keychain
   (`security find-identity -v -p codesigning` lists it).
3. Store notarization credentials in the keychain under the profile `theorize-notary`.
   With an App Store Connect API key (App Store Connect → Users and Access →
   Integrations → Team Keys, Developer access; download its `.p8`):

   ```sh
   xcrun notarytool store-credentials theorize-notary \
     --key AuthKey_<KEYID>.p8 --key-id <KEYID> --issuer <issuer ID>
   ```

   Or with your Apple ID and an app-specific password (made at
   [account.apple.com](https://account.apple.com) → Sign-In and Security →
   App-Specific Passwords; the command asks for it):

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
| `APPLE_API_ISSUER` | the App Store Connect API key's issuer ID (for notarization) |
| `APPLE_API_KEY` | the key's ID |
| `APPLE_API_KEY_P8` | the contents of its `.p8` file |

Instead of the API key, an Apple ID works too: `APPLE_ID` (the email) and
`APPLE_PASSWORD` (an app-specific password from [account.apple.com](https://account.apple.com)).

Setting them from a terminal (the values never touch the repository):

```sh
base64 -i ~/Desktop/DeveloperID.p12 | gh secret set APPLE_CERTIFICATE
gh secret set APPLE_CERTIFICATE_PASSWORD   # prompts for the value
gh secret set APPLE_API_ISSUER
gh secret set APPLE_API_KEY
gh secret set APPLE_API_KEY_P8 < AuthKey_<KEYID>.p8
```

**Actions → release → Run workflow** does a dry run (build, sign, notarize; the DMG is
kept as an artifact). Pushing a tag (`git tag v0.1.0 && git push origin v0.1.0`) makes the
draft release.

Delete the exported `.p12` once it's stored as a secret, and keep the `.p8` somewhere safer than Downloads (a password manager). The repository
ignores those file types and scans for secrets, but they're best not left lying around.

## Checking a build

```sh
codesign --verify --deep --strict --verbose=2 target/release/bundle/macos/Theorize.app
spctl --assess --type execute --verbose=2 target/release/bundle/macos/Theorize.app
xcrun stapler validate target/release/bundle/macos/Theorize.app
```
