//! Databases of older versions.

use std::collections::BTreeMap;

use rusqlite::params;

use super::{Store, Tick};
use crate::error::AppError;
use crate::food::{is_tap_water, key_of};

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
        self.rename_pantry_keys()?;
        self.rename_tick_keys()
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

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use jiff::civil::Date;
    use rusqlite::Connection;

    use super::*;
    use crate::food::Food;
    use crate::photo::Size;
    use crate::shopping;
    use crate::store::Who;

    const OLD: &str = include_str!("../../tests/v0.1.0.sql");

    fn old() -> Connection {
        let db = Connection::open_in_memory().expect("in-memory database");
        db.execute_batch(OLD).expect("the old database");
        db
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
        let store = Store::prepare(old()).expect("migrated");
        assert_eq!(
            columns(&store),
            columns(&Store::in_memory().expect("a new one"))
        );
        let problems: i64 = store
            .db
            .query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |row| {
                row.get(0)
            })
            .expect("checked");
        assert_eq!(problems, 0);

        assert_eq!(store.meals().expect("meals").len(), 5);
        let soup = store.meal(1).expect("the soup");
        assert_eq!(soup.slug.as_deref(), Some("polevka"));
        assert_eq!(soup.data.ingredients.lines().count(), 4);
        let version = soup.photo.expect("a photo");
        let photo = store.photo_part(1, Size::Small, &version, 0, 100);
        assert_eq!(photo.expect("a photo").len(), 23);
        assert!(store.meal(6).is_ok(), "a removed meal stays");
        assert_eq!(store.settings().expect("settings").portions_family, 5);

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

        // Food at home has no date; carrots written twice are there once.
        let mut foods = store.pantry().expect("a pantry");
        foods.sort_by_key(|food| food.id);
        let names: Vec<&str> = foods.iter().map(|food| food.name.as_str()).collect();
        assert_eq!(names, ["mrkve", "rýže", "hladká mouka"]);
        for food in &foods {
            assert_eq!(
                (food.bought_for, food.use_up, food.revision),
                (None, false, 1)
            );
            assert_eq!(Food::named(&food.name).as_ref(), Some(&food.food));
        }
        // An id is never used again.
        store.add_to_pantry("okurka", false).expect("added");
        let newest = store.pantry().expect("a pantry");
        assert_eq!(newest.iter().map(|food| food.id).max(), Some(6));
    }

    #[test]
    fn what_was_ticked_stays_ticked() {
        let store = Store::prepare(old()).expect("migrated");
        let (monday, today) = (date("2026-12-28"), date("2026-12-23"));
        let list = shopping::list(&store, monday, today).expect("a list");
        let bought: Vec<_> = list.items.iter().filter(|item| item.bought).collect();
        let names: Vec<&str> = bought.iter().map(|item| item.name.as_str()).collect();
        // Tomatoes were two items, both ticked. Of the meat only one was, so
        // there is not enough. Nobody buys water.
        assert_eq!(names, ["cibule", "rajčata"]);
        assert!(list.items.iter().any(|item| item.name == "mleté maso"));
        assert_eq!(list.without_ingredients[0].name, "Ovocný salát");

        let keys = bought.iter().map(|item| item.key.clone()).collect();
        shopping::stock_bought(&store, monday, today, &keys).expect("moved");
        let pantry = store.pantry().expect("a pantry");
        let tomatoes = pantry
            .iter()
            .find(|item| Some(&item.food) == Food::named("rajče").as_ref());
        let bought_for = tomatoes.expect("tomatoes").bought_for.expect("a date");
        assert_eq!(
            (bought_for.dinners, bought_for.until),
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
            ("PRAGMA user_version = 3", true),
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
}
