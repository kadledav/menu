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
  meatless     optional; true or false when the app should not go by the
               ingredients, null when it should again.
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

Two more files are optional; both may be given more than once:

    --tips FILE         more meals, in the same format as recipes.json, that are
                        only ideas for new dishes. The app keeps them apart until
                        somebody takes one. Their photos are in DIRECTORY, too.
    --categories FILE   what makes meals alike, an object by slug:
                        {"palacinky": {"base": "dough", "protein": "egg",
                                       "group": {"id": "pancakes"}}}

  group        meals with the same id do not come soon after each other. null,
               an id, or an object with the id.
  base, protein
               neighbouring days should differ in them. null or "none" when it
               has none. All the other fields are ignored.

It is safe to run again. A meal is known by its slug or else, when it or the
stored one has no slug, by its name; a known one is left alone, it only gets
a photo when it has none, and categories when it has none. With --update it is
overwritten with what the files say, its photo too, and a category that its
entry in the file has no more is taken away; but one that somebody changed in
the app is still left alone. A category taken away in the app stays away. A tip that somebody took stays among
the family's meals. A meal that was removed in the app is added again.

Everything is read and checked before the first change. A meal whose photo is
refused is taken back, so none is left half done. The exit code is 0 only when
all went well.

Standard library only.
"""

import argparse
import collections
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
CATEGORY_CHARS = 60
CATEGORIES = ("group", "base", "protein")
# What the server stores of a recipe.
RECIPE = ("name", "servings", "minutes", "kids_eat", "ingredients", "steps")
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
    raise Refused(f"{field} musí být text nebo pole textů")


def picture(folder, name, most_kb):
    """The content of a JPEG in `folder`."""
    if not isinstance(name, str):
        raise Refused(f"jméno souboru v {folder.name}/ musí být text")
    path = folder / name
    try:
        if not path.resolve().is_relative_to(folder.resolve()):
            raise Refused(f"{name} je mimo {folder.name}/")
        content = path.read_bytes()
    except OSError as error:
        raise Refused(f"{folder.name}/{name}: {error.strerror}") from None
    except ValueError as error:
        raise Refused(f"{folder.name}/{name!r}: {error}") from None
    if len(content) > most_kb * 1024:
        raise Refused(f"{folder.name}/{name} má víc než {most_kb} kB")
    if not content.startswith(JPEG):
        raise Refused(f"{folder.name}/{name} není JPEG")
    return content


def category(raw, field):
    """A word of the categories, or None."""
    value = raw.get(field)
    if field == "group" and isinstance(value, dict):
        value = value.get("id")
    if value is None or value == "none":
        return None
    if not isinstance(value, str) or not 1 <= len(value.strip()) <= CATEGORY_CHARS:
        raise Refused(f"{field} musí být text o délce 1 až {CATEGORY_CHARS} znaků")
    return value.strip()


class Meal:
    """One meal of recipes.json or of the tips, checked."""

    def __init__(self, directory, raw, tip, categories):
        if not isinstance(raw, dict):
            raise Refused("není objekt")
        for field, kind in (("name", str), ("servings", int), ("kids_eat", bool)):
            if type(raw.get(field)) is not kind:
                raise Refused(f"{field} chybí nebo má špatný typ")
        self.name = raw["name"]
        self.slug = raw.get("slug")
        if self.slug is not None and not (
            isinstance(self.slug, str) and re.fullmatch(r"[a-z0-9-]{1,100}", self.slug)
        ):
            raise Refused(f"slug {self.slug!r} smí mít jen a-z, 0-9 a pomlčku")
        minutes = raw.get("minutes")
        if minutes is not None and type(minutes) is not int:
            raise Refused("minutes musí být celé číslo nebo null")
        meatless = raw.get("meatless")
        if meatless is not None and type(meatless) is not bool:
            raise Refused("meatless musí být true, false nebo null")
        self.data = {
            "name": self.name,
            "slug": self.slug,
            "servings": raw["servings"],
            "minutes": minutes,
            "kids_eat": raw["kids_eat"],
            "ingredients": lines(raw.get("ingredients"), "ingredients"),
            "steps": lines(raw.get("steps"), "steps"),
        }
        if "meatless" in raw:
            self.data["meatless"] = meatless
        self.tip = tip
        self.categories = categories.get(self.slug, {})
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


def read_json(path, kind, what):
    """The content of a file, which has to be a list or a dict."""
    try:
        raw = json.loads(path.read_text(encoding="utf-8"))
    except OSError as error:
        raise Refused(f"{path.name}: {error.strerror}") from None
    except ValueError as error:
        raise Refused(f"{path.name}: {error}") from None
    except RecursionError:
        raise Refused(f"{path.name} má příliš mnoho úrovní") from None
    if not isinstance(raw, kind):
        raise Refused(f"{path.name} musí být {what}")
    return raw


def read_categories(paths):
    """Words by slug, None for those that are not known."""
    categories = {}
    for path in paths:
        for slug, raw in read_json(path, dict, "objekt").items():
            try:
                if not isinstance(raw, dict):
                    raise Refused("není objekt")
                words = {field: category(raw, field) for field in CATEGORIES}
            except Refused as problem:
                raise Refused(f"{path.name}: {slug}: {problem}") from None
            categories[slug] = words
    return categories


def read(directory, tips, categories):
    """All meals of the files and the slugs of categories that are of none of
    them, or Refused with everything that is wrong."""
    categories = read_categories(categories)
    raw = [
        (number, item, is_tip)
        for path, is_tip in [(directory / "recipes.json", False), *((path, True) for path in tips)]
        for number, item in enumerate(read_json(path, list, "pole"), 1)
    ]
    meals, problems, seen = [], [], {}
    for number, item, is_tip in raw:
        label = item.get("name") if isinstance(item, dict) else None
        label = f"{'tip' if is_tip else 'jídlo'} {number} ({label})"
        try:
            meal = Meal(directory, item, is_tip, categories)
            for key in filter(None, (meal.slug and f"slug {meal.slug}", f"název {fold(meal.name)}")):
                if key in seen:
                    raise Refused(f"stejný {key.split()[0]} má i {seen[key]}")
                seen[key] = label
            meals.append(meal)
        except Refused as problem:
            problems.append(f"{label}: {problem}")
    if problems:
        raise Refused("nic se neposlalo, nejdřív opravte:\n  " + "\n  ".join(problems))
    unused = sorted(categories.keys() - {meal.slug for meal in meals})
    return meals, unused


def is_stored_meal(meal):
    return (
        isinstance(meal, dict)
        and {"id", "revision", "photo", "edited", "meatless", *RECIPE, *CATEGORIES} <= meal.keys()
        and isinstance(meal.get("name"), str)
        and isinstance(meal.get("slug", 0), (str, type(None)))
    )


def ask_password():
    try:
        return os.environ.get("MENU_PASSWORD") or getpass.getpass("Heslo: ")
    # AttributeError: without a terminal getpass reads stdin, which may be closed.
    except (EOFError, AttributeError):
        raise Refused("chybí heslo: nastavte MENU_PASSWORD, nebo spusťte import v terminálu") from None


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
                f"{address} není adresa jako https://menu.example.com"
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
            raise Refused(f"server neodpovídá: {error or type(error).__name__}") from None
        if answer.status >= 300:
            try:
                message = json.loads(content)["message"]
            except (ValueError, KeyError, TypeError, RecursionError):
                message = content.decode(errors="replace").strip()[:200]
            raise Refused(f"server to odmítl ({answer.status}): {message}")
        if cookie := answer.headers.get("Set-Cookie"):
            self.cookie = cookie.split(";")[0]
        try:
            return json.loads(content) if content else None
        except (ValueError, RecursionError):
            raise self.stranger() from None

    def stranger(self):
        return Refused(f"na adrese {self.address} tahle aplikace neběží")

    def meals(self):
        """The meals already there, tips too."""
        found = []
        for path in ("/meals", "/tips"):
            meals = self.call("GET", path)
            if not isinstance(meals, list) or not all(map(is_stored_meal, meals)):
                raise self.stranger()
            found += meals
        return found

    def add(self, data):
        """Stores a new meal; says its id."""
        added = self.call("POST", "/meals", data)
        if not isinstance(added, dict) or "id" not in added:
            raise self.stranger()
        return added["id"]

    def change(self, known, data):
        """Overwrites a stored meal, unless it was changed since it was read. Says
        whether its recipe was another one."""
        body = data | {"revision": known["revision"], "imported": True}
        changed = self.call("PUT", f"/meals/{known['id']}", body)
        if not isinstance(changed, dict) or "revision" not in changed:
            raise self.stranger()
        return changed["revision"] != known["revision"]

    def put_photo(self, meal_id, meal, shown=None):
        """Replaces the photo of version `shown`; fails if it is not there now. Says
        whether it was another one."""
        thumb, photo = meal.upload()
        path = f"/meals/{meal_id}/photo?shown={shown or 'none'}&thumb={len(thumb)}"
        stored = self.call("PUT", path, thumb + photo)
        if not isinstance(stored, dict) or "photo" not in stored:
            raise self.stranger()
        return stored["photo"] != shown


def send(server, meal, known, update):
    """Sends one meal; says what became of it."""
    if known is None:
        added = server.add(meal.data | meal.categories | {"tip": meal.tip})
        if meal.pictures:
            try:
                server.put_photo(added, meal)
            except Refused as problem:
                try:
                    server.call("DELETE", f"/meals/{added}")
                except Refused:
                    raise Refused(
                        f"přidáno bez fotky, spusťte import znovu: {problem}"
                    ) from None
                raise
        return "přidáno"
    if update and not known["edited"]:
        # A word that is not in the file any more goes away; the app takes "" for it.
        words = {field: word or "" for field, word in meal.categories.items()}
        is_new = server.change(known, meal.data | words)
        is_new |= any(word != (known[field] or "") for field, word in words.items())
        is_new |= meal.data.get("meatless", known["meatless"]) != known["meatless"]
        is_new |= known["slug"] is None and meal.slug is not None
        if meal.pictures:
            try:
                is_new |= server.put_photo(known["id"], meal, known["photo"])
            except Refused as problem:
                raise Refused(f"přepsáno, ale bez fotky: {problem}") from None
        return "přepsáno" if is_new else "beze změny"
    given = []
    # An empty word was taken away in the app, so it is known as well.
    if any(meal.categories.values()) and all(known[field] is None for field in CATEGORIES):
        server.change(known, {field: known[field] for field in RECIPE} | meal.categories)
        given.append("kategorie")
    if meal.pictures and not known["photo"]:
        server.put_photo(known["id"], meal)
        given.append("fotka")
    if given:
        return f"doplněno ({' a '.join(given)})"
    return "ponecháno, jak je upravené v aplikaci" if update else "přeskočeno"


def run(arguments):
    meals, unused = read(arguments.directory, arguments.tips, arguments.categories)
    server = Server(arguments.server)
    server.call("POST", "/login", {"password": ask_password()})
    stored = server.meals()
    by_slug = {meal["slug"]: meal for meal in stored if meal["slug"]}
    # A meal that recipes.json knows by its slug is not somebody else's namesake.
    slugs = {meal.slug for meal in meals if meal.slug}
    by_name = {fold(meal["name"]): meal for meal in stored if meal["slug"] not in slugs}
    # Known slugs first: an update may give up a name that another meal takes.
    meals.sort(key=lambda meal: meal.slug not in by_slug)

    counts = collections.Counter()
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
    done = ", ".join(f"{what}: {n}" for what, n in sorted(counts.items()))
    print(f"Jídel celkem {len(meals)}:", done or "nic se nezměnilo")
    if unused:
        print(f"Kategorie, ke kterým žádné jídlo není ({len(unused)}):", ", ".join(unused))
    if small := [meal.name for meal in meals if meal.lacks_thumb]:
        print(f"Neposlané fotky, chybí jim náhled ({len(small)}):", ", ".join(small))
    if problems:
        raise Refused(f"nepovedlo se ({len(problems)}):\n  " + "\n  ".join(problems))


def main():
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    parser.add_argument("directory", type=pathlib.Path, help="with recipes.json and photos/")
    parser.add_argument("server", help="address of the app, e.g. https://menu.example.com")
    parser.add_argument(
        "--update", action="store_true", help="overwrite the meals nobody changed in the app"
    )
    for option, what in (("--tips", "ideas for new dishes"), ("--categories", "what makes meals alike")):
        parser.add_argument(option, type=pathlib.Path, action="append", default=[], metavar="FILE", help=what)
    try:
        run(parser.parse_args())
    except Refused as problem:
        sys.exit(f"import: {problem}")


if __name__ == "__main__":
    main()
