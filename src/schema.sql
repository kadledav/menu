CREATE TABLE meal (
    id          INTEGER PRIMARY KEY,
    name        TEXT NOT NULL,
    name_key    TEXT NOT NULL,
    servings    INTEGER NOT NULL,
    minutes     INTEGER,
    kids_eat    INTEGER NOT NULL,
    ingredients TEXT NOT NULL,
    steps       TEXT NOT NULL,
    -- A removed meal stays for the history of past dinners.
    archived    INTEGER NOT NULL DEFAULT 0,
    -- Grows with every change, so that a stale page cannot overwrite a newer one.
    revision    INTEGER NOT NULL DEFAULT 1
) STRICT;
CREATE UNIQUE INDEX meal_name ON meal (name_key) WHERE archived = 0;

-- Past days are the history of what was eaten. Rows are never deleted: the
-- revision of a day only grows.
CREATE TABLE plan (
    date     TEXT PRIMARY KEY,
    who      TEXT NOT NULL,
    meal_id  INTEGER REFERENCES meal (id),
    locked   INTEGER NOT NULL,
    revision INTEGER NOT NULL
) STRICT;

CREATE TABLE pantry (
    id       INTEGER PRIMARY KEY,
    name     TEXT NOT NULL,
    name_key TEXT NOT NULL UNIQUE
) STRICT;

-- What was ticked in the shopping list of a week.
CREATE TABLE bought (
    week     TEXT NOT NULL,
    item_key TEXT NOT NULL,
    name     TEXT NOT NULL,
    -- The bought amounts, a JSON object from unit to number.
    amounts  TEXT NOT NULL,
    -- The day of the tick: the amounts are for the dinners from this day on.
    since    TEXT NOT NULL,
    PRIMARY KEY (week, item_key)
) STRICT;

CREATE TABLE settings (
    id              INTEGER PRIMARY KEY CHECK (id = 1),
    portions_two    INTEGER NOT NULL,
    portions_family INTEGER NOT NULL
) STRICT;
INSERT INTO settings VALUES (1, 2, 4);

CREATE TABLE session (
    digest  TEXT PRIMARY KEY,
    expires INTEGER NOT NULL
) STRICT;
