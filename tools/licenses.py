#!/usr/bin/env python3
"""Third-party notices of what is linked into the `menu` binary.

    python3 tools/licenses.py           write THIRD-PARTY-NOTICES.txt
    python3 tools/licenses.py --check   fail if it or the image label is stale

Crates are the normal dependencies on the two release targets, from
`cargo metadata --locked`. For `A OR B` the first of PREFERENCE is taken, the
licence texts come from the crate's sources. The Rust standard library, musl,
LLVM libunwind and the bundled SQLite are listed besides the crates.
Standard library only (and cargo).
"""

from __future__ import annotations

import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
NOTICES = ROOT / "THIRD-PARTY-NOTICES.txt"
DOCKERFILE = ROOT / "Dockerfile"
PACKAGE = "menu"
TARGETS = ["x86_64-unknown-linux-musl", "aarch64-unknown-linux-musl"]
PREFERENCE = ["MIT", "Apache-2.0", "BSD-3-Clause", "Zlib", "Unicode-3.0", "Unlicense"]
# File names that hold licence texts, and how to tell which licence.
LICENCE_FILE = re.compile(r"^(licen[cs]e|copying|copyright|notice|unlicense)([-._].*)?$", re.I)
MARKERS = {
    "MIT": r"Permission is hereby granted, free of charge",
    "Apache-2.0": r"Apache License,?\s+Version 2\.0",
    "BSD-3-Clause": r"Redistribution and use in source and binary forms",
    "Zlib": r"provided ['‘]as-is['’]",
    "Unicode-3.0": r"UNICODE LICENSE V3",
    "Unlicense": r"free and unencumbered software released into the public domain",
}
MIT_TEXT = """\
MIT License

Copyright (c) {holders}

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and
associated documentation files (the "Software"), to deal in the Software without restriction, including
without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the
following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial
portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT
LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO
EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER
IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE
USE OR OTHER DEALINGS IN THE SOFTWARE.
"""
SQLITE_TEXT = """\
SQLite is in the public domain (https://sqlite.org/copyright.html).
"""
LLVM_EXCEPTION = """\
---- LLVM Exceptions to the Apache 2.0 License ----

As an exception, if, as a result of your compiling your source code, portions
of this Software are embedded into an Object form of such source code, you
may redistribute such embedded portions in such Object form without complying
with the conditions of Sections 4(a), 4(b) and 4(d) of the License.

In addition, if you combine or link compiled forms of this Software with
software that is licensed under the GPLv2 ("Combined Software") and if a
court of competent jurisdiction determines that the patent provision (Section
3), the indemnity provision (Section 9) or other Section of the License
conflicts with the conditions of the GPLv2, you may retroactively and
prospectively choose to deem waived or otherwise exclude such Section(s) of
the License, but only in their entirety and only with respect to the Combined
Software.
"""


def choose(expression: str) -> list[str]:
    """One option of every OR (best by PREFERENCE), every operand of AND.
    Understands the forms crates use: `A OR B`, `A/B`, `(A OR B) AND C`."""
    chosen: list[str] = []
    for part in re.split(r"\s+AND\s+", expression):
        options = [o.strip() for o in re.split(r"\s+OR\s+|/", part.strip().strip("()"))]
        known = [o for o in options if o in PREFERENCE]
        if not known:
            raise ValueError(f"no acceptable licence in {expression!r}")
        chosen.append(min(known, key=PREFERENCE.index))
    return sorted(set(chosen), key=PREFERENCE.index)


def texts_of(package: dict, chosen: list[str]) -> list[str]:
    directory = Path(package["manifest_path"]).parent
    files = [
        f.read_text(encoding="utf-8", errors="replace")
        for f in sorted(directory.iterdir())
        if f.is_file() and LICENCE_FILE.match(f.name)
    ]
    texts: list[str] = []
    for licence in chosen:
        found = [t for t in files if re.search(MARKERS[licence], t, re.I)]
        if not found:
            if licence != "MIT":
                raise ValueError(f"{package['name']}: no {licence} text in the crate")
            holders = ", ".join(re.sub(r"\s*<[^>]*>", "", a) for a in package["authors"])
            found = [MIT_TEXT.format(holders=holders or f"the {package['name']} authors")]
        texts += [t for t in found if t not in texts]
    return texts


