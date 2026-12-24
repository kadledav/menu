#!/usr/bin/env python3
"""Fails if anything pinned in the repository was released less than --days
(default 5) ago, is not pinned, or cannot be dated.

Checked: crates of Cargo.lock (transitive ones included), the Rust release of
rust-toolchain.toml, `FROM` images, apt packages and the Debian snapshot of the
Dockerfile, and in .github/workflows every `uses:` (commit SHA with its tag),
`runs-on:`, `cargo install` and `image:tag@digest` reference; `image:` lines of
deploy/*.yml. It catches accidents, not someone who sets out to hide a
dependency. Set GITHUB_TOKEN to raise the GitHub API rate limit.
Standard library only.
"""

from __future__ import annotations

import argparse
import datetime as dt
import json
import os
import re
import sys
import time
import tomllib
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CRATES_IO = "registry+https://github.com/rust-lang/crates.io-index"
# Built from this repository, so not a third-party dependency.
OWN_IMAGE = "ghcr.io/kadledav/menu"
ARCHES = ("amd64", "arm64")
IMAGE_REF = re.compile(r"(?P<name>[a-z0-9./_-]+):(?P<tag>[A-Za-z0-9_.-]+)@(?P<digest>sha256:[0-9a-f]{64})")
USES = re.compile(
    r"^\s*(?:-\s+)?uses:\s+(?:(?P<local>\./\S+)|(?P<repo>[\w.-]+/[\w.-]+)(?:/[\w./-]+)?@(?P<sha>[0-9a-f]{40})"
    r"\s+#\s+(?P<tag>v\d+\.\d+\.\d+))\s*$"
)
# With the lock file of the tool, nothing in it is younger than the tool itself.
TOOL = re.compile(r"cargo install --locked (?P<name>[\w-]+) --version (?P<version>\d+\.\d+\.\d+)\s*$")
APT_PIN = re.compile(r"^(?P<package>[a-z0-9][a-z0-9+.-]+)=(?P<version>[0-9A-Za-z.+~:-]+)$")
SNAPSHOT = re.compile(r"https://snapshot\.debian\.org/archive/debian/(\d{8}T\d{6}Z)")
MANIFEST_TYPES = ", ".join(
    f"application/vnd.{kind}+json"
    for kind in ("oci.image.index.v1", "docker.distribution.manifest.list.v2",
                 "oci.image.manifest.v1", "docker.distribution.manifest.v2")
)


class Unknown(Exception):
    """A release that cannot be dated; the check fails."""


def fetch(url: str, headers: dict[str, str] | None = None) -> bytes:
    headers = {"User-Agent": "dep-age-check/1.0", **(headers or {})}
    for attempt in range(4):
        try:
            with urllib.request.urlopen(urllib.request.Request(url, headers=headers), timeout=60) as response:
                return response.read()
        except urllib.error.HTTPError as error:
            if error.code not in (429, 500, 502, 503, 504) or attempt == 3:
                raise
        except (urllib.error.URLError, TimeoutError):
            if attempt == 3:
                raise
        time.sleep(2 ** (attempt + 1))
    raise Unknown(url)


def timestamp(text: str) -> dt.datetime:
    return dt.datetime.fromisoformat(text.replace("Z", "+00:00"))


def end_of_day(day: str) -> dt.datetime:
    return dt.datetime.combine(dt.date.fromisoformat(day), dt.time.max, dt.timezone.utc)


def crate_date(name: str, version: str) -> dt.datetime:
    time.sleep(1)  # crates.io asks for at most one request per second
    return timestamp(json.loads(fetch(f"https://crates.io/api/v1/crates/{name}/{version}"))["version"]["created_at"])


def rust_date(version: str) -> dt.datetime:
    manifest = fetch(f"https://static.rust-lang.org/dist/channel-rust-{version}.toml").decode()
    return end_of_day(tomllib.loads(manifest)["date"])


def github(path: str) -> dict:
    headers = {"Accept": "application/vnd.github+json"}
    if token := os.environ.get("GITHUB_TOKEN"):
        headers["Authorization"] = f"Bearer {token}"
    return json.loads(fetch(f"https://api.github.com{path}", headers))


