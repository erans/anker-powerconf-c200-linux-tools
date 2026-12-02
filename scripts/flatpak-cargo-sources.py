#!/usr/bin/env python3
"""Lists the crates in ui/Cargo.lock as Flatpak sources.

flatpak-builder has no network while it builds, so every crate is declared
with its checksum and unpacked where cargo looks for vendored sources.
Run this again whenever ui/Cargo.lock changes:

    scripts/flatpak-cargo-sources.py
"""

import json
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LOCK = ROOT / "ui" / "Cargo.lock"
OUTPUT = ROOT / "packaging" / "flatpak" / "cargo-sources.json"
REGISTRY = "registry+https://github.com/rust-lang/crates.io-index"
VENDOR = "cargo/vendor"

CONFIG = f"""[source.crates-io]
replace-with = "vendored-sources"

[source.vendored-sources]
directory = "{VENDOR}"
"""


def main() -> int:
    packages = tomllib.loads(LOCK.read_text())["package"]
    sources = []
    for package in sorted(packages, key=lambda item: (item["name"], item["version"])):
        source = package.get("source")
        if source is None:
            continue  # the interface itself
        if source != REGISTRY:
            print(f"unsupported source for {package['name']}: {source}", file=sys.stderr)
            return 1
        name, version, checksum = package["name"], package["version"], package["checksum"]
        directory = f"{VENDOR}/{name}-{version}"
        sources.append(
            {
                "type": "archive",
                "archive-type": "tar-gzip",
                "url": f"https://static.crates.io/crates/{name}/{name}-{version}.crate",
                "sha256": checksum,
                "dest": directory,
            }
        )
        # cargo checks vendored crates against this file.
        sources.append(
            {
                "type": "inline",
                "contents": json.dumps({"package": checksum, "files": {}}),
                "dest": directory,
                "dest-filename": ".cargo-checksum.json",
            }
        )
    sources.append({"type": "inline", "contents": CONFIG, "dest": "cargo", "dest-filename": "config.toml"})
    OUTPUT.write_text(json.dumps(sources, indent=2) + "\n")
    print(f"{OUTPUT.relative_to(ROOT)}: {len(packages) - 1} crates")
    return 0


if __name__ == "__main__":
    sys.exit(main())
