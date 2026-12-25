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
    slug        TEXT,
    -- An idea for a new dish, not one of the family's own meals yet.
    tip         INTEGER NOT NULL DEFAULT 0,
    -- Somebody changed it in the app, so an import leaves it alone.
    edited      INTEGER NOT NULL DEFAULT 0,
    -- Free words, all optional: meals of one group are much alike, and dinners
    -- next to each other should differ in the other two. An empty one was taken
    -- away in the app, so an import does not fill it in again.
    group_name  TEXT,
    base        TEXT,
    protein     TEXT,
    -- How often the household wants it: often, sometimes or never. Empty until
    -- somebody says it.
    taste       TEXT,
    -- Is it without meat, when somebody said so. Empty while its ingredients say it.
    meatless    INTEGER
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
    -- Empty for a day that is as if nobody had planned it yet.
    who      TEXT NOT NULL,
    meal_id  INTEGER REFERENCES meal (id),
    revision INTEGER NOT NULL,
    -- For how many it is cooked that evening, when it is another number than
    -- `who` makes.
    portions INTEGER,
    -- The dish was cooked on this day before, for both evenings; nobody cooks.
    cooked_on TEXT,
    -- For how many portions it was cooked for both evenings, once that day is over:
    -- what becomes of the other one changes nothing of it any more.
    cooked_for REAL
) STRICT;

-- Evenings when dinner is to be without meat. They stay when the dinner goes elsewhere.
CREATE TABLE meatless_evening (
    date TEXT PRIMARY KEY
) STRICT;

-- Rows are deleted, and AUTOINCREMENT never gives their id to another food: a
-- stale page would remove that one instead.
CREATE TABLE pantry (
    id       INTEGER PRIMARY KEY AUTOINCREMENT,
    name     TEXT NOT NULL,
    name_key TEXT NOT NULL UNIQUE,
    -- From the day `since` on there is this much of it, and the last dinner it
    -- was bought for was planned for `until`. When nothing is left that is the
    -- day the last of it was eaten. Without these the food is there until
    -- somebody removes it.
    since    TEXT,
    until    TEXT,
    -- It does for so many dinners, whatever they need of it, and on top of that
    -- there are the bought amounts, as in `bought`, for so many `measured`
    -- dinners. See supply.rs. Food that somebody only typed has none, see
    -- stock/said.rs.
    dinners  INTEGER,
    amounts  TEXT,
    measured INTEGER,
    -- To be used up soon.
    use_up   INTEGER NOT NULL DEFAULT 0,
    -- It is in the freezer, where it keeps for months.
    frozen   INTEGER NOT NULL DEFAULT 0,
    -- Grows with every change, so that a stale page cannot remove food that
    -- was bought again meanwhile.
    revision INTEGER NOT NULL DEFAULT 1,
    -- What was put away while somebody only said that some of it is there: a JSON
    -- array, see `Kept` in store.rs. The dinners take of it from `since` on.
    kept     TEXT NOT NULL DEFAULT '[]'
) STRICT;

-- What the dinners of the last days took, written down when they are taken off the
-- food: for a dinner that was not cooked after all. See `Eaten` in store/eaten.rs.
CREATE TABLE eaten (
    day      TEXT NOT NULL,
    item_key TEXT NOT NULL,
    -- Monday of the list where it was ticked, empty for food from the kitchen.
    week     TEXT NOT NULL,
    name     TEXT NOT NULL,
    -- How much it was and what was known of it, JSON.
    part     TEXT NOT NULL,
    PRIMARY KEY (day, item_key, week)
) STRICT;

-- Dinners of the past that were planned and not cooked: how the day was planned, to be
-- put back when somebody takes that back. Their days in `plan` are empty.
CREATE TABLE uncooked (
    date     TEXT PRIMARY KEY,
    meal_id  INTEGER NOT NULL REFERENCES meal (id),
    who      TEXT NOT NULL,
    portions INTEGER,
    -- As in `plan`: then it was the second evening of a dish that is there, cooked.
    cooked_on TEXT,
    -- Where the dinner was put instead, JSON.
    later    TEXT,
    -- The second evening of the dish, which there was none for then, JSON.
    fell     TEXT,
    -- All that was known of the food before, and a digest of what was known after, JSON.
    food     TEXT
) STRICT;

