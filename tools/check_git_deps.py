#!/usr/bin/env python3
"""Verify upstream Git dependencies and lockfile integrity for MisaRin2.

Rules enforced:
1. Forbid `[patch]` or local `path` overrides for `bern*` or
   `aimes-plugin-mirror-client` across Cargo.toml, crates/*/Cargo.toml,
   and server/*/Cargo.toml.
2. Require every Git dependency URL (in manifests and Cargo.lock) to normalize
   strictly to an official AimesSoft repository:
     - https://github.com/AimesSoft/Bern
     - https://github.com/AimesSoft/plugin-mirror
3. Forbid floating `branch = "..."` pins; require either `tag = "v..."` or a
   40-character lowercase hex `rev = "..."`.
4. Require `bern` and `bern-script` to pin the exact same ref, and require all
   locked packages from each official repo in Cargo.lock to share one identical
   40-character commit SHA matching any explicit `rev`.
5. Unless `--offline` is passed, verify upstream provenance against the official
   GitHub repository:
     - `tag = "v..."`: confirm the tag exists upstream via `git ls-remote` and
       its dereferenced commit SHA matches Cargo.lock.
     - `rev = "<sha>"`: fetch commit history metadata (`--filter=blob:none`)
       from the official repository and verify `<sha>` is an ancestor of
       upstream `HEAD` or an official `refs/tags/v*` release tag.
6. Support `--print-bern-url` and `--print-bern-rev` to print the exact locked
   Bern repository URL and 40-char commit SHA from Cargo.lock for CI/build
   scripts (works with both `tag = "v..."` and `rev = "..."`).
"""

from __future__ import annotations

import argparse
from dataclasses import dataclass
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import tomllib
from urllib.parse import urlparse

OFFICIAL_REPOS: dict[str, str] = {
    "https://github.com/AimesSoft/Bern": "https://github.com/AimesSoft/Bern.git",
    "https://github.com/AimesSoft/plugin-mirror": "https://github.com/AimesSoft/plugin-mirror.git",
}

BERN_CANONICAL = "https://github.com/AimesSoft/Bern"
SHA40_RE = re.compile(r"^[0-9a-f]{40}$")
TAG_RE = re.compile(r"^v[0-9A-Za-z._-]+$")
LOCK_GIT_RE = re.compile(r"^git\+([^?#]+)(?:\?[^#]*)?#([0-9a-f]{40})$")


@dataclass(frozen=True)
class GitDepDecl:
    manifest: str
    section: str
    dep_key: str
    package_name: str
    raw_url: str
    canonical_url: str
    ref_kind: str  # "tag" or "rev"
    ref_value: str


def is_protected_pkg(name: str) -> bool:
    return (
        name == "bern"
        or name.startswith("bern-")
        or name == "aimes-plugin-mirror-client"
    )


def normalize_repo_url(raw_url: str) -> str | None:
    text = raw_url.strip()
    if text.startswith("git+"):
        text = text[4:]
    parsed = urlparse(text)
    if parsed.scheme != "https" or parsed.netloc.lower() != "github.com":
        return None
    path = parsed.path.rstrip("/")
    if path.endswith(".git"):
        path = path[:-4]
    canonical = f"https://github.com{path}"
    return canonical


def iter_dep_tables(data: dict) -> list[tuple[str, dict]]:
    tables: list[tuple[str, dict]] = []
    ws = data.get("workspace")
    if isinstance(ws, dict) and isinstance(ws.get("dependencies"), dict):
        tables.append(("workspace.dependencies", ws["dependencies"]))
    for key in ("dependencies", "dev-dependencies", "build-dependencies"):
        tbl = data.get(key)
        if isinstance(tbl, dict):
            tables.append((key, tbl))
    target = data.get("target")
    if isinstance(target, dict):
        for cfg, cfg_tbl in target.items():
            if not isinstance(cfg_tbl, dict):
                continue
            for key in ("dependencies", "dev-dependencies", "build-dependencies"):
                tbl = cfg_tbl.get(key)
                if isinstance(tbl, dict):
                    tables.append((f"target.{cfg}.{key}", tbl))
    return tables


def collect_manifests(repo_root: Path) -> list[Path]:
    manifests = [repo_root / "Cargo.toml"]
    for pattern in ("crates/*/Cargo.toml", "server/*/Cargo.toml"):
        manifests.extend(sorted(repo_root.glob(pattern)))
    return [p for p in manifests if p.is_file()]


