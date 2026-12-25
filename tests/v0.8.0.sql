-- A database made by the code of version 0.8.0 from the one of 0.7.0 and through its
-- API, as dumped by sqlite3: an invented household to try the migration on.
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
    protein     TEXT,
    -- How often the household wants it: often, sometimes or never. Empty until
    -- somebody says it.
    taste       TEXT
) STRICT;
INSERT INTO meal VALUES(1,'Rizoto','rizoto',3,NULL,1,unistr('300 g rýže\u000a100 g sýr\u000a1 cibule\u000asladká paprika'),'',0,1,NULL,0,0,NULL,NULL,NULL,'sometimes');
INSERT INTO meal VALUES(2,'Špagety','spagety',3,NULL,1,unistr('200 g těstoviny\u000a400 g mleté maso\u000aolej'),'',0,1,NULL,0,0,NULL,NULL,NULL,NULL);
INSERT INTO meal VALUES(3,'Omeleta','omeleta',3,NULL,1,unistr('4 vejce\u000a100 g sýr\u000asůl\u000apepř'),'',0,1,NULL,0,0,NULL,NULL,NULL,NULL);
INSERT INTO meal VALUES(4,'Čočka na kyselo','cocka na kyselo',3,NULL,1,unistr('200 g čočka\u000a30 g hladká mouka\u000aocet'),'',0,1,NULL,0,0,NULL,NULL,NULL,'often');
CREATE TABLE photo (
    meal_id INTEGER PRIMARY KEY REFERENCES meal (id),
    -- Changes with the content.
    version TEXT NOT NULL,
    small   BLOB NOT NULL,
    large   BLOB NOT NULL
) STRICT;
CREATE TABLE plan (
    date     TEXT PRIMARY KEY,
    who      TEXT NOT NULL,
    meal_id  INTEGER REFERENCES meal (id),
    revision INTEGER NOT NULL,
    -- For how many it is cooked that evening, when it is another number than
    -- `who` makes.
    portions INTEGER
, cooked_on TEXT, cooked_for REAL) STRICT;
INSERT INTO "plan" VALUES('2026-12-28','family',1,1,NULL,NULL,NULL);
INSERT INTO "plan" VALUES('2026-12-29','nobody',NULL,3,NULL,NULL,NULL);
INSERT INTO "plan" VALUES('2026-12-30','family',2,3,NULL,NULL,NULL);
INSERT INTO "plan" VALUES('2026-12-31','family',1,3,NULL,NULL,NULL);
INSERT INTO "plan" VALUES('2027-01-01','family',4,1,NULL,NULL,NULL);
INSERT INTO "plan" VALUES('2027-01-02','family',3,1,NULL,NULL,NULL);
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
    -- It is in the freezer, where it keeps for months.
    frozen   INTEGER NOT NULL DEFAULT 0,
    -- Grows with every change, so that a stale page cannot remove food that
    -- was bought again meanwhile.
    revision INTEGER NOT NULL DEFAULT 1
