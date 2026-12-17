#!/usr/bin/env bash
#
# The signing keychain of the `macos` job in .github/workflows/release.yml. Not meant for a desk,
# where the login keychain already holds both identities and `notarytool store-credentials` has
# already been run once.
#
#   bash tools/platform/macos/ci-keychain.sh create   # both identities and the notarytool profile
#   bash tools/platform/macos/ci-keychain.sh delete   # the keychain and the key files, always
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
# Reads the secrets every macOS release of the owner's repositories reads:
#
#   MACOS_CERTIFICATE_P12        a .p12 in base64, holding the Developer ID Application and the
#                                Developer ID Installer, each with its private key
#   MACOS_CERTIFICATES_P12_B64   optional: a second .p12, for an Installer identity exported apart
#   MACOS_CERTIFICATE_PASSWORD   the password both .p12 files open with
#   NOTARY_API_KEY               an App Store Connect API key: the .p8's text, or the .p8 in base64
#   NOTARY_API_KEY_ID            that key's id
#   NOTARY_API_ISSUER            the issuer id of the team that owns the key
#
# **The identities' names are never printed, and are masked for every later step.** They carry the
# certificate holder's name, and a public repository's run logs are public.
#
# The keychain password protects a file deleted when the job ends, so a random one serves.

set -euo pipefail

: "${RUNNER_TEMP:?ci-keychain: RUNNER_TEMP is not set; this runs in a GitHub Actions job}"
: "${GITHUB_ENV:?ci-keychain: GITHUB_ENV is not set; this runs in a GitHub Actions job}"

KEYCHAIN="$RUNNER_TEMP/signing.keychain-db"
P12="$RUNNER_TEMP/signing.p12"
P8="$RUNNER_TEMP/notary.p8"
PROFILE=km-video-tools-ci

case "${1:-}" in
  create)
    # All five or nothing is useful, and naming the missing ones is the whole diagnosis: a secret
    # that is not set reaches the job as an empty string, and `security import` would then fail on a
    # certificate it was never given.
    missing=()
    for v in MACOS_CERTIFICATE_P12 MACOS_CERTIFICATE_PASSWORD \
             NOTARY_API_KEY NOTARY_API_KEY_ID NOTARY_API_ISSUER; do
      [ -n "${!v:-}" ] || missing+=("$v")
    done
    if [ "${#missing[@]}" -gt 0 ]; then
      echo "ci-keychain: the macOS package is signed and notarized here, and these secrets are not set:" >&2
      printf '             %s\n' "${missing[@]}" >&2
      exit 1
    fi

    password="$(openssl rand -hex 24)"
    security create-keychain -p "$password" "$KEYCHAIN"
    security set-keychain-settings -lut 21600 "$KEYCHAIN"
    security unlock-keychain -p "$password" "$KEYCHAIN"

    for name in MACOS_CERTIFICATE_P12 MACOS_CERTIFICATES_P12_B64; do
      [ -n "${!name:-}" ] || continue
      printf '%s' "${!name}" | base64 -d > "$P12"
      if ! security import "$P12" -k "$KEYCHAIN" -f pkcs12 -A \
          -P "$MACOS_CERTIFICATE_PASSWORD" > /dev/null; then
        rm -f "$P12"
        echo "ci-keychain: $name does not open as a .p12 with MACOS_CERTIFICATE_PASSWORD." >&2
        exit 1
      fi
      rm -f "$P12"
      echo "ci-keychain: imported $name"
    done

    # Without the partition list, codesign and productbuild ask for the key through a dialog that a
    # runner has no one to answer, and the job waits on it until the timeout.
    security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "$password" "$KEYCHAIN" > /dev/null
    # shellcheck disable=SC2046  # one word per keychain already on the search list
    security list-keychains -d user -s "$KEYCHAIN" $(security list-keychains -d user | tr -d '"')

    # Checked here, by kind and without the name, so a .p12 exported without its private key or
    # missing the Installer identity fails at the step that imported it rather than after a build.
    absent=()
    for kind in "Developer ID Application" "Developer ID Installer"; do
      if security find-identity -v "$KEYCHAIN" | grep -q "\"$kind: "; then
        echo "ci-keychain: the keychain holds a $kind identity"
      else
        absent+=("$kind")
      fi
    done
    if [ "${#absent[@]}" -gt 0 ]; then
      echo "ci-keychain: no valid identity of these kinds came out of the .p12:" >&2
      printf '             %s\n' "${absent[@]}" >&2
      echo "           Export each certificate with its private key. An Installer identity exported" >&2
      echo "           apart goes in MACOS_CERTIFICATES_P12_B64, with the same password." >&2
      exit 1
    fi

    # installer.sh reports the identities it signed with, which is right at a desk and a name in a
    # public log here, so the runner is told to mask each one in every later step's output.
    security find-identity -v "$KEYCHAIN" | sed -n 's/.*"\(Developer ID [^"]*\)".*/\1/p' \
      | while IFS= read -r identity; do echo "::add-mask::$identity"; done

    # `notarytool` reads the key from a file, and the secret may hold the file's text or the file in
    # base64.
    case "$NOTARY_API_KEY" in
      *"BEGIN PRIVATE KEY"*) printf '%s\n' "$NOTARY_API_KEY" > "$P8" ;;
      *)                     printf '%s' "$NOTARY_API_KEY" | base64 -d > "$P8" ;;
    esac
    xcrun notarytool store-credentials "$PROFILE" --keychain "$KEYCHAIN" \
      --key "$P8" --key-id "$NOTARY_API_KEY_ID" --issuer "$NOTARY_API_ISSUER"
    rm -f "$P8"

    {
      echo "KM_NOTARY_KEYCHAIN=$KEYCHAIN"
      echo "KM_NOTARY_PROFILE=$PROFILE"
    } >> "$GITHUB_ENV"
    ;;
  delete)
    rm -f "$P12" "$P8"
    if [ -e "$KEYCHAIN" ]; then
      security delete-keychain "$KEYCHAIN" || true
    fi
    ;;
  *)
    echo "usage: tools/platform/macos/ci-keychain.sh create | delete" >&2
    exit 2
    ;;
esac
