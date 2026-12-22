# Signing Releases

The [Release workflow](../.github/workflows/release.yml) can sign the macOS and
Windows builds. Both switches are off by default. Until the settings below exist,
builds stay ad hoc signed on macOS and unsigned on Windows.

When a switch is on, a missing setting, rejected notarization, or failed
signature check stops the run. It never falls back to an unsigned file.

Never put a certificate, password, or key in an issue, a pull request, or a chat.

## 1. Protect the credentials

In **Settings > Environments**, create an environment named `release-signing`:

- add yourself as a required reviewer;
- under **Deployment branches and tags**, allow only `main` and tags matching `v*`.

Add everything below to that environment, not to the repository. Signing jobs
then wait for your approval before they can read anything. Start signed runs from
`main`.

## 2. macOS

Requires Apple Developer Program membership for the company.

1. Create a **Developer ID Application** certificate and export it from Keychain
   Access as a password-protected `.p12` file.
2. In App Store Connect, under **Users and Access > Integrations**, create a team
   API key and download its `.p8` file. It can be downloaded only once.
3. Copy the certificate as text: `openssl base64 -A -in certificate.p12 | pbcopy`.

| Name | Kind | Value |
| --- | --- | --- |
| `APPLE_CERTIFICATE` | Secret | The `.p12` file as base64 text |
| `APPLE_CERTIFICATE_PASSWORD` | Secret | The password chosen at export |
| `APPLE_API_ISSUER` | Secret | Issuer ID shown above the API keys |
| `APPLE_API_KEY` | Secret | Key ID of the API key |
| `APPLE_API_PRIVATE_KEY` | Secret | Full contents of the `.p8` file |
| `APPLE_SIGNING_IDENTITY` | Variable | `Developer ID Application: <company> (<team ID>)` |

The app and the disk image are both notarized and stapled, so the first launch
works offline. Signed builds use the hardened runtime, which notarization
requires, through `src-tauri/tauri.signed.conf.json`.

## 3. Windows

Requires a Microsoft Artifact Signing account with a completed organization
identity check and a **Public Trust** certificate profile.

GitHub signs in to Azure with a short-lived token, so no Azure password is stored:

1. In Microsoft Entra ID, create an app registration.
2. Add a federated credential for GitHub Actions: organization `whyagents`,
   repository `Node`, entity type **Environment**, name `release-signing`.
3. On the certificate profile, give the app registration the **Artifact Signing
   Certificate Profile Signer** role.

| Name | Kind | Value |
| --- | --- | --- |
| `AZURE_CLIENT_ID` | Variable | Application (client) ID |
| `AZURE_TENANT_ID` | Variable | Directory (tenant) ID |
| `AZURE_SUBSCRIPTION_ID` | Variable | Subscription ID |
| `ARTIFACT_SIGNING_ENDPOINT` | Variable | Endpoint for the account's region |
| `ARTIFACT_SIGNING_ACCOUNT` | Variable | Artifact Signing account name |
| `ARTIFACT_SIGNING_PROFILE` | Variable | Certificate profile name |
| `WINDOWS_PUBLISHER` | Variable | Common name on the certificate |

The app, its uninstaller, the setup program, and the MSI are all signed.
SmartScreen can still warn while a new signed app builds reputation.

## 4. Run it

1. Open **Actions > Release > Run workflow** on `main`.
2. Enter the tag and tick the platforms to sign.
3. Leave **Create a draft GitHub release** off for a trial run. The files stay on
   the workflow run.
4. Install both builds on real computers.
5. Run it again with the draft option on, then review and publish the draft.

The tag must include the signing files, so releases up to v0.17.11 cannot be
signed this way.

After the first signed release, update the installation warnings in `README.md`,
`docs/INSTALL.md`, and the why.com download page.
