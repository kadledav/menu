-- A household of version 0.7.0 with foods that got another key in 0.8.0, made by the
-- real server: what is ticked, at home, had, put away and placed by hand.
BEGIN TRANSACTION;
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
INSERT INTO "always_home" VALUES('a1',1,0,NULL,NULL,NULL,NULL,NULL);
CREATE TABLE asked_staple (
    item_key TEXT PRIMARY KEY
) STRICT;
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
INSERT INTO "bought" VALUES('2026-12-28','musl','mušle','{"g":1300.0}','2026-12-24','2026-12-31',2);
INSERT INTO "bought" VALUES('2026-12-28','oregan','čerstvé oregano','{"svazek":1.0}','2026-12-24','2026-12-28',1);
INSERT INTO "bought" VALUES('2026-12-28','cil','čili','{"ks":2.0}','2026-12-24','2026-12-28',1);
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
INSERT INTO "brought" VALUES('2026-12-28','bryndz','{"g":250.0}','["2026-12-29"]','["t4"]','2026-12-24',8);
CREATE TABLE habit (
    weekday INTEGER PRIMARY KEY,
    chosen  INTEGER NOT NULL,
    who     TEXT NOT NULL
) STRICT;
CREATE TABLE had (
    mark     TEXT NOT NULL,
    week     TEXT NOT NULL,
    item_key TEXT NOT NULL,
    dinners  TEXT NOT NULL,
    PRIMARY KEY (mark, week, item_key)
) STRICT;
INSERT INTO "had" VALUES('h1','2026-12-28','tymian','[{"date":"2026-12-29","meal_id":2,"on_top_of":{}}]');
CREATE TABLE home_before (
    mark     TEXT NOT NULL,
    item_key TEXT NOT NULL,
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
CREATE TABLE left_food (
    item_key TEXT PRIMARY KEY,
    name     TEXT NOT NULL,
    -- The day it was left.
    day      TEXT NOT NULL,
    answered INTEGER NOT NULL DEFAULT 0
) STRICT;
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
    taste       TEXT
) STRICT;
INSERT INTO "meal" VALUES(1,'Mušle na víně','musle na vine',4,30,1,'1 kg mušle
1 svazek čerstvé oregano
2 čili
3 lžíce balsamikový ocet','',0,1,NULL,0,0,NULL,NULL,NULL,NULL);
INSERT INTO "meal" VALUES(2,'Halušky s bryndzou','halusky s bryndzou',4,30,1,'250 g bryndza
1 kg brambory
1 svazek čerstvý tymián','',0,1,NULL,0,0,NULL,NULL,NULL,NULL);
INSERT INTO "meal" VALUES(3,'Pizza z plechu','pizza z plechu',4,30,1,'500 g hladká mouka
3 chilli
200 g brynza','',0,1,NULL,0,0,NULL,NULL,NULL,NULL);
INSERT INTO "meal" VALUES(4,'Ovocná mísa','ovocna misa',4,30,1,'300 g müsli
4 jablka','',0,1,NULL,0,0,NULL,NULL,NULL,NULL);
CREATE TABLE opened_list (
    id   INTEGER PRIMARY KEY CHECK (id = 1),
    day  TEXT NOT NULL,
    week TEXT NOT NULL
) STRICT;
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
INSERT INTO "own_item" VALUES('o1','chil paprick','chili papričky','{"ks":5.0}',NULL);
INSERT INTO "own_item" VALUES('o2','bryndz','bryndza','{"g":125.0}',NULL);
CREATE TABLE own_name (
    item_key TEXT PRIMARY KEY,
    name     TEXT NOT NULL,
    times    INTEGER NOT NULL,
    last     TEXT NOT NULL
) STRICT;
INSERT INTO "own_name" VALUES('chil paprick','chili papričky',1,'2026-12-24');
INSERT INTO "own_name" VALUES('bryndz','bryndza',1,'2026-12-24');
CREATE TABLE own_purchase (
    own_id  TEXT NOT NULL REFERENCES own_item (id) ON DELETE CASCADE,
    mark    TEXT NOT NULL,
    -- How much of it the phone showed.
    amounts TEXT NOT NULL,
    had     INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (own_id, mark)
) STRICT;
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
INSERT INTO "pantry" VALUES(1,'balsamikový ocet','balsamikov ocet',NULL,NULL,NULL,NULL,NULL,0,0,1,'[]');
INSERT INTO "pantry" VALUES(2,'bryndza','bryndz','2026-12-24','2026-12-29',0,'{"g":250.0}',1,0,0,1,'[]');
CREATE TABLE photo (
    meal_id INTEGER PRIMARY KEY REFERENCES meal (id),
    -- Changes with the content.
    version TEXT NOT NULL,
    small   BLOB NOT NULL,
    large   BLOB NOT NULL
) STRICT;
CREATE TABLE placement (
    item_key   TEXT PRIMARY KEY,
    department TEXT NOT NULL
) STRICT;
INSERT INTO "placement" VALUES('musl','frozen');
CREATE TABLE plan (
    date     TEXT PRIMARY KEY,
    who      TEXT NOT NULL,
    meal_id  INTEGER REFERENCES meal (id),
    revision INTEGER NOT NULL,
    -- For how many it is cooked that evening, when it is another number than
    -- `who` makes.
    portions INTEGER
) STRICT;
INSERT INTO "plan" VALUES('2026-12-28','family',1,1,NULL);
INSERT INTO "plan" VALUES('2026-12-29','family',2,1,NULL);
INSERT INTO "plan" VALUES('2026-12-30','family',3,1,NULL);
INSERT INTO "plan" VALUES('2026-12-31','family',4,1,NULL);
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
INSERT INTO "purchase" VALUES('2026-12-28','musl','t1','{"already":null,"days":["2026-12-28","2026-12-31"],"had":false,"key":"musl","meals":["Mušle na víně","Ovocná mísa"],"name":"mušle","need":{"g":1300.0},"since":"2026-12-24","stamp":0}');
INSERT INTO "purchase" VALUES('2026-12-28','oregan','t2','{"already":null,"days":["2026-12-28"],"had":false,"key":"oregan","meals":["Mušle na víně"],"name":"čerstvé oregano","need":{"svazek":1.0},"since":"2026-12-24","stamp":0}');
INSERT INTO "purchase" VALUES('2026-12-28','cil','t3','{"already":null,"days":["2026-12-28"],"had":false,"key":"cil","meals":["Mušle na víně"],"name":"čili","need":{"ks":2.0},"since":"2026-12-24","stamp":0}');
CREATE TABLE put_away (
    mark TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    day  TEXT NOT NULL
) STRICT;
INSERT INTO "put_away" VALUES('t4','bryndza','2026-12-24');
CREATE TABLE refusal (
    meal_id  INTEGER NOT NULL REFERENCES meal (id),
    date     TEXT NOT NULL,
    -- From 0 to 1.
    strength REAL NOT NULL,
    -- It was too long for the evening, which says nothing about weekends.
    only_workdays INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (meal_id, date)
) STRICT;
CREATE TABLE sent_change (
    number INTEGER PRIMARY KEY AUTOINCREMENT,
    id     TEXT NOT NULL UNIQUE,
    day    TEXT NOT NULL
) STRICT;
INSERT INTO "sent_change" VALUES(1,'t1','2026-12-24');
INSERT INTO "sent_change" VALUES(2,'t2','2026-12-24');
INSERT INTO "sent_change" VALUES(3,'t3','2026-12-24');
INSERT INTO "sent_change" VALUES(4,'a1','2026-12-24');
INSERT INTO "sent_change" VALUES(5,'p1','2026-12-24');
INSERT INTO "sent_change" VALUES(6,'h1','2026-12-24');
INSERT INTO "sent_change" VALUES(7,'t4','2026-12-24');
INSERT INTO "sent_change" VALUES(8,'put away t4 2026-12-28 bryndz','2026-12-24');
INSERT INTO "sent_change" VALUES(9,'o1','2026-12-24');
INSERT INTO "sent_change" VALUES(10,'o2','2026-12-24');
CREATE TABLE session (
    digest  TEXT PRIMARY KEY,
    expires INTEGER NOT NULL
) STRICT;
CREATE TABLE settings (
    id           INTEGER PRIMARY KEY CHECK (id = 1),
    adults       INTEGER NOT NULL,
    children     INTEGER NOT NULL,
    child_halves INTEGER NOT NULL,
    staples_asked INTEGER NOT NULL DEFAULT 0,
    workday_minutes INTEGER
) STRICT;
INSERT INTO "settings" VALUES(1,2,2,2,0,NULL);
CREATE UNIQUE INDEX meal_name ON meal (name_key) WHERE archived = 0;
CREATE UNIQUE INDEX meal_slug ON meal (slug) WHERE archived = 0;
DELETE FROM "sqlite_sequence";
INSERT INTO "sqlite_sequence" VALUES('sent_change',10);
INSERT INTO "sqlite_sequence" VALUES('pantry',2);
COMMIT;
PRAGMA user_version = 8;
