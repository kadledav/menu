-- Rows are never deleted, so an id always means the same meal.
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
    revision    INTEGER NOT NULL DEFAULT 1,
    -- The key of the meal outside the app, given by an import. It outlives a
    -- change of the name.
    slug        TEXT
) STRICT;
CREATE UNIQUE INDEX meal_name ON meal (name_key) WHERE archived = 0;
CREATE UNIQUE INDEX meal_slug ON meal (slug) WHERE archived = 0;

-- On its own, so that nothing but a request for a photo reads the pictures.
-- The small one comes first: SQLite reads through what stands before a column.
CREATE TABLE photo (
    meal_id INTEGER PRIMARY KEY REFERENCES meal (id),
    -- Changes with the content.
    version TEXT NOT NULL,
    small   BLOB NOT NULL,
    large   BLOB NOT NULL
) STRICT;

-- Past days are the history of what was eaten. Rows are never deleted: the
-- revision of a day only grows.
CREATE TABLE plan (
    date     TEXT PRIMARY KEY,
    who      TEXT NOT NULL,
    meal_id  INTEGER REFERENCES meal (id),
    revision INTEGER NOT NULL
) STRICT;

-- Rows are deleted, and AUTOINCREMENT never gives their id to another food: a
-- stale page would remove that one instead.
CREATE TABLE pantry (
    id       INTEGER PRIMARY KEY AUTOINCREMENT,
    name     TEXT NOT NULL,
    name_key TEXT NOT NULL UNIQUE,
    -- From this day on it does for so many dinners, and the last one it was
    -- bought for was planned for `until`. With no dinners left it is the day
    -- the last of it was eaten. Without these the food is there until somebody
    -- removes it.
    since    TEXT,
    dinners  INTEGER,
    until    TEXT,
    -- To be used up soon.
    use_up   INTEGER NOT NULL DEFAULT 0,
    -- Grows with every change, so that a stale page cannot remove food that
    -- was bought again meanwhile.
    revision INTEGER NOT NULL DEFAULT 1
) STRICT;

-- What was ticked in the shopping list of a week.
CREATE TABLE bought (
    week     TEXT NOT NULL,
    item_key TEXT NOT NULL,
    name     TEXT NOT NULL,
    -- The bought amounts, a JSON object from unit to number.
    amounts  TEXT NOT NULL,
    -- The amounts are for the dinners from this day on: the day of the tick,
    -- or the last one when what was left was written down.
    since    TEXT NOT NULL,
    -- The last of those dinners; not known for ticks from version 0.1.
    last_dinner TEXT,
    -- How many of them there were; not known for such ticks either.
    dinners  INTEGER,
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