-- Meat and fish that somebody took out of the freezer for this dinner. When it is not
-- planned any more, the food is not frozen any more either.
CREATE TABLE taken_out (
    date     TEXT NOT NULL,
    item_key TEXT NOT NULL,
    meal_id  INTEGER NOT NULL REFERENCES meal (id),
    PRIMARY KEY (date, item_key, meal_id)
) STRICT;

-- Changes sent by phones that said a food is always at home, and what was known
-- of it before that, as in `pantry`: to be put back when somebody takes it back.
CREATE TABLE always_home (
    mark      TEXT PRIMARY KEY,
    food      INTEGER NOT NULL,
    was_there INTEGER NOT NULL,
    since     TEXT,
    until     TEXT,
    dinners   INTEGER,
    amounts   TEXT,
    measured  INTEGER
) STRICT;

-- Changes sent by phones that said on the shopping list that a food at home has to be
-- bought, or that it is there after all, and what was known of it before, as in
-- `pantry`: to be put back when somebody takes it back.
CREATE TABLE home_before (
    mark     TEXT NOT NULL,
    item_key TEXT NOT NULL,
    -- Its number in `pantry`, which it gets back. Empty when it was not at home.
    food     INTEGER,
    -- Empty when it was not at home.
    name     TEXT,
    since    TEXT,
    until    TEXT,
    dinners  INTEGER,
    amounts  TEXT,
    measured INTEGER,
    use_up   INTEGER,
    frozen   INTEGER,
    kept     TEXT,
    -- The revision of the food after the change, empty when the change took it away.
    left_at  INTEGER,
    PRIMARY KEY (mark, item_key)
) STRICT;

