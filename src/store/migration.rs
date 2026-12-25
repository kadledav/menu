//! Databases of older versions.

use std::collections::{BTreeMap, HashSet};

use jiff::civil::Date;
use rusqlite::params;

use super::{Store, Tick};
use crate::error::AppError;
use crate::food::{is_tap_water, key_of};
use crate::stock::claim;

impl Store {
    /// From version 0.1. Days are no longer locked, food at home has a date,
    /// a flag and a revision, and foods are compared in another way.
    pub(super) fn migrate_from_1(&self) -> Result<(), AppError> {
        self.db.execute_batch(
            "ALTER TABLE plan DROP COLUMN locked;
             ALTER TABLE pantry ADD COLUMN since TEXT;
             ALTER TABLE pantry ADD COLUMN dinners INTEGER;
             ALTER TABLE pantry ADD COLUMN until TEXT;
             ALTER TABLE pantry ADD COLUMN use_up INTEGER NOT NULL DEFAULT 0;
             ALTER TABLE pantry ADD COLUMN revision INTEGER NOT NULL DEFAULT 1;
             ALTER TABLE bought ADD COLUMN last_dinner TEXT;
             ALTER TABLE bought ADD COLUMN dinners INTEGER;",
        )?;
        Ok(())
    }

    /// Also from version 0.1, before `migrate_from_4`.
    pub(super) fn rename_keys(&self) -> Result<(), AppError> {
        self.rename_pantry_keys()?;
        self.rename_tick_keys()
    }

    /// From version 0.3. The shopping has things added by hand, departments
    /// and changes sent by phones.
    pub(super) fn migrate_from_3(&self) -> Result<(), AppError> {
        self.db.execute_batch(
            "ALTER TABLE bought ADD COLUMN mark TEXT NOT NULL DEFAULT '';
             CREATE TABLE own_item (
                 id       TEXT PRIMARY KEY,
                 item_key TEXT NOT NULL,
                 name     TEXT NOT NULL,
                 amounts  TEXT NOT NULL,
                 mark     TEXT,
                 removed  TEXT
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
             ) STRICT;",
        )?;
        Ok(())
    }