, kept TEXT NOT NULL DEFAULT '[]') STRICT;
INSERT INTO pantry VALUES(1,'olej','olej',NULL,NULL,NULL,NULL,NULL,0,0,1,'[]');
INSERT INTO pantry VALUES(2,'vejce','vejce','2026-12-30','2026-12-24',4,'{}',0,0,0,1,'[]');
INSERT INTO pantry VALUES(3,'čočka','cock','2026-12-30','2027-02-08',4,'{}',0,0,0,1,'[]');
INSERT INTO pantry VALUES(4,'mražený hrášek','hrask mrazen','2026-12-30','2027-02-08',4,'{}',0,0,0,2,'[]');
INSERT INTO pantry VALUES(5,'losos','losos','2026-12-24','2026-12-24',1,'{}',0,0,0,2,'[]');
INSERT INTO pantry VALUES(6,'okurka','okurk','2026-12-30','2026-12-24',4,'{}',0,0,0,1,'[]');
INSERT INTO pantry VALUES(7,'sůl','sul',NULL,NULL,NULL,NULL,NULL,0,0,1,'[]');
INSERT INTO pantry VALUES(8,'sýr','syr','2026-12-30','2026-12-30',0,'{"g":100.0}',1,0,0,1,'[]');
INSERT INTO pantry VALUES(9,'hladká mouka','hladk mouk',NULL,NULL,NULL,NULL,NULL,0,0,1,'[]');
INSERT INTO pantry VALUES(10,'těstoviny','testovin',NULL,NULL,NULL,NULL,NULL,0,0,1,'[]');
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
INSERT INTO always_home VALUES('c3',9,0,NULL,NULL,NULL,NULL,NULL);
INSERT INTO always_home VALUES('c4',10,0,NULL,NULL,NULL,NULL,NULL);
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
INSERT INTO bought VALUES('2026-12-28','ryz','rýže','{"g":0.0}','2026-12-30','2026-12-28',0);
INSERT INTO bought VALUES('2026-12-28','cibul','cibule','{"ks":0.0}','2026-12-30','2026-12-28',0);
INSERT INTO bought VALUES('2026-12-28','mas mlet','mleté maso','{"g":530.0}','2026-12-30','2026-12-29',1);
INSERT INTO bought VALUES('2026-12-28','ocet','ocet','{}','2026-12-30','2027-01-01',1);
INSERT INTO bought VALUES('2026-12-28','pepr','pepř','{}','2026-12-30','2026-12-31',1);
INSERT INTO bought VALUES('2026-12-28','paprik sladk','sladká paprika','{}','2026-12-30','2026-12-28',0);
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
INSERT INTO purchase VALUES('2026-12-28','ryz','c2','{"already":null,"days":["2026-12-28"],"had":false,"key":"ryz","meals":["Rizoto"],"name":"rýže","need":{"g":300.0},"since":"2026-12-24","stamp":2}');
INSERT INTO purchase VALUES('2026-12-28','cibul','d1','{"already":null,"days":["2026-12-28"],"had":false,"key":"cibul","meals":["Rizoto"],"name":"cibule","need":{"ks":1.0},"since":"2026-12-24","stamp":7}');
INSERT INTO purchase VALUES('2026-12-28','mas mlet','d2','{"already":null,"days":["2026-12-29"],"had":false,"key":"mas mlet","meals":["Špagety"],"name":"mleté maso","need":{"g":530.0},"since":"2026-12-24","stamp":7}');
INSERT INTO purchase VALUES('2026-12-28','ocet','d3','{"already":null,"days":["2027-01-01"],"had":false,"key":"ocet","meals":["Čočka na kyselo"],"name":"ocet","need":{},"since":"2026-12-24","stamp":7}');
INSERT INTO purchase VALUES('2026-12-28','pepr','d4','{"already":null,"days":["2026-12-31"],"had":false,"key":"pepr","meals":["Omeleta"],"name":"pepř","need":{},"since":"2026-12-24","stamp":7}');
INSERT INTO purchase VALUES('2026-12-28','paprik sladk','d5','{"already":null,"days":["2026-12-28"],"had":false,"key":"paprik sladk","meals":["Rizoto"],"name":"sladká paprika","need":{},"since":"2026-12-24","stamp":7}');
CREATE TABLE had (
    mark     TEXT NOT NULL,
    week     TEXT NOT NULL,
    item_key TEXT NOT NULL,
    dinners  TEXT NOT NULL,
    PRIMARY KEY (mark, week, item_key)
) STRICT;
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
INSERT INTO brought VALUES('2026-12-28','syr','{"g":200.0}','["2026-12-28","2026-12-30"]','["c1"]','2026-12-24',2);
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
CREATE TABLE own_purchase (
    own_id  TEXT NOT NULL REFERENCES own_item (id) ON DELETE CASCADE,
    mark    TEXT NOT NULL,
    -- How much of it the phone showed.
    amounts TEXT NOT NULL,
    had     INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (own_id, mark)
) STRICT;
CREATE TABLE own_name (
    item_key TEXT PRIMARY KEY,
    name     TEXT NOT NULL,
    times    INTEGER NOT NULL,
    last     TEXT NOT NULL
) STRICT;
CREATE TABLE placement (
    item_key   TEXT PRIMARY KEY,
    department TEXT NOT NULL
) STRICT;
CREATE TABLE sent_change (
    number INTEGER PRIMARY KEY AUTOINCREMENT,
    id     TEXT NOT NULL UNIQUE,
    day    TEXT NOT NULL
) STRICT;
INSERT INTO sent_change VALUES(1,'c1','2026-12-24');
INSERT INTO sent_change VALUES(2,'put away c1 2026-12-28 syr','2026-12-24');
INSERT INTO sent_change VALUES(3,'c2','2026-12-24');
INSERT INTO sent_change VALUES(4,'c3','2026-12-24');
INSERT INTO sent_change VALUES(5,'c4','2026-12-24');
INSERT INTO sent_change VALUES(6,'c5','2026-12-24');
INSERT INTO sent_change VALUES(7,'c6','2026-12-24');
INSERT INTO sent_change VALUES(8,'d1','2026-12-24');
INSERT INTO sent_change VALUES(9,'d2','2026-12-24');
INSERT INTO sent_change VALUES(10,'d3','2026-12-24');
INSERT INTO sent_change VALUES(11,'d4','2026-12-24');
INSERT INTO sent_change VALUES(12,'d5','2026-12-24');
INSERT INTO sent_change VALUES(13,'d6','2026-12-30');
INSERT INTO sent_change VALUES(14,'d7','2026-12-30');
CREATE TABLE put_away (
    mark TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    day  TEXT NOT NULL
) STRICT;
INSERT INTO put_away VALUES('c1','sýr','2026-12-24');
CREATE TABLE refusal (
    meal_id  INTEGER NOT NULL REFERENCES meal (id),
    date     TEXT NOT NULL,
    -- From 0 to 1.
    strength REAL NOT NULL,
    -- It was too long for the evening, which says nothing about weekends.
    only_workdays INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (meal_id, date)
) STRICT;
CREATE TABLE left_food (
    item_key TEXT PRIMARY KEY,
    name     TEXT NOT NULL,
    -- The day it was left.
    day      TEXT NOT NULL,
    answered INTEGER NOT NULL DEFAULT 0
) STRICT;
CREATE TABLE settings (
    id           INTEGER PRIMARY KEY CHECK (id = 1),
    adults       INTEGER NOT NULL,
    children     INTEGER NOT NULL,
    child_halves INTEGER NOT NULL,
    staples_asked INTEGER NOT NULL DEFAULT 0,
    workday_minutes INTEGER
) STRICT;
INSERT INTO settings VALUES(1,2,2,1,1,NULL);
CREATE TABLE habit (
    weekday INTEGER PRIMARY KEY,
    chosen  INTEGER NOT NULL,
    who     TEXT NOT NULL
) STRICT;
CREATE TABLE session (
    digest  TEXT PRIMARY KEY,
    expires INTEGER NOT NULL
) STRICT;
CREATE TABLE home_before (
                 mark     TEXT NOT NULL,
                 item_key TEXT NOT NULL,
                 name     TEXT,
                 since    TEXT,
                 until    TEXT,
                 dinners  INTEGER,
                 amounts  TEXT,
                 measured INTEGER,
                 use_up   INTEGER,
                 frozen   INTEGER,
                 kept     TEXT,
                 left_at  INTEGER, food INTEGER,
                 PRIMARY KEY (mark, item_key)
             ) STRICT;
