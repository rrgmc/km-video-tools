# Releasing

A release is a tag, a GitHub release, and one setup program per platform attached to it. Pushing the
tag builds the Windows installer and the signed, notarized macOS package, each on a runner of its
own platform, and attaches both to a draft release. See `The tag builds both setup programs, and
notarizes the macOS one` in `docs/decisions.md`.

`.github/workflows/ci.yml` runs on pushes and pull requests to `master` and publishes nothing.
`.github/workflows/release.yml` runs on a `v*` tag, and on a manual button that stops at a workflow
artifact. That button is the dry run, and GitHub offers it for workflows on the default branch
alone, so the release job is proved from `master` rather than from the branch that adds it.
`.github/workflows/update-manifest.yml` runs when the draft is published, and attaches `update.json`;
its manual button writes it again for a tag that is already published.

## The version is authored in one place

`[workspace.package] version` in `Cargo.toml`, and nothing else in the tree states it. The three
crates inherit it, clap turns it into `--version` for both programs, `winresource` writes it into
the Windows VERSIONINFO, and every script under `tools/dist` reads it back **out of the built
executable** rather than out of the manifest.

That last rule is what a release depends on: `dist_version()` in `tools/dist/common.sh` asks the
binary, so a folder name cannot disagree with the program inside it. `dist_staged_dir()` picks the
folder by the manifest and the binary inside still says what it is. The tag build asks the same
question of the tag: `vX.Y.Z` has to equal what the executable answers, or the job attaches nothing.

## Each platform builds its own half

Inno Setup is a Windows program and `pkgbuild` is a macOS one. Neither cross-builds, so the release
workflow builds each on a runner of that platform, and attaches the pair once both have succeeded.
**A tag is not a finished release.** The notes are written by hand to describe both, which is why
the tag leaves a draft.

The macOS job signs and notarizes with repository secrets, under the names every macOS release of
the owner's repositories reads:

| Secret | Holds |
|---|---|
| `MACOS_CERTIFICATE_P12` | a `.p12` with the Developer ID Application and the Developer ID Installer certificates, each with its private key, base64-encoded |
| `MACOS_CERTIFICATES_P12_B64` | optional: a second `.p12`, for an Installer identity exported apart, opened with the same password |
| `MACOS_CERTIFICATE_PASSWORD` | the password the `.p12` was exported with |
| `NOTARY_API_KEY` | an App Store Connect API key: the `.p8` file's text, or the file in base64 |
| `NOTARY_API_KEY_ID` | that key's id |
| `NOTARY_API_ISSUER` | the issuer id shown beside it in App Store Connect |

```sh
base64 -i <the .p12> | gh secret set MACOS_CERTIFICATE_P12
gh secret set MACOS_CERTIFICATE_PASSWORD
gh secret set NOTARY_API_KEY < <the .p8>
gh secret set NOTARY_API_KEY_ID
gh secret set NOTARY_API_ISSUER
```

A run without them fails at the macOS job's keychain step, naming the ones that are missing; a
`.p12` without both identities fails there too, naming the kind that is absent.

## Cutting it

### 1. Bump the version, and write the changelog entry

One line in `Cargo.toml`, then any cargo command to update `Cargo.lock`. Commit as
`chore(release): X.Y.Z, <the phrase that names the release>`, with a body saying what moved and why
the minor rather than the patch.

The commit goes on a branch of its own and reaches `master` through a pull request, like every other
change. See `Nothing reaches master except through a pull request` in `docs/decisions.md`.

**`CHANGELOG.md` gains its entry in that same commit**, which is the one arrangement where the
number and the entry cannot disagree. It is assembled from the fragments in `changelog.d/`, which
the commit deletes, and `changelog.d/README.md` has their shape. It carries the date, the sections
`Keep a Changelog` names, and a link to the release, and that link is dead until the draft is
published. Keep it to what a
reader deciding whether to upgrade needs; the install steps and the checksums belong to the notes.

### 2. Prove the tree

```sh
task check          # toolchain pin, fmt, clippy -D warnings, tests
```

CI runs every platform on `master` and again on the tag, so a red run there stops the release before
either installer is built. The test counts differ between platforms: two tests live in
`crates/km-video-downloader/src/alert/macos.rs` and run on macOS alone.

### 3. Merge, then tag

Open a pull request for the release branch and merge it once `CI result` passes. Then tag the merge
commit on `master` with an annotated tag whose message is the bare version:

```sh
gh pr create --fill
gh pr merge --merge --delete-branch   # once CI passes
git switch master && git pull --ff-only origin master
git tag -a vX.Y.Z -m "X.Y.Z"
git push origin vX.Y.Z
```

The tag is pushed on its own because `master` accepts no push. The rule covers the branch only, so a
tag still goes straight to the remote.

### 4. Watch the tag build

```sh
gh run watch $(gh run list --workflow release --limit 1 --json databaseId -q '.[0].databaseId')
```

The Windows job stages both programs, compiles the installer, installs and uninstalls it. The macOS
job stages and signs both programs, builds and signs the package, has Apple notarize it, staples the
ticket and checks the result with `pkgutil`, `stapler` and `spctl`. Each checks the tag against
what its executable answers. The `release` job then leaves a draft release with
`km-video-tools-setup-X.Y.Z-x86_64.exe` and `km-video-tools-setup-X.Y.Z-aarch64.pkg` attached.

**The run summary is where the notes come from**: it carries each file's SHA-256, its size and the
commit it was built from, which is what **Checksums** in the notes asks for.

**A failure on either platform attaches nothing.** Fix what stopped it — an expired certificate, a
secret not set, Apple's notary service unreachable — and press *Re-run failed jobs*; the jobs that
passed are kept, and `release` runs once both have.

