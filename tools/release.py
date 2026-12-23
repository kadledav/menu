#!/usr/bin/env python3
"""The release steps of .github/workflows/release.yml.

    release.py check vX.Y.Z           the tag matches Cargo.toml, the commit is on main
    release.py publish X.Y.Z D1 D2    one index X.Y.Z of the two pushed images
    release.py notes vX.Y.Z DIGEST    the reference into the summary and release notes

An existing version tag is never moved. Standard library only.
"""

from __future__ import annotations

import json
import os
import re
import subprocess
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
IMAGE = "ghcr.io/kadledav/menu"
DIGEST = re.compile(r"sha256:[0-9a-f]{64}")


def run(*args: str) -> subprocess.CompletedProcess:
    return subprocess.run(args, cwd=ROOT, capture_output=True, text=True, timeout=600)


def output(*args: str) -> str:
    result = run(*args)
    if result.returncode != 0:
        sys.exit(f"{' '.join(args[:4])} failed: {result.stderr.strip()}")
    return result.stdout.strip()


def emit(variable: str, line: str) -> None:
    """Appends to the file GitHub names in `variable`, else prints."""
    if path := os.environ.get(variable):
        with open(path, "a", encoding="utf-8") as file:
            file.write(line + "\n")
    else:
        print(line)


def check(tag: str) -> None:
    match = re.fullmatch(r"v((?:0|[1-9]\d*)\.(?:0|[1-9]\d*)\.(?:0|[1-9]\d*))", tag)
    if not match:
        sys.exit(f"tag {tag} is not vX.Y.Z")
    version = tomllib.loads((ROOT / "Cargo.toml").read_text())["package"]["version"]
    if match[1] != version:
        sys.exit(f"tag {tag} differs from version {version} in Cargo.toml")
    if run("git", "merge-base", "--is-ancestor", "HEAD", "origin/main").returncode != 0:
        sys.exit("the tagged commit is not on main")
    emit("GITHUB_OUTPUT", f"version={version}")


def existing_index(reference: str) -> tuple[str, set[str]] | None:
    """(digest, child digests) of a tag, None when it does not exist."""
    result = run("docker", "buildx", "imagetools", "inspect", "--raw", reference)
    if result.returncode != 0:
        if re.search(r"not found|manifest unknown", result.stderr, re.I):
            return None
        sys.exit(f"cannot tell whether {reference} exists: {result.stderr.strip()}")
    digest = output("docker", "buildx", "imagetools", "inspect", reference, "--format", "{{.Manifest.Digest}}")
    return digest, {m["digest"] for m in json.loads(result.stdout).get("manifests", [])}


def publish(version: str, images: list[str]) -> None:
    if len(images) != 2 or not all(DIGEST.fullmatch(d) for d in images):
        sys.exit(f"expected the digests of both platforms, got {images}")
    reference = f"{IMAGE}:{version}"
    found = existing_index(reference)
    if found is None:
        output("docker", "buildx", "imagetools", "create", "--tag", reference, *(f"{IMAGE}@{d}" for d in images))
        found = existing_index(reference)
    # A re-run of this job finds its own index; anything else stays untouched.
    if found is None or found[1] != set(images):
        sys.exit(f"{reference} already exists with other images; it is not moved. "
                 "To finish an interrupted release, re-run only the failed jobs")
    emit("GITHUB_OUTPUT", f"digest={found[0]}")


def notes(tag: str, digest: str) -> None:
    if not DIGEST.fullmatch(digest):
        sys.exit(f"not a digest: {digest}")
    reference = f"{tag.removeprefix('v')}@{digest}"
    block = f"Image (linux/amd64, linux/arm64), deploy by tag and digest:\n\n    {IMAGE}:{reference}\n"
    emit("GITHUB_STEP_SUMMARY", f"### {reference}\n\n{block}")
    view = run("gh", "release", "view", tag, "--json", "body", "--jq", ".body")
    if view.returncode != 0:
        if "not found" not in view.stderr.lower():
            sys.exit(f"gh release view failed: {view.stderr.strip()}")
        output("gh", "release", "create", tag, "--title", tag, "--notes", block, "--verify-tag")
    elif reference not in view.stdout:
        output("gh", "release", "edit", tag, "--notes", f"{view.stdout.rstrip()}\n\n{block}".lstrip())


def main(argv: list[str]) -> None:
    match argv:
        case ["check", tag]:
            check(tag)
        case ["publish", version, *digests]:
            publish(version, digests)
        case ["notes", tag, digest]:
            notes(tag, digest)
        case _:
            sys.exit(__doc__)


if __name__ == "__main__":
    main(sys.argv[1:])
