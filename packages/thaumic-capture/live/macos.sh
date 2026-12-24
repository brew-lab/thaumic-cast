#!/usr/bin/env bash
# Runs the live tests of the macOS capture (src/tap/live.rs) on one of GitHub's
# own runners. It installs a sound driver and writes into the permission
# database, so it stops anywhere else.
#
# Usage: macos.sh <test binary>
set -euo pipefail

# GITHUB_ACTIONS alone would let a self-hosted runner through, which is on
# somebody's Mac.
if [ "${GITHUB_ACTIONS:-}" != true ] || [ "${RUNNER_ENVIRONMENT:-}" != github-hosted ] ||
  [ "${RUNNER_OS:-}" != macOS ] || [ "$HOME" != /Users/runner ]; then
  echo "This only runs on a macOS runner hosted by GitHub." >&2
  exit 2
fi
if csrutil status | grep -q 'status: enabled'; then
  echo "System Integrity Protection is on, so this is no throwaway runner." >&2
  exit 2
fi

tests="$(cd "$(dirname "$1")" && pwd)/$(basename "$1")"
work="$RUNNER_TEMP/tap-live"
mkdir -p "$work"

# BlackHole is an output that gives back what it is given as its own input
# (GPL-3.0; on the runner only, never shipped).
install_output() {
  local version=0.7.1 pkg="$work/BlackHole2ch.pkg"
  local sum=57b540f27a3e29c37e310e01bee0fdfab76733087e47f997ef9dccf851400dcf
  curl --fail --silent --show-error --location --retry 5 --retry-all-errors --retry-delay 20 \
    -o "$pkg" "https://existential.audio/downloads/BlackHole2ch-$version.pkg"
  echo "$sum  $pkg" | shasum -a 256 -c -
  sudo installer -pkg "$pkg" -target /
}

# Writes the answer to macOS' question, 2 for yes and 0 for no, for all that
# can count as the program that asks: the runner's agent, which the image lets
# use the microphone, the shells and the tests.
answer() {
  local columns='service, client, client_type, auth_value, auth_reason, auth_version, csreq, flags, last_modified'
  local service=kTCCServiceAudioCapture now client db
  now="$(date +%s)"
  local sql="DELETE FROM access WHERE service = '$service';
    INSERT OR REPLACE INTO access ($columns)
      SELECT DISTINCT '$service', client, client_type, $1, 4, 1, csreq, 0, $now
      FROM access WHERE service = 'kTCCServiceMicrophone';"
  for client in /bin/bash /bin/zsh "$tests"; do
    sql+="INSERT OR REPLACE INTO access ($columns)
      VALUES ('$service', '$client', 1, $1, 4, 1, NULL, 0, $now);"
  done
  for db in "$HOME/Library/Application Support/com.apple.TCC/TCC.db" \
    "/Library/Application Support/com.apple.TCC/TCC.db"; do
    if sudo test -f "$db"; then
      sudo sqlite3 "$db" "$sql
        SELECT service, client, auth_value FROM access
          WHERE service IN ('$service', 'kTCCServiceMicrophone');"
    fi
  done
  # Both keep their answers in memory. launchd starts them again, and the first
  # moments after that have given wrong ones. Core Audio asks the other as it
  # starts, so it comes second.
  sudo killall tccd || true
  sleep 3
  sudo killall coreaudiod || true
  sleep 3
}

failed=()
# One process for each test, see src/tap/live.rs.
try() {
  echo "::group::$1"
  "$tests" --ignored --exact "tap::live::$1" --nocapture 2>&1 | tee "$work/$1.log" || failed+=("$1")
  echo "::endgroup::"
  # A name that is not found passes too.
  grep -q '^running 1 test' "$work/$1.log" || failed+=("$1, which is not there")
}

# Has Safari play 1200 Hz while `try` runs. A page may only sound after a click,
# so WebDriver clicks.
try_with_safari() {
  mkdir -p "$work/page"
  cat > "$work/page/index.html" <<'HTML'
<!doctype html><title>Tone</title><button id="play">Play</button>
<script>
  document.getElementById('play').onclick = () => {
    const audio = new AudioContext();
    const tone = new OscillatorNode(audio, { frequency: 1200 });
    tone.connect(new GainNode(audio, { gain: 0.25 })).connect(audio.destination);
    tone.start();
  };
</script>
HTML
  python3 -m http.server 8123 --bind 127.0.0.1 --directory "$work/page" > "$work/page.log" 2>&1 &
  local server=$!
  sudo safaridriver --enable
  safaridriver -p 4444 > "$work/safaridriver.log" 2>&1 &
  local driver=$! to=http://127.0.0.1:4444/session session button
  sleep 3
  ask() { curl --fail-with-body -sS --max-time 60 -H 'Content-Type: application/json' "$@"; }
  if session="$(ask "$to" -d '{"capabilities":{"alwaysMatch":{"browserName":"safari"}}}' | jq -er .value.sessionId)" &&
    ask "$to/$session/url" -d '{"url":"http://127.0.0.1:8123/"}' > /dev/null &&
    button="$(ask "$to/$session/element" -d '{"using":"css selector","value":"#play"}' | jq -er '.value[]')" &&
    ask "$to/$session/element/$button/click" -d '{}' > /dev/null; then
    try "$1"
    ask -X DELETE "$to/$session" > /dev/null || true
  else
    failed+=("$1, as Safari would not play")
  fi
  kill "$driver" "$server" || true
}

install_output
answer 2
try a_tone_is_heard_on_the_mac
if [ "${#failed[@]}" -gt 0 ]; then
  echo '::error::The output is not heard, so no other test can tell anything'
  exit 1
fi
try each_cast_hears_its_app_alone_until_that_quits
try helpers_come_and_go
try a_cast_that_begins_in_silence_goes_on
try a_cast_goes_on_while_its_device_stands_still
try only_the_apps_that_are_cast_are_muted
try casts_survive_apps_that_are_held_up
try a_new_output_is_followed_and_stays_muted
try a_crash_gives_the_sound_back
try_with_safari safaris_sound_is_found
try a_cast_survives_a_restart_of_core_audio
answer 0
try a_refusal_is_told_at_once

if [ "${#failed[@]}" -gt 0 ]; then
  printf '::error::Failed: %s\n' "${failed[@]}"
  exit 1
fi
