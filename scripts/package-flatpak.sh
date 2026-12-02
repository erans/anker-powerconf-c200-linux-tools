#!/usr/bin/env bash
# Builds the Flatpak for this machine's architecture and writes it to dist/
# as a single-file bundle with its checksum.
#
#   package-flatpak.sh <version>
#
# Needs flatpak and flatpak-builder. The runtime and SDK are installed for
# the current user from Flathub when they are missing.
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
APP_ID="io.github.giacomoguaresi.AnkerC200"
MANIFEST="${ROOT_DIR}/packaging/flatpak/${APP_ID}.yml"
FLATHUB="https://dl.flathub.org/repo/flathub.flatpakrepo"
VERSION="${1:-}"

if [[ -z "${VERSION}" ]]; then
  echo "usage: $0 <version>" >&2
  exit 2
fi

BUNDLE="anker-c200-ui-${VERSION}-$(uname -m).flatpak"

cd "${ROOT_DIR}"
mkdir -p build dist

# The crate list follows ui/Cargo.lock.
./scripts/flatpak-cargo-sources.py

flatpak remote-add --user --if-not-exists flathub "${FLATHUB}"
flatpak-builder --user --install-deps-from=flathub --force-clean \
  --repo=build/flatpak-repo build/flatpak "${MANIFEST}"

# The bundle remembers where to get the runtime from.
flatpak build-bundle --runtime-repo="${FLATHUB}" build/flatpak-repo "dist/${BUNDLE}" "${APP_ID}" stable
(cd dist && sha256sum "${BUNDLE}" > "${BUNDLE}.sha256")

ls -1 dist