def shipped_packages() -> list[dict]:
    args = ["cargo", "metadata", "--locked", "--format-version", "1"]
    for target in TARGETS:
        args += ["--filter-platform", target]
    metadata = json.loads(subprocess.run(args, cwd=ROOT, check=True, capture_output=True, text=True).stdout)
    packages = {p["id"]: p for p in metadata["packages"]}
    nodes = {n["id"]: n for n in metadata["resolve"]["nodes"]}
    seen: set[str] = set()
    stack = [i for i in metadata["workspace_members"] if packages[i]["name"] == PACKAGE]
    while stack:
        current = stack.pop()
        if current not in seen:
            seen.add(current)
            stack += [d["pkg"] for d in nodes[current]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
    return sorted(
        (packages[i] for i in seen if packages[i]["source"] is not None),
        key=lambda p: (p["name"], p["version"]),
    )


def generate() -> tuple[str, str]:
    """The notices file and the combined licence expression."""
    packages = shipped_packages()
    components = [
        (f"{p['name']} {p['version']}", p["license"], choose(p["license"]), texts_of(p, choose(p["license"])))
        for p in packages
    ]
    components += [
        ("Rust standard library", "MIT OR Apache-2.0", ["MIT"],
         [MIT_TEXT.format(holders="The Rust Project Contributors")]),
        ("musl libc", "MIT", ["MIT"], [MIT_TEXT.format(holders="2005-2020 Rich Felker, et al.")]),
        ("LLVM libunwind", "Apache-2.0 WITH LLVM-exception", ["Apache-2.0 WITH LLVM-exception"], [LLVM_EXCEPTION]),
        ("SQLite (bundled by libsqlite3-sys)", "public domain", [], [SQLITE_TEXT]),
    ]
    order = [*PREFERENCE, "Apache-2.0 WITH LLVM-exception"]
    used = sorted({i for c in components for i in c[2]} - {"MIT"}, key=order.index)
    expression = " AND ".join(["MIT", *used])
    lines = [
        "THIRD-PARTY NOTICES of the menu binary and container image",
        "",
        "Generated by tools/licenses.py from Cargo.lock; do not edit by hand.",
        f"Combined licence expression: {expression}",
        "(the project's own code: MIT, see LICENSE)",
        "",
        "Components (name, version, licence expression -> licence(s) used):",
        "",
    ]
    lines += [f"  {name}: {offered} -> {' AND '.join(chosen) or offered}" for name, offered, chosen, _ in components]
    groups: dict[str, tuple[str, list[str]]] = {}
    for name, _, _, texts in components:
        for text in texts:
            groups.setdefault(" ".join(text.split()), (text, []))[1].append(name)
    for text, users in groups.values():
        body = "\n".join(line.rstrip() for line in text.replace("\r", "").strip("\n").split("\n"))
        lines += ["", "=" * 78, "Used by: " + ", ".join(users), "=" * 78, "", body]
    return "\n".join(lines) + "\n", expression


def main(argv: list[str]) -> int:
    try:
        text, expression = generate()
    except subprocess.CalledProcessError as error:
        print(f"FAIL: {' '.join(error.cmd[:2])} exited {error.returncode}:\n{error.stderr.strip()}")
        return 1
    if argv != ["--check"]:
        NOTICES.write_text(text, encoding="utf-8")
        print(f"wrote {NOTICES.name}; combined licence {expression}")
        return 0
    problems = []
    if not NOTICES.is_file() or NOTICES.read_text(encoding="utf-8") != text:
        problems.append(f"{NOTICES.name} is stale: run python3 tools/licenses.py and commit it")
    label = f'org.opencontainers.image.licenses="{expression}"'
    if label not in DOCKERFILE.read_text():
        problems.append(f"Dockerfile must carry {label}")
    for problem in problems:
        print(f"FAIL: {problem}")
    print(f"licenses: {expression}; {len(problems)} problem(s)")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
