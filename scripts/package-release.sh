#!/usr/bin/env bash
# Builds the command-line tool and the graphical interface and packs them as
# a tarball, a .deb package and an AppImage, each with its checksum.
#
#   package-release.sh <version> <amd64|arm64> [c-compiler]
#
# Set APPIMAGE=0 to skip the AppImage, which needs a download.
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BUILD_DIR="${ROOT_DIR}/build"
DIST_DIR="${ROOT_DIR}/dist"
PACKAGING_DIR="${ROOT_DIR}/packaging"
CLI_NAME="anker-powerconf-c200-linux-tools"
UI_NAME="anker-c200-ui"
METAINFO="io.github.giacomoguaresi.AnkerC200.metainfo.xml"
REPOSITORY="https://github.com/GiacomoGuaresi/anker-powerconf-c200-linux-tools-UI"
VERSION="${1:-}"
TARGET_ARCH="${2:-}"
CC_BIN="${3:-${CC:-cc}}"

if [[ -z "${VERSION}" || -z "${TARGET_ARCH}" ]]; then
  echo "usage: $0 <version> <amd64|arm64> [compiler]" >&2
  exit 2
fi

case "${TARGET_ARCH}" in
  amd64) RUST_TARGET="x86_64-unknown-linux-gnu"; APPIMAGE_ARCH="x86_64" ;;
  arm64) RUST_TARGET="aarch64-unknown-linux-gnu"; APPIMAGE_ARCH="aarch64" ;;
  *) echo "unknown architecture: ${TARGET_ARCH}" >&2; exit 2 ;;
esac

# Debian versions start with a digit: v0.1.0 becomes 0.1.0.
DEB_VERSION="${VERSION#v}"
if [[ ! "${DEB_VERSION}" =~ ^[0-9] ]]; then
  DEB_VERSION="0~${DEB_VERSION}"
fi

TARBALL_NAME="${CLI_NAME}-${VERSION}-linux-${TARGET_ARCH}"
DEB_NAME="${UI_NAME}_${DEB_VERSION}_${TARGET_ARCH}.deb"
APPIMAGE_NAME="${UI_NAME}-${VERSION}-${APPIMAGE_ARCH}.AppImage"

checksum() {
  (cd "${DIST_DIR}" && sha256sum "$1" > "$1.sha256")
}

# Empties a staging folder under build/, which `make clean` has just recreated.
fresh_dir() {
  local name="$1"
  if [[ -d "${BUILD_DIR:?}/${name:?}" ]]; then
    rm -r "${BUILD_DIR:?}/${name:?}"
  fi
  mkdir -p "${BUILD_DIR}/${name}"
}

# --- Build -------------------------------------------------------------------

make -C "${ROOT_DIR}" clean
make -C "${ROOT_DIR}" test
make -C "${ROOT_DIR}" CC="${CC_BIN}"
mkdir -p "${DIST_DIR}"

# The linker for the Rust build is the C compiler, so cross builds follow it.
LINKER_VARIABLE="CARGO_TARGET_$(echo "${RUST_TARGET}" | tr 'a-z-' 'A-Z_')_LINKER"
(cd "${ROOT_DIR}/ui" && env "${LINKER_VARIABLE}=${CC_BIN}" \
  cargo build --release --locked --target "${RUST_TARGET}")

CLI_BIN="${BUILD_DIR}/${CLI_NAME}"
UI_BIN="${ROOT_DIR}/ui/target/${RUST_TARGET}/release/${UI_NAME}"

# Lays the files out under a prefix the way a system installation has them.
install_tree() {
  local prefix="$1"
  install -Dm 0755 "${UI_BIN}" "${prefix}/bin/${UI_NAME}"
  install -Dm 0755 "${CLI_BIN}" "${prefix}/bin/${CLI_NAME}"
  install -Dm 0644 "${PACKAGING_DIR}/${UI_NAME}.desktop" "${prefix}/share/applications/${UI_NAME}.desktop"
  install -Dm 0644 "${PACKAGING_DIR}/${UI_NAME}.svg" "${prefix}/share/icons/hicolor/scalable/apps/${UI_NAME}.svg"
  install -Dm 0644 "${PACKAGING_DIR}/${METAINFO}" "${prefix}/share/metainfo/${METAINFO}"
}

# --- Tarball -----------------------------------------------------------------

fresh_dir tarball
TARBALL_ROOT="${BUILD_DIR}/tarball/${TARBALL_NAME}"
mkdir -p "${TARBALL_ROOT}"