INSERT INTO home_before VALUES('c6','mrazen',NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL,NULL);
CREATE TABLE asked_staple (
                 item_key TEXT PRIMARY KEY
             ) STRICT;
INSERT INTO asked_staple VALUES('olej');
INSERT INTO asked_staple VALUES('sul');
INSERT INTO asked_staple VALUES('hladk mouk');
CREATE TABLE stand_in (
                 id      INTEGER PRIMARY KEY CHECK (id = 1),
                 date    TEXT NOT NULL,
                 planned TEXT NOT NULL
             ) STRICT;
INSERT INTO stand_in VALUES(1,'2026-12-31','{"meal_id":3,"moved_to":"2027-01-02","moved":[],"days":[{"before":{"date":"2026-12-31","who":"family","meal_id":3,"portions":null,"cooked_on":null,"revision":3},"left":{"who":"family","meal_id":1,"portions":null,"cooked_on":null}},{"before":{"date":"2027-01-02","who":"family","meal_id":null,"portions":null,"cooked_on":null,"revision":1},"left":{"who":"family","meal_id":3,"portions":null,"cooked_on":null}}],"same":[],"turned_down":[]}');
CREATE TABLE eaten (
                 day      TEXT NOT NULL,
                 item_key TEXT NOT NULL,
                 week     TEXT NOT NULL,
                 name     TEXT NOT NULL,
                 part     TEXT NOT NULL,
                 PRIMARY KEY (day, item_key, week)
             ) STRICT;
