#!/usr/bin/env bash
# Cuts a release: bumps the committed version, regenerates what derives from
# it, commits, tags, and asks before pushing.
set -euo pipefail

usage() {
	cat <<'EOF'
Usage: scripts/release.sh app   (VERSION | --major | --minor | --patch) [--dry-run]
       scripts/release.sh chart (VERSION | --major | --minor | --patch)
                                [--app-version VERSION] [--dry-run]

app    tags vVERSION: bumps the Cargo workspace and the webapp.
chart  tags chart-VERSION: bumps helm/radinage/Chart.yaml. appVersion defaults
       to the latest v* tag; --app-version pins another released one.

--major, --minor and --patch increment the committed version and reset the
components below. They refuse a committed pre-release: give the VERSION.

Options:
  --major, --minor, --patch  bump that component of the committed version
  --app-version VERSION      appVersion to pin in the chart (must be a v* tag)
  --dry-run                  print what would change, change nothing
  -h, --help                 show this help

Examples:
  scripts/release.sh app --minor
  scripts/release.sh app 0.2.0-rc1
  scripts/release.sh chart --patch
  scripts/release.sh chart --app-version 0.1.0 0.1.1
EOF
}

die() {
	echo "error: $*" >&2
	exit 1
}

usage_error() {
	echo "error: $*" >&2
	usage >&2
	exit 1
}

bumped() {
	local current=$1 part=$2
	[[ "$current" =~ ^([0-9]+)\.([0-9]+)\.([0-9]+)$ ]] ||
		die "--$part needs a stable committed version, not $current: give the VERSION"
	local major=${BASH_REMATCH[1]} minor=${BASH_REMATCH[2]} patch=${BASH_REMATCH[3]}
	case "$part" in
	major) echo "$((major + 1)).0.0" ;;
	minor) echo "$major.$((minor + 1)).0" ;;
	patch) echo "$major.$minor.$((patch + 1))" ;;
	esac
}

[ $# -gt 0 ] || usage_error "name the artefact to release: app or chart"
case "$1" in
-h | --help)
	usage
	exit 0
	;;
app) chart=false ;;
chart) chart=true ;;
*) usage_error "unknown artefact '$1': app or chart" ;;
esac
shift

dry_run=false
app_version=""
version=""
bump=""

while [ $# -gt 0 ]; do
	case "$1" in
	--major | --minor | --patch)
		[ -z "$version$bump" ] || usage_error "give one VERSION or one bump flag, not both"
		bump="${1#--}"
		;;
	--app-version)
		$chart || usage_error "--app-version only applies to chart"
		[ $# -ge 2 ] || usage_error "--app-version needs a value"
		app_version="$2"
		shift
		;;
	--dry-run) dry_run=true ;;
	-h | --help)
		usage
		exit 0
		;;
	-*) usage_error "unknown option: $1" ;;
	*)
		[ -z "$version$bump" ] || usage_error "give one VERSION or one bump flag, not both"
		version="$1"
		;;
	esac
	shift
done

semver='^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$'
[ -n "$version$bump" ] || usage_error "give a VERSION or one of --major, --minor, --patch"
[ -z "$version" ] || [[ "$version" =~ $semver ]] || usage_error "VERSION must be semver, got '$version'"

cd "$(git rev-parse --show-toplevel)"

chart_dir=helm/radinage
default_branch="$(git symbolic-ref --short refs/remotes/origin/HEAD 2>/dev/null | sed 's|^origin/||')"
default_branch="${default_branch:-main}"
branch="$(git rev-parse --abbrev-ref HEAD)"

[ -z "$(git status --porcelain)" ] || die "working tree is not clean"
[ "$branch" = "$default_branch" ] || die "releases are cut from $default_branch, not $branch"
git fetch --quiet --tags origin "$default_branch"
[ "$(git rev-list --count "HEAD..origin/$default_branch")" -eq 0 ] ||
	die "$branch is behind origin/$default_branch: pull first"

if $chart; then
	current="$(sed -n 's/^version: //p' "$chart_dir/Chart.yaml")"
else
	current="$(cargo metadata --no-deps --format-version 1 | jq -r '.packages[0].version')"
fi
[ -z "$bump" ] || version="$(bumped "$current" "$bump")"

if $chart; then
	tag="chart-$version"
	if [ -z "$app_version" ]; then
		app_version="$(git tag --list 'v*' | grep -v -- - | sort -V | tail -n 1)"
		app_version="${app_version#v}"
		[ -n "$app_version" ] || die "no v* tag to pin as appVersion: pass --app-version"
	fi
	git rev-parse --quiet --verify "refs/tags/v$app_version" >/dev/null ||
		die "appVersion $app_version is not a released tag (v$app_version)"
	subject="chart: release $version"
else
	tag="v$version"
	subject="release $version"
fi

! git rev-parse --quiet --verify "refs/tags/$tag" >/dev/null || die "tag $tag already exists"

if $dry_run; then
	if $chart; then echo "artefact:        chart"; else echo "artefact:        app"; fi
	echo "current version: $current"
	echo "target version:  $version"
	! $chart || echo "appVersion:      $app_version"
	echo "commit subject:  $subject"
	echo "tag:             $tag"
	exit 0
fi

if $chart; then
	sed -i.bak -E "s/^version: .*/version: $version/; s/^appVersion: .*/appVersion: \"$app_version\"/" \
		"$chart_dir/Chart.yaml"
	rm "$chart_dir/Chart.yaml.bak"
	helm-docs --chart-search-root "$chart_dir"
	# An rc must not become what the README tells people to install.
	if [ "${version#*-}" = "$version" ]; then
		sed -i.bak -E "s/(helm install .*--version )[^ ]+/\1$version/; s#(/charts/radinage:)[^ ]+#\1$version#" README.md
		rm README.md.bak
	fi
	git add "$chart_dir/Chart.yaml" "$chart_dir/README.md" README.md
else
	cargo set-version --workspace "$version"
	(cd radinage-webapp && npm version "$version" --no-git-tag-version >/dev/null)
	if [ "${version#*-}" = "$version" ]; then
		sed -i.bak -E "s#(/radinage-(api|webapp):)[^ ]+#\1$version#" README.md
		rm README.md.bak
	fi
	git add Cargo.toml Cargo.lock radinage-webapp/package.json radinage-webapp/package-lock.json README.md
fi

git commit --quiet --message "$subject"
git tag --annotate "$tag" --message "$subject"
echo "committed and tagged $tag"

push_cmd="git push --atomic origin $branch $tag"
if [ -t 0 ]; then
	printf 'push %s and %s to origin? this publishes the release. [y/N] ' "$branch" "$tag"
	read -r reply
	case "$reply" in
	y | Y | yes)
		$push_cmd
		exit 0
		;;
	esac
fi
echo "not pushed. publish later with: $push_cmd"