def action_date(repo: str, sha: str, tag: str) -> dt.datetime:
    """The latest of commit, tag and release date; the tag must name the SHA."""
    target = github(f"/repos/{repo}/git/ref/tags/{tag}")["object"]
    dates = []
    if target["type"] == "tag":
        annotated = github(f"/repos/{repo}/git/tags/{target['sha']}")
        dates.append(timestamp(annotated["tagger"]["date"]))
        target = annotated["object"]
    if target["sha"] != sha:
        raise Unknown(f"tag {tag} is {target['sha']}, not the pinned {sha}")
    dates.append(timestamp(github(f"/repos/{repo}/commits/{sha}")["commit"]["committer"]["date"]))
    try:
        dates.append(timestamp(github(f"/repos/{repo}/releases/tags/{tag}")["published_at"]))
    except urllib.error.HTTPError as error:
        if error.code != 404:
            raise
    return max(dates)


def image_date(name: str, digest: str) -> dt.datetime:
    """gcr.io's upload time; elsewhere the newest `created` of the configs."""
    first, _, rest = name.partition("/")
    if first == "gcr.io":
        info = json.loads(fetch(f"https://gcr.io/v2/{rest}/tags/list"))["manifest"][digest]
        return dt.datetime.fromtimestamp(int(info["timeUploadedMs"]) / 1000, dt.timezone.utc)
    if "." in first:
        raise Unknown(f"registry {first} is not supported")
    repo = name if "/" in name else f"library/{name}"
    token = json.loads(fetch(
        f"https://auth.docker.io/token?service=registry.docker.io&scope=repository:{repo}:pull"))["token"]

    def get(path: str) -> dict:
        class NoForward(urllib.request.HTTPRedirectHandler):
            # Blob storage rejects requests that carry the registry token.
            def redirect_request(self, req, fp, code, msg, headers, newurl):
                return urllib.request.Request(newurl, headers={"User-Agent": "dep-age-check/1.0"})

        request = urllib.request.Request(
            f"https://registry-1.docker.io/v2/{repo}/{path}",
            headers={"Authorization": f"Bearer {token}", "Accept": MANIFEST_TYPES, "User-Agent": "dep-age-check/1.0"},
        )
        with urllib.request.build_opener(NoForward).open(request, timeout=60) as response:
            return json.loads(response.read())

    top = get(f"manifests/{digest}")
    manifests = [
        get(f"manifests/{m['digest']}") for m in top.get("manifests", [])
        if m.get("platform", {}).get("os") not in (None, "unknown")
    ] or [top]
    created = max(timestamp(get(f"blobs/{m['config']['digest']}")["created"]) for m in manifests)
    if created.year < 2015:
        raise Unknown("the image has no real creation date")
    return created


def debian_date(package: str, version: str) -> dt.datetime:
    """When the package first was in the archive, for the later architecture."""
    data = json.loads(fetch(
        f"https://snapshot.debian.org/mr/binary/{urllib.parse.quote(package)}/"
        f"{urllib.parse.quote(version)}/binfiles?fileinfo=1"))
    dates = []
    for arch in ARCHES:
        seen = [
            info["first_seen"]
            for item in data["result"] if item["architecture"] in (arch, "all")
            for info in data["fileinfo"][item["hash"]] if info["archive_name"] in ("debian", "debian-security")
        ]
        if not seen:
            raise Unknown(f"not in the Debian archive for {arch}")
        dates.append(timestamp(min(seen)))
    return max(dates)