-- Salt and the like that somebody was asked about, or said to have always. None is
-- asked about twice.
CREATE TABLE asked_staple (
    item_key TEXT PRIMARY KEY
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

-- Every tick that `bought` is made of, in the order they came: two phones may
-- tick the same, and each takes back only the ticks it saw.
CREATE TABLE purchase (
    week     TEXT NOT NULL,
    item_key TEXT NOT NULL,
    -- The change that made it. Empty for ticks from before version 0.4.
    mark     TEXT NOT NULL,
    -- The line as the phone showed it, JSON; not known for older ticks.
    seen     TEXT,
    PRIMARY KEY (week, item_key, mark),
    FOREIGN KEY (week, item_key) REFERENCES bought (week, item_key) ON DELETE CASCADE
) STRICT;

-- Somebody said, by the change `mark`, that this time they have a food at home.
-- It holds for these dinners, a JSON array, whatever they need of it, and goes
-- with them when they move.
CREATE TABLE had (
    mark     TEXT NOT NULL,
    week     TEXT NOT NULL,
    item_key TEXT NOT NULL,
    dinners  TEXT NOT NULL,
    PRIMARY KEY (mark, week, item_key)
) STRICT;

-- What of `bought` is at home already: how much, for which days and made by which
-- changes, JSON arrays. Another phone may tell later that it bought the very same.
CREATE TABLE brought (
    week     TEXT NOT NULL,
    item_key TEXT NOT NULL,
    amounts  TEXT NOT NULL,
    days     TEXT NOT NULL,
    marks    TEXT NOT NULL,
    -- The day it was put away, and the number of the last change by then.
    day      TEXT NOT NULL,
    number   INTEGER NOT NULL
) STRICT;

-- The list somebody opened from the plan the last time. That day the other phone
-- opens it too, once this week needs nothing more.
CREATE TABLE opened_list (
    id   INTEGER PRIMARY KEY CHECK (id = 1),
    day  TEXT NOT NULL,
    week TEXT NOT NULL
) STRICT;

-- What somebody added to the shopping by hand. It belongs to no week.
CREATE TABLE own_item (
    -- Given by the phone it was written on.
    id       TEXT PRIMARY KEY,
    item_key TEXT NOT NULL,
    name     TEXT NOT NULL,
    -- As in `bought`; empty when none was written.
    amounts  TEXT NOT NULL,
    -- The day somebody took it off the list. It is kept for a while: another
    -- phone without a connection may have bought it before that.
    removed  TEXT
) STRICT;

-- Every tick of such a thing, as in `purchase`. Without one it is to be bought.
CREATE TABLE own_purchase (
    own_id  TEXT NOT NULL REFERENCES own_item (id) ON DELETE CASCADE,
    mark    TEXT NOT NULL,
    -- How much of it the phone showed.
    amounts TEXT NOT NULL,
    had     INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (own_id, mark)
) STRICT;

-- What was added by hand before, to be offered while typing.
CREATE TABLE own_name (
    item_key TEXT PRIMARY KEY,
    name     TEXT NOT NULL,
    times    INTEGER NOT NULL,
    last     TEXT NOT NULL
) STRICT;

-- Where the household looks for a thing in the shop, when it is not where the
-- app would. See department.rs.
CREATE TABLE placement (
    item_key   TEXT PRIMARY KEY,
    department TEXT NOT NULL
) STRICT;

-- Changes of the shopping that phones sent lately, in the order they came.
-- One that is sent again, because its answer got lost, is not made twice.
CREATE TABLE sent_change (
    number INTEGER PRIMARY KEY AUTOINCREMENT,
    id     TEXT NOT NULL UNIQUE,
    day    TEXT NOT NULL
) STRICT;

-- Ticks whose things left the basket for good. Somebody who takes such a tick
-- back later has to hear of it.
CREATE TABLE put_away (
    mark TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    day  TEXT NOT NULL
) STRICT;

-- Meals somebody did not feel like. See refusal.rs for how long they count.
CREATE TABLE refusal (
    meal_id  INTEGER NOT NULL REFERENCES meal (id),
    date     TEXT NOT NULL,
    -- From 0 to 1.
    strength REAL NOT NULL,
    -- It was too long for the evening, which says nothing about weekends.
    only_workdays INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (meal_id, date)
) STRICT;

-- Food that spoils and was bought for a dinner that will not come. It is asked
-- about once; the row stays until the food is used, so that it is not asked again.
CREATE TABLE left_food (
    item_key TEXT PRIMARY KEY,
    name     TEXT NOT NULL,
    -- The day it was left.
    day      TEXT NOT NULL,
    answered INTEGER NOT NULL DEFAULT 0
) STRICT;

-- The planned dinner that something quick stands in for on this evening, and where it was
-- put, JSON. See `Back` in hurry.rs.
CREATE TABLE stand_in (
    id      INTEGER PRIMARY KEY CHECK (id = 1),
    date    TEXT NOT NULL,
    planned TEXT NOT NULL
) STRICT;

-- The dinners that both phones offer for this evening, JSON: see `Offered` in
-- three/shared.rs. The number grows whenever other ones come instead.
CREATE TABLE shared_three (
    id      INTEGER PRIMARY KEY CHECK (id = 1),
    number  INTEGER NOT NULL,
    date    TEXT NOT NULL,
    offered TEXT NOT NULL
) STRICT;

-- The household. A child eats one or two halves of a portion. `workday_minutes` says
-- how long they cook on working days, when that matters. `staples_asked` is of no use
-- since version 0.7, see `asked_staple`.
CREATE TABLE settings (
    id           INTEGER PRIMARY KEY CHECK (id = 1),
    adults       INTEGER NOT NULL,
    children     INTEGER NOT NULL,
    child_halves INTEGER NOT NULL,
    staples_asked INTEGER NOT NULL DEFAULT 0,
    workday_minutes INTEGER
) STRICT;
INSERT INTO settings (id, adults, children, child_halves) VALUES (1, 2, 2, 1);

-- For which days of the week, from Monday as 0, and for whom the household
-- planned the last time.
CREATE TABLE habit (
    weekday INTEGER PRIMARY KEY,
    chosen  INTEGER NOT NULL,
    who     TEXT NOT NULL
) STRICT;

CREATE TABLE session (
    digest  TEXT PRIMARY KEY,
    expires INTEGER NOT NULL
) STRICT;
