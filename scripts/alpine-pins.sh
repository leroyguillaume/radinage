#!/usr/bin/env bash
# Moves each Alpine pin of a Dockerfile (a repology `alpine_<x>_<y>/<package>`
# annotation and the ARG after it) whose stage is on another Alpine release to
# that release, at its current version. Renovate runs it after bumping a base
# image: see "Dependency updates" in CONTRIBUTING.md.

set -euo pipefail

usage() {
  echo "usage: $0 [DOCKERFILE]" >&2
  echo "ALPINE_MIRROR overrides the package mirror (default: https://dl-cdn.alpinelinux.org/alpine)" >&2
}

dockerfile=Dockerfile
case $# in
  0) ;;
  1)
    case $1 in
      -h | --help)
        usage
        exit 0
        ;;
      *) dockerfile=$1 ;;
    esac
    ;;
  *)
    usage
    exit 2
    ;;
esac

mirror=${ALPINE_MIRROR:-https://dl-cdn.alpinelinux.org/alpine}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

# Prints the Alpine release of an image reference as <x>_<y>, or nothing when
# it is not an Alpine image: alpine:3.25, alpine:3.25.1, nginx:1.31.10-alpine3.24.
image_release() {
  local ref=${1%@*} name tag
  name=${ref##*/}
  tag=${name#*:}
  [[ $tag == "$name" ]] && return 0
  name=${name%%:*}
  if [[ $name == alpine && $tag =~ ^([0-9]+)\.([0-9]+)(\.[0-9]+)?$ ]] ||
    [[ $tag =~ -alpine([0-9]+)\.([0-9]+)$ ]]; then
    echo "${BASH_REMATCH[1]}_${BASH_REMATCH[2]}"
  fi
}

# Prints the version of a package in an Alpine release, from the main and
# community indexes. Versions are the same on every architecture.
package_version() {
  local release=$1 package=$2 index="$tmp/${1}.index" repo
  if [[ ! -f $index ]]; then
    for repo in main community; do
      curl -fsSL "$mirror/v${release/_/.}/$repo/x86_64/APKINDEX.tar.gz" |
        tar -xzO APKINDEX |
        awk -F: '$1 == "P" { p = $2 } $1 == "V" { print p, $2 }'
    done >"$index"
  fi
  awk -v p="$package" '$1 == p { print $2; found = 1; exit } END { exit !found }' "$index"
}

stages=" "
release=""
in_stage=false
pending=""
lineno=0
out="$tmp/Dockerfile"

while IFS= read -r line || [[ -n $line ]]; do
  lineno=$((lineno + 1))

  if [[ -n $pending ]]; then
    read -r package new_release <<<"$pending"
    pending=""
    if [[ ! $line =~ ^ARG\ ([A-Za-z_][A-Za-z0-9_]*)=[^[:space:]]+$ ]]; then
      echo "$dockerfile:$lineno: expected ARG <NAME>=<version> after the annotation of $package" >&2
      exit 1
    fi
    if ! version=$(package_version "$new_release" "$package"); then
      echo "$dockerfile:$lineno: $package is not in Alpine ${new_release/_/.}" >&2
      exit 1
    fi
    echo "${package}: ${version} (Alpine ${new_release/_/.})" >&2
    line="ARG ${BASH_REMATCH[1]}=$version"
  elif [[ $line =~ ^FROM[[:space:]]+(--[^[:space:]]+[[:space:]]+)*([^[:space:]]+)([[:space:]]+[Aa][Ss][[:space:]]+([^[:space:]]+))? ]]; then
    image=${BASH_REMATCH[2]}
    stage=${BASH_REMATCH[4]}
    if [[ $stages == *" $image="* ]]; then
      release=${stages#* "$image"=}
      release=${release%% *}
    else
      release=$(image_release "$image")
    fi
    [[ -n $stage ]] && stages+="$stage=$release "
    in_stage=true
  elif [[ $line =~ ^(#[[:space:]]*renovate:.*datasource=repology.*depName=alpine_)([0-9]+_[0-9]+)/([^[:space:]]+)(.*)$ ]]; then
    if ! $in_stage || [[ -z $release ]]; then
      echo "$dockerfile:$lineno: an Alpine pin belongs in the stage that installs it, on an Alpine base image" >&2
      exit 1
    fi
    if [[ ${BASH_REMATCH[2]} != "$release" ]]; then
      pending="${BASH_REMATCH[3]} $release"
      line="${BASH_REMATCH[1]}${release}/${BASH_REMATCH[3]}${BASH_REMATCH[4]}"
    fi
  fi

  printf '%s\n' "$line"
done <"$dockerfile" >"$out"

if [[ -n $pending ]]; then
  echo "$dockerfile: the last annotation has no ARG after it" >&2
  exit 1
fi

cat "$out" >"$dockerfile"
