# Stable release signing

Configure GitHub Actions under Settings → Secrets and variables → Actions.
Restrict creation and updates of v* tags to trusted maintainers before enabling
signing. Set the repository variable `SIGN_RELEASES` to `true` only after
configuring both providers. A signed release fails if either provider fails.
With this variable unset, Windows packages remain unsigned and macOS packages
use ad hoc signing without notarization. Branch builds, pull requests and
native-* previews keep their development packaging.

## Windows

Create a Public Trust profile in [Microsoft Artifact Signing](https://github.com/Azure/artifact-signing-action).
Grant the application the Artifact Signing Certificate Profile Signer role
on that profile. Set the following repository values.

| Kind | Names |
| --- | --- |
| Variables | `AZURE_TENANT_ID`, `AZURE_CLIENT_ID`, `SIGNING_ENDPOINT` (regional URL), `SIGNING_ACCOUNT`, `SIGNING_PROFILE` |
| Secret | `AZURE_CLIENT_SECRET` (application secret value) |

CI signs the executable before NSIS packages it, then signs the installer.
It checks both Authenticode signatures and timestamps during installation.
The NSIS uninstaller is outside this signing step.

## macOS

Export one Developer ID Application certificate and its private key as a
password-protected PKCS#12 file. Use an Apple account authorized to notarize
for the same team. See [Apple notarization](https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution).

| Kind | Names |
| --- | --- |
| Variable | `APPLE_TEAM_ID` |
| Secrets | `MAC_P12_BASE64` (base64 of the exported file), `MAC_P12_PASSWORD`, `APPLE_ID` (email), `APPLE_PASSWORD` (app-specific password) |

Each Mac runner signs the app and DMG, submits the DMG to Apple, staples the
ticket and checks Gatekeeper before running the launch test. Only the final
packages enter SHA256SUMS. Verify the published version before changing the
download page's signing notices.
