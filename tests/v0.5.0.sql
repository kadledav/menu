-- A database made by the code of version 0.5.0 through its API, as dumped by
-- sqlite3: an invented household to try the migration on.
PRAGMA foreign_keys=OFF;
BEGIN TRANSACTION;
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
    protein     TEXT
) STRICT;
INSERT INTO meal VALUES(1,'Rajčatová polévka','rajcatova polevka',4,30,1,unistr('6 rajče\u000a1 cibule\u000asůl'),'Uvařit.',0,1,NULL,0,0,'polévky',NULL,NULL);
INSERT INTO meal VALUES(2,'Těstoviny s rajčaty','testoviny s rajcaty',4,30,1,unistr('400 g těstoviny\u000arajčata 3 ks\u000amleté maso 300 g'),'Uvařit.',0,1,NULL,0,0,NULL,'těstoviny',NULL);
INSERT INTO meal VALUES(3,'Palačinky','palacinky',4,30,1,unistr('500 ml mléko\u000a3 vejce\u000a250 g hladká mouka'),'Uvařit.',0,1,NULL,0,0,NULL,NULL,NULL);
INSERT INTO meal VALUES(4,'Rizoto','rizoto',4,75,1,unistr('300 g rýže\u000a1 cibule\u000a100 g sýr\u000a400 g kuřecí prsa'),'Uvařit.',0,1,NULL,0,0,NULL,NULL,NULL);
INSERT INTO meal VALUES(5,'Tip na kari','tip na kari',4,30,1,'300 g rýže','Uvařit.',0,1,NULL,1,0,NULL,NULL,NULL);
CREATE TABLE photo (
    meal_id INTEGER PRIMARY KEY REFERENCES meal (id),
    -- Changes with the content.
    version TEXT NOT NULL,
    small   BLOB NOT NULL,
    large   BLOB NOT NULL
) STRICT;
INSERT INTO photo VALUES(1,'9eb9d1f41160e17b',x'ffd8ff00000000000000000000000000000000000000',x'ffd8ff01010101010101010101010101010101010101010101010101010101010101010101010101010101');
CREATE TABLE plan (
    date     TEXT PRIMARY KEY,
    who      TEXT NOT NULL,
    meal_id  INTEGER REFERENCES meal (id),
    revision INTEGER NOT NULL,
    -- For how many it is cooked that evening, when it is another number than
    -- `who` makes.
    portions INTEGER
) STRICT;
INSERT INTO "plan" VALUES('2026-12-28','family',3,1,NULL);
INSERT INTO "plan" VALUES('2026-12-29','two',2,1,NULL);
INSERT INTO "plan" VALUES('2026-12-30','nobody',NULL,1,NULL);
INSERT INTO "plan" VALUES('2026-12-31','family',4,2,6);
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
    -- dinners. See supply.rs.
    dinners  INTEGER,
    amounts  TEXT,
    measured INTEGER,
    -- To be used up soon.
    use_up   INTEGER NOT NULL DEFAULT 0,
    -- Grows with every change, so that a stale page cannot remove food that
    -- was bought again meanwhile.
    revision INTEGER NOT NULL DEFAULT 1
) STRICT;
INSERT INTO pantry VALUES(1,'olej','olej',NULL,NULL,NULL,NULL,NULL,0,1);
INSERT INTO pantry VALUES(2,'čočka','cock',NULL,NULL,NULL,NULL,NULL,0,1);
INSERT INTO pantry VALUES(3,'sůl','sul',NULL,NULL,NULL,NULL,NULL,0,1);
INSERT INTO pantry VALUES(4,'sýr','syr','2026-12-24','2026-12-31',0,'{"g":100.0}',1,0,1);
INSERT INTO pantry VALUES(5,'hladká mouka','hladk mouk',NULL,NULL,NULL,NULL,NULL,0,1);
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
INSERT INTO always_home VALUES('h1',5,0,NULL,NULL,NULL,NULL,NULL);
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
INSERT INTO bought VALUES('2026-12-28','testovin','těstoviny','{"g":200.0}','2026-12-24','2026-12-29',1);
INSERT INTO bought VALUES('2026-12-28','ryz','rýže','{"g":450.0}','2026-12-24','2026-12-31',1);
INSERT INTO bought VALUES('2026-12-28','kurec prs','kuřecí prsa','{"g":400.0}','2026-12-24','2026-12-31',1);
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
INSERT INTO purchase VALUES('2026-12-28','testovin','t1','{"already":null,"days":["2026-12-29"],"had":false,"key":"testovin","meals":null,"name":"těstoviny","need":{"g":200.0},"since":"2026-12-24","stamp":4}');
INSERT INTO purchase VALUES('2026-12-28','ryz','t2','{"already":null,"days":["2026-12-31"],"had":false,"key":"ryz","meals":null,"name":"rýže","need":{"g":300.0},"since":"2026-12-24","stamp":5}');
INSERT INTO purchase VALUES('2026-12-28','kurec prs','t3','{"already":null,"days":["2026-12-31"],"had":false,"key":"kurec prs","meals":null,"name":"kuřecí prsa","need":{"g":400.0},"since":"2026-12-24","stamp":6}');
INSERT INTO purchase VALUES('2026-12-28','ryz','t6','{"already":{"amounts":{"g":300.0},"dinners":1,"marks":["t2"]},"days":["2026-12-31"],"had":false,"key":"ryz","meals":null,"name":"rýže","need":{"g":450.0},"since":"2026-12-24","stamp":9}');
CREATE TABLE had (
    mark     TEXT NOT NULL,
    week     TEXT NOT NULL,
    item_key TEXT NOT NULL,
    dinners  TEXT NOT NULL,
    PRIMARY KEY (mark, week, item_key)
) STRICT;
INSERT INTO had VALUES('t4','2026-12-28','vejce','[{"date":"2026-12-28","meal_id":3,"on_top_of":{}}]');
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
INSERT INTO brought VALUES('2026-12-28','syr','{"g":100.0}','["2026-12-31"]','["t5"]','2026-12-24',9);
INSERT INTO brought VALUES('2026-12-28','papirov uterk','{}','[]','["t7"]','2026-12-24',12);
CREATE TABLE opened_list (
    id   INTEGER PRIMARY KEY CHECK (id = 1),
    day  TEXT NOT NULL,
    week TEXT NOT NULL
) STRICT;
INSERT INTO opened_list VALUES(1,'2026-12-24','2026-12-28');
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
INSERT INTO own_item VALUES('o1','mlek','mléko','{"ml":2000.0}',NULL);
INSERT INTO own_item VALUES('o2','papirov uterk','papírové utěrky','{}',NULL);
INSERT INTO own_item VALUES('o3','granul','granule','{}',NULL);
CREATE TABLE own_purchase (
    own_id  TEXT NOT NULL REFERENCES own_item (id) ON DELETE CASCADE,
    mark    TEXT NOT NULL,
    -- How much of it the phone showed.
    amounts TEXT NOT NULL,
    had     INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (own_id, mark)
) STRICT;
INSERT INTO own_purchase VALUES('o2','t7','{}',0);
CREATE TABLE own_name (
    item_key TEXT PRIMARY KEY,
    name     TEXT NOT NULL,
    times    INTEGER NOT NULL,
    last     TEXT NOT NULL
) STRICT;
INSERT INTO own_name VALUES('mlek','mléko',1,'2026-12-24');
INSERT INTO own_name VALUES('papirov uterk','papírové utěrky',1,'2026-12-24');
INSERT INTO own_name VALUES('granul','granule',1,'2026-12-24');
CREATE TABLE placement (
    item_key   TEXT PRIMARY KEY,
    department TEXT NOT NULL
) STRICT;
INSERT INTO placement VALUES('granul','household');
CREATE TABLE sent_change (
    number INTEGER PRIMARY KEY AUTOINCREMENT,
    id     TEXT NOT NULL UNIQUE,
    day    TEXT NOT NULL
) STRICT;
INSERT INTO sent_change VALUES(1,'o1','2026-12-24');
INSERT INTO sent_change VALUES(2,'o2','2026-12-24');
INSERT INTO sent_change VALUES(3,'o3','2026-12-24');
INSERT INTO sent_change VALUES(4,'p1','2026-12-24');
INSERT INTO sent_change VALUES(5,'t1','2026-12-24');
INSERT INTO sent_change VALUES(6,'t2','2026-12-24');
INSERT INTO sent_change VALUES(7,'t3','2026-12-24');
INSERT INTO sent_change VALUES(8,'t5','2026-12-24');
INSERT INTO sent_change VALUES(9,'put away t5 2026-12-28 syr','2026-12-24');
INSERT INTO sent_change VALUES(10,'t6','2026-12-24');
INSERT INTO sent_change VALUES(11,'t4','2026-12-24');
INSERT INTO sent_change VALUES(12,'t7','2026-12-24');
INSERT INTO sent_change VALUES(13,'h1','2026-12-24');
INSERT INTO sent_change VALUES(14,'w1','2026-12-24');
CREATE TABLE put_away (
    mark TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    day  TEXT NOT NULL
) STRICT;
INSERT INTO put_away VALUES('t5','sýr','2026-12-24');
CREATE TABLE refusal (
    meal_id  INTEGER NOT NULL REFERENCES meal (id),
    date     TEXT NOT NULL,
    -- From 0 to 1.
    strength REAL NOT NULL,
    PRIMARY KEY (meal_id, date)
) STRICT;
INSERT INTO refusal VALUES(1,'2026-12-24',1.0);
CREATE TABLE settings (
    id           INTEGER PRIMARY KEY CHECK (id = 1),
    adults       INTEGER NOT NULL,
    children     INTEGER NOT NULL,
    child_halves INTEGER NOT NULL,
    staples_asked INTEGER NOT NULL DEFAULT 0
) STRICT;
INSERT INTO settings VALUES(1,2,2,2,1);
CREATE TABLE habit (
    weekday INTEGER PRIMARY KEY,
    chosen  INTEGER NOT NULL,
    who     TEXT NOT NULL
) STRICT;
CREATE TABLE session (
    digest  TEXT PRIMARY KEY,
    expires INTEGER NOT NULL
) STRICT;
PRAGMA writable_schema=ON;
CREATE TABLE IF NOT EXISTS sqlite_sequence(name,seq);
DELETE FROM sqlite_sequence;
INSERT INTO sqlite_sequence VALUES('pantry',5);
INSERT INTO sqlite_sequence VALUES('sent_change',14);
CREATE UNIQUE INDEX meal_name ON meal (name_key) WHERE archived = 0;
CREATE UNIQUE INDEX meal_slug ON meal (slug) WHERE archived = 0;
PRAGMA writable_schema=OFF;
COMMIT;
PRAGMA user_version = 6;