install -m 0755 "${CLI_BIN}" "${UI_BIN}" "${PACKAGING_DIR}/install.sh" "${TARBALL_ROOT}/"
install -m 0644 "${PACKAGING_DIR}/${UI_NAME}.desktop" "${PACKAGING_DIR}/${UI_NAME}.svg" \
  "${PACKAGING_DIR}/${METAINFO}" "${ROOT_DIR}/README.md" "${ROOT_DIR}/LICENSE" "${TARBALL_ROOT}/"

tar -C "${BUILD_DIR}/tarball" -czf "${DIST_DIR}/${TARBALL_NAME}.tar.gz" "${TARBALL_NAME}"
checksum "${TARBALL_NAME}.tar.gz"

# --- Debian package ----------------------------------------------------------

fresh_dir deb
DEB_ROOT="${BUILD_DIR}/deb"
install_tree "${DEB_ROOT}/usr"
install -Dm 0644 "${ROOT_DIR}/LICENSE" "${DEB_ROOT}/usr/share/doc/${UI_NAME}/copyright"

mkdir -p "${DEB_ROOT}/DEBIAN"
cat > "${DEB_ROOT}/DEBIAN/control" <<CONTROL
Package: ${UI_NAME}
Version: ${DEB_VERSION}
Section: video
Priority: optional
Architecture: ${TARGET_ARCH}
Depends: libc6 (>= 2.35), libegl1, libxkbcommon0, libwayland-client0 | libx11-6
Recommends: libwayland-egl1, libxkbcommon-x11-0
Installed-Size: $(du -sk "${DEB_ROOT}/usr" | cut -f1)
Maintainer: Giacomo Guaresi <GiacomoGuaresi@users.noreply.github.com>
Homepage: ${REPOSITORY}
Description: Settings for the Anker PowerConf C200 webcam
 A window to adjust field of view, zoom, picture, exposure, white balance
 and focus of the Anker PowerConf C200, with a live preview, saved profiles
 and a system tray icon. Includes the command-line tool it is built on.
 .
 Unofficial; not affiliated with Anker.
CONTROL

dpkg-deb --root-owner-group --build "${DEB_ROOT}" "${DIST_DIR}/${DEB_NAME}" > /dev/null
checksum "${DEB_NAME}"

# --- AppImage ----------------------------------------------------------------

if [[ "${APPIMAGE:-1}" != "0" ]]; then
  fresh_dir AppDir
  APPDIR="${BUILD_DIR}/AppDir"
  # Kept outside build/ so `make clean` does not force a new download.
  TOOLS_DIR="${ROOT_DIR}/.tools"
  TOOL="${TOOLS_DIR}/appimagetool"
  RUNTIME="${TOOLS_DIR}/runtime-${APPIMAGE_ARCH}"
  mkdir -p "${TOOLS_DIR}"

  # The tool runs on the build machine; the runtime is for the target.
  if [[ ! -x "${TOOL}" ]]; then
    curl -fsSL -o "${TOOL}" \
      "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-$(uname -m).AppImage"
    chmod +x "${TOOL}"
  fi
  if [[ ! -f "${RUNTIME}" ]]; then
    curl -fsSL -o "${RUNTIME}" \
      "https://github.com/AppImage/type2-runtime/releases/download/continuous/runtime-${APPIMAGE_ARCH}"
  fi

  install_tree "${APPDIR}/usr"
  ln -s "usr/share/applications/${UI_NAME}.desktop" "${APPDIR}/${UI_NAME}.desktop"
  ln -s "usr/share/icons/hicolor/scalable/apps/${UI_NAME}.svg" "${APPDIR}/${UI_NAME}.svg"
  ln -s "${UI_NAME}.svg" "${APPDIR}/.DirIcon"
  cat > "${APPDIR}/AppRun" <<'APPRUN'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
exec "$HERE/usr/bin/anker-c200-ui" "$@"
APPRUN
  chmod +x "${APPDIR}/AppRun"

  ARCH="${APPIMAGE_ARCH}" "${TOOL}" --appimage-extract-and-run --no-appstream \
    --runtime-file "${RUNTIME}" "${APPDIR}" "${DIST_DIR}/${APPIMAGE_NAME}" > /dev/null
  chmod +x "${DIST_DIR}/${APPIMAGE_NAME}"
  checksum "${APPIMAGE_NAME}"
fi

ls -1 "${DIST_DIR}"
