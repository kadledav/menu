#!/usr/bin/env python3
"""Smoke test of the menu image: python3 tools/image-smoke.py <image> [--port N]

Runs the locally built image as Compose does (read-only root, no capabilities,
no-new-privileges, only /data writable), as its default user on a fresh named
volume and as another user that owns its data directory. Checks non-root,
health, login, a database write, and that the data survives a restart and a
new container. Works with Docker and Podman; removes what it creates.
Standard library only.
"""

from __future__ import annotations

import argparse
import json
import re
import secrets
import subprocess
import sys
import time
import urllib.error
import urllib.request
from pathlib import Path

DEFAULT_USER = "65532:65532"
OTHER_USER = "3105:3105"
HOST = "menu.example.com"
HARDENING = ["--read-only", "--cap-drop", "ALL", "--security-opt", "no-new-privileges"]
PREFIX = f"menu-smoke-{secrets.token_hex(3)}"
# Never through a proxy of the environment.
OPENER = urllib.request.build_opener(urllib.request.ProxyHandler({}))


class Failed(Exception):
    pass


def docker(*args: str, check: bool = True) -> subprocess.CompletedProcess:
    result = subprocess.run(["docker", *args], capture_output=True, text=True, timeout=600)
    if check and result.returncode != 0:
        raise Failed(f"docker {' '.join(args[:2])}: {(result.stderr + result.stdout).strip()[-500:]}")
    return result


def expect(condition: bool, message: str, detail: object = "") -> None:
    if not condition:
        raise Failed(f"{message}: {detail}")
    print(f"ok: {message}", flush=True)


class App:
    def __init__(self, port: int) -> None:
        self.base = f"http://127.0.0.1:{port}"
        self.cookie = ""

    def call(self, method: str, path: str, body: object = None) -> tuple[int, str, bytes]:
        """Status, Set-Cookie and body."""
        headers = {"Host": HOST, "Content-Type": "application/json", "Cookie": self.cookie}
        data = None if body is None else json.dumps(body).encode()
        request = urllib.request.Request(self.base + path, data=data, method=method, headers=headers)
        try:
            with OPENER.open(request, timeout=10) as response:
                return response.status, response.headers.get("Set-Cookie", ""), response.read()
        except urllib.error.HTTPError as error:
            return error.code, "", error.read()

    def wait(self) -> None:
        deadline = time.monotonic() + 60
        while time.monotonic() < deadline:
            try:
                if self.call("GET", "/healthz")[0] == 200:
                    return
            except OSError:
                pass
            time.sleep(0.3)
        raise Failed("the app did not become healthy")

    def meal_names(self) -> list[str]:
        status, _, body = self.call("GET", "/api/meals")
        if status != 200:
            raise Failed(f"GET /api/meals: {status} {body[:200]!r}")
        return [meal["name"] for meal in json.loads(body)]


def process_uids(name: str) -> set[str]:
    podman = "podman" in docker("version").stdout.lower()
    listing = docker("top", name, "pid", "uid") if podman else docker("top", name, "-eo", "pid,uid")
    return {line.split()[1] for line in listing.stdout.splitlines()[1:] if line.split()}


def build_image() -> str:
    """The pinned image of the build stage: it has a shell for preparing a
    data directory owned by another user."""
    dockerfile = (Path(__file__).resolve().parent.parent / "Dockerfile").read_text()
    return re.search(r"^FROM (\S+) AS build", dockerfile, re.M)[1]


def check_image(image: str) -> None:
    inspected = json.loads(docker("image", "inspect", image).stdout)[0]
    config = inspected["Config"]
    expect(config.get("User") == DEFAULT_USER, "the image user is not root", config.get("User"))
    expect("/data" in (config.get("Volumes") or {}), "/data is a volume", config.get("Volumes"))
    # Docker keeps it in the configuration, Podman beside it.
    healthcheck = (config.get("Healthcheck") or inspected.get("Healthcheck") or {}).get("Test")
    expect(healthcheck == ["CMD", "/menu", "healthcheck"], "the image has its healthcheck", healthcheck)
    shell = docker("run", "--rm", "--pull=never", "--entrypoint", "/bin/sh", image, "-c", "true", check=False)
    expect(shell.returncode != 0, "there is no shell in the image")
    refused = docker("run", "--rm", "--pull=never", *HARDENING, "--network", "none", image, check=False)
    expect(refused.returncode != 0 and "MENU_PASSWORD" in refused.stdout + refused.stderr,
           "it refuses to start without a password", refused.stdout + refused.stderr)


def check_user(image: str, user: str | None, port: int) -> None:
    """One data volume through two containers; `user` None is the image's own."""
    uid = (user or DEFAULT_USER).split(":")[0]
    name = f"{PREFIX}-{uid}"
    password = f"test-{secrets.token_hex(12)}"
    run = ["run", "-d", "--pull=never", "--name", name, *HARDENING, "-p", f"127.0.0.1:{port}:8080",
           "-v", f"{name}:/data", "-e", f"MENU_PASSWORD={password}", "-e", f"MENU_PUBLIC_HOST={HOST}"]
    if user:
        run += ["--user", user]
    docker("volume", "create", name)
    try:
        if user:
            # A data directory owned by that user; the marker file keeps the
            # engine from resetting an empty volume to the image's owner.
            docker("run", "--rm", "--network", "none", "--user", "0:0", "-v", f"{name}:/data", build_image(),
                   "sh", "-c", f"touch /data/.owner && chown -R {user} /data")
        docker(*run, image)
        app = App(port)
        app.wait()
        expect(process_uids(name) == {uid}, f"[{uid}] runs as this user", process_uids(name))
        health = docker("exec", name, "/menu", "healthcheck", check=False)
        expect(health.returncode == 0, f"[{uid}] the healthcheck command passes", health.stderr)
        status = app.call("GET", "/api/meals")[0]
        expect(status == 401, f"[{uid}] the API needs a login", status)
        status = app.call("POST", "/api/login", {"password": "wrong-password"})[0]
        expect(400 <= status < 500, f"[{uid}] a wrong password is refused", status)
        status, cookie, body = app.call("POST", "/api/login", {"password": password})
        expect(status == 204 and cookie.startswith("menu_session="), f"[{uid}] login works", (status, body))
        app.cookie = cookie.split(";")[0]
        meal = {"name": "Smoke test soup", "servings": 4, "minutes": 20, "kids_eat": True,
                "ingredients": "500 g mouka", "steps": "test"}
        status, _, body = app.call("POST", "/api/meals", meal)
        expect(status == 200, f"[{uid}] a meal is saved", (status, body))

        docker("restart", name)
        app.wait()
        expect(meal["name"] in app.meal_names(), f"[{uid}] data and login survive a restart")
        docker("rm", "-f", name)
        docker(*run, image)
        app.wait()
        expect(meal["name"] in app.meal_names(), f"[{uid}] data survives a new container")
        logs = docker("logs", name)
        expect(password not in logs.stdout + logs.stderr, f"[{uid}] the password is not logged")
    except Failed:
        logs = docker("logs", "--tail", "30", name, check=False)
        print(logs.stdout + logs.stderr)
        raise
    finally:
        docker("rm", "-f", name, check=False)
        docker("volume", "rm", "-f", name, check=False)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("image")
    parser.add_argument("--port", type=int, default=8092, help="host port on 127.0.0.1 (default: %(default)s)")
    args = parser.parse_args()
    try:
        check_image(args.image)
        check_user(args.image, None, args.port)
        check_user(args.image, OTHER_USER, args.port)
    except Failed as error:
        print(f"FAIL: {error}")
        return 1
    print("image smoke test passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