INSERT INTO eaten VALUES('2026-12-28','syr','','sýr','{"supply":{"dinners":0,"amounts":{"g":100.0},"measured":1},"kept":[],"until":"2026-12-30","use_up":false,"frozen":false,"gone":false}');
INSERT INTO eaten VALUES('2026-12-28','ryz','2026-12-28','rýže','{"supply":{"dinners":0,"amounts":{"g":300.0},"measured":1},"kept":[],"until":"2026-12-28","use_up":false,"frozen":false,"gone":false}');
INSERT INTO eaten VALUES('2026-12-28','cibul','2026-12-28','cibule','{"supply":{"dinners":0,"amounts":{"ks":1.0},"measured":1},"kept":[],"until":"2026-12-28","use_up":false,"frozen":false,"gone":false}');
INSERT INTO eaten VALUES('2026-12-28','paprik sladk','2026-12-28','sladká paprika','{"supply":{"dinners":0,"amounts":{},"measured":1},"kept":[],"until":"2026-12-28","use_up":false,"frozen":false,"gone":false}');
CREATE TABLE uncooked (
                 date     TEXT PRIMARY KEY,
                 meal_id  INTEGER NOT NULL REFERENCES meal (id),
                 who      TEXT NOT NULL,
                 portions INTEGER,
                 cooked_on TEXT,
                 later    TEXT,
                 fell     TEXT,
                 food     TEXT
             ) STRICT;
