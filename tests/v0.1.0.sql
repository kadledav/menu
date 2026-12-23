-- A database made by the code of the tag v0.1.0 through its API, as dumped by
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
    slug        TEXT
) STRICT;
INSERT INTO meal VALUES(1,'Rajčatová polévka','rajcatova polevka',4,30,1,unistr('6 rajče\u000a1 cibule\u000a600 ml voda\u000asůl'),'Uvařit.',0,1,'polevka');
INSERT INTO meal VALUES(2,'Těstoviny s rajčaty','testoviny s rajcaty',4,30,1,unistr('400 g těstoviny\u000arajčata 3 ks\u000amleté maso 300 g'),unistr('Uvařit.\u000aSmíchat.'),0,1,NULL);
INSERT INTO meal VALUES(3,'Karbanátky','karbanatky',4,30,1,unistr('500 g mletého masa\u000a1 vejce\u000ahladká mouka 50 g'),'Usmažit.',0,1,NULL);
INSERT INTO meal VALUES(4,'Pálivé kari','palive kari',4,30,0,unistr('400 ml kokosové mléko\u000a300 g rýže'),'Podusit.',0,1,NULL);
INSERT INTO meal VALUES(5,'Ovocný salát','ovocny salat',4,30,1,'','',0,1,NULL);
INSERT INTO meal VALUES(6,'Odebrané','odebrane',4,NULL,1,'1 kg cukr','',1,1,NULL);
CREATE TABLE photo (
    meal_id INTEGER PRIMARY KEY REFERENCES meal (id),
    -- Changes with the content.
    version TEXT NOT NULL,
    small   BLOB NOT NULL,
    large   BLOB NOT NULL
) STRICT;
INSERT INTO photo VALUES(1,'865dd231b2979f88',x'ffd8ff0101010101010101010101010101010101010101',x'ffd8ff020202020202020202020202020202020202020202020202020202020202020202020202020202020202020202020202020202020202020202020202');
INSERT INTO photo VALUES(3,'34e3ed2c36b8f47a',x'ffd8ff03030303030303030303030303030303030303030303030303',x'ffd8ff04040404040404040404040404040404040404040404040404040404040404040404040404040404040404040404040404040404040404040404040404040404040404040404');
CREATE TABLE plan (
    date     TEXT PRIMARY KEY,
    who      TEXT NOT NULL,
    meal_id  INTEGER REFERENCES meal (id),
    locked   INTEGER NOT NULL,
    revision INTEGER NOT NULL
) STRICT;
INSERT INTO "plan" VALUES('2026-12-23','two',4,1,1);
INSERT INTO "plan" VALUES('2026-12-28','family',1,1,2);
INSERT INTO "plan" VALUES('2026-12-29','two',2,1,1);
INSERT INTO "plan" VALUES('2026-12-30','family',3,0,1);
INSERT INTO "plan" VALUES('2026-12-31','nobody',NULL,1,1);
INSERT INTO "plan" VALUES('2027-01-01','two',5,1,1);
CREATE TABLE pantry (
    id       INTEGER PRIMARY KEY AUTOINCREMENT,
    name     TEXT NOT NULL,
    name_key TEXT NOT NULL UNIQUE
) STRICT;
INSERT INTO pantry VALUES(1,'mrkve','mrkv');
INSERT INTO pantry VALUES(2,'rýže','ryz');
INSERT INTO pantry VALUES(3,'mrkev','mrkev');
INSERT INTO pantry VALUES(5,'hladká mouka','hladk mouk');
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
INSERT INTO bought VALUES('2026-12-28','rajc','rajče','{"ks":7.5}','2026-12-23');
INSERT INTO bought VALUES('2026-12-28','rajcat','rajčata','{"ks":1.5}','2026-12-23');
INSERT INTO bought VALUES('2026-12-28','vod','voda','{"ml":750.0}','2026-12-23');
INSERT INTO bought VALUES('2026-12-28','mlet mas','mleté maso','{"g":150.0}','2026-12-23');
INSERT INTO bought VALUES('2026-12-28','cibul','cibule','{"ks":1.25}','2026-12-23');
CREATE TABLE settings (
    id              INTEGER PRIMARY KEY CHECK (id = 1),
    portions_two    INTEGER NOT NULL,
    portions_family INTEGER NOT NULL
) STRICT;
INSERT INTO settings VALUES(1,2,5);
CREATE TABLE session (
    digest  TEXT PRIMARY KEY,
    expires INTEGER NOT NULL
) STRICT;
PRAGMA writable_schema=ON;
CREATE TABLE IF NOT EXISTS sqlite_sequence(name,seq);
DELETE FROM sqlite_sequence;
INSERT INTO sqlite_sequence VALUES('pantry',5);
CREATE UNIQUE INDEX meal_name ON meal (name_key) WHERE archived = 0;
CREATE UNIQUE INDEX meal_slug ON meal (slug) WHERE archived = 0;
PRAGMA writable_schema=OFF;
COMMIT;
PRAGMA user_version = 1;
