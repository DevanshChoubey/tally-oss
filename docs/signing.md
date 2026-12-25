# Signing the installers

Releases so far ship an unsigned Windows installer and a macOS app signed only ad hoc, so both
systems warn on first run. This page says how the owner gets a free Windows code-signing certificate
through the SignPath Foundation, what the release workflow already does once the secrets exist, and
what Apple asks for a macOS app that opens without the warning.

# Windows

Sources: the SignPath Foundation terms (<https://signpath.org/terms>, read 2026-11-27) and the
`signpath/github-action-submit-signing-request` action (`action.yml` at tag v3.2, commit
`a2c5b60d9c75f073142b653c354b632eedce097b`, read 2026-11-27).

**Checked again on 2026-12-25, only in part.** signpath.org, signpath.io, about.signpath.io and
docs.signpath.io could not be opened (the network used for the check refuses them), so nothing below
that rests on the Foundation's terms, its application form or SignPath's own screens was compared
with a current page. Those parts are marked **not checked 2026-12-25**: read the live pages before
applying. What could be read is the action's own `action.yml` on GitHub, at tags v3.0 to v3.3
(<https://github.com/SignPath/github-action-submit-signing-request>, read 2026-12-25):

- The input names the workflow uses are all still there, and v3.3 has the same `action.yml` as v3.2.
- The action's default `connector-url` is
  `https://pipelineconnector.connectors.signpath.io/GitHubActions/GitHubCom`. `release.yml` sets
  another one, `https://githubactions.connectors.signpath.io`. Whether that address still answers was
  not checked. Before the first signed release, take the address SignPath's documentation gives, or
  remove the line so the action's default is used.
- `wait-for-completion-timeout-in-seconds` is 600 unless set, and `release.yml` does not set it. A
  request that no one approves within ten minutes therefore fails the `windows` job.

## What the workflow does now

`.github/workflows/release.yml`, job `windows`:

1. Builds and packages as before (`packaging/windows/package.ps1`).
2. When both `SIGNPATH_API_TOKEN` and `SIGNPATH_ORGANIZATION_ID` are set as repository secrets,
   it uploads the unsigned installer as the artifact `windows-installer-unsigned`, submits it to
   SignPath (project slug `ledgerly`, signing policy `release-signing`), waits for the signed
   file, checks its Authenticode signature with `Get-AuthenticodeSignature` (anything but `Valid`
   stops the release) and replaces the installer with it.
3. When either secret is missing (forks, and today), those three steps are skipped and the
   installer ships unsigned, exactly as in 1.0.0.

The `publish` job copies only the `linux`, `windows`, `windows-installer` and `macos` artifacts
into the release, so the unsigned copy sent to SignPath can never be released. `SHA256SUMS.txt`,
the build provenance attestation and the winget and Chocolatey manifests are all made from the
released (signed, when signing ran) installer.

Only the installer is signed. The `.exe` files inside the zip stay unsigned; signing them too is a
second artifact configuration in SignPath and is not set up.

## Applying to the SignPath Foundation (not checked 2026-12-25)

The Foundation signs open-source projects for free. Its terms ask for, in short:

- **An OSI-approved licence for every component, and no commercial dual licensing.** Ledgerly is
  AGPL-3.0-or-later, with some format crates under MIT OR Apache-2.0 (`LICENSING.md`). Both are
  OSI-approved. Before applying, confirm with the Foundation that the Developer Certificate of
  Origin or CLA choice (spec section 13) is not "commercial dual licensing".
- **No malware or potentially unwanted programs, and no hacking tools.**
- **An active, released project, with its functions described on the download page.** This is the
  GitHub releases page and README.
- **Automated, verifiable builds from this repository.** The release workflow builds from the tag
  on GitHub-hosted runners. Build scripts and CI configuration count as source and need review.
- **Manual approval of every signing request** by an approver.
- **Product name and version set in the signed binary.** Inno Setup writes them from `AppName`
  and `AppVersion` (`packaging/windows/ledgerly.iss`).
- **Team roles named publicly (authors, reviewers, approvers), with multi-factor authentication**
  on SignPath and on GitHub for every member.
- **A "Code signing policy" section, linked from the home page and the download page.** It holds
  the attribution line the terms give, the team roles with links to the members, and a privacy
  statement.
- **A privacy statement.** Ledgerly sends nothing over the network unless the user asks. The opt-in
  update check (off by default) contacts `api.github.com` and GitHub's release download hosts. The
  AI features are not in this release. Say exactly that.
- **A warning before system changes, and uninstall instructions.** The Inno Setup installer has an
  uninstaller listed in Windows' installed apps.
- **The certificate is issued to "SignPath Foundation".** Windows will show that name as the
  publisher, not the project.

### Steps

Steps 1, 3 and 4 rest on SignPath pages that were not checked on 2026-12-25.

1. Add a `Code signing policy` section to `README.md` and to `RELEASE-NOTES.md` (the release
   page), with the attribution line copied word for word from <https://signpath.org/terms>, the
   team roles and the privacy statement above.
2. Turn on two-factor authentication for every maintainer on GitHub.
3. Apply through the form at <https://signpath.org/apply>, naming the repository
   `DevanshChoubey/tally-oss` and the artifact (the Inno Setup installer
   `ledgerly-<version>-windows-x86_64-setup.exe`).
4. Once accepted, in SignPath:
   - create the project with slug `ledgerly`;
   - create the signing policy `release-signing`, with manual approval;
   - add the GitHub connector as a trusted build system for the project;
   - make the artifact configuration a single PE file (the installer). The action uploads the
     artifact as a zip, which SignPath unpacks.
5. In GitHub, under Settings > Secrets and variables > Actions, add:
   - `SIGNPATH_API_TOKEN`: an API token of a SignPath CI user that may submit to the project;
   - `SIGNPATH_ORGANIZATION_ID`: the organisation id shown in SignPath.
6. Push a release tag. The `windows` job waits for an approver to approve the request in SignPath,
   then continues. It waits 600 seconds (see above), so have the approver ready, or first set
   `wait-for-completion-timeout-in-seconds` in `release.yml`.

If the project or policy slugs differ from `ledgerly` and `release-signing`, change them in
`release.yml`.

# macOS

`packaging/macos/package.sh` signs `Ledgerly.app` ad hoc and puts it in a `.dmg`. There is no Apple
certificate, no hardened runtime and no notarization, and the workflow has no step for them. The
facts below were read on Apple's public pages on 2026-12-25; nothing was applied for or signed in to.

## What users see now

An app that is not notarized is stopped by Gatekeeper the first time it is opened. Since macOS 15
(Sequoia), Control-click no longer gets past that: the user goes to **System Settings > Privacy &
Security**, reviews the message and allows the app there
(<https://developer.apple.com/news/?id=saqachfa>). An ad hoc signature cannot be notarized: the
notary service asks for a Developer ID certificate and names ad hoc as one not to use.

## What Apple asks for

- **Membership of the Apple Developer Program: 99 USD a year**, or the local price shown while
  enrolling. An individual needs an Apple Account with two-factor authentication, must be of legal
  age, and enrols under their legal name, not a project or company name. An organisation must be a
  legal entity (no trade names or branches) with a D-U-N-S Number, a working website on its own
  domain, an e-mail address on that domain, and a person with authority to bind it
  (<https://developer.apple.com/programs/enroll/>,
  <https://developer.apple.com/help/account/membership/program-enrollment/>).
- **No free route for a single maintainer.** The fee waiver is for nonprofit organisations,
  accredited educational institutions and government entities, never an individual, a sole proprietor
  or a single-person business
  (<https://developer.apple.com/help/account/membership/fee-waivers/>).
- **A "Developer ID Application" certificate** for the app. A "Developer ID Installer" certificate is
  only for a `.pkg`, which Ledgerly does not ship. An app signed while the certificate was valid
  still installs after it expires, and after the membership ends; new builds need a valid one, and a
  revoked certificate stops the app
  (<https://developer.apple.com/help/account/certificates/create-developer-id-certificates/>).
- **Notarization.** Software built after 1 June 2019 and distributed with a Developer ID must be
  notarized from macOS 10.15 on. Every executable must be signed with the Developer ID, with the
  hardened runtime on and a secure timestamp, and without the `com.apple.security.get-task-allow`
  entitlement. `altool` has not been accepted since 1 November 2023; `notarytool` (Xcode 13 or later)
  is the command-line tool
  (<https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution>).
- **Hardened runtime.** Most apps run unchanged under it. It forbids some things, such as
  just-in-time compilation, unless an entitlement allows them
  (<https://developer.apple.com/documentation/security/hardened-runtime>). Ledgerly has not been run
  under it.
- **Stapling.** A `.dmg` and an app bundle can carry the ticket, so Gatekeeper finds it with no
  network; a bare executable and a `.zip` cannot
  (<https://developer.apple.com/documentation/security/customizing-the-notarization-workflow>).

## Steps, once the owner has a membership

Not built and not tried. In `package.sh`, in place of the ad hoc signing, sign the two executables
first and the bundle last, then sign, notarize and staple the disk image:

```bash
id="Developer ID Application: <name> (<team id>)"
codesign --force --options runtime --timestamp --sign "$id" "$app/Contents/MacOS/ledgerly"
codesign --force --options runtime --timestamp --sign "$id" "$app/Contents/MacOS/ledgerly-app"
codesign --force --options runtime --timestamp --sign "$id" "$app"
# ... hdiutil create, as now ...
codesign --force --timestamp --sign "$id" "$out/$name.dmg"
xcrun notarytool submit "$out/$name.dmg" --keychain-profile "<profile>" --wait
xcrun stapler staple "$out/$name.dmg"
```

`<profile>` is a keychain item made with `xcrun notarytool store-credentials` from the Apple Account,
the team id and an app-specific password. Read the notary log even when the answer is Accepted. The
build runner needs the certificate, its private key and those credentials as repository secrets.
The `codesign` options are from its manual page as remembered, not from a page read for this check;
the `notarytool` and `stapler` lines follow Apple's workflow page above.

# Package manager manifests

The templates are in `packaging/winget/` (manifest 1.6.0, three files) and
`packaging/chocolatey/`. The `publish` job runs `scripts/fill-package-manifests.sh`, which reads the
installer's line in `SHA256SUMS.txt` and fills in the version and hash. The filled files are
uploaded as the workflow artifact `package-manifests`. No hash is ever typed by hand, and the
script fails rather than write a manifest without one.

To submit them:

- **winget:** open a pull request to `microsoft/winget-pkgs` that adds the three filled files under
  `manifests/l/Ledgerly/Ledgerly/<version>/`. Check them first with
  `winget validate --manifest <folder>`.
- **Chocolatey:** run `choco pack` in the filled `chocolatey` folder, then
  `choco push ledgerly.<version>.nupkg --source https://push.chocolatey.org/` with the owner's API
  key. The first version goes through community moderation.

Until the installer is signed, both stores accept it, but users still see the SmartScreen warning.