    /// From a version 0.4 that was only tried out. Every tick is kept on its
    /// own, not only one of each line.
    pub(super) fn migrate_from_4(&self) -> Result<(), AppError> {
        self.db.execute_batch(
            "CREATE TABLE purchase (
                 week     TEXT NOT NULL,
                 item_key TEXT NOT NULL,
                 mark     TEXT NOT NULL,
                 seen     TEXT,
                 PRIMARY KEY (week, item_key, mark),
                 FOREIGN KEY (week, item_key) REFERENCES bought (week, item_key) ON DELETE CASCADE
             ) STRICT;
             INSERT INTO purchase (week, item_key, mark) SELECT week, item_key, mark FROM bought;
             ALTER TABLE bought DROP COLUMN mark;
             CREATE TABLE own_purchase (
                 own_id  TEXT NOT NULL REFERENCES own_item (id) ON DELETE CASCADE,
                 mark    TEXT NOT NULL,
                 amounts TEXT NOT NULL,
                 PRIMARY KEY (own_id, mark)
             ) STRICT;
             INSERT INTO own_purchase (own_id, mark, amounts)
                 SELECT id, mark, amounts FROM own_item WHERE mark IS NOT NULL;
             ALTER TABLE own_item DROP COLUMN mark;
             CREATE TABLE opened_list (
                 id   INTEGER PRIMARY KEY CHECK (id = 1),
                 day  TEXT NOT NULL,
                 week TEXT NOT NULL
             ) STRICT;
             CREATE TABLE put_away (
                 mark TEXT PRIMARY KEY,
                 name TEXT NOT NULL,
                 day  TEXT NOT NULL
             ) STRICT;",
        )?;
        Ok(())
    }

    /// From version 0.4. A dinner may be for another number of people, food at home
    /// has amounts, and phones may say what is at home, this time or always. How
    /// much there is of the food put away before, nobody knows.
    pub(super) fn migrate_from_5(&self) -> Result<(), AppError> {
        self.db.execute_batch(
            "ALTER TABLE plan ADD COLUMN portions INTEGER;
             ALTER TABLE pantry ADD COLUMN amounts TEXT;
             ALTER TABLE pantry ADD COLUMN measured INTEGER;
             UPDATE pantry SET amounts = '{}', measured = 0 WHERE until IS NOT NULL;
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
                 day      TEXT NOT NULL,
                 number   INTEGER NOT NULL
             ) STRICT;
             ALTER TABLE own_purchase ADD COLUMN had INTEGER NOT NULL DEFAULT 0;
             CREATE TABLE always_home (
                 mark      TEXT PRIMARY KEY,
                 food      INTEGER NOT NULL,
                 was_there INTEGER NOT NULL,
                 since     TEXT,
                 until     TEXT,
                 dinners   INTEGER,
                 amounts   TEXT,
                 measured  INTEGER
             ) STRICT;",
        )?;
        Ok(())
    }

    /// From version 0.5. A meal has a taste, food left after a dinner that was called
    /// off is asked about and may be frozen, a refusal may be only for working days, and the time for
    /// cooking then is remembered.
    pub(super) fn migrate_from_6(&self) -> Result<(), AppError> {
        self.db.execute_batch(
            "ALTER TABLE meal ADD COLUMN taste TEXT;
             ALTER TABLE pantry ADD COLUMN frozen INTEGER NOT NULL DEFAULT 0;
             ALTER TABLE refusal ADD COLUMN only_workdays INTEGER NOT NULL DEFAULT 0;
             ALTER TABLE settings ADD COLUMN workday_minutes INTEGER;
             CREATE TABLE left_food (
                 item_key TEXT PRIMARY KEY,
                 name     TEXT NOT NULL,
                 day      TEXT NOT NULL,
                 answered INTEGER NOT NULL DEFAULT 0
             ) STRICT;",
        )?;
        Ok(())
    }

    /// From version 0.6. Every staple is asked about once, and phones may say that a food
    /// has to be bought though it is at home. Until now everything typed was there for
    /// good, and nobody can tell it from what was put away before version 0.2. So only
    /// staples and what somebody lately said to have always stay so; the rest is as if
    /// it was typed today.
    pub(super) fn migrate_from_7(&self) -> Result<(), AppError> {
        self.db.execute_batch(
            "ALTER TABLE pantry ADD COLUMN kept TEXT NOT NULL DEFAULT '[]';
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
                 left_at  INTEGER,
                 PRIMARY KEY (mark, item_key)
             ) STRICT;
             CREATE TABLE asked_staple (
                 item_key TEXT PRIMARY KEY
             ) STRICT;",
        )?;
        // By UTC, so never a day that did not begin here yet.
        let today: String = self
            .db
            .query_row("SELECT date('now')", [], |row| row.get(0))?;
        let today: Date = today
            .parse()
            .map_err(|_| AppError::Internal(format!("{today} is no date")))?;
        let said_always: HashSet<i64> = self
            .db
            .prepare("SELECT food FROM always_home")?
            .query_map([], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        let placements = self.placements()?;
        for item in self.pantry()? {
            if item.bought_for.is_some() {
                continue;
            }
            if item.food.is_staple() {
                self.note_staple_asked(&item.food.plain().key())?;
            } else if !said_always.contains(&item.id) {
                let said = claim(&placements, &item.food, &item.name, today);
                self.settle_pantry(item.id, &said)?;
            }
        }
        Ok(())
    }

    /// From version 0.7. A dish may be cooked for two evenings, the server remembers what the
    /// quick dinner of tonight stands in for, and what dinners took is written down for a few
    /// days, for one that was not cooked after all.
    pub(super) fn migrate_from_8(&self) -> Result<(), AppError> {
        self.db.execute_batch(
            "ALTER TABLE plan ADD COLUMN cooked_on TEXT;
             ALTER TABLE plan ADD COLUMN cooked_for REAL;
             CREATE TABLE stand_in (
                 id      INTEGER PRIMARY KEY CHECK (id = 1),
                 date    TEXT NOT NULL,
                 planned TEXT NOT NULL
             ) STRICT;
             CREATE TABLE eaten (
                 day      TEXT NOT NULL,
                 item_key TEXT NOT NULL,
                 week     TEXT NOT NULL,
                 name     TEXT NOT NULL,
                 part     TEXT NOT NULL,
                 PRIMARY KEY (day, item_key, week)
             ) STRICT;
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
             CREATE TABLE taken_out (
                 date     TEXT NOT NULL,
                 item_key TEXT NOT NULL,
                 meal_id  INTEGER NOT NULL REFERENCES meal (id),
                 PRIMARY KEY (date, item_key, meal_id)
             ) STRICT;
             ALTER TABLE home_before ADD COLUMN food INTEGER;",
        )?;
        Ok(())
    }

    /// From version 0.8. Both phones offer the same dinners for an evening, and one can be
    /// without meat.
    pub(super) fn migrate_from_9(&self) -> Result<(), AppError> {
        self.db.execute_batch(
            "CREATE TABLE shared_three (
                 id      INTEGER PRIMARY KEY CHECK (id = 1),
                 number  INTEGER NOT NULL,
                 date    TEXT NOT NULL,
                 offered TEXT NOT NULL
             ) STRICT;
             CREATE TABLE meatless_evening (
                 date TEXT PRIMARY KEY
             ) STRICT;
             ALTER TABLE meal ADD COLUMN meatless INTEGER;",
        )?;
        Ok(())
    }

    /// From version 0.2. There are tips, meals that are alike and refusals, and
    /// the portions follow from the people of the household.
    pub(super) fn migrate_from_2(&self) -> Result<(), AppError> {
        let (two, family): (u32, u32) = self.db.query_row(
            "SELECT portions_two, portions_family FROM settings",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        // A new meal has the revision 1, so another one was changed since.
        self.db.execute_batch(
            "ALTER TABLE meal ADD COLUMN tip INTEGER NOT NULL DEFAULT 0;
             ALTER TABLE meal ADD COLUMN edited INTEGER NOT NULL DEFAULT 0;
             ALTER TABLE meal ADD COLUMN group_name TEXT;
             ALTER TABLE meal ADD COLUMN base TEXT;
             ALTER TABLE meal ADD COLUMN protein TEXT;
             UPDATE meal SET edited = revision > 1;
             CREATE TABLE refusal (
                 meal_id  INTEGER NOT NULL REFERENCES meal (id),
                 date     TEXT NOT NULL,
                 strength REAL NOT NULL,
                 PRIMARY KEY (meal_id, date)
             ) STRICT;
             CREATE TABLE habit (
                 weekday INTEGER PRIMARY KEY,
                 chosen  INTEGER NOT NULL,
                 who     TEXT NOT NULL
             ) STRICT;
             DROP TABLE settings;
             CREATE TABLE settings (
                 id           INTEGER PRIMARY KEY CHECK (id = 1),
                 adults       INTEGER NOT NULL,
                 children     INTEGER NOT NULL,
                 child_halves INTEGER NOT NULL,
                 staples_asked INTEGER NOT NULL DEFAULT 0
             ) STRICT;",
        )?;
        let (children, child_halves) = children_eating(family.saturating_sub(two));
        self.db.execute(
            "INSERT INTO settings (id, adults, children, child_halves) VALUES (1, ?1, ?2, ?3)",
            params![two, children, child_halves],
        )?;
        Ok(())
    }

    /// What is one food now stays there once, under the name written first.
    fn rename_pantry_keys(&self) -> Result<(), AppError> {
        let foods: Vec<(i64, String)> = self
            .db
            .prepare("SELECT id, name FROM pantry ORDER BY id")?
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<Result<_, _>>()?;
        // Out of the way first: an old key may be the new one of another food.
        self.db
            .execute("UPDATE pantry SET name_key = '#' || id", [])?;
        for (id, name) in foods {
            let kept = self.db.execute(
                "UPDATE OR IGNORE pantry SET name_key = ?2 WHERE id = ?1",
                params![id, key_of(&name)],
            )?;
            if kept == 0 {
                self.db.execute("DELETE FROM pantry WHERE id = ?1", [id])?;
            }
        }
        Ok(())
    }

    /// Ticks of what is one item now become one, for what both of them were.
    fn rename_tick_keys(&self) -> Result<(), AppError> {
        let mut ticks: BTreeMap<_, Tick> = BTreeMap::new();
        for mut tick in self.ticks()? {
            if is_tap_water(&tick.name) {
                continue;
            }
            tick.key = key_of(&tick.name);
            match ticks.get_mut(&(tick.week, tick.key.clone())) {
                Some(same) => {
                    // From the later day on both amounts are there.
                    same.since = same.since.max(tick.since);
                    for (unit, amount) in tick.amounts {
                        *same.amounts.entry(unit).or_default() += amount;
                    }
                }
                None => {
                    ticks.insert((tick.week, tick.key.clone()), tick);
                }
            }
        }
        self.db.execute("DELETE FROM bought", [])?;
        ticks.values().try_for_each(|tick| self.set_tick(tick))
    }
}

