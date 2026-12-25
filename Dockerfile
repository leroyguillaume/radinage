# Each Alpine pin sits in the stage that installs it, its repology repo naming
# that stage's Alpine release: scripts/alpine-pins.sh moves both when a base
# image changes release.

# renovate: datasource=crate depName=cargo-chef
ARG CARGO_CHEF_VERSION=0.1.77
# renovate: datasource=crate depName=cargo-auditable
ARG CARGO_AUDITABLE_VERSION=0.7.7

# =============================================================================
# Stage 1: Rust builder — uses cargo-chef to cache dependency compilation
# independently from package version bumps.
# =============================================================================
FROM rust:1.100.1-alpine3.23@sha256:b9b9d6f45c5f82e9e4fa064028381e9fda9092f38dd880f90d5471355b4711ee AS chef

ARG CARGO_CHEF_VERSION
ARG CARGO_AUDITABLE_VERSION

# renovate: datasource=repology depName=alpine_3_23/musl-dev versioning=loose
ARG MUSL_DEV_VERSION=1.2.5-r24
# renovate: datasource=repology depName=alpine_3_23/openssl-dev versioning=loose
ARG OPENSSL_DEV_VERSION=3.5.10-r0
# renovate: datasource=repology depName=alpine_3_23/openssl-libs-static versioning=loose
ARG OPENSSL_LIBS_STATIC_VERSION=3.5.10-r0

RUN apk add --no-cache musl-dev="${MUSL_DEV_VERSION}" openssl-dev="${OPENSSL_DEV_VERSION}" \
        openssl-libs-static="${OPENSSL_LIBS_STATIC_VERSION}" \
    && cargo install --locked "cargo-chef@${CARGO_CHEF_VERSION}" "cargo-auditable@${CARGO_AUDITABLE_VERSION}"

WORKDIR /usr/local/src/radinage

# Planner: produces a recipe.json describing only the dependency graph. It
# ignores workspace package versions, so bumping the release version does not
# invalidate the downstream `cargo chef cook` cache.
FROM chef AS planner

COPY Cargo.toml Cargo.lock ./
COPY radinage-api/Cargo.toml radinage-api/Cargo.toml

RUN mkdir -p radinage-api/src \
    && echo "fn main() {}" > radinage-api/src/main.rs \
    && cargo chef prepare --recipe-path recipe.json

# Actual build: cook dependencies from the recipe (cached until deps change),
# then compile the real workspace sources.
FROM chef AS rust-builder

COPY --from=planner /usr/local/src/radinage/recipe.json recipe.json
RUN cargo chef cook --release --locked --recipe-path recipe.json

COPY Cargo.toml Cargo.lock ./
COPY radinage-api/ radinage-api/

RUN cargo auditable build --release --locked

# =============================================================================
# Stage 2: Node builder (webapp)
# =============================================================================
FROM node:26.15.1-alpine3.25@sha256:5f34ae846dc28d3666d2929d94301a3cf79ca946c36f467525ee869dfb171e33 AS webapp-builder

WORKDIR /usr/local/src/radinage

COPY radinage-webapp/package.json radinage-webapp/package-lock.json ./
RUN npm ci

COPY radinage-webapp/ .
RUN npm run build

# =============================================================================
# Target: radinage-api
# =============================================================================
FROM alpine:3.25@sha256:deacde40308b959536d03736c06b3d40e090189155a25fe244ec5c606cf9dc2e AS api

# The base image lags behind Alpine security fixes: these upgrade the packages
# Trivy flags, until a newer image ships them.
# renovate: datasource=repology depName=alpine_3_25/busybox versioning=loose
ARG BUSYBOX_VERSION=1.38.0-r13
# renovate: datasource=repology depName=alpine_3_25/busybox-binsh versioning=loose
ARG BUSYBOX_BINSH_VERSION=1.38.0-r13
# renovate: datasource=repology depName=alpine_3_25/ssl_client versioning=loose
ARG SSL_CLIENT_VERSION=1.38.0-r13
# renovate: datasource=repology depName=alpine_3_25/libcrypto3 versioning=loose
ARG LIBCRYPTO3_VERSION=3.5.10-r0
# renovate: datasource=repology depName=alpine_3_25/libssl3 versioning=loose
ARG LIBSSL3_VERSION=3.5.10-r0

