#!/bin/sh
# Installs the programs from this folder for the current user, or removes them.
#   ./install.sh              install into ~/.local
#   ./install.sh --uninstall  remove them again
#   sudo PREFIX=/usr/local ./install.sh   install for every user
set -eu

HERE="$(cd "$(dirname "$0")" && pwd)"
PREFIX="${PREFIX:-$HOME/.local}"

BIN="$PREFIX/bin"
APPLICATIONS="$PREFIX/share/applications"
ICONS="$PREFIX/share/icons/hicolor/scalable/apps"
METAINFO="$PREFIX/share/metainfo"
METAINFO_FILE="io.github.giacomoguaresi.AnkerC200.metainfo.xml"

if [ "${1:-}" = "--uninstall" ]; then
  for file in \
    "$BIN/anker-c200-ui" \
    "$BIN/anker-powerconf-c200-linux-tools" \
    "$APPLICATIONS/anker-c200-ui.desktop" \
    "$ICONS/anker-c200-ui.svg" \
    "$METAINFO/$METAINFO_FILE"; do
    if [ -f "$file" ]; then
      unlink "$file"
    fi
  done
  echo "Removed from $PREFIX"
  exit 0
fi

install -Dm 0755 "$HERE/anker-c200-ui" "$BIN/anker-c200-ui"
install -Dm 0755 "$HERE/anker-powerconf-c200-linux-tools" "$BIN/anker-powerconf-c200-linux-tools"
install -Dm 0644 "$HERE/anker-c200-ui.desktop" "$APPLICATIONS/anker-c200-ui.desktop"
install -Dm 0644 "$HERE/anker-c200-ui.svg" "$ICONS/anker-c200-ui.svg"
install -Dm 0644 "$HERE/$METAINFO_FILE" "$METAINFO/$METAINFO_FILE"

echo "Installed into $PREFIX"
case ":$PATH:" in
  *":$BIN:"*) ;;
  *) echo "Note: $BIN is not in your PATH" ;;
esac