def inspect_manifests(
    repo_root: Path, errors: list[str]
) -> list[GitDepDecl]:
    decls: list[GitDepDecl] = []
    for manifest in collect_manifests(repo_root):
        rel = manifest.relative_to(repo_root).as_posix()
        data = tomllib.loads(manifest.read_text(encoding="utf-8"))

        # Rule 1a: forbid [patch] overrides for protected packages or official repos.
        patch = data.get("patch")
        if isinstance(patch, dict):
            for registry, entries in patch.items():
                if not isinstance(entries, dict):
                    continue
                for dep_key, spec in entries.items():
                    pkg_name = (
                        spec.get("package", dep_key)
                        if isinstance(spec, dict)
                        else dep_key
                    )
                    norm_reg = normalize_repo_url(str(registry))
                    if is_protected_pkg(pkg_name) or norm_reg in OFFICIAL_REPOS:
                        errors.append(
                            f"{rel}: forbidden [patch.\"{registry}\"] override for `{dep_key}`"
                        )

        # Inspect all dependency tables.
        for section, table in iter_dep_tables(data):
            for dep_key, spec in table.items():
                if not isinstance(spec, dict):
                    continue
                pkg_name = str(spec.get("package", dep_key))

                # Rule 1b: forbid local path overrides for protected packages.
                if is_protected_pkg(pkg_name) and "path" in spec:
                    errors.append(
                        f"{rel} [{section}]: forbidden local `path` override for `{dep_key}` (`{pkg_name}`)"
                    )

                if "git" not in spec:
                    continue

                raw_url = str(spec["git"])
                canonical = normalize_repo_url(raw_url)
                if canonical not in OFFICIAL_REPOS:
                    errors.append(
                        f"{rel} [{section}].{dep_key}: unauthorized git URL `{raw_url}`; "
                        f"expected one of {sorted(OFFICIAL_REPOS)}"
                    )
                    continue

                if "branch" in spec:
                    errors.append(
                        f"{rel} [{section}].{dep_key}: floating `branch = \"{spec['branch']}\"` is forbidden; "
                        "pin an explicit `tag = \"v...\"` or 40-char `rev = \"...\"`"
                    )
                    continue

                has_tag = "tag" in spec
                has_rev = "rev" in spec
                if has_tag == has_rev:
                    errors.append(
                        f"{rel} [{section}].{dep_key}: must specify exactly one of `tag = \"v...\"` or 40-char `rev = \"...\"`"
                    )
                    continue

                if has_tag:
                    ref_kind = "tag"
                    ref_value = str(spec["tag"])
                    if not TAG_RE.match(ref_value):
                        errors.append(
                            f"{rel} [{section}].{dep_key}: invalid tag `{ref_value}` (must match `v...`)"
                        )
                        continue
                else:
                    ref_kind = "rev"
                    ref_value = str(spec["rev"])
                    if not SHA40_RE.match(ref_value):
                        errors.append(
                            f"{rel} [{section}].{dep_key}: invalid rev `{ref_value}` (must be a 40-char lowercase hex SHA)"
                        )
                        continue

                decls.append(
                    GitDepDecl(
                        manifest=rel,
                        section=section,
                        dep_key=dep_key,
                        package_name=pkg_name,
                        raw_url=raw_url,
                        canonical_url=canonical,
                        ref_kind=ref_kind,
                        ref_value=ref_value,
                    )
                )
    return decls


def inspect_lockfile(
    lock_path: Path, repo_root: Path, errors: list[str]
) -> tuple[dict[str, set[str]], dict[str, tuple[str, str]]]:
    """Return:
    - repo_shas: canonical_url -> set of locked 40-char SHAs across all packages
    - pkg_locks: package_name -> (raw_url, sha) for git packages (first seen;
      duplicates with differing SHA are recorded as errors)
    """
    rel = lock_path.relative_to(repo_root).as_posix()
    data = tomllib.loads(lock_path.read_text(encoding="utf-8"))
    repo_shas: dict[str, set[str]] = {}
    pkg_locks: dict[str, tuple[str, str]] = {}

    for pkg in data.get("package", []):
        source = pkg.get("source")
        if not isinstance(source, str) or not source.startswith("git+"):
            continue
        name = str(pkg.get("name", "<unknown>"))
        m = LOCK_GIT_RE.match(source)
        if not m:
            errors.append(f"{rel}: unrecognized git source format for `{name}`: `{source}`")
            continue
        raw_url, sha = m.group(1), m.group(2)
        canonical = normalize_repo_url(raw_url)
        if canonical not in OFFICIAL_REPOS:
            errors.append(
                f"{rel}: package `{name}` uses unauthorized git source `{raw_url}`"
            )
            continue
        repo_shas.setdefault(canonical, set()).add(sha)
        prev = pkg_locks.get(name)
        if prev is not None and prev[1] != sha:
            errors.append(
                f"{rel}: package `{name}` is locked to multiple git SHAs: {prev[1]} vs {sha}"
            )
        else:
            pkg_locks[name] = (raw_url, sha)

    for canonical, shas in sorted(repo_shas.items()):
        if len(shas) > 1:
            errors.append(
                f"{rel}: packages from `{canonical}` are locked to multiple SHAs: {sorted(shas)}"
            )

    return repo_shas, pkg_locks