RUN apk add --no-cache busybox="${BUSYBOX_VERSION}" busybox-binsh="${BUSYBOX_BINSH_VERSION}" ssl_client="${SSL_CLIENT_VERSION}" \
        libcrypto3="${LIBCRYPTO3_VERSION}" libssl3="${LIBSSL3_VERSION}" \
    && addgroup -g 65532 -S radinage \
    && adduser -u 65532 -S -D -H -h /nonexistent -s /sbin/nologin -G radinage radinage

COPY --from=rust-builder /usr/local/src/radinage/target/release/radinage-api /usr/local/bin/radinage-api

USER 65532:65532

EXPOSE 3000

# Through sh so the probe follows ROOT_PATH, which the API nests every route under.
HEALTHCHECK CMD ["sh", "-c", "p=\"$(printf %s \"$ROOT_PATH\" | sed 's|^/*||')\"; wget -q -O /dev/null \"http://127.0.0.1:3000/${p:+$p/}health\""]

ENTRYPOINT ["radinage-api"]

# =============================================================================
# Target: radinage-webapp
# =============================================================================
FROM nginx:1.31.11-alpine3.24@sha256:25a0ee122bb000ec1286aa01f6dd34c8e01fb1a2c730e723398c513093cdc2c8 AS webapp

# The nginx image lags behind Alpine security fixes: these upgrade the packages
# Trivy flags, CVE-2026-86144 (libxml2) included, until a newer image ships them.
# renovate: datasource=repology depName=alpine_3_24/libxml2 versioning=loose
ARG LIBXML2_VERSION=2.13.9-r5
# renovate: datasource=repology depName=alpine_3_24/busybox versioning=loose
ARG BUSYBOX_VERSION=1.37.0-r35
# renovate: datasource=repology depName=alpine_3_24/busybox-binsh versioning=loose
ARG BUSYBOX_BINSH_VERSION=1.37.0-r35
# renovate: datasource=repology depName=alpine_3_24/ssl_client versioning=loose
ARG SSL_CLIENT_VERSION=1.37.0-r35
# renovate: datasource=repology depName=alpine_3_24/libcrypto3 versioning=loose
ARG LIBCRYPTO3_VERSION=3.5.10-r0
# renovate: datasource=repology depName=alpine_3_24/libssl3 versioning=loose
ARG LIBSSL3_VERSION=3.5.10-r0

RUN apk add --no-cache libxml2="${LIBXML2_VERSION}" busybox="${BUSYBOX_VERSION}" busybox-binsh="${BUSYBOX_BINSH_VERSION}" ssl_client="${SSL_CLIENT_VERSION}" \
        libcrypto3="${LIBCRYPTO3_VERSION}" libssl3="${LIBSSL3_VERSION}" \
    && addgroup -g 65532 -S radinage \
    && adduser -u 65532 -S -D -H -h /nonexistent -s /sbin/nologin -G radinage radinage \
    && chown -R radinage:radinage /etc/nginx/conf.d

COPY nginx.conf /etc/nginx/nginx.conf
COPY default.conf.template /etc/nginx/templates/default.conf.template
COPY --from=webapp-builder /usr/local/src/radinage/dist /usr/share/nginx/html

ENV API_HOST=api:3000

USER 65532:65532

EXPOSE 8080

HEALTHCHECK CMD ["wget", "-q", "-O", "/dev/null", "http://127.0.0.1:8080/"]

CMD ["nginx", "-g", "daemon off;"]