def collect(problems: list[str]) -> dict[str, object]:
    """Every pin as {label: lookup of its date}."""
    pins: dict[str, object] = {}

    def image(match: re.Match) -> None:
        name, tag, digest = match["name"], match["tag"], match["digest"]
        pins[f"image {name}:{tag}@{digest[:19]}"] = lambda: image_date(name, digest)

    for package in tomllib.loads((ROOT / "Cargo.lock").read_text())["package"]:
        name, version, source = package["name"], package["version"], package.get("source")
        if source == CRATES_IO:
            pins[f"crate {name} {version}"] = lambda n=name, v=version: crate_date(n, v)
        elif source is not None or name != "menu":
            problems.append(f"Cargo.lock: {name} {version} does not come from crates.io")

    rust = tomllib.loads((ROOT / "rust-toolchain.toml").read_text())["toolchain"]["channel"]
    if re.fullmatch(r"\d+\.\d+\.\d+", rust):
        pins[f"Rust {rust}"] = lambda: rust_date(rust)
    else:
        problems.append(f"rust-toolchain.toml: channel {rust} is not an exact release")

    # Dockerfile, with continued lines joined and comments dropped.
    text = "\n".join(l for l in (ROOT / "Dockerfile").read_text().splitlines() if not l.lstrip().startswith("#"))
    text = text.replace("\\\n", " ")
    stages: set[str] = set()
    for line in text.splitlines():
        words = line.split()
        if words and words[0].upper() == "FROM":
            source = next(w for w in words[1:] if not w.startswith("--"))
            if match := IMAGE_REF.fullmatch(source):
                image(match)
                if match["name"] == "rust" and not match["tag"].startswith(f"{rust}-"):
                    problems.append(f"Dockerfile: {source} is not Rust {rust} of rust-toolchain.toml")
            elif source not in stages and source != "scratch":
                problems.append(f"Dockerfile: FROM {source} is not pinned by tag and digest")
            if len(words) >= 3 and words[-2].upper() == "AS":
                stages.add(words[-1])
    for arguments in re.findall(r"apt-get install([^&|;)\"]*)", text):
        for word in arguments.split():
            if match := APT_PIN.match(word):
                package, version = match["package"], match["version"]
                pins[f"apt {package} {version}"] = lambda p=package, v=version: debian_date(p, v)
            elif not word.startswith("-"):
                problems.append(f"Dockerfile: apt package {word} has no exact version")
    snapshots = SNAPSHOT.findall(text)
    if "apt-get install" in text and not snapshots:
        problems.append("Dockerfile: apt must use a snapshot.debian.org archive")
    for stamp in snapshots:
        pins[f"Debian snapshot {stamp}"] = lambda s=stamp: dt.datetime.strptime(
            s, "%Y%m%dT%H%M%SZ").replace(tzinfo=dt.timezone.utc)

    for path in sorted((ROOT / ".github" / "workflows").glob("*.y*ml")):
        for number, line in enumerate(path.read_text().splitlines(), 1):
            where = f"{path.name}:{number}"
            line = "" if line.lstrip().startswith("#") else line
            for match in IMAGE_REF.finditer(line):
                image(match)
            if re.match(r"\s*(-\s+)?uses:", line):
                match = USES.match(line)
                if not match:
                    problems.append(f"{where}: pin the action as owner/repo@<commit SHA> # vX.Y.Z")
                elif not match["local"]:
                    repo, sha, tag = match["repo"], match["sha"], match["tag"]
                    pins[f"action {repo} {tag}"] = lambda r=repo, s=sha, t=tag: action_date(r, s, t)
            if "cargo install" in line:
                if match := TOOL.search(line):
                    name, version = match["name"], match["version"]
                    pins[f"tool {name} {version}"] = lambda n=name, v=version: crate_date(n, v)
                else:
                    problems.append(f"{where}: write cargo install --locked NAME --version X.Y.Z")
            if re.search(r"runs-on:.*latest|runner:.*latest", line):
                problems.append(f"{where}: use a versioned runner label")

    for path in sorted((ROOT / "deploy").glob("*.y*ml")):
        for reference in re.findall(r"^\s*image:\s*(\S+)", path.read_text(), re.M):
            if reference.startswith(f"{OWN_IMAGE}:"):
                continue
            if match := IMAGE_REF.fullmatch(reference):
                image(match)
            else:
                problems.append(f"{path.name}: image {reference} is not pinned by tag and digest")
    return pins


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--days", type=int, default=5, help="minimal age of a release (default: %(default)s)")
    args = parser.parse_args()
    problems: list[str] = []
    pins = collect(problems)
    limit = dt.datetime.now(dt.timezone.utc) - dt.timedelta(days=args.days)
    for label, lookup in pins.items():
        try:
            published = lookup()
        except (Unknown, urllib.error.URLError, TimeoutError, KeyError, ValueError) as error:
            problems.append(f"{label}: cannot be dated: {error}")
            continue
        if published > limit:
            problems.append(f"{label}: released {published:%Y-%m-%d}, younger than {args.days} days")
        elif not label.startswith("crate "):
            print(f"ok: {label} ({published:%Y-%m-%d})")
    for problem in problems:
        print(f"FAIL: {problem}")
    print(f"dep-age: {len(pins)} pins checked, {len(problems)} problem(s)")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
