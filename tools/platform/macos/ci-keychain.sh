#!/usr/bin/env bash
#
# The signing keychain of the `macos` job in .github/workflows/release.yml. Not meant for a desk,
# where the login keychain already holds both identities and `notarytool store-credentials` has
# already been run once.
#
#   bash tools/platform/macos/ci-keychain.sh create   # both identities and the notarytool profile
#   bash tools/platform/macos/ci-keychain.sh delete   # the keychain and the .p12, always
#
# **What it leaves is exactly what `installer.sh --notarize` looks for on a Mac.** Both Developer ID
# identities go into a keychain made for the job and put on the search list, where `security
# find-identity -v` finds each one alone; the notary profile is stored in that same keychain. So the
# job runs `task dist:setup:notarized` like a person does, and nothing about signing is written
# twice.
#
# **The profile is stored in the job's keychain, and the script is told which one.** A runner has no
# login session for `notarytool`'s default keychain to belong to. `KM_NOTARY_KEYCHAIN` and
# `KM_NOTARY_PROFILE` go into `$GITHUB_ENV`, and installer.sh passes the first as `--keychain` to
# every `notarytool` call.
#
# Reads `KM_MACOS_CERTIFICATES_P12_B64` and `KM_MACOS_CERTIFICATES_PASSWORD` -- one base64 `.p12`
# holding the Developer ID Application and the Developer ID Installer -- and `KM_NOTARY_APPLE_ID`,
# `KM_NOTARY_PASSWORD` (an app-specific password) and `KM_APPLE_TEAM_ID`. The keychain password
# protects a file deleted when the job ends, so a random one serves.

set -euo pipefail

: "${RUNNER_TEMP:?ci-keychain: RUNNER_TEMP is not set; this runs in a GitHub Actions job}"
: "${GITHUB_ENV:?ci-keychain: GITHUB_ENV is not set; this runs in a GitHub Actions job}"

KEYCHAIN="$RUNNER_TEMP/signing.keychain-db"
P12="$RUNNER_TEMP/signing.p12"
PROFILE=km-video-tools-ci

case "${1:-}" in
  create)
    # All five or none is useful, and naming the missing ones is the whole diagnosis: a secret that
    # is not set reaches the job as an empty string, and `security import` would then fail on a
    # certificate it was never given.
    missing=()
    for v in KM_MACOS_CERTIFICATES_P12_B64 KM_MACOS_CERTIFICATES_PASSWORD \
             KM_NOTARY_APPLE_ID KM_NOTARY_PASSWORD KM_APPLE_TEAM_ID; do
      [ -n "${!v:-}" ] || missing+=("$v")
    done
    if [ "${#missing[@]}" -gt 0 ]; then
      echo "ci-keychain: the macOS package is signed and notarized here, and these are not set:" >&2
      printf '             %s\n' "${missing[@]}" >&2
      echo "           KM_APPLE_TEAM_ID is a repository variable; the others are secrets." >&2
      exit 1
    fi

    password="$(openssl rand -hex 24)"
    printf '%s' "$KM_MACOS_CERTIFICATES_P12_B64" | base64 -d > "$P12"
    security create-keychain -p "$password" "$KEYCHAIN"
    security set-keychain-settings -lut 21600 "$KEYCHAIN"
    security unlock-keychain -p "$password" "$KEYCHAIN"
    security import "$P12" -k "$KEYCHAIN" -f pkcs12 -A -P "$KM_MACOS_CERTIFICATES_PASSWORD"
    rm -f "$P12"
    # Without the partition list, codesign and productbuild ask for the key through a dialog that a
    # runner has no one to answer, and the job waits on it until the timeout.
    security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "$password" "$KEYCHAIN" > /dev/null
    # shellcheck disable=SC2046  # one word per keychain already on the search list
    security list-keychains -d user -s "$KEYCHAIN" $(security list-keychains -d user | tr -d '"')
    xcrun notarytool store-credentials "$PROFILE" --keychain "$KEYCHAIN" \
      --apple-id "$KM_NOTARY_APPLE_ID" --team-id "$KM_APPLE_TEAM_ID" --password "$KM_NOTARY_PASSWORD"
    {
      echo "KM_NOTARY_KEYCHAIN=$KEYCHAIN"
      echo "KM_NOTARY_PROFILE=$PROFILE"
    } >> "$GITHUB_ENV"
    ;;
  delete)
    rm -f "$P12"
    if [ -e "$KEYCHAIN" ]; then
      security delete-keychain "$KEYCHAIN" || true
    fi
    ;;
  *)
    echo "usage: tools/platform/macos/ci-keychain.sh create | delete" >&2
    exit 2
    ;;
esac