/// The children, and the halves of a portion each of them eats, that make up
/// the portions a family had on top of those for two.
fn children_eating(portions: u32) -> (u32, u32) {
    match portions {
        1 => (2, 1),
        _ => (portions, 2),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use rusqlite::Connection;
    use serde::de::IgnoredAny;

    use super::*;
    use crate::food::Food;
    use crate::leftover;
    use crate::own;
    use crate::photo::Size;
    use crate::shopping;
    use crate::store::{PantryItem, PlanDay, Traits, Twice, Who};

    const OLD: &str = include_str!("../../tests/v0.1.0.sql");
    const OLD_2: &str = include_str!("../../tests/v0.2.0.sql");
    const OLD_3: &str = include_str!("../../tests/v0.3.0.sql");
    const OLD_4: &str = include_str!("../../tests/v0.4.0.sql");
    const OLD_5: &str = include_str!("../../tests/v0.5.0.sql");
    const OLD_6: &str = include_str!("../../tests/v0.6.0.sql");
    const OLD_7: &str = include_str!("../../tests/v0.7.0.sql");
    const OLD_8: &str = include_str!("../../tests/v0.8.0.sql");

    fn old(dump: &str) -> Connection {
        let db = Connection::open_in_memory().expect("in-memory database");
        db.execute_batch(dump).expect("the old database");
        db
    }

    fn assert_sound(store: &Store) {
        assert_eq!(
            columns(store),
            columns(&Store::in_memory().expect("a new one"))
        );
        let sql = "SELECT count(*) FROM pragma_foreign_key_check";
        let problems: i64 = store
            .db
            .query_row(sql, [], |row| row.get(0))
            .expect("checked");
        assert_eq!(problems, 0);
    }

    fn date(text: &str) -> Date {
        text.parse().expect("a date")
    }

    fn columns(store: &Store) -> BTreeSet<(String, String, String, bool)> {
        store
            .db
            .prepare(
                "SELECT t.name, c.name, c.type, c.\"notnull\" FROM sqlite_schema t
                 JOIN pragma_table_info(t.name) c WHERE t.type = 'table'",
            )
            .expect("a query")
            .query_map([], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
            })
            .expect("columns")
            .collect::<Result<_, _>>()
            .expect("columns")
    }

    #[test]
    fn a_household_of_version_0_1_moves_with_everything() {
        let store = Store::prepare(old(OLD)).expect("migrated");
        assert_sound(&store);

        assert_eq!(store.meals().expect("meals").len(), 5);
        let soup = store.meal(1).expect("the soup");
        assert_eq!(soup.slug.as_deref(), Some("polevka"));
        assert_eq!(soup.data.ingredients.lines().count(), 4);
        let version = soup.photo.expect("a photo");
        let photo = store.photo_part(1, Size::Small, &version, 0, 100);
        assert_eq!(photo.expect("a photo").len(), 23);
        assert!(store.meal(6).is_ok(), "a removed meal stays");
        let settings = store.settings().expect("settings");
        assert_eq!(settings.portions(Who::Two), 2.0);
        assert_eq!(settings.portions(Who::Family), 5.0);

        let plan: Vec<_> = store
            .plan()
            .expect("a plan")
            .iter()
            .map(|day| (day.date.to_string(), day.who, day.meal_id, day.revision))
            .collect();
        assert_eq!(
            plan,
            [
                ("2026-12-23".to_owned(), Who::Two, Some(4), 1),
                ("2026-12-28".to_owned(), Who::Family, Some(1), 2),
                ("2026-12-29".to_owned(), Who::Two, Some(2), 1),
                ("2026-12-30".to_owned(), Who::Family, Some(3), 1),
                ("2026-12-31".to_owned(), Who::Nobody, None, 1),
                ("2027-01-01".to_owned(), Who::Two, Some(5), 1),
            ]
        );

        // Carrots written twice are there once. Of what had no date only staples are there
        // for good now, the rest is as if it was typed today.
        let mut foods = store.pantry().expect("a pantry");
        foods.sort_by_key(|food| food.id);
        let names: Vec<&str> = foods.iter().map(|food| food.name.as_str()).collect();
        assert_eq!(names, ["mrkve", "rýže", "hladká mouka"]);
        for food in &foods {
            let bought_for = food.bought_for.as_ref();
            let is_said = bought_for.is_some_and(|left| left.supply.is_said());
            assert_eq!(is_said, food.name != "hladká mouka");
            assert_eq!((food.use_up, food.revision), (false, 1));
            assert_eq!(Food::named(&food.name).as_ref(), Some(&food.food));
        }
        // An id is never used again.
        store.add_to_pantry("okurka", false).expect("added");
        let newest = store.pantry().expect("a pantry");
        assert_eq!(newest.iter().map(|food| food.id).max(), Some(6));
    }

    #[test]
    fn a_household_of_version_0_2_moves_with_everything() {
        let store = Store::prepare(old(OLD_2)).expect("migrated");
        assert_sound(&store);

        let meals = store.meals().expect("meals");
        assert_eq!(meals.len(), 4);
        assert!(store.tips().expect("tips").is_empty());
        for meal in &meals {
            assert_eq!(meal.traits, Traits::default());
            // Only one was changed after it had been added.
            assert_eq!(meal.edited, meal.id == 2, "{}", meal.data.name);
        }
        assert!(store.meal(1).expect("the soup").photo.is_some());
        assert_eq!(store.plan().expect("a plan").len(), 5);
        assert!(store.refusals().expect("refusals").is_empty());
        assert!(store.habits().expect("habits").is_empty());

        // The amounts are the same: 4 portions for the family, 2 for two.
        let monday = date("2026-12-28");
        let list = shopping::list(&store, monday, date("2026-12-24")).expect("a list");
        let amount = |name: &str| {
            let item = list.items.iter().find(|item| item.name == name);
            item.and_then(|item| item.need.values().next().copied())
        };
        assert_eq!(amount("hladká mouka"), Some(250.0));
        assert_eq!(amount("mleté maso"), Some(150.0));
        let bought = list.items.iter().filter(|item| item.bought);
        let bought: Vec<&str> = bought.map(|item| item.name.as_str()).collect();
        assert_eq!(bought, ["těstoviny"]);
        let pantry = store.pantry().expect("a pantry");
        assert!(
            pantry
                .iter()
                .any(|food| food.name == "vejce" && food.use_up)
        );
        assert!(pantry.iter().any(|food| food.bought_for.is_some()));
    }

    #[test]
    fn a_household_of_version_0_3_moves_with_everything() {
        let store = Store::prepare(old(OLD_3)).expect("migrated");
        assert_sound(&store);
        assert_eq!(store.meals().expect("meals").len(), 4);
        assert_eq!(store.tips().expect("tips").len(), 1);
        assert_eq!(store.refusals().expect("refusals").len(), 1);
        assert_eq!(store.pantry().expect("a pantry").len(), 4);
        assert!(store.own_items().expect("own items").is_empty());

        // What was ticked stays so, and can be unticked.
        let (monday, today) = (date("2026-12-28"), date("2026-12-24"));
        let bought = || {
            let items = shopping::list(&store, monday, today).expect("a list").items;
            let bought = items.into_iter().filter(|item| item.bought);
            bought
                .map(|item| (item.name, item.marks))
                .collect::<Vec<_>>()
        };
        let no_mark = vec![String::new()];
        assert_eq!(
            bought(),
            [
                ("rýže".to_owned(), no_mark.clone()),
                ("těstoviny".to_owned(), no_mark.clone())
            ]
        );
        let marks = no_mark.iter().cloned().collect();
        shopping::untick(&store, monday, today, "ryz", &marks).expect("unticked");
        assert_eq!(bought().len(), 1);

        // Another phone ticks what is left, too, and takes only that back.
        let shown = serde_json::json!({
            "key": "testovin", "name": "těstoviny", "need": { "g": 400.0 }, "days": ["2026-12-29"]
        });
        let shown = serde_json::from_value(shown).expect("a line");
        shopping::tick(&store, monday, today, &shown, "a").expect("ticked");
        let marks = [String::new(), "a".to_owned()];
        assert_eq!(bought(), [("těstoviny".to_owned(), marks.to_vec())]);
        let marks = ["a".to_owned()].into();
        shopping::untick(&store, monday, today, "testovin", &marks).expect("unticked");
        assert_eq!(bought(), [("těstoviny".to_owned(), no_mark.clone())]);
    }

    #[test]
    fn ticks_of_an_unfinished_version_0_4_can_be_taken_back() {
        let store = Store { db: old(OLD_3) };
        store.migrate_from_3().expect("as it was");
        store
            .db
            .execute_batch(
                "UPDATE bought SET mark = 'a';
                 INSERT INTO own_item VALUES ('b', 'mlek', 'mléko', '{\"l\":2.0}', 'c', NULL);
                 INSERT INTO own_item VALUES ('d', 'granul', 'granule', '{}', NULL, NULL);
                 PRAGMA user_version = 4;",
            )
            .expect("written");
        let store = Store::prepare(store.db).expect("migrated");
        assert_sound(&store);
        let (monday, today) = (date("2026-12-28"), date("2026-12-24"));
        let marks = || -> BTreeSet<String> {
            let items = shopping::list(&store, monday, today).expect("a list").items;
            items.into_iter().flat_map(|item| item.marks).collect()
        };
        assert_eq!(marks(), ["a", "c"].map(str::to_owned).into());
        own::untick(&store, &["c".to_owned()].into()).expect("unticked");
        assert_eq!(marks(), ["a".to_owned()].into());
    }

    #[test]
    fn a_household_of_version_0_4_moves_with_everything() {
        let store = Store::prepare(old(OLD_4)).expect("migrated");
        assert_sound(&store);
        assert_eq!(store.meals().expect("meals").len(), 4);
        assert_eq!(store.plan().expect("a plan").len(), 4);
        for day in store.plan().expect("a plan") {
            assert_eq!(day.portions, None);
        }
        assert_eq!(store.refusals().expect("refusals").len(), 1);
        assert_eq!(store.pantry().expect("a pantry").len(), 4);
        assert_eq!(store.last_change().expect("a number"), 12);

        let (monday, today) = (date("2026-12-28"), date("2026-12-24"));
        let opened = store.opened_list(today).expect("a list");
        assert_eq!(opened, Some(monday));
        let lines = || {
            let items = shopping::list(&store, monday, today).expect("a list").items;
            let bought = items.into_iter().filter(|item| item.bought);
            bought
                .map(|item| (item.name, item.marks, item.had))
                .collect::<Vec<_>>()
        };
        let line = |name: &str, marks: &[&str]| {
            let marks = marks.iter().map(|mark| (*mark).to_owned()).collect();
            (name.to_owned(), marks, false)
        };
        let paper = line("papírové utěrky", &["t4"]);
        let pasta = line("těstoviny", &["t1"]);
        assert_eq!(
            lines(),
            [paper.clone(), line("rýže", &["t2", "t3"]), pasta.clone()]
        );
        // Each phone takes back its own tick only, as before.
        for (mark, left) in [("t3", 3), ("t2", 2)] {
            let marks = [mark.to_owned()].into();
            shopping::untick(&store, monday, today, "ryz", &marks).expect("unticked");
            assert_eq!(lines().len(), left, "{mark}");
        }
        assert_eq!(lines(), [paper, pasta]);
        let milk = shopping::list(&store, monday, today).expect("a list").items;
        let milk = milk.into_iter().find(|item| item.name == "mléko");
        assert_eq!(
            milk.and_then(|item| item.quantity).as_deref(),
            Some("2,5 l")
        );
        assert_eq!(
            store.put_away("t5").expect("a name").as_deref(),
            Some("sýr")
        );
    }

    #[test]
    fn a_household_of_version_0_5_moves_with_everything() {
        let store = Store::prepare(old(OLD_5)).expect("migrated");
        assert_sound(&store);
        let meals = store.meals().expect("meals");
        assert_eq!(meals.len(), 4);
        // Nobody was asked yet.
        assert!(meals.iter().all(|meal| meal.taste.is_none()));
        assert!(store.left_foods().expect("foods").is_empty());
        let plan = store.plan().expect("a plan");
        assert_eq!(plan.len(), 4);
        assert_eq!(plan[3].portions, Some(6));
        assert_eq!(store.pantry().expect("a pantry").len(), 5);
        assert_eq!(store.last_change().expect("a number"), 14);

        // The list says what the one of version 0.5 said: what is ticked, what they
        // have this time, what was put away, and what six portions need on top.
        let (monday, today) = (date("2026-12-28"), date("2026-12-24"));
        let lines = || -> Vec<String> {
            let items = shopping::list(&store, monday, today).expect("a list").items;
            let line = |item: shopping::Item| {
                let state = match (item.at_home, item.had, item.bought) {
                    (true, ..) => "HOME",
                    (_, true, _) => "HAD",
                    (_, _, true) => "BASKET",
                    _ => "BUY",
                };
                format!(
                    "{} {} {state}",
                    item.name,
                    item.quantity.unwrap_or_default()
                )
            };
            items.into_iter().map(line).collect()
        };
        assert_eq!(
            lines(),
            [
                "cibule 2× BUY",
                "granule  BUY",
                "hladká mouka 250 g HOME",
                "kuřecí prsa 200 g BUY",
                "kuřecí prsa 400 g BASKET",
                "mléko 2,5 l BUY",
                "mleté maso 150 g BUY",
                "papírové utěrky  BASKET",
                "rajčata 2× BUY",
                "rýže 450 g BASKET",
                "sýr 50 g BUY",
                "sýr 100 g HOME",
                "těstoviny 200 g BASKET",
                "vejce 3× HAD",
            ]
        );
        let brought = store.brought(monday, "syr").expect("cheese");
        assert_eq!(brought.len(), 1);
        // The second tick of the rice goes, the first one stays.
        shopping::untick(&store, monday, today, "ryz", &["t6".to_owned()].into())
            .expect("unticked");
        let rice = lines().into_iter().filter(|line| line.starts_with("rýže"));
        assert_eq!(
            rice.collect::<Vec<_>>(),
            ["rýže 150 g BUY", "rýže 300 g BASKET"]
        );

        // What was bought before the change is known to be left after it.
        let day = plan.iter().find(|day| day.meal_id == Some(4));
        let empty = PlanDay {
            meal_id: None,
            ..*day.expect("a dinner")
        };
        store.set_day(&empty).expect("dropped");
        leftover::note(&store, today).expect("noted");
        let left = store.left_foods().expect("foods");
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].name, "kuřecí prsa");
    }

    #[test]
    fn food_typed_in_version_0_6_is_not_believed_for_ever() {
        let store = Store::prepare(old(OLD_6)).expect("migrated");
        assert_sound(&store);
        assert_eq!(store.meals().expect("meals").len(), 4);
        assert_eq!(store.last_change().expect("a number"), 5);
        // How many dinners each does for, and for how many days nobody doubts it.
        let known = |food: &PantryItem| {
            let left = food.bought_for.as_ref()?;
            let days = left.until.duration_since(left.since).as_hours() / 24;
            left.supply.is_said().then_some((left.supply.dinners, days))
        };
        let foods = store.pantry().expect("a pantry");
        let mut said: Vec<_> = foods
            .iter()
            .filter_map(|food| Some((food.name.as_str(), known(food)?)))
            .collect();
        said.sort_unstable();
        assert_eq!(
            said,
            [
                ("losos", (1, 0)),
                ("mražený hrášek", (4, 46)),
                ("okurka", (4, 0)),
                ("vejce", (4, 0)),
                ("čočka", (4, 46)),
            ]
        );
        // Staples stay, and so does what they said to have always.
        let mut always: Vec<_> = foods
            .iter()
            .filter(|food| food.bought_for.is_none())
            .map(|food| food.name.as_str())
            .collect();
        always.sort_unstable();
        assert_eq!(always, ["hladká mouka", "olej", "sůl", "těstoviny"]);
        let asked = store.asked_staples().expect("asked");
        assert_eq!(
            asked,
            ["olej", "sul", "hladk mouk"].map(str::to_owned).into()
        );

        // On the first day the list asks for nothing it did not ask for before.
        let (monday, today) = (date("2026-12-28"), date("2026-12-24"));
        let to_buy = |store: &Store| -> Vec<String> {
            let items = shopping::list(store, monday, today).expect("a list").items;
            let to_buy = items
                .into_iter()
                .filter(|item| !item.at_home && !item.bought);
            to_buy.map(|item| item.name).collect()
        };
        assert_eq!(
            to_buy(&store),
            ["cibule", "mleté maso", "ocet", "pepř", "sladká paprika"]
        );
        // The undo of a change made before the update works on.
        assert!(store.unset_always_home("c4").expect("taken back"));
        assert!(to_buy(&store).contains(&"těstoviny".to_owned()));
    }

    #[test]
    fn a_plan_of_version_0_7_has_one_evening_for_each_dinner() {
        let store = Store::prepare(old(OLD_7)).expect("migrated");
        assert_sound(&store);
        let plan = store.plan().expect("a plan");
        let days: Vec<_> = plan
            .iter()
            .map(|day| (day.date.day(), day.who, day.meal_id, day.revision))
            .collect();
        assert_eq!(
            days,
            [
                (28, Who::Family, Some(1), 1),
                (29, Who::Two, Some(2), 2),
                (30, Who::Family, None, 2),
                (31, Who::Family, Some(3), 1),
                (1, Who::Family, Some(4), 1),
            ]
        );
        assert!(plan.iter().all(|day| day.twice == Twice::No));
        assert_eq!(plan[1].portions, Some(4));
        let settings = store.settings().expect("settings");
        assert!((settings.portions_on(&plan[1]) - 4.0).abs() < 1e-9);
        assert_eq!(store.pantry().expect("a pantry").len(), 10);
        assert_eq!(store.last_change().expect("a number"), 7);

        // From now on one may be for two evenings.
        let again = PlanDay {
            meal_id: plan[1].meal_id,
            twice: Twice::Again(plan[1].date),
            ..plan[2]
        };
        store.set_day(&again).expect("planned");
        let plan = store.plan().expect("a plan");
        assert!(matches!(
            plan[1].twice,
            Twice::Cooked { again: Some(_), .. }
        ));
        let both = 4.0 + settings.portions(plan[2].who);
        assert!((settings.portions_on(&plan[1]) - both).abs() < 1e-9);
    }

    #[test]
    fn a_family_keeps_its_portions() {
        for two in 1..=20 {
            for family in two..=20 {
                let db = old(OLD_2);
                db.execute(
                    "UPDATE settings SET portions_two = ?1, portions_family = ?2",
                    [two, family],
                )
                .expect("changed");
                let store = Store::prepare(db).expect("migrated");
                let settings = store.settings().expect("settings");
                assert_eq!(settings.portions(Who::Two), f64::from(two));
                assert_eq!(settings.portions(Who::Family), f64::from(family));
                store.set_settings(&settings).expect("within the limits");
            }
        }
    }

    #[test]
    fn what_was_ticked_stays_ticked() {
        let store = Store::prepare(old(OLD)).expect("migrated");
        let (monday, today) = (date("2026-12-28"), date("2026-12-23"));
        let list = shopping::list(&store, monday, today).expect("a list");
        let bought: Vec<_> = list.items.iter().filter(|item| item.bought).collect();
        let names: Vec<&str> = bought.iter().map(|item| item.name.as_str()).collect();
        // Tomatoes were two items, both ticked. Of the meat only one was, so
        // the rest is still to be bought. Nobody buys water.
        assert_eq!(names, ["cibule", "mleté maso", "rajčata"]);
        let is_rest = |item: &shopping::Item| item.name == "mleté maso" && !item.bought;
        assert!(list.items.iter().any(is_rest));
        assert_eq!(list.without_ingredients[0].name, "Ovocný salát");

        let keys = bought.iter().map(|item| item.key.clone()).collect();
        shopping::stock_bought(&store, monday, today, &keys).expect("moved");
        let pantry = store.pantry().expect("a pantry");
        let tomatoes = pantry
            .iter()
            .find(|item| Some(&item.food) == Food::named("rajče").as_ref());
        let bought_for = tomatoes
            .expect("tomatoes")
            .bought_for
            .as_ref()
            .expect("a date");
        assert_eq!(
            (bought_for.supply.measured, bought_for.until),
            (2, date("2026-12-29"))
        );
    }

    #[test]
    fn a_database_that_cannot_be_used_stays_as_it_was() {
        let file = std::env::temp_dir().join(format!("menu-migration-{}", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let state = |db: &Connection| -> (i64, Vec<String>) {
            let version = db
                .query_row("PRAGMA user_version", [], |row| row.get(0))
                .expect("a version");
            let tables = db
                .prepare("SELECT sql FROM sqlite_schema WHERE sql IS NOT NULL")
                .expect("a query")
                .query_map([], |row| row.get(0))
                .expect("tables")
                .collect::<Result<_, _>>()
                .expect("tables");
            (version, tables)
        };
        // One fails in the last step, the other comes from a newer version.
        for (change, is_newer) in [
            ("UPDATE bought SET since = 'nikdy'", false),
            ("PRAGMA user_version = 11", true),
        ] {
            let db = Connection::open(&file).expect("a file");
            db.execute_batch(OLD).expect("the old database");
            db.execute_batch(change).expect("changed");
            let before = state(&db);
            drop(db);
            let error = Store::open(&file).expect_err("refused").to_string();
            assert_eq!(error.contains("newer than this app"), is_newer, "{error}");
            let db = Connection::open(&file).expect("a file");
            assert_eq!(state(&db), before);
            drop(db);
            std::fs::remove_file(&file).expect("removed");
        }
    }

    #[test]
    fn what_a_dinner_stands_in_for_is_remembered_since_version_0_8() {
        let store = Store::prepare(old(OLD_7)).expect("migrated");
        assert_sound(&store);
        assert!(!store.meals().expect("meals").is_empty());
        assert!(!store.plan().expect("a plan").is_empty());
        let day = date("2027-01-04");
        assert_eq!(store.stand_in::<i64>(day).expect("read"), None);
        store.set_stand_in(day, &1).expect("written");
        store.set_stand_in(day, &2).expect("written again");
        assert_eq!(store.stand_in(day).expect("read"), Some(2));
        assert_eq!(
            store.stand_in::<i64>(date("2027-01-05")).expect("read"),
            None
        );
        store.forget_stand_in().expect("forgotten");
        assert_eq!(store.stand_in::<i64>(day).expect("read"), None);
    }

    #[test]
    fn a_household_of_version_0_7_keeps_its_food_and_can_say_what_was_not_cooked() {
        let store = Store::prepare(old(OLD_7)).expect("migrated");
        assert_sound(&store);
        assert_eq!(store.meals().expect("meals").len(), 4);
        assert_eq!(store.plan().expect("a plan").len(), 5);
        assert_eq!(store.ticks().expect("ticks").len(), 1);
        let foods = store.pantry().expect("a pantry");
        let waiting = foods.iter().filter(|food| food.bought_for.is_some());
        assert_eq!((foods.len(), waiting.count()), (10, 6));

        let monday = date("2026-12-28");
        assert!(store.eaten_on(monday).expect("foods").is_empty());
        assert!(
            store
                .uncooked::<IgnoredAny>(monday)
                .expect("an answer")
                .is_none()
        );
        // Dinners eaten before the new version can be given back as well.
        let today = date("2026-12-31");
        crate::shopping::note_eaten(&store, today).expect("noted");
        let given_back = store.eaten_on(monday).expect("foods");
        crate::uncooked::say(&store, monday, 1, None, today).expect("said");
        assert!(store.eaten_on(monday).expect("foods").is_empty());
        let mut given_back: Vec<_> = given_back.iter().map(|food| food.name.as_str()).collect();
        given_back.sort_unstable();
        assert_eq!(given_back, ["rýže", "sýr"]);
    }

    #[test]
    fn a_household_of_version_0_8_loses_nothing_and_can_offer_the_same_on_both_phones() {
        let db = old(OLD_8);
        let all = |db: &Connection| -> Vec<String> {
            let tables: Vec<String> = db
                .prepare("SELECT name FROM sqlite_schema WHERE type = 'table' AND name NOT IN ('shared_three', 'meatless_evening') AND name NOT LIKE 'sqlite%'")
                .expect("a query")
                .query_map([], |row| row.get(0))
                .expect("tables")
                .collect::<Result<_, _>>()
                .expect("tables");
            let rows = |table: String| -> String {
                let columns: String = db
                    .prepare("SELECT group_concat(name) FROM pragma_table_info(?1) WHERE (?1, name) <> ('meal', 'meatless')")
                    .expect("a query")
                    .query_row([&table], |row| row.get(0))
                    .expect("columns");
                let mut query = db
                    .prepare(&format!("SELECT {columns} FROM {table}"))
                    .expect("a query");
                let columns = query.column_count();
                let rows: Vec<String> = query
                    .query_map([], |row| {
                        let values =
                            (0..columns).map(|at| row.get::<_, rusqlite::types::Value>(at));
                        Ok(format!("{:?}", values.collect::<Vec<_>>()))
                    })
                    .expect("rows")
                    .collect::<Result<_, _>>()
                    .expect("rows");
                format!("{table}: {rows:?}")
            };
            tables.into_iter().map(rows).collect()
        };
        let before = all(&db);
        assert!(before.len() > 15);
        let store = Store::prepare(db).expect("migrated again");
        assert_sound(&store);
        assert_eq!(all(&store.db), before);
        assert!(store.shared_three::<i64>().expect("read").is_none());
        // Nobody said anything of meat.
        let said = store.meals().expect("meals").into_iter();
        assert!(said.map(|meal| meal.meatless).all(|said| said.is_none()));
        let evenings = store.meatless_evenings(date("2026-01-01"));
        assert!(evenings.expect("read").is_empty());

        // What was done that evening can be taken back still: a hurry, and before it a dinner
        // that was not cooked and got the next evening.
        let today = date("2026-12-31");
        let waiting = crate::hurry::waiting(&store, today).expect("read");
        assert_eq!(waiting.expect("a dinner").meal.id, 3);
        let shown = crate::moving::Shown {
            date: today,
            revision: 3,
        };
        crate::hurry::take_back(&store, shown, today).expect("taken back");
        crate::uncooked::take_back(&store, date("2026-12-29"), 2, today).expect_err("eaten");
        let day_before = date("2026-12-30");
        crate::uncooked::take_back(&store, date("2026-12-29"), 2, day_before).expect("taken back");
        let plan = store.plan().expect("a plan");
        let meals = plan.iter().map(|day| day.meal_id).collect::<Vec<_>>();
        assert_eq!(meals[..5], [Some(1), Some(2), None, Some(3), Some(4)]);
    }
}
