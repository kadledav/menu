#!/usr/bin/env python3
"""Adds meals with their photos to a running menu server, through its API.

    MENU_PASSWORD='...' python3 tools/import.py DIRECTORY https://menu.example.com

Without MENU_PASSWORD it asks for the password. DIRECTORY holds:

    recipes.json    an array of meals
    photos/         their photos
    thumbs/         the same photos, small

A meal in recipes.json:

    {
      "slug": "palacinky",
      "name": "Palačinky",
      "servings": 4,
      "minutes": 30,
      "kids_eat": true,
      "ingredients": ["mléko 500 ml", "vejce 2 ks", "hladká mouka 250 g"],
      "steps": ["Všechno rozmíchejte.", "Smažte na pánvi."],
      "photo": "palacinky.jpg",
      "thumb": "palacinky.jpg"
    }

  slug         the lasting key of the meal: a-z, 0-9 and "-". The app keeps it
               when the meal is renamed, so photos can be matched to it later.
  name, servings, kids_eat
               required.
  minutes      optional; null when not known.
  ingredients, steps
               optional; one text with lines, or an array of lines.
  photo        optional; a JPEG in photos/, at most 600 kB. About 1200 px on
               the longest side is plenty.
  thumb        the same photo small; a JPEG in thumbs/, at most 40 kB, about
               240 px on the longest side. Optional, but without it the meal
               is sent without its photo.

Other fields are ignored. Photos are sent as they are: remove the location
from them first. One way to make a thumbnail (ImageMagick):

    magick photos/a.jpg -auto-orient -strip -resize 240x240 -quality 75 thumbs/a.jpg

It is safe to run again. A meal is known by its slug or else, when it or the
stored one has no slug, by its name; a known one is left alone, it only gets
a photo when it has none. With --update it is overwritten with what
recipes.json says, its photo too. A meal that was removed in the app is added
again.

Everything is read and checked before the first change. A meal whose photo is
refused is taken back, so none is left half done. The exit code is 0 only when
all went well.

Standard library only.
"""

import argparse
import getpass
import http.client
import json
import os
import pathlib
import re
import sys
import unicodedata
import urllib.parse

JPEG = b"\xff\xd8\xff"
# The most the server takes.
PHOTO_KB = 600
THUMB_KB = 40
TIMEOUT_SECONDS = 30


class Refused(Exception):
    """Something cannot be done; the text says what."""


def lines(value, field):
    """A text, or an array of lines, as one text."""
    if value is None:
        return ""
    if isinstance(value, str):
        return value
    if isinstance(value, list) and all(isinstance(line, str) for line in value):
        return "\n".join(value)
    raise Refused(f"{field} must be a text or an array of texts")


def picture(folder, name, most_kb):
    """The content of a JPEG in `folder`."""
    if not isinstance(name, str):
        raise Refused(f"the file name in {folder.name}/ must be a text")
    path = folder / name
    try:
        if not path.resolve().is_relative_to(folder.resolve()):
            raise Refused(f"{name} is outside {folder.name}/")
        content = path.read_bytes()
    except OSError as error:
        raise Refused(f"{folder.name}/{name}: {error.strerror}") from None
    except ValueError as error:
        raise Refused(f"{folder.name}/{name!r}: {error}") from None
    if len(content) > most_kb * 1024:
        raise Refused(f"{folder.name}/{name} is larger than {most_kb} kB")
    if not content.startswith(JPEG):
        raise Refused(f"{folder.name}/{name} is not a JPEG")
    return content


