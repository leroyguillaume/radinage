#!/usr/bin/env bash
# Tests scripts/alpine-pins.sh offline, against package indexes served from a
# local mirror.

set -euo pipefail

script="$(cd "$(dirname "$0")" && pwd)/alpine-pins.sh"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
failures=0

index() {
  local dir="$tmp/mirror/v$1/$2/x86_64"
  mkdir -p "$dir"
  printf '%s\n' "${@:3}" >"$dir/APKINDEX"
  tar -czf "$dir/APKINDEX.tar.gz" -C "$dir" APKINDEX
}

index 3.25 main 'C:Q1' 'P:busybox' 'V:1.38.0-r9' 'A:x86_64' '' 'P:libssl3' 'V:3.5.10-r0' ''
index 3.25 community 'P:libxml2' 'V:2.14.1-r0' ''
export ALPINE_MIRROR="file://$tmp/mirror"

check() {
  local name=$1 expected=$2
  if diff -u "$expected" "$tmp/Dockerfile"; then
    echo "ok: $name"
  else
    echo "FAIL: $name"
    failures=$((failures + 1))
  fi
}

fails() {
  local name=$1 message=$2 output
  if output=$("$script" "$tmp/Dockerfile" 2>&1); then
    echo "FAIL: $name: succeeded"
    failures=$((failures + 1))
  elif [[ $output != *"$message"* ]]; then
    echo "FAIL: $name: $output"
    failures=$((failures + 1))
  else
    echo "ok: $name"
  fi
}

cat >"$tmp/Dockerfile" <<'EOF'
FROM rust:1.100.1-alpine3.23 AS chef
# renovate: datasource=repology depName=alpine_3_23/musl-dev versioning=loose
ARG MUSL_DEV_VERSION=1.2.5-r24

FROM chef AS builder
# renovate: datasource=repology depName=alpine_3_23/openssl-dev versioning=loose
ARG OPENSSL_DEV_VERSION=3.5.10-r0

FROM --platform=$BUILDPLATFORM alpine:3.25.1@sha256:0123 AS api
# renovate: datasource=repology depName=alpine_3_24/busybox versioning=loose
ARG BUSYBOX_VERSION=1.37.0-r32
# renovate: datasource=repology depName=alpine_3_24/libssl3 versioning=loose
ARG LIBSSL3_VERSION=3.5.9-r0

FROM nginx:1.31.10-alpine3.25 AS webapp
# renovate: datasource=repology depName=alpine_3_25/busybox versioning=loose
ARG BUSYBOX_VERSION=1.38.0-r8
# renovate: datasource=repology depName=alpine_3_24/libxml2 versioning=loose
ARG LIBXML2_VERSION=2.13.9-r5
EOF
cat >"$tmp/expected" <<'EOF'
FROM rust:1.100.1-alpine3.23 AS chef
# renovate: datasource=repology depName=alpine_3_23/musl-dev versioning=loose
ARG MUSL_DEV_VERSION=1.2.5-r24

FROM chef AS builder
# renovate: datasource=repology depName=alpine_3_23/openssl-dev versioning=loose
ARG OPENSSL_DEV_VERSION=3.5.10-r0

FROM --platform=$BUILDPLATFORM alpine:3.25.1@sha256:0123 AS api
# renovate: datasource=repology depName=alpine_3_25/busybox versioning=loose
ARG BUSYBOX_VERSION=1.38.0-r9
# renovate: datasource=repology depName=alpine_3_25/libssl3 versioning=loose
ARG LIBSSL3_VERSION=3.5.10-r0

FROM nginx:1.31.10-alpine3.25 AS webapp
# renovate: datasource=repology depName=alpine_3_25/busybox versioning=loose
ARG BUSYBOX_VERSION=1.38.0-r8
# renovate: datasource=repology depName=alpine_3_25/libxml2 versioning=loose
ARG LIBXML2_VERSION=2.14.1-r0
EOF
"$script" "$tmp/Dockerfile" 2>/dev/null
check "moves only the pins of the stages whose release changed" "$tmp/expected"

"$script" "$tmp/Dockerfile" 2>/dev/null
check "leaves pins already on their stage's release alone" "$tmp/expected"

cat >"$tmp/Dockerfile" <<'EOF'
# renovate: datasource=repology depName=alpine_3_24/busybox versioning=loose
ARG BUSYBOX_VERSION=1.37.0-r32
FROM alpine:3.25
EOF
fails "rejects a pin outside any stage" "belongs in the stage that installs it"

cat >"$tmp/Dockerfile" <<'EOF'
FROM debian:13-slim
# renovate: datasource=repology depName=alpine_3_24/busybox versioning=loose
ARG BUSYBOX_VERSION=1.37.0-r32
EOF
fails "rejects a pin on a stage that is not Alpine" "belongs in the stage that installs it"

cat >"$tmp/Dockerfile" <<'EOF'
FROM alpine:3.25
# renovate: datasource=repology depName=alpine_3_24/zlib versioning=loose
ARG ZLIB_VERSION=1.3.1-r2
EOF
fails "rejects a package the new release does not ship" "zlib is not in Alpine 3.25"

cat >"$tmp/Dockerfile" <<'EOF'
FROM alpine:3.25
# renovate: datasource=repology depName=alpine_3_24/busybox versioning=loose
RUN apk add --no-cache busybox
EOF
fails "rejects an annotation not followed by its ARG" "expected ARG <NAME>=<version>"

if ((failures > 0)); then
  echo "$failures failed" >&2
  exit 1
fi