def verify_upstream_tag(official_git_url: str, tag: str, locked_sha: str) -> str | None:
    proc = subprocess.run(
        [
            "git",
            "ls-remote",
            "--tags",
            official_git_url,
            f"refs/tags/{tag}",
            f"refs/tags/{tag}^{{}}",
        ],
        capture_output=True,
        text=True,
        check=False,
    )
    if proc.returncode != 0:
        return (
            f"git ls-remote failed for {official_git_url} tag `{tag}`: "
            f"{proc.stderr.strip()}"
        )
    direct_sha: str | None = None
    peeled_sha: str | None = None
    for line in proc.stdout.splitlines():
        parts = line.split()
        if len(parts) != 2:
            continue
        sha, ref = parts
        if ref == f"refs/tags/{tag}":
            direct_sha = sha
        elif ref == f"refs/tags/{tag}^{{}}":
            peeled_sha = sha
    resolved = peeled_sha or direct_sha
    if not resolved:
        return f"tag `{tag}` does not exist on official upstream {official_git_url}"
    if resolved != locked_sha:
        return (
            f"tag `{tag}` on {official_git_url} resolves to {resolved}, "
            f"but Cargo.lock pins {locked_sha}"
        )
    return None


def verify_upstream_rev(official_git_url: str, rev: str) -> str | None:
    with tempfile.TemporaryDirectory(prefix="misarin-dep-verify-") as tmpdir:
        init = subprocess.run(
            ["git", "init", "--bare", "--quiet", tmpdir],
            capture_output=True,
            text=True,
            check=False,
        )
        if init.returncode != 0:
            return f"git init --bare failed: {init.stderr.strip()}"

        def run_git(*args: str) -> subprocess.CompletedProcess[str]:
            return subprocess.run(
                ["git", f"--git-dir={tmpdir}", *args],
                capture_output=True,
                text=True,
                check=False,
            )

        fetch_head = run_git(
            "fetch",
            "--quiet",
            "--filter=blob:none",
            "--no-tags",
            official_git_url,
            "HEAD",
        )
        if fetch_head.returncode != 0:
            return (
                f"git fetch HEAD failed for {official_git_url}: "
                f"{fetch_head.stderr.strip()}"
            )

        anc_head = run_git("merge-base", "--is-ancestor", rev, "FETCH_HEAD")
        if anc_head.returncode == 0:
            return None

        # Fallback: allow commits that are ancestors of an official v* release tag.
        fetch_tags = run_git(
            "fetch",
            "--quiet",
            "--filter=blob:none",
            official_git_url,
            "refs/tags/v*:refs/tags/v*",
        )
        if fetch_tags.returncode == 0:
            tag_list = run_git("for-each-ref", "--format=%(refname)", "refs/tags/v*")
            if tag_list.returncode == 0:
                for tag_ref in tag_list.stdout.splitlines():
                    tag_ref = tag_ref.strip()
                    if not tag_ref:
                        continue
                    anc_tag = run_git("merge-base", "--is-ancestor", rev, tag_ref)
                    if anc_tag.returncode == 0:
                        return None

        return (
            f"commit `{rev}` is NOT an ancestor of upstream HEAD or any official "
            f"`refs/tags/v*` tag on {official_git_url}"
        )


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Verify official upstream Git dependencies and Cargo.lock pins."
    )
    parser.add_argument(
        "--offline",
        action="store_true",
        help="Skip online GitHub provenance checks (ls-remote / fetch).",
    )
    parser.add_argument(
        "--print-bern-url",
        action="store_true",
        help="Print the locked official Bern Git repository URL from Cargo.lock and exit.",
    )
    parser.add_argument(
        "--print-bern-rev",
        action="store_true",
        help="Print the locked 40-char Bern commit SHA from Cargo.lock and exit.",
    )
    args = parser.parse_args()

    if args.print_bern_url and args.print_bern_rev:
        print("error: pass only one of --print-bern-url or --print-bern-rev", file=sys.stderr)
        return 2

    repo_root = Path(__file__).resolve().parent.parent
    errors: list[str] = []

    decls = inspect_manifests(repo_root, errors)

    root_lock = repo_root / "Cargo.lock"
    if not root_lock.is_file():
        errors.append("Cargo.lock not found at repository root")
        repo_shas: dict[str, set[str]] = {}
        pkg_locks: dict[str, tuple[str, str]] = {}
    else:
        repo_shas, pkg_locks = inspect_lockfile(root_lock, repo_root, errors)

    # Also ensure standalone server/plugin-mirror/Cargo.lock has no unauthorized git deps.
    mirror_lock = repo_root / "server/plugin-mirror/Cargo.lock"
    if mirror_lock.is_file():
        inspect_lockfile(mirror_lock, repo_root, errors)

    # Rule 4: verify bern & bern-script agree, and all manifest declarations align with Cargo.lock.
    bern_decls = [d for d in decls if d.package_name == "bern"]
    bern_script_decls = [d for d in decls if d.package_name == "bern-script"]
    if not bern_decls:
        errors.append("Cargo.toml: missing `bern` git dependency declaration")
    if not bern_script_decls:
        errors.append("Cargo.toml: missing `bern-script` git dependency declaration")

    bern_pins = {
        (d.canonical_url, d.ref_kind, d.ref_value)
        for d in (*bern_decls, *bern_script_decls)
    }
    if len(bern_pins) > 1:
        errors.append(
            f"`bern` and `bern-script` pins diverge across manifests: {sorted(bern_pins)}"
        )

    for decl in decls:
        locked_set = repo_shas.get(decl.canonical_url, set())
        if not locked_set:
            errors.append(
                f"{decl.manifest} [{decl.section}].{decl.dep_key}: "
                f"no locked package from `{decl.canonical_url}` found in Cargo.lock"
            )
            continue
        if len(locked_set) == 1:
            locked_sha = next(iter(locked_set))
            if decl.ref_kind == "rev" and decl.ref_value != locked_sha:
                errors.append(
                    f"{decl.manifest} [{decl.section}].{decl.dep_key}: "
                    f"manifest rev `{decl.ref_value}` != Cargo.lock SHA `{locked_sha}`"
                )

    if "bern" not in pkg_locks:
        errors.append("Cargo.lock: missing locked `bern` git package")

    if errors:
        for err in errors:
            print(f"ERROR: {err}", file=sys.stderr)
        return 1

    bern_url, bern_rev = pkg_locks["bern"]
    if args.print_bern_url:
        print(bern_url)
        return 0
    if args.print_bern_rev:
        print(bern_rev)
        return 0

    # Rule 5: online upstream provenance verification.
    if not args.offline:
        seen_checks: set[tuple[str, str, str, str]] = set()
        for decl in decls:
            locked_sha = next(iter(repo_shas[decl.canonical_url]))
            key = (decl.canonical_url, decl.ref_kind, decl.ref_value, locked_sha)
            if key in seen_checks:
                continue
            seen_checks.add(key)
            official_git_url = OFFICIAL_REPOS[decl.canonical_url]
            if decl.ref_kind == "tag":
                err = verify_upstream_tag(official_git_url, decl.ref_value, locked_sha)
            else:
                err = verify_upstream_rev(official_git_url, decl.ref_value)
            if err:
                errors.append(f"{decl.manifest} [{decl.section}].{decl.dep_key}: {err}")

    if errors:
        for err in errors:
            print(f"ERROR: {err}", file=sys.stderr)
        return 1

    mode = "offline" if args.offline else "online"
    summary = ", ".join(
        f"{url.rsplit('/', 1)[-1]}@{next(iter(shas))[:12]}"
        for url, shas in sorted(repo_shas.items())
    )
    print(f"OK ({mode}): verified official upstream Git dependencies ({summary})")
    return 0


if __name__ == "__main__":
    sys.exit(main())
