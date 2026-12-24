#!/usr/bin/env bash
# Command of the Renovate container in the renovate workflow. Since mise
# 2026.12.8 (jdx/mise#16561), `mise lock` fails when a pypi tool needs uv to
# lock its dependencies and uv is in mise.toml but not installed; Renovate
# installs only mise for it (renovatebot/renovate#47884), so without uv on
# PATH every Renovate PR touching mise.lock fails renovate/artifacts.
# Containerbase installs uv with pip, hence Python first. The workflow mounts
# mise.toml outside the clone's parent directories, where mise would load it.

set -euo pipefail

tool_version() {
  sed -n "s/^$1 = \"\(.*\)\"$/\1/p" /renovate-entrypoint/mise.toml
}

python_version=$(tool_version python)
uv_version=$(tool_version uv)
if [[ -z $python_version || -z $uv_version ]]; then
  echo "mise.toml pins no plain python or uv version" >&2
  exit 1
fi

install-tool python "$python_version"
install-tool uv "$uv_version"
exec renovate
