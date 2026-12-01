#!/usr/bin/env bash
# Install the system packages the Rust build needs, and make the install
# survive a flaky apt index.
#
# The hosted ubuntu runner's apt mirror intermittently serves an index that
# does not contain the package we asked for. The symptom is not a network
# error: `apt-get update` succeeds, and then `apt-get install` reports
#
#   E: Unable to locate package libdbus-1-dev
#
# which fails the job before any crate compiles. It is not a property of the
# tree — the same package installs fine on the other workflows of the same
# commit — so the fix belongs in the install step rather than in the build.
#
# The step is used by ci.yml, coverage.yml, exercise-path.yml,
# quota-router.yml and zk-capability-circuit.yml, all of which need the same
# two packages for the same reason: `octo-cable -> bluer -> dbus ->
# libdbus-sys`, whose build.rs panics with "you may need to install
# dbus-1-dev" when the headers are absent.
#
# The retry below re-runs `apt-get update` and asks apt to verify the package
# is actually resolvable before the install is attempted, so a partial index
# is retried rather than turned into a red build. The update is itself
# retried: a transient network error on the runner's mirror is a failed
# attempt and not a failed job.
#
# Usage:
#   bash scripts/ci/install-system-deps.sh

set -euo pipefail

# The packages every job in this repository needs: libdbus-1-dev for the
# libdbus-sys headers, pkg-config for the pkg-config-based build scripts that
# find them.
PACKAGES=(libdbus-1-dev pkg-config)

# How many times to try before giving up. Each attempt re-fetches the index.
ATTEMPTS=3

# True when every package in PACKAGES resolves in the current index.
packages_resolvable() {
  local pkg policy
  for pkg in "${PACKAGES[@]}"; do
    # `apt-cache policy` prints the package with no "Candidate:" line when the
    # index does not know it.
    #
    # The output is captured before it is grepped rather than piped into
    # `grep -q`: `grep -q` exits at the first match, which closes the pipe
    # while `apt-cache` is still writing, and under `set -o pipefail` that
    # SIGPIPE (exit 141) fails the whole pipeline. A package that *is*
    # resolvable would then read as one that is not.
    policy="$(apt-cache policy "$pkg" 2>/dev/null || true)"
    if ! grep -q "Candidate:" <<<"$policy"; then
      return 1
    fi
  done
  return 0
}

for attempt in $(seq 1 "$ATTEMPTS"); do
  # `--fix-missing` lets apt repair a partially-fetched index rather than
  # failing the whole update.
  #
  # The update itself fails on a transient network error: the hosted runner's
  # mirror occasionally answers with a broken HTTP/2 frame, and the download
  # of the package index is what fails. A failed update is a failed
  # **attempt**, not a failed job — so it is retried here, and the index it
  # left behind is cleared first so the next attempt fetches it again from
  # scratch rather than reusing a partial one.
  if ! sudo apt-get update --fix-missing; then
    echo "::warning::apt update failed (attempt ${attempt}/${ATTEMPTS}); retrying"
    sudo rm -rf /var/lib/apt/lists/* || true
    sleep $((attempt * 5))
    continue
  fi

  if packages_resolvable; then
    sudo apt-get install -y "${PACKAGES[@]}"
    exit 0
  fi

  echo "::warning::apt index does not resolve ${PACKAGES[*]} (attempt ${attempt}/${ATTEMPTS}); retrying"
  # A stale index is the likely cause; clearing it makes the next update
  # re-fetch from scratch rather than reuse the partial one.
  sudo rm -rf /var/lib/apt/lists/* || true
  sleep $((attempt * 5))
done

echo "::error::could not install ${PACKAGES[*]} after ${ATTEMPTS} attempts"
exit 1
