#!/usr/bin/env bash
# Format or check formatting for every Rust file across the repository:
#   1. All Cargo workspace member crates (automatically excluding third_party/psd)
#   2. Standalone server/plugin-mirror crate
#   3. Every git-tracked Rust source under crates/ and server/ (including
#      co-located NativeView sources under crates/misa-rin-ui/src/native/ that
#      are outside lib.rs's module tree), respecting each crate's Cargo edition.
#
# Usage:
#   ./tools/fmt.sh          # Format in place
#   ./tools/fmt.sh --check  # Verify formatting without modifying files

set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$REPO_ROOT"

CHECK_MODE=0
if [ "$#" -gt 1 ]; then
    echo "Usage: $0 [--check]" >&2
    exit 2
elif [ "$#" -eq 1 ]; then
    if [ "$1" = "--check" ]; then
        CHECK_MODE=1
    else
        echo "Unknown argument: $1" >&2
        echo "Usage: $0 [--check]" >&2
        exit 2
    fi
fi

# 1. Format all Cargo workspace members (derived dynamically from Cargo.toml so
#    excluded vendor crates such as third_party/psd are never touched).
WORKSPACE_PKGS=()
while IFS= read -r pkg; do
    [ -n "$pkg" ] && WORKSPACE_PKGS+=(-p "$pkg")
done < <(python3 - <<'PY'
from pathlib import Path
import tomllib

root = tomllib.loads(Path("Cargo.toml").read_text(encoding="utf-8"))
for member in root.get("workspace", {}).get("members", []):
    manifest = Path(member) / "Cargo.toml"
    data = tomllib.loads(manifest.read_text(encoding="utf-8"))
    name = data.get("package", {}).get("name")
    if name:
        print(name)
PY
)

if [ "${#WORKSPACE_PKGS[@]}" -eq 0 ]; then
    echo "error: no workspace member packages found in Cargo.toml" >&2
    exit 1
fi

if [ "$CHECK_MODE" -eq 1 ]; then
    cargo fmt "${WORKSPACE_PKGS[@]}" -- --check
    cargo fmt --manifest-path server/plugin-mirror/Cargo.toml --all -- --check
else
    cargo fmt "${WORKSPACE_PKGS[@]}"
    cargo fmt --manifest-path server/plugin-mirror/Cargo.toml --all
fi

# 3. Format every tracked .rs file under crates/ and server/ (covers standalone
#    NativeView files outside lib.rs, matching each crate's declared edition).
python3 - "$CHECK_MODE" <<'PY'
from collections import defaultdict
from pathlib import Path
import subprocess
import sys
import tomllib

check_mode = sys.argv[1] == "1"

root_manifest = tomllib.loads(Path("Cargo.toml").read_text(encoding="utf-8"))
workspace_edition = str(
    root_manifest.get("workspace", {}).get("package", {}).get("edition", "2024")
)

crate_editions: list[tuple[str, str]] = []
for pattern in ("crates/*/Cargo.toml", "server/*/Cargo.toml"):
    for manifest_path in sorted(Path(".").glob(pattern)):
        data = tomllib.loads(manifest_path.read_text(encoding="utf-8"))
        ed = data.get("package", {}).get("edition", workspace_edition)
        if isinstance(ed, dict) and ed.get("workspace"):
            ed = workspace_edition
        crate_dir = manifest_path.parent.as_posix().rstrip("/") + "/"
        crate_editions.append((crate_dir, str(ed)))

# Match longest prefix first in case nested crates are ever added.
crate_editions.sort(key=lambda item: len(item[0]), reverse=True)

tracked = subprocess.check_output(
    ["git", "ls-files", "-z", "crates/**/*.rs", "server/**/*.rs"],
    text=False,
)
files = [
    entry.decode("utf-8")
    for entry in tracked.split(b"\0")
    if entry
]

by_edition: dict[str, list[str]] = defaultdict(list)
for rel in files:
    edition = workspace_edition
    for prefix, crate_ed in crate_editions:
        if rel.startswith(prefix):
            edition = crate_ed
            break
    by_edition[edition].append(rel)

failed = False
for edition in sorted(by_edition):
    cmd = ["rustfmt", "--edition", edition]
    if check_mode:
        cmd.append("--check")
    cmd.extend(by_edition[edition])
    proc = subprocess.run(cmd)
    if proc.returncode != 0:
        failed = True

if failed:
    sys.exit(1)
PY
