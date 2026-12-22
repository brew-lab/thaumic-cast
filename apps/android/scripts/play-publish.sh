#!/usr/bin/env bash
# Sends an app bundle to Google Play's production track, for review. The release workflow
# runs it; it needs bun, curl and jq.
#
# Usage: TOKEN=<Google access token> play-publish.sh <bundle.aab>
#        TOKEN=<Google access token> play-publish.sh --status   (prints the tracks only)
# PLAY_HOST points it at a stand-in server, to test it without Google Play.
set -euo pipefail

TARGET=$1
PACKAGE=com.thaumiccast.android
HOST=${PLAY_HOST:-https://androidpublisher.googleapis.com}
API="$HOST/androidpublisher/v3/applications/$PACKAGE/edits"
ANDROID=$(cd "$(dirname "$0")/.." && pwd)
WORK=$(mktemp -d)
RESP="$WORK/response.json"
trap 'rm -rf "$WORK"' EXIT
if [ -n "${GITHUB_ACTIONS:-}" ]; then echo "::add-mask::$TOKEN"; fi

# Calls Play, leaving the body in $RESP. On failure only the body's error fields are shown:
# never the request, which carries the token.
play() {
  local method=$1 url=$2
  shift 2
  rm -f "$RESP"
  if ! curl -sS --fail-with-body --max-time 300 -o "$RESP" -X "$method" \
    -H "Authorization: Bearer $TOKEN" "$@" "$url"; then
    echo "::error title=Google Play::$method $url failed:" \
      "$(jq -ce '.error | select(.) | {code, status, message}' "$RESP" 2>/dev/null ||
        echo 'no error body')"
    return 1
  fi
}
summary() { echo "Google Play: $1" | tee -a "${GITHUB_STEP_SUMMARY:-/dev/null}"; }

# Every read and change goes through an edit, and nothing changes until it is committed. One
# left open does no harm: it expires, and the next one replaces it.
play POST "$API" -H 'Content-Type: application/json' -d '{}'
EDIT="$API/$(jq -er '.id' "$RESP")"

if [ "$TARGET" = --status ]; then
  play GET "$EDIT/tracks"
  summary "$(jq -r '[.tracks[]? | .track as $track | .releases[]? |
    "\($track): \(.name // "unnamed"), version code \((.versionCodes // []) | join(", ")), \(.status)"] |
    if . == [] then "no releases on any track" else join("; ") end' "$RESP")"
  exit 0
fi

CODE=$(sed -nE 's/^ *versionCode = ([0-9]+)$/\1/p' "$ANDROID/app/build.gradle.kts")
VERSION=$(jq -er '.version' "$ANDROID/package.json")
[ -n "$CODE" ] || { echo "::error::No versionCode in build.gradle.kts"; exit 1; }

play GET "$EDIT/tracks/production"
STATUS=$(jq -r --arg code "$CODE" \
  'first(.releases[]? | select((.versionCodes // []) | index($code)) | .status) // ""' "$RESP")
case "$STATUS" in
  completed | inProgress)
    summary "v$VERSION is already in production ($STATUS)"
    exit 0
    ;;
  halted)
    echo "::error::v$VERSION was halted in Play Console. Resume it there, or release a new version."
    exit 1
    ;;
esac
# Play wants an app's first release made by hand, with its forms and review.
if ! jq -e 'any(.releases[]?; .status == "completed")' "$RESP" >/dev/null; then
  MSG="Not submitted: the first production release is made by hand, with the android-app-bundle artifact"
  echo "::notice title=Google Play::$MSG"
  summary "$MSG"
  exit 0
fi

# Before the upload, so a changelog it cannot read stops the job early.
NOTES=$(bun "$ANDROID/scripts/play-release-notes.ts")

# Play takes a version code once, so use a bundle it already has (from a test track or a
# run that failed after the upload).
play GET "$EDIT/bundles"
if ! jq -e --argjson code "$CODE" 'any(.bundles[]?; .versionCode == $code)' "$RESP" >/dev/null; then
  play POST "$HOST/upload${EDIT#"$HOST"}/bundles?uploadType=media" \
    -H 'Content-Type: application/octet-stream' -T "$TARGET"
  UPLOADED=$(jq -r '.versionCode' "$RESP")
  if [ "$UPLOADED" != "$CODE" ]; then
    echo "::error::The bundle's version code is $UPLOADED, not $CODE"
    exit 1
  fi
fi

jq -n --arg name "$VERSION" --arg code "$CODE" --arg notes "$NOTES" '{
  track: "production",
  releases: [{
    name: $name, versionCodes: [$code], status: "completed",
    releaseNotes: [{language: "en-GB", text: $notes}]
  }]
}' > "$WORK/track.json"
play PUT "$EDIT/tracks/production" -H 'Content-Type: application/json' -d @"$WORK/track.json"

# By default a commit cancels a review under way. That is a person's call, so fail instead.
play POST "$EDIT:commit?changesInReviewBehavior=ERROR_IF_IN_REVIEW" -H 'Content-Length: 0'
summary "v$VERSION (version code $CODE) submitted for review"