class Meal:
    """One meal of recipes.json, checked."""

    def __init__(self, directory, raw):
        if not isinstance(raw, dict):
            raise Refused("not an object")
        for field, kind in (("name", str), ("servings", int), ("kids_eat", bool)):
            if type(raw.get(field)) is not kind:
                raise Refused(f"{field} is missing or of a wrong type")
        self.name = raw["name"]
        self.slug = raw.get("slug")
        if self.slug is not None and not (
            isinstance(self.slug, str) and re.fullmatch(r"[a-z0-9-]{1,100}", self.slug)
        ):
            raise Refused(f"slug {self.slug!r} may only have a-z, 0-9 and '-'")
        minutes = raw.get("minutes")
        if minutes is not None and type(minutes) is not int:
            raise Refused("minutes must be a whole number or null")
        self.data = {
            "name": self.name,
            "slug": self.slug,
            "servings": raw["servings"],
            "minutes": minutes,
            "kids_eat": raw["kids_eat"],
            "ingredients": lines(raw.get("ingredients"), "ingredients"),
            "steps": lines(raw.get("steps"), "steps"),
        }
        self.pictures = None
        self.lacks_thumb = bool(raw.get("photo") and not raw.get("thumb"))
        if raw.get("photo") and raw.get("thumb"):
            self.pictures = (
                directory / "thumbs",
                raw["thumb"],
                directory / "photos",
                raw["photo"],
            )
            self.upload()

    def upload(self):
        """The thumbnail and the photo. Not kept: there may be hundreds."""
        thumbs, thumb, photos, photo = self.pictures
        return picture(thumbs, thumb, THUMB_KB), picture(photos, photo, PHOTO_KB)


def fold(name):
    """Equal for names that the app takes for the same one."""
    plain = unicodedata.normalize("NFD", name.lower())
    return " ".join("".join(c for c in plain if not unicodedata.combining(c)).split())


def read(directory):
    """All meals of the directory, or Refused with everything that is wrong."""
    try:
        raw = json.loads((directory / "recipes.json").read_text(encoding="utf-8"))
    except OSError as error:
        raise Refused(f"recipes.json: {error.strerror}") from None
    except ValueError as error:
        raise Refused(f"recipes.json: {error}") from None
    except RecursionError:
        raise Refused("recipes.json is nested too deeply") from None
    if not isinstance(raw, list):
        raise Refused("recipes.json must be an array")
    meals, problems, seen = [], [], {}
    for number, item in enumerate(raw, 1):
        label = item.get("name") if isinstance(item, dict) else None
        label = f"meal {number} ({label})"
        try:
            meal = Meal(directory, item)
            for key in filter(None, (meal.slug and f"slug {meal.slug}", f"name {fold(meal.name)}")):
                if key in seen:
                    raise Refused(f"the same {key.split()[0]} as {seen[key]}")
                seen[key] = label
            meals.append(meal)
        except Refused as problem:
            problems.append(f"{label}: {problem}")
    if problems:
        raise Refused("nothing was sent, fix this first:\n  " + "\n  ".join(problems))
    return meals


def is_stored_meal(meal):
    return (
        isinstance(meal, dict)
        and {"id", "revision", "photo"} <= meal.keys()
        and isinstance(meal.get("name"), str)
        and isinstance(meal.get("slug", 0), (str, type(None)))
    )


def ask_password():
    try:
        return os.environ.get("MENU_PASSWORD") or getpass.getpass("Password: ")
    # AttributeError: without a terminal getpass reads stdin, which may be closed.
    except (EOFError, AttributeError):
        raise Refused("no password: set MENU_PASSWORD, or run it in a terminal") from None