### 5. Check the draft

```sh
gh release view vX.Y.Z --json assets -q '.assets[].name'   # the .exe and the .pkg
```

Confirm the version in both names is the tag's. Each job already refused a binary that disagreed
with the tag, so a wrong number here means a wrong tag.

### 6. Write the notes, and publish the draft

```sh
gh release edit vX.Y.Z   --title "vX.Y.Z — <the same phrase>"   --notes-file <notes describing both platforms>   --draft=false
```

Publishing starts `update-manifest`, which attaches `update.json` listing both installers. A release
published with one gets a manifest with one, and `gh workflow run update-manifest -f tag=vX.Y.Z`
writes it again once the other is there.

## The macOS package is signed, notarized and stapled

**`task dist:setup:notarized`, and nothing else is handed to anybody.** `task dist:setup` produces
`...-unsigned.pkg`, which is the right default for a build you are testing and the wrong file to
publish: a downloaded copy of it is refused by Gatekeeper, and telling people to right-click *Open*
is a workaround for a problem that has a fix.

What the task does, in `tools/platform/macos/installer.sh`:

- resolves both certificates out of the keychain — a Developer ID **Application** for code, a
  Developer ID **Installer** for the package, because `productbuild` refuses the other one — and
  checks the notary profile against Apple **before staging**, so a wrong value costs a second;
- **signs as it stages.** `dist_codesign()` in `tools/dist/common.sh` applies `--options runtime` at
  every call, because sealing a bundle does not add the hardened runtime to code already signed
  inside it, and `codesign --verify --deep --strict` does not notice when it is missing;
- signs the package, submits it with `notarytool submit --wait`, and **staples** the returned ticket
  into the file, without which a first open on a machine that cannot reach Apple is refused exactly
  as an unsigned package would be;
- proves all of it before calling the build done: every shipped executable carries the team
  identifier, and the finished package passes `pkgutil --check-signature`, `stapler validate` and
  `spctl -a -t install`.

Three traps, each of which is refused or asserted by the script rather than left to be remembered:

- **`--notarize` cannot be combined with `--no-build`.** Code is signed as it is staged, so skipping
  the staging would leave an ad-hoc payload inside a signed wrapper.
- **The identity has to be exported**, because the payload is signed by `tools/dist/cmd.sh` in a
  child process. The round trip's *every shipped executable carries …* line is what reads that
  child's work back.
- **A signed `productbuild` may raise a keychain dialog** the build then waits on indefinitely, with
  no output after `== building the package`. Answer it with *Always Allow*. A build blocked on an
  invisible dialog looks exactly like one that has hung.

### On the runner

`tools/platform/macos/ci-keychain.sh` gives the macOS job what a Mac already has. It decodes the
`.p12` into a keychain made for the job, sets the key partition list so `codesign` and `productbuild`
use the keys without the dialog above, puts the keychain on the search list where `security
find-identity` finds each identity alone, and stores the notary profile in it. `KM_NOTARY_KEYCHAIN`
and `KM_NOTARY_PROFILE` tell the script where that profile is. The keychain is deleted when the job
ends, failed or not.

### On a Mac

The same file can be built by hand, and attached with `gh release upload vX.Y.Z <the .pkg>
--clobber` to a draft the tag made. Credentials are stored once per machine and never appear in the
tree:

```sh
xcrun notarytool store-credentials km-video-tools --apple-id <apple-id> --team-id <team-id>
```

The password it asks for is an app-specific one from appleid.apple.com. Ask Apple whether it took —
`xcrun notarytool history --keychain-profile km-video-tools` — and not the keychain: `notarytool`
uses the data-protection keychain, which the `security` CLI cannot see into, so a local probe reports
a working profile missing.

Then, on the tagged commit:

```sh
git rev-parse HEAD vX.Y.Z^{commit}    # the same sha twice, and a clean tree
task clean:old                        # take away older staged versions -- see the trap below
task dist:setup:notarized
```

> **The trap `clean:old` exists for.** A staged folder carries its version in its name, so a build of
> one version lands *beside* another rather than replacing it. A carrier that searched for its
> payload would find the wrong one, and everything downstream would then agree about it, because the
> version is read out of those same executables. `dist_staged_dir()` names the folder instead of
> searching, and `clean:old` stops there being a second one to find. A runner starts with an empty
> `dist/` and skips it.

The Windows installer is unsigned and there is no equivalent for it. That needs a purchased
certificate, and until there is one SmartScreen stops a first run.

## What the notes say

**Short.** An opening line on what the release is for; **What is new** as bullets, one per thing
somebody would notice; **Install** with a paragraph per platform and the line that yt-dlp and ffmpeg
are not bundled; **Checksums**, the SHA-256 of each attached installer and nothing around it. See
`Release notes are what a reader needs to decide and to install` in `docs/decisions.md`.

What a build proved stays in the build. The round trips, the tag-against-binary check and the test
counts are in the workflow run and in `Checking a published release` below.

Write the notes for somebody who has not read the commits.

## Checking a published release

```sh
gh release download vX.Y.Z -p '<the artifact>' -D /tmp/check
shasum -a 256 /tmp/check/<the artifact>            # matches the notes
spctl -a -vv -t install /tmp/check/<the .pkg>      # accepted, source=Notarized Developer ID
xcrun stapler validate /tmp/check/<the .pkg>       # the ticket travelled with the file
```

Check the copy GitHub serves rather than the one on the build machine. That is the file people get.

```sh
gh release download vX.Y.Z -p update.json -O -    # the version, and both installers with their sha-256
```