INSERT INTO uncooked VALUES('2026-12-29',2,'two',4,NULL,'{"date":"2026-12-30","revision":3,"people":["family",null]}',NULL,'{"state":[{"columns":["id","name","name_key","since","until","dinners","amounts","measured","use_up","frozen","revision","kept"],"rows":[[1,"olej","olej",null,null,null,null,null,0,0,1,"[]"],[2,"vejce","vejce","2026-12-24","2026-12-24",4,"{}",0,0,0,1,"[]"],[3,"čočka","cock","2026-12-24","2027-02-08",4,"{}",0,0,0,1,"[]"],[4,"mražený hrášek","hrask mrazen","2026-12-24","2027-02-08",4,"{}",0,0,0,2,"[]"],[5,"losos","losos","2026-12-24","2026-12-24",1,"{}",0,0,0,2,"[]"],[6,"okurka","okurk","2026-12-24","2026-12-24",4,"{}",0,0,0,1,"[]"],[7,"sůl","sul",null,null,null,null,null,0,0,1,"[]"],[8,"sýr","syr","2026-12-24","2026-12-30",0,"{\"g\":200.0}",2,0,0,1,"[]"],[9,"hladká mouka","hladk mouk",null,null,null,null,null,0,0,1,"[]"],[10,"těstoviny","testovin",null,null,null,null,null,0,0,1,"[]"]]},{"columns":["day","item_key","week","name","part"],"rows":[]},{"columns":["date","item_key","meal_id"],"rows":[]},{"columns":["week","item_key","name","amounts","since","last_dinner","dinners"],"rows":[["2026-12-28","ryz","rýže","{\"g\":300.0}","2026-12-24","2026-12-28",1],["2026-12-28","cibul","cibule","{\"ks\":1.0}","2026-12-24","2026-12-28",1],["2026-12-28","mas mlet","mleté maso","{\"g\":530.0}","2026-12-24","2026-12-29",1],["2026-12-28","ocet","ocet","{}","2026-12-24","2027-01-01",1],["2026-12-28","pepr","pepř","{}","2026-12-24","2026-12-31",1],["2026-12-28","paprik sladk","sladká paprika","{}","2026-12-24","2026-12-28",1]]},{"columns":["week","item_key","mark","seen"],"rows":[["2026-12-28","ryz","c2","{\"already\":null,\"days\":[\"2026-12-28\"],\"had\":false,\"key\":\"ryz\",\"meals\":[\"Rizoto\"],\"name\":\"rýže\",\"need\":{\"g\":300.0},\"since\":\"2026-12-24\",\"stamp\":2}"],["2026-12-28","cibul","d1","{\"already\":null,\"days\":[\"2026-12-28\"],\"had\":false,\"key\":\"cibul\",\"meals\":[\"Rizoto\"],\"name\":\"cibule\",\"need\":{\"ks\":1.0},\"since\":\"2026-12-24\",\"stamp\":7}"],["2026-12-28","mas mlet","d2","{\"already\":null,\"days\":[\"2026-12-29\"],\"had\":false,\"key\":\"mas mlet\",\"meals\":[\"Špagety\"],\"name\":\"mleté maso\",\"need\":{\"g\":530.0},\"since\":\"2026-12-24\",\"stamp\":7}"],["2026-12-28","ocet","d3","{\"already\":null,\"days\":[\"2027-01-01\"],\"had\":false,\"key\":\"ocet\",\"meals\":[\"Čočka na kyselo\"],\"name\":\"ocet\",\"need\":{},\"since\":\"2026-12-24\",\"stamp\":7}"],["2026-12-28","pepr","d4","{\"already\":null,\"days\":[\"2026-12-31\"],\"had\":false,\"key\":\"pepr\",\"meals\":[\"Omeleta\"],\"name\":\"pepř\",\"need\":{},\"since\":\"2026-12-24\",\"stamp\":7}"],["2026-12-28","paprik sladk","d5","{\"already\":null,\"days\":[\"2026-12-28\"],\"had\":false,\"key\":\"paprik sladk\",\"meals\":[\"Rizoto\"],\"name\":\"sladká paprika\",\"need\":{},\"since\":\"2026-12-24\",\"stamp\":7}"]]},{"columns":["mark","week","item_key","dinners"],"rows":[]},{"columns":["week","item_key","amounts","days","marks","day","number"],"rows":[["2026-12-28","syr","{\"g\":200.0}","[\"2026-12-28\",\"2026-12-30\"]","[\"c1\"]","2026-12-24",2]]},{"columns":["mark","name","day"],"rows":[["c1","sýr","2026-12-24"]]},{"columns":["item_key","name","day","answered"],"rows":[]}],"after":"bb127f499ace1ffa67010d43eb531834d4b1893a74af3d2860af045eab896525"}');
CREATE TABLE taken_out (
                 date     TEXT NOT NULL,
                 item_key TEXT NOT NULL,
                 meal_id  INTEGER NOT NULL REFERENCES meal (id),
                 PRIMARY KEY (date, item_key, meal_id)
             ) STRICT;
PRAGMA writable_schema=ON;
CREATE TABLE IF NOT EXISTS sqlite_sequence(name,seq);
DELETE FROM sqlite_sequence;
INSERT INTO sqlite_sequence VALUES('pantry',11);
INSERT INTO sqlite_sequence VALUES('sent_change',14);
CREATE UNIQUE INDEX meal_name ON meal (name_key) WHERE archived = 0;
CREATE UNIQUE INDEX meal_slug ON meal (slug) WHERE archived = 0;
PRAGMA writable_schema=OFF;
COMMIT;
PRAGMA user_version = 9;