class Server:
    """The API of the app, over one connection."""

    def __init__(self, address):
        kinds = {"http": http.client.HTTPConnection, "https": http.client.HTTPSConnection}
        try:
            url = urllib.parse.urlsplit(address)
            host = (url.hostname or "").encode("idna").decode()
            if not host:
                raise ValueError("no host name")
            self.connection = kinds[url.scheme](host, url.port, timeout=TIMEOUT_SECONDS)
        except (KeyError, ValueError, http.client.InvalidURL):
            raise Refused(
                f"{address} is not an address like https://menu.example.com"
            ) from None
        self.address = address
        self.base = urllib.parse.quote(url.path.rstrip("/"), safe="/%")
        self.cookie = ""

    def call(self, method, path, body=None):
        """The answer to a request; `body` is bytes, or sent as JSON."""
        headers = {"Cookie": self.cookie} if self.cookie else {}
        if body is not None and not isinstance(body, bytes):
            body = json.dumps(body).encode()
            headers["Content-Type"] = "application/json"
        try:
            self.connection.request(method, f"{self.base}/api{path}", body, headers)
            answer = self.connection.getresponse()
            content = answer.read()
        except (OSError, http.client.HTTPException) as error:
            self.connection.close()
            raise Refused(f"the server does not answer: {error or type(error).__name__}") from None
        if answer.status >= 300:
            try:
                message = json.loads(content)["message"]
            except (ValueError, KeyError, TypeError, RecursionError):
                message = content.decode(errors="replace").strip()[:200]
            raise Refused(f"the server refused it ({answer.status}): {message}")
        if cookie := answer.headers.get("Set-Cookie"):
            self.cookie = cookie.split(";")[0]
        try:
            return json.loads(content) if content else None
        except (ValueError, RecursionError):
            raise self.stranger() from None

    def stranger(self):
        return Refused(f"{self.address} is not a menu server")

    def meals(self):
        """The meals already there."""
        meals = self.call("GET", "/meals")
        if not isinstance(meals, list) or not all(map(is_stored_meal, meals)):
            raise self.stranger()
        return meals

    def add(self, data):
        """Stores a new meal; says its id."""
        added = self.call("POST", "/meals", data)
        if not isinstance(added, dict) or "id" not in added:
            raise self.stranger()
        return added["id"]

    def put_photo(self, meal_id, meal, shown=None):
        """Replaces the photo of version `shown`; fails if it is not there now."""
        thumb, photo = meal.upload()
        path = f"/meals/{meal_id}/photo?shown={shown or 'none'}&thumb={len(thumb)}"
        self.call("PUT", path, thumb + photo)


def send(server, meal, known, update):
    """Sends one meal; says what became of it."""
    if known is None:
        added = server.add(meal.data)
        if meal.pictures:
            try:
                server.put_photo(added, meal)
            except Refused as problem:
                try:
                    server.call("DELETE", f"/meals/{added}")
                except Refused:
                    raise Refused(
                        f"added without its photo, run the import again: {problem}"
                    ) from None
                raise
        return "added"
    if update:
        server.call("PUT", f"/meals/{known['id']}", meal.data | {"revision": known["revision"]})
        if meal.pictures:
            try:
                server.put_photo(known["id"], meal, known["photo"])
            except Refused as problem:
                raise Refused(f"updated, but not its photo: {problem}") from None
        return "updated"
    if meal.pictures and not known["photo"]:
        server.put_photo(known["id"], meal)
        return "given a photo"
    return "skipped"


def run(arguments):
    meals = read(arguments.directory)
    server = Server(arguments.server)
    server.call("POST", "/login", {"password": ask_password()})
    stored = server.meals()
    by_slug = {meal["slug"]: meal for meal in stored if meal["slug"]}
    # A meal that recipes.json knows by its slug is not somebody else's namesake.
    slugs = {meal.slug for meal in meals if meal.slug}
    by_name = {fold(meal["name"]): meal for meal in stored if meal["slug"] not in slugs}
    # Known slugs first: an update may give up a name that another meal takes.
    meals.sort(key=lambda meal: meal.slug not in by_slug)

    counts = dict.fromkeys(("added", "updated", "given a photo", "skipped"), 0)
    problems = []
    for meal in meals:
        known = by_slug.get(meal.slug) or by_name.get(fold(meal.name))
        if known and known["slug"] and meal.slug and known["slug"] != meal.slug:
            # Another meal of the same name; the server will say so.
            known = None
        try:
            counts[send(server, meal, known, arguments.update)] += 1
        except Refused as problem:
            problems.append(f"{meal.name}: {problem}")
    print(f"{len(meals)} meals:", ", ".join(f"{n} {what}" for what, n in counts.items() if n) or "0 done")
    if small := [meal.name for meal in meals if meal.lacks_thumb]:
        print(f"{len(small)} photos not sent, they have no thumb:", ", ".join(small))
    if problems:
        raise Refused(f"{len(problems)} failed:\n  " + "\n  ".join(problems))


def main():
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    parser.add_argument("directory", type=pathlib.Path, help="with recipes.json and photos/")
    parser.add_argument("server", help="address of the app, e.g. https://menu.example.com")
    parser.add_argument("--update", action="store_true", help="overwrite the meals already there")
    try:
        run(parser.parse_args())
    except Refused as problem:
        sys.exit(f"import: {problem}")


if __name__ == "__main__":
    main()
