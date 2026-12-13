#!/usr/bin/env bash
# Tests scripts/release.sh against a throwaway repository and its local origin.

set -euo pipefail

script="$(cd "$(dirname "$0")" && pwd)/release.sh"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
failures=0

# The fixture must not pick up the caller's signing keys or hooks.
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1
export GIT_AUTHOR_NAME=test GIT_AUTHOR_EMAIL=test@example.com
export GIT_COMMITTER_NAME=test GIT_COMMITTER_EMAIL=test@example.com

git init --quiet --bare --initial-branch main "$tmp/origin.git"
git clone --quiet "$tmp/origin.git" "$tmp/repo" 2>/dev/null
cd "$tmp/repo"
mkdir -p src helm/radinage
printf 'Cargo.lock\ntarget/\n' >.gitignore
printf '[package]\nname = "fixture"\nversion = "1.3.2"\nedition = "2024"\n' >Cargo.toml
touch src/lib.rs
cat >helm/radinage/Chart.yaml <<'EOF'
apiVersion: v2
name: radinage
version: 1.10.0
appVersion: "2.4.0"
dependencies:
  - name: dep
    version: 9.9.9
EOF
touch helm/radinage/values.yaml
echo 'helm install radinage oci://ghcr.io/owner/charts/radinage --version 1.10.0' >README.md
git add .
git commit --quiet --message init
git tag v2.4.0
git tag v2.5.0
git tag v2.6.0-rc1
git push --quiet origin main --tags
git remote set-head origin --auto >/dev/null

run() {
  "$script" "$@" </dev/null 2>&1
}

outputs() {
  local name=$1 expected=$2 output
  shift 2
  if ! output=$(run "$@"); then
    echo "FAIL: $name: $output"
    failures=$((failures + 1))
  elif [[ $output != *"$expected"* ]]; then
    echo "FAIL: $name: expected '$expected' in: $output"
    failures=$((failures + 1))
  else
    echo "ok: $name"
  fi
}

fails() {
  local name=$1 message=$2 output
  shift 2
  if output=$(run "$@"); then
    echo "FAIL: $name: succeeded"
    failures=$((failures + 1))
  elif [[ $output != *"$message"* ]]; then
    echo "FAIL: $name: $output"
    failures=$((failures + 1))
  else
    echo "ok: $name"
  fi
}

fails "no artefact" "name the artefact"
fails "unknown artefact" "unknown artefact 'lib'" lib 1.0.0
fails "old --chart flag" "unknown artefact '--chart'" --chart 1.0.0
fails "usage on error" "Usage: scripts/release.sh app" app
fails "no version" "give a VERSION or one of" app --dry-run
fails "version and flag" "not both" app 1.4.0 --minor
fails "two flags" "not both" app --minor --patch
fails "non-semver version" "must be semver" app 1.4
fails "app-version on app" "only applies to chart" app --app-version 2.5.0 1.4.0
fails "unreleased app-version" "not a released tag" chart --app-version 9.9.9 --dry-run 1.11.0
fails "existing tag" "tag v2.5.0 already exists" app --dry-run 2.5.0

outputs "app --major" "target version:  2.0.0" app --major --dry-run
outputs "app --minor" "target version:  1.4.0" app --minor --dry-run
outputs "app --patch" "tag:             v1.3.3" app --patch --dry-run
outputs "app pre-release" "tag:             v1.4.0-rc1" app --dry-run 1.4.0-rc1
outputs "chart --minor" "tag:             chart-1.11.0" chart --minor --dry-run
outputs "chart latest appVersion" "appVersion:      2.5.0" chart --minor --dry-run
outputs "chart pinned appVersion" "appVersion:      2.4.0" chart --app-version 2.4.0 --dry-run 1.11.0

outputs "chart pre-release" "not pushed" chart 1.11.0-rc1
fails "bump from a pre-release" "needs a stable committed version" chart --patch --dry-run
if grep -q -- '--version 1.10.0' README.md; then
  echo "ok: pre-release leaves the README"
else
  echo "FAIL: pre-release leaves the README"
  failures=$((failures + 1))
fi

outputs "chart release" "committed and tagged chart-1.11.0" chart 1.11.0
expected=$'version: 1.11.0\nappVersion: "2.5.0"\n    version: 9.9.9'
actual=$(grep -E 'version:|appVersion:' helm/radinage/Chart.yaml)
if [ "$actual" = "$expected" ] && grep -q -- '--version 1.11.0' README.md &&
  git rev-parse --quiet --verify refs/tags/chart-1.11.0 >/dev/null &&
  [ -z "$(git ls-remote --tags origin chart-1.11.0)" ]; then
  echo "ok: chart release bumps, tags and does not push"
else
  echo "FAIL: chart release bumps, tags and does not push"
  failures=$((failures + 1))
fi

[ "$failures" -eq 0 ]
