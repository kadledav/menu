-- A database made by the code of version 0.2.0 through its API, as dumped by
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
INSERT INTO meal VALUES(1,'Rajčatová polévka','rajcatova polevka',4,30,1,unistr('6 rajče\u000a1 cibule\u000asůl'),'Uvařit.',0,1,'polevka');
INSERT INTO meal VALUES(2,'Těstoviny s rajčaty','testoviny s rajcaty',4,25,1,unistr('400 g těstoviny\u000arajčata 3 ks\u000amleté maso 300 g'),unistr('Uvařit.\u000aSmíchat.'),0,2,'testoviny');
INSERT INTO meal VALUES(3,'Pálivé kari','palive kari',4,30,0,unistr('400 ml kokosové mléko\u000a300 g rýže'),'Uvařit.',0,1,NULL);
INSERT INTO meal VALUES(4,'Palačinky','palacinky',4,30,1,unistr('500 ml mléko\u000a3 vejce\u000a250 g hladká mouka'),'Uvařit.',0,1,NULL);
INSERT INTO meal VALUES(5,'Odebrané','odebrane',4,30,1,'1 kg cukr','Uvařit.',1,1,NULL);
CREATE TABLE photo (
    meal_id INTEGER PRIMARY KEY REFERENCES meal (id),
    -- Changes with the content.
    version TEXT NOT NULL,
    small   BLOB NOT NULL,
    large   BLOB NOT NULL
) STRICT;
INSERT INTO photo VALUES(1,'865dd231b2979f88',x'ffd8ff0101010101010101010101010101010101010101',x'ffd8ff020202020202020202020202020202020202020202020202020202020202020202020202020202020202020202020202020202020202020202020202');
CREATE TABLE plan (
    date     TEXT PRIMARY KEY,
    who      TEXT NOT NULL,
    meal_id  INTEGER REFERENCES meal (id),
    revision INTEGER NOT NULL
) STRICT;
INSERT INTO "plan" VALUES('2026-12-24','two',3,1);
INSERT INTO "plan" VALUES('2026-12-28','family',4,2);
INSERT INTO "plan" VALUES('2026-12-29','two',2,1);
INSERT INTO "plan" VALUES('2026-12-30','nobody',NULL,1);
INSERT INTO "plan" VALUES('2026-12-31','family',NULL,2);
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
INSERT INTO pantry VALUES(1,'rýže','ryz',NULL,NULL,NULL,0,1);
INSERT INTO pantry VALUES(2,'vejce','vejce',NULL,NULL,NULL,1,2);
INSERT INTO pantry VALUES(3,'mléko','mlek','2026-12-24',1,'2026-12-28',0,1);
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
CREATE TABLE settings (
    id              INTEGER PRIMARY KEY CHECK (id = 1),
    portions_two    INTEGER NOT NULL,
    portions_family INTEGER NOT NULL
) STRICT;
INSERT INTO settings VALUES(1,2,4);
CREATE TABLE session (
    digest  TEXT PRIMARY KEY,
    expires INTEGER NOT NULL
) STRICT;
PRAGMA writable_schema=ON;
CREATE TABLE IF NOT EXISTS sqlite_sequence(name,seq);
DELETE FROM sqlite_sequence;
INSERT INTO sqlite_sequence VALUES('pantry',3);
CREATE UNIQUE INDEX meal_name ON meal (name_key) WHERE archived = 0;
CREATE UNIQUE INDEX meal_slug ON meal (slug) WHERE archived = 0;
PRAGMA writable_schema=OFF;
COMMIT;
PRAGMA user_version = 2;
