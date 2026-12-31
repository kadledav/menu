//! Everything the app remembers, in one SQLite file. The only module with SQL.

mod always;
mod before;
mod brief;
mod brought;
mod eaten;
mod food_state;
mod freezer;
mod had;
mod household;
mod left;
mod meatless;
mod migration;
mod own;
mod photos;
mod refusals;
mod renaming;
mod shared_three;
mod stand_in;
mod tastes;
mod twice;
mod uncooked;

use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use rusqlite::types::{Type, ValueRef};
use rusqlite::{Connection, OptionalExtension, Row, Transaction, TransactionBehavior, params};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::amounts::Amounts;
use crate::error::AppError;
use crate::food::Food;
use crate::ingredient::parse_lines;
use crate::supply::Supply;
use crate::text::fold;

pub use self::always::Known;
pub use self::brought::Brought;
pub use self::eaten::{Eaten, Part};
pub use self::food_state::FoodState;
pub use self::freezer::TakenOut;
pub use self::had::{Had, HadDinner};
pub use self::household::{HabitDay, Settings};
pub use self::left::LeftFood;
pub use self::own::{OwnItem, OwnPurchase};
pub use self::refusals::Refusal;
pub use self::shared_three::Numbered;
pub use self::tastes::Taste;
pub use self::twice::{Amount, Twice};
pub use self::uncooked::{Fell, FoodBefore, Later, Uncooked};

const SCHEMA_VERSION: i64 = 10;
const MOST_FOODS: usize = 200;
/// How long to wait for another process that has the database locked. Short,
/// because the only thread waits with it.
const BUSY_TIMEOUT: Duration = Duration::from_secs(1);
/// Longest name of a food at home, in characters.
pub const PANTRY_NAME_CHARS: usize = 80;
/// Longest group, base or protein of a meal, in characters.
const TRAIT_CHARS: usize = 60;
/// The most portions of a recipe, and of one evening.
const MOST_PORTIONS: u32 = 50;

#[derive(Debug)]
pub struct Store {
    db: Connection,
}

/// Who eats: decides the portions and whether children must like the meal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Who {
    Two,
    Family,
    Nobody,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MealData {
    pub name: String,
    /// Portions the ingredients are written for.
    pub servings: u32,
    pub minutes: Option<u32>,
    pub kids_eat: bool,
    /// One ingredient per line, as typed.
    pub ingredients: String,
    pub steps: String,
}

/// What makes meals alike. Free words, all optional; an empty one was taken
/// away on purpose.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Traits {
    /// Meals of one group are nearly the same dinner.
    pub group: Option<String>,
    /// What fills the plate: rice, potatoes…
    pub base: Option<String>,
    pub protein: Option<String>,
}

/// Who changes a meal: an import must not undo what a person did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Editor {
    Person,
    Import,
}

#[derive(Debug, Clone, Serialize)]
pub struct Meal {
    pub id: i64,
    pub revision: i64,
    /// An idea for a new dish, not one of the family's own meals yet.
    pub tip: bool,
    /// Was it changed in the app?
    pub edited: bool,
    #[serde(flatten)]
    pub traits: Traits,
    /// How often the household wants it, once somebody said so.
    pub taste: Option<Taste>,
    /// Is it without meat, when a person said so? Else its ingredients say it.
    pub meatless: Option<bool>,
    /// The key of the meal outside the app, when it was imported.
    pub slug: Option<String>,
    /// Version of its photo, when it has one.
    pub photo: Option<String>,
    #[serde(flatten)]
    pub data: MealData,
}

/// What `read_meal` reads.
const SELECT_MEAL: &str = "SELECT id, name, servings, minutes, kids_eat, ingredients, steps,
    revision, slug, (SELECT version FROM photo WHERE meal_id = meal.id),
    tip, edited, group_name, base, protein, taste, meatless FROM meal";

/// How many meals there are to choose from.
#[derive(Debug, Clone, Copy)]
pub struct Counts {
    pub meals: u32,
    pub tips: u32,
}

#[derive(Debug, Clone, Copy)]
pub struct PlanDay {
    pub date: Date,
    pub who: Who,
    pub meal_id: Option<i64>,
    /// Grows with every change of the day; 0 when nothing is stored for it.
    pub revision: i64,
    /// For how many it is cooked that evening, when `who` does not say it.
    pub portions: Option<u32>,
    pub twice: Twice,
}

/// A ticked item of the shopping list.
#[derive(Debug, Clone)]
pub struct Tick {
    /// Monday of the list's week.
    pub week: Date,
    pub key: String,
    pub name: String,
    /// What was bought, for the dinners from `since` on. Less what they ate
    /// by the last time it was settled.
    pub amounts: Amounts,
    pub since: Date,
    /// The day it was bought for, the last of those dinners: see `BoughtFor::until`.
    /// Not known for ticks from version 0.1.
    pub last_dinner: Option<Date>,
    /// How many there are; not known for ticks from version 0.1.
    pub dinners: Option<u32>,
}

/// One of the ticks that a `Tick` is made of.
#[derive(Debug)]
pub struct Purchase {
    pub week: Date,
    pub key: String,
    /// The change that made it; empty for ticks from before version 0.4.
    pub mark: String,
    /// The line as the phone showed it; not known for older ticks.
    pub seen: Option<Value>,
}

/// How much there is of a food that was brought home for some dinners.
#[derive(Debug, Clone, PartialEq)]
pub struct BoughtFor {
    /// It is at home for the dinners from this day on.
    pub since: Date,
    pub supply: Supply,
    /// The day it was bought for: that of the last of its dinners, as the plan was when
    /// somebody bought it. How long it keeps is counted from here.
    ///
    /// - `stock::day_bought_for` alone says which day that is, when a tick is counted
    ///   (it is `Tick::last_dinner` then) and when that is put away.
    /// - Nothing moves it later afterwards: not a dinner that is put off, moved to
    ///   another week or replaced, not putting away, not a phone that tells late. Else
    ///   old meat would count as fresh. It is another day only when more of the food is
    ///   bought on top, and that of the fresher part then.
    /// - Food other than meat is not that strict: it may be for a dinner planned since,
    ///   and it is good on the day that somebody puts it away.
    /// - Of food that nobody bought, somebody only typed that it is there, it is the last
    ///   day that nobody doubts it: `stock::claim`.
    /// - When nothing is left, this is the day the last of it was eaten. It says nothing
    ///   about what is bought next.
    pub until: Date,
}

/// A food at home.
#[derive(Debug, Clone)]
pub struct PantryItem {
    pub id: i64,
    pub revision: i64,
    pub name: String,
    pub food: Food,
    /// Without it the food is there until somebody removes it. Not only bought food has
    /// it, see `stock::claim`.
    pub bought_for: Option<BoughtFor>,
    /// What was bought on top of that and is not to be mixed with it.
    pub kept: Vec<Kept>,
    pub use_up: bool,
    pub frozen: bool,
}

/// What was put away of the basket of one week while somebody only said that they have
/// some of the food: see `stock::put_away`. It is for the dinners from the day on that
/// `BoughtFor::since` of the food says.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Kept {
    pub week: Date,
    /// As in `Tick`.
    pub amounts: Amounts,
    pub dinners: u32,
    /// As in `BoughtFor`.
    pub until: Date,
}

impl Who {
    fn as_str(self) -> &'static str {
        match self {
            Self::Two => "two",
            Self::Family => "family",
            Self::Nobody => "nobody",
        }
    }

    fn from_column(text: &str) -> Self {
        match text {
            "family" => Self::Family,
            "nobody" => Self::Nobody,
            _ => Self::Two,
        }
    }
}

impl MealData {
    fn checked(&self) -> Result<Self, AppError> {
        let name = spaced(&self.name);
        if name.is_empty() || name.chars().count() > 120 {
            return Err(AppError::invalid("Název jídla musí mít 1 až 120 znaků."));
        }
        check_portions(self.servings)?;
        if self
            .minutes
            .is_some_and(|minutes| !(1..=1440).contains(&minutes))
        {
            return Err(AppError::invalid("Doba vaření musí být 1 až 1440 minut."));
        }
        if self.ingredients.len() > 20_000 || self.steps.len() > 50_000 {
            return Err(AppError::invalid("Recept je příliš dlouhý."));
        }
        if parse_lines(&self.ingredients).len() > MOST_FOODS {
            return Err(AppError::invalid("Recept má příliš mnoho surovin."));
        }
        Ok(Self {
            name,
            ingredients: self.ingredients.trim().to_owned(),
            steps: self.steps.trim().to_owned(),
            ..self.clone()
        })
    }
}

impl Store {
    pub fn open(path: &Path) -> Result<Self, AppError> {
        Self::prepare(Connection::open(path)?)
    }

    pub fn in_memory() -> Result<Self, AppError> {
        Self::prepare(Connection::open_in_memory()?)
    }

    fn prepare(db: Connection) -> Result<Self, AppError> {
        // By UTC, so never a day that did not begin here yet.
        Self::prepare_on(Timestamp::now().to_zoned(TimeZone::UTC).date(), db)
    }

    /// Only a database of an older version needs `today`, to be brought up to date.
    fn prepare_on(today: Date, db: Connection) -> Result<Self, AppError> {
        db.busy_timeout(BUSY_TIMEOUT)?;
        // A phone deletes a change once it is answered, so by then it has to be on the
        // disk: NORMAL would lose the last ones when the power goes out.
        // A small page cache: the whole database is a few hundred kilobytes.
        db.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = FULL;
             PRAGMA foreign_keys = ON;
             PRAGMA cache_size = -512;",
        )?;
        let store = Self { db };
        store.atomically(|store| store.prepare_schema(today))?;
        Ok(store)
    }

    /// Creates the tables, or brings the ones of an older version up to date.
    /// To be run atomically.
    fn prepare_schema(&self, today: Date) -> Result<(), AppError> {
        let version: i64 = self
            .db
            .query_row("PRAGMA user_version", [], |row| row.get(0))?;
        match version {
            0 => Ok(self.db.execute_batch(&format!(
                "{} PRAGMA user_version = {SCHEMA_VERSION};",
                include_str!("schema.sql")
            ))?),
            1..SCHEMA_VERSION => {
                if version == 1 {
                    self.migrate_from_1()?;
                }
                if version <= 2 {
                    self.migrate_from_2()?;
                }
                if version <= 3 {
                    self.migrate_from_3()?;
                }
                if version == 1 {
                    self.rename_keys()?;
                }
                if version <= 4 {
                    self.migrate_from_4()?;
                }
                if version <= 5 {
                    self.migrate_from_5()?;
                }
                if version <= 6 {
                    self.migrate_from_6()?;
                }
                if version <= 7 {
                    self.migrate_from_7(today)?;
                }
                if version <= 8 {
                    self.migrate_from_8()?;
                }
                self.migrate_from_9()?;
                // After all the other steps: it looks for the tables that name a food.
                self.rename_foods(version)?;
                Ok(self
                    .db
                    .execute_batch(&format!("PRAGMA user_version = {SCHEMA_VERSION};"))?)
            }
            SCHEMA_VERSION => Ok(()),
            newer => Err(AppError::Internal(format!(
                "database version {newer} is newer than this app"
            ))),
        }
    }

    /// Runs `work` so that either all its changes are kept or none. Nobody
    /// else can write from its first read on.
    pub fn atomically<T>(
        &self,
        work: impl FnOnce(&Self) -> Result<T, AppError>,
    ) -> Result<T, AppError> {
        let transaction = Transaction::new_unchecked(&self.db, TransactionBehavior::Immediate)?;
        let result = work(self)?;
        transaction.commit()?;
        Ok(result)
    }

    /// What `work` would find out if its changes were made. None of them is. It may ask the
    /// same again on top of its own changes.
    pub fn as_if<T>(&self, work: impl FnOnce(&Self) -> Result<T, AppError>) -> Result<T, AppError> {
        if !self.db.is_autocommit() {
            self.db.execute_batch("SAVEPOINT as_if")?;
            let result = work(self);
            self.db.execute_batch("ROLLBACK TO as_if; RELEASE as_if")?;
            return result;
        }
        let transaction = Transaction::new_unchecked(&self.db, TransactionBehavior::Immediate)?;
        let result = work(self);
        transaction.rollback()?;
        result
    }

    // ── meals ──────────────────────────────────────────────────────────────

    /// The family's own meals by name.
    pub fn meals(&self) -> Result<Vec<Meal>, AppError> {
        self.listed(false)
    }

    /// Ideas for new dishes by name.
    pub fn tips(&self) -> Result<Vec<Meal>, AppError> {
        self.listed(true)
    }

    fn listed(&self, tips: bool) -> Result<Vec<Meal>, AppError> {
        let mut meals = self
            .db
            .prepare_cached(&format!("{SELECT_MEAL} WHERE archived = 0 AND tip = ?1"))?
            .query_map([tips], read_meal)?
            .collect::<Result<Vec<_>, _>>()?;
        meals.sort_by_cached_key(|meal| fold(&meal.data.name));
        Ok(meals)
    }

    /// Also finds removed meals, which past days still show.
    pub fn meal(&self, id: i64) -> Result<Meal, AppError> {
        self.db
            .prepare_cached(&format!("{SELECT_MEAL} WHERE id = ?1"))?
            .query_row([id], read_meal)
            .optional()?
            .ok_or(AppError::NotFound)
    }

    pub fn counts(&self) -> Result<Counts, AppError> {
        let sql = "SELECT count(*) FILTER (WHERE NOT tip), count(*) FILTER (WHERE tip)
                   FROM meal WHERE archived = 0";
        Ok(self.db.prepare_cached(sql)?.query_row([], |row| {
            Ok(Counts {
                meals: row.get(0)?,
                tips: row.get(1)?,
            })
        })?)
    }

    /// What is known about each meal, also about the removed ones, which past
    /// days still have.
    pub fn traits(&self) -> Result<HashMap<i64, Traits>, AppError> {
        Ok(self
            .db
            .prepare_cached(
                "SELECT id, group_name, base, protein FROM meal
                 WHERE coalesce(group_name, base, protein) IS NOT NULL",
            )?
            .query_map([], |row| Ok((row.get(0)?, read_traits(row, 1)?)))?
            .collect::<Result<_, _>>()?)
    }

    /// Names of the other meals in the group of this one.
    pub fn names_alike(&self, id: i64) -> Result<Vec<String>, AppError> {
        let group = |meal: &Meal| meal.traits.group.as_deref().map(fold);
        let Some(wanted) = group(&self.meal(id)?).filter(|group| !group.is_empty()) else {
            return Ok(Vec::new());
        };
        let mut meals = self.meals()?;
        meals.extend(self.tips()?);
        meals.retain(|meal| meal.id != id && group(meal).as_ref() == Some(&wanted));
        Ok(meals.into_iter().map(|meal| meal.data.name).collect())
    }

    /// Is the meal still there, that is not removed? A tip is, too.
    pub fn offers_meal(&self, id: i64) -> Result<bool, AppError> {
        Ok(self
            .db
            .prepare_cached("SELECT 1 FROM meal WHERE id = ?1 AND archived = 0")?
            .exists([id])?)
    }

    pub fn has_meal_named(&self, name: &str) -> Result<bool, AppError> {
        self.name_taken(name, None)
    }

    fn name_taken(&self, name: &str, except: Option<i64>) -> Result<bool, AppError> {
        Ok(self
            .db
            .prepare_cached(
                "SELECT 1 FROM meal WHERE archived = 0 AND name_key = ?1 AND id IS NOT ?2",
            )?
            .exists(params![fold(name), except])?)
    }

    pub fn add_meal(&self, data: &MealData) -> Result<i64, AppError> {
        let data = data.checked()?;
        self.refuse_taken_name(&data.name, None)?;
        self.db.execute(
            "INSERT INTO meal (name, name_key, servings, minutes, kids_eat, ingredients, steps)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                data.name,
                fold(&data.name),
                data.servings,
                data.minutes,
                data.kids_eat,
                data.ingredients,
                data.steps
            ],
        )?;
        Ok(self.db.last_insert_rowid())
    }

    /// Fails when the meal is no longer at `revision`, the one the change was
    /// made from.
    pub fn change_meal(
        &self,
        id: i64,
        revision: i64,
        data: &MealData,
        editor: Editor,
    ) -> Result<(), AppError> {
        let data = data.checked()?;
        if !self.offers_meal(id)? {
            return Err(AppError::NotFound);
        }
        if editor == Editor::Import {
            // The files are sent again and again, and mostly nothing in them is new.
            let known = self.meal(id)?;
            if known.revision == revision && known.data == data {
                return Ok(());
            }
        }
        self.refuse_taken_name(&data.name, Some(id))?;
        let changed = self.db.execute(
            "UPDATE meal SET name = ?2, name_key = ?3, servings = ?4, minutes = ?5,
                             kids_eat = ?6, ingredients = ?7, steps = ?8,
                             edited = edited OR ?10, revision = revision + 1
             WHERE id = ?1 AND revision = ?9",
            params![
                id,
                data.name,
                fold(&data.name),
                data.servings,
                data.minutes,
                data.kids_eat,
                data.ingredients,
                data.steps,
                revision,
                editor == Editor::Person
            ],
        )?;
        meal_changed(changed)
    }

    /// Notes whether children eat it, as a person said. Fails when the meal is
    /// no longer at `revision`; answers the next one.
    pub fn set_kids_eat(&self, id: i64, revision: i64, eat: bool) -> Result<i64, AppError> {
        if !self.offers_meal(id)? {
            return Err(AppError::NotFound);
        }
        let changed = self.db.execute(
            "UPDATE meal SET kids_eat = ?3, edited = 1, revision = revision + 1
             WHERE id = ?1 AND revision = ?2",
            params![id, revision, eat],
        )?;
        meal_changed(changed)?;
        Ok(revision + 1)
    }

    /// Changes what is given; an empty word takes away the one that was there.
    /// When a person does so, the empty one stays as a note for the imports.
    pub fn set_traits(&self, id: i64, traits: &Traits, editor: Editor) -> Result<(), AppError> {
        let words = [&traits.group, &traits.base, &traits.protein]
            .map(|word| word.as_ref().map(|word| spaced(word)));
        if words
            .iter()
            .flatten()
            .any(|word| word.chars().count() > TRAIT_CHARS)
        {
            return Err(AppError::invalid(format!(
                "Skupina jídla může mít nejvýš {TRAIT_CHARS} znaků."
            )));
        }
        let [group, base, protein] = words;
        self.db.execute(
            "UPDATE meal SET group_name = iif(?2 = '' AND (?5 OR group_name IS NULL), NULL, ifnull(?2, group_name)),
                             base = iif(?3 = '' AND (?5 OR base IS NULL), NULL, ifnull(?3, base)),
                             protein = iif(?4 = '' AND (?5 OR protein IS NULL), NULL, ifnull(?4, protein))
             WHERE id = ?1",
            params![id, group, base, protein, editor == Editor::Import],
        )?;
        Ok(())
    }

    /// Puts a new meal among the tips.
    pub fn make_tip(&self, id: i64) -> Result<(), AppError> {
        self.db
            .execute("UPDATE meal SET tip = 1 WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Makes a tip one of the family's own meals; those stay as they are.
    pub fn adopt(&self, id: i64) -> Result<(), AppError> {
        self.db.execute(
            "UPDATE meal SET tip = 0, revision = revision + 1 WHERE id = ?1 AND tip",
            [id],
        )?;
        Ok(())
    }

    /// The tip with this name, if there is one.
    pub fn tip_named(&self, name: &str) -> Result<Option<i64>, AppError> {
        Ok(self
            .db
            .prepare_cached("SELECT id FROM meal WHERE archived = 0 AND tip AND name_key = ?1")?
            .query_row([fold(name)], |row| row.get(0))
            .optional()?)
    }

    /// Gives a meal its key; one it already has never changes.
    pub fn set_slug(&self, id: i64, slug: &str) -> Result<(), AppError> {
        let allowed = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
        if !(1..=100).contains(&slug.len()) || !slug.chars().all(allowed) {
            return Err(AppError::invalid(
                "Klíč jídla smí mít jen malá písmena bez diakritiky, číslice a pomlčky, nejvýš 100 znaků.",
            ));
        }
        let taken = self
            .db
            .prepare_cached("SELECT 1 FROM meal WHERE archived = 0 AND slug = ?1 AND id <> ?2")?
            .exists(params![slug, id])?;
        if taken {
            return Err(AppError::invalid(format!(
                "Klíč „{slug}“ už má jiné jídlo."
            )));
        }
        self.db.execute(
            "UPDATE meal SET slug = ?2 WHERE id = ?1 AND slug IS NULL",
            params![id, slug],
        )?;
        Ok(())
    }

    fn refuse_taken_name(&self, name: &str, except: Option<i64>) -> Result<(), AppError> {
        if self.name_taken(name, except)? {
            if self.tip_named(name)?.is_some() {
                return Err(AppError::invalid(format!(
                    "Jídlo „{name}“ už je mezi tipy na nová jídla."
                )));
            }
            return Err(AppError::invalid(format!(
                "Jídlo „{name}“ už v seznamu je."
            )));
        }
        Ok(())
    }

    /// Takes a meal off the list and out of the plan from `today` on. Its
    /// photo goes for good.
    pub fn remove_meal(&self, id: i64, today: Date) -> Result<(), AppError> {
        let changed = self.db.execute(
            "UPDATE meal SET archived = 1 WHERE id = ?1 AND archived = 0",
            [id],
        )?;
        if changed == 0 {
            return Err(AppError::NotFound);
        }
        self.forget_photo(id)?;
        self.forget_refusals_of(id)?;
        self.db.execute(
            "UPDATE plan SET meal_id = NULL, cooked_on = NULL, revision = revision + 1
             WHERE meal_id = ?1 AND date >= ?2",
            params![id, today.to_string()],
        )?;
        Ok(())
    }

    // ── plan ───────────────────────────────────────────────────────────────

    /// Every planned day, past and future, oldest first.
    pub fn plan(&self) -> Result<Vec<PlanDay>, AppError> {
        let mut cooked_for = Vec::new();
        let mut plan = self
            .db
            .prepare_cached(
                "SELECT date, who, meal_id, revision, portions, cooked_on, cooked_for
                 FROM plan WHERE who <> '' ORDER BY date",
            )?
            .query_map([], |row| {
                let who: String = row.get(1)?;
                let date = read_date(row, 0)?;
                if let Some(portions) = row.get(6)? {
                    cooked_for.push((date, portions));
                }
                Ok(PlanDay {
                    date,
                    who: Who::from_column(&who),
                    meal_id: row.get(2)?,
                    revision: row.get(3)?,
                    portions: row.get(4)?,
                    twice: read_optional_date(row, 5)?.map_or(Twice::No, Twice::Again),
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        twice::link(&mut plan, &cooked_for);
        Ok(plan)
    }

    /// Fails when the stored day is no longer at `day.revision`, the one the
    /// change was made from.
    pub fn set_day(&self, day: &PlanDay) -> Result<(), AppError> {
        day.portions.map_or(Ok(()), check_portions)?;
        let cooked_on = match day.twice {
            Twice::Again(date) => Some(date.to_string()),
            Twice::No | Twice::Cooked { .. } => None,
        };
        let sql = if day.revision == 0 {
            "INSERT INTO plan (date, who, meal_id, revision, portions, cooked_on)
             VALUES (?1, ?2, ?3, ?4 + 1, ?5, ?6)
             ON CONFLICT (date) DO UPDATE
             SET who = excluded.who,
                 meal_id = excluded.meal_id,
                 portions = excluded.portions,
                 cooked_on = excluded.cooked_on,
                 revision = plan.revision + 1
             WHERE plan.who = ''"
        } else {
            "UPDATE plan SET who = ?2, meal_id = ?3, revision = revision + 1, portions = ?5,
                             cooked_on = ?6
             WHERE date = ?1 AND revision = ?4"
        };
        let changed = self.db.execute(
            sql,
            params![
                day.date.to_string(),
                day.who.as_str(),
                day.meal_id,
                day.revision,
                day.portions,
                cooked_on
            ],
        )?;
        if changed == 0 {
            Err(AppError::conflict(
                "Tenhle den mezitím změnil někdo jiný. Teď vidíte, co je naplánované.",
            ))
        } else {
            Ok(())
        }
    }

    /// The day is as if nobody had planned it yet, unless it is no longer at `revision`.
    pub fn unplan(&self, date: Date, revision: i64) -> Result<(), AppError> {
        self.db.execute(
            "UPDATE plan SET who = '', meal_id = NULL, portions = NULL, cooked_on = NULL,
                             revision = revision + 1
             WHERE date = ?1 AND revision = ?2",
            params![date.to_string(), revision],
        )?;
        Ok(())
    }

    /// What was written down on the day `from` counts from the day `to` on.
    pub fn count_food_from(&self, from: Date, to: Date) -> Result<(), AppError> {
        for table in ["pantry", "bought"] {
            self.db.execute(
                &format!("UPDATE {table} SET since = ?2 WHERE since = ?1"),
                [from.to_string(), to.to_string()],
            )?;
        }
        Ok(())
    }

    // ── food at home ───────────────────────────────────────────────────────

    pub fn pantry(&self) -> Result<Vec<PantryItem>, AppError> {
        Ok(self
            .db
            .prepare_cached(
                "SELECT id, revision, name, name_key, use_up,
                        since, until, dinners, amounts, measured, frozen, kept FROM pantry",
            )?
            .query_map([], |row| {
                let key: String = row.get(3)?;

                Ok(PantryItem {
                    id: row.get(0)?,
                    revision: row.get(1)?,
                    name: row.get(2)?,
                    food: Food::from_key(&key),
                    bought_for: read_bought_for(row, 5)?,
                    kept: read_json(row, 11)?,
                    use_up: row.get(4)?,
                    frozen: row.get(10)?,
                })
            })?
            .collect::<Result<_, _>>()?)
    }

    /// Writes down a food that is at home until somebody removes it. One that
    /// is there with a date loses the date; other than that nothing changes.
    /// For `same` see `stock`.
    pub fn add_to_pantry(&self, name: &str, same: bool) -> Result<(), AppError> {
        self.keep_in_pantry(name.trim(), &named(name)?, same)
    }

    /// Writes down a food that somebody says is there, as `said` tells. One that is
    /// there for good stays so. `same` tells that they mean what is known already: it is
    /// still to be used up then, and in the freezer.
    pub fn say_in_pantry(&self, name: &str, said: &BoughtFor, same: bool) -> Result<(), AppError> {
        self.write_stock(name.trim(), &named(name)?, said, same, same)
    }

    /// The same for a food whose name was read already.
    fn keep_in_pantry(&self, name: &str, food: &Food, same: bool) -> Result<(), AppError> {
        self.db.execute(
            "INSERT INTO pantry (name, name_key) VALUES (?1, ?2)
             ON CONFLICT (name_key) DO UPDATE
             SET since = NULL,
                 until = NULL,
                 dinners = NULL,
                 amounts = NULL,
                 measured = NULL,
                 use_up = use_up AND ?3,
                 revision = revision + 1
             WHERE until IS NOT NULL",
            params![name, food.key(), same],
        )?;
        Ok(())
    }

    /// Writes down a food bought for some dinners, in place of what was known
    /// about it. One that is there without a date stays without it. `same`
    /// tells that a part of what was there still is; otherwise it is another
    /// purchase and is not marked to be used up. What is bought is fresh, so
    /// together they do not count as frozen.
    pub fn stock(
        &self,
        name: &str,
        food: &Food,
        bought_for: &BoughtFor,
        same: bool,
    ) -> Result<(), AppError> {
        self.write_stock(name, food, bought_for, same, false)
    }

    fn write_stock(
        &self,
        name: &str,
        food: &Food,
        left: &BoughtFor,
        is_same: bool,
        is_still_frozen: bool,
    ) -> Result<(), AppError> {
        self.db.execute(
            "INSERT INTO pantry (name, name_key, since, until, dinners, amounts, measured)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT (name_key) DO UPDATE
             SET since = excluded.since,
                 until = excluded.until,
                 dinners = excluded.dinners,
                 amounts = excluded.amounts,
                 measured = excluded.measured,
                 use_up = use_up AND ?8,
                 frozen = frozen AND ?9,
                 revision = revision + 1
             WHERE until IS NOT NULL",
            params![
                name,
                food.key(),
                left.since.to_string(),
                left.until.to_string(),
                left.supply.dinners,
                written(&left.supply.amounts)?,
                left.supply.measured,
                is_same,
                is_still_frozen
            ],
        )?;
        Ok(())
    }

    /// Writes down all that is kept next to a food that somebody only said is there,
    /// maybe under the name of another one: then `empty` says that nothing else is known
    /// of this one. What is bought is fresh, so it does not count as frozen, and what was
    /// in the freezer counts as bought for the day in `empty`.
    pub fn keep_apart(
        &self,
        name: &str,
        food: &Food,
        kept: &[Kept],
        empty: &BoughtFor,
    ) -> Result<(), AppError> {
        self.db.execute(
            "INSERT INTO pantry (name, name_key, since, until, dinners, amounts, measured, kept)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT (name_key) DO UPDATE
             SET kept = excluded.kept,
                 until = iif(frozen, max(until, excluded.since), until),
                 frozen = 0,
                 revision = revision + 1
             WHERE until IS NOT NULL",
            params![
                name,
                food.key(),
                empty.since.to_string(),
                empty.until.to_string(),
                empty.supply.dinners,
                written(&empty.supply.amounts)?,
                empty.supply.measured,
                written_json(&kept)?
            ],
        )?;
        Ok(())
    }

    /// Writes down how much is left of what is kept apart; the revision stays.
    pub fn settle_kept(&self, id: i64, kept: &[Kept]) -> Result<(), AppError> {
        self.db.execute(
            "UPDATE pantry SET kept = ?2 WHERE id = ?1",
            params![id, written_json(&kept)?],
        )?;
        Ok(())
    }

    /// Writes down how much is left of a food. Nothing changes for the pages,
    /// so the revision stays.
    pub fn settle_pantry(&self, id: i64, left: &BoughtFor) -> Result<(), AppError> {
        self.db.execute(
            "UPDATE pantry SET since = ?2, until = ?3, dinners = ?4, amounts = ?5, measured = ?6
             WHERE id = ?1",
            params![
                id,
                left.since.to_string(),
                left.until.to_string(),
                left.supply.dinners,
                written(&left.supply.amounts)?,
                left.supply.measured
            ],
        )?;
        Ok(())
    }

    /// Changes whether a food is to be used up and how much of it is left, when
    /// given. To be run atomically. Fails when it is no longer at `revision`, the
    /// one the change was made from.
    pub fn change_pantry(
        &self,
        id: i64,
        revision: i64,
        use_up: Option<bool>,
        left: Option<&BoughtFor>,
    ) -> Result<(), AppError> {
        let changed = self.db.execute(
            "UPDATE pantry SET use_up = ifnull(?3, use_up), revision = revision + 1
             WHERE id = ?1 AND revision = ?2",
            params![id, revision, use_up],
        )?;
        if changed == 0 {
            return Err(pantry_changed());
        }
        left.map_or(Ok(()), |left| self.settle_pantry(id, left))
    }

    /// Writes down whether a food is to be used up and whether it is frozen,
    /// whatever was known of that.
    pub fn mark_in_pantry(&self, id: i64, use_up: bool, frozen: bool) -> Result<(), AppError> {
        self.db.execute(
            "UPDATE pantry SET use_up = ?2, frozen = ?3, revision = revision + 1 WHERE id = ?1",
            params![id, use_up, frozen],
        )?;
        Ok(())
    }

    /// Fails when the food is no longer at `revision`, the one the page showed.
    /// One that is not there at all is fine. Nor does it come back with a dinner that was
    /// not cooked.
    pub fn remove_from_pantry(&self, id: i64, revision: i64) -> Result<(), AppError> {
        let mut pantry = self.pantry()?.into_iter();
        if let Some(item) = pantry.find(|item| (item.id, item.revision) == (id, revision)) {
            self.forget_eaten(&item.food.key())?;
            self.forget_all_taken_out(&item.food.key())?;
        }
        let removed = self.db.execute(
            "DELETE FROM pantry WHERE id = ?1 AND revision = ?2",
            [id, revision],
        )?;
        let is_there = || {
            self.db
                .prepare_cached("SELECT 1 FROM pantry WHERE id = ?1")?
                .exists([id])
        };
        if removed == 0 && is_there()? {
            return Err(pantry_changed());
        }
        Ok(())
    }

    /// Forgets the food bought for dinners before `date` only, and the frozen one
    /// for those before `frozen`.
    pub fn forget_pantry_before(&self, date: Date, frozen: Date) -> Result<(), AppError> {
        self.db.execute(
            "DELETE FROM pantry WHERE until < iif(frozen, ?2, ?1) AND kept = '[]'",
            [date.to_string(), frozen.to_string()],
        )?;
        Ok(())
    }

    // ── shopping ───────────────────────────────────────────────────────────

    /// The ticks of all weeks.
    pub fn ticks(&self) -> Result<Vec<Tick>, AppError> {
        Ok(self
            .db
            .prepare_cached(
                "SELECT week, item_key, name, amounts, since, last_dinner, dinners FROM bought",
            )?
            .query_map([], |row| {
                Ok(Tick {
                    week: read_date(row, 0)?,
                    key: row.get(1)?,
                    name: row.get(2)?,
                    amounts: read_amounts(row, 3)?,
                    since: read_date(row, 4)?,
                    last_dinner: read_optional_date(row, 5)?,
                    dinners: row.get(6)?,
                })
            })?
            .collect::<Result<_, _>>()?)
    }

    pub fn set_tick(&self, tick: &Tick) -> Result<(), AppError> {
        self.db.execute(
            "INSERT INTO bought (week, item_key, name, amounts, since, last_dinner, dinners)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT (week, item_key) DO UPDATE
             SET name = excluded.name,
                 amounts = excluded.amounts,
                 since = excluded.since,
                 last_dinner = excluded.last_dinner,
                 dinners = excluded.dinners",
            params![
                tick.week.to_string(),
                tick.key,
                tick.name,
                written(&tick.amounts)?,
                tick.since.to_string(),
                tick.last_dinner.map(|date| date.to_string()),
                tick.dinners
            ],
        )?;
        Ok(())
    }

    /// Tells whether there was such a tick. Its purchases go with it.
    pub fn remove_tick(&self, week: Date, key: &str) -> Result<bool, AppError> {
        let removed = self.db.execute(
            "DELETE FROM bought WHERE week = ?1 AND item_key = ?2",
            params![week.to_string(), key],
        )?;
        Ok(removed > 0)
    }

    /// Of all weeks, in the order they came.
    pub fn purchases(&self) -> Result<Vec<Purchase>, AppError> {
        Ok(self
            .db
            .prepare_cached("SELECT week, item_key, mark, seen FROM purchase ORDER BY rowid")?
            .query_map([], |row| {
                let seen: Option<String> = row.get(3)?;
                let seen = seen.map(|seen| serde_json::from_str(&seen));
                Ok(Purchase {
                    week: read_date(row, 0)?,
                    key: row.get(1)?,
                    mark: row.get(2)?,
                    seen: seen
                        .transpose()
                        .map_err(|error| unreadable(3, Box::new(error)))?,
                })
            })?
            .collect::<Result<_, _>>()?)
    }

    /// Adds it to those of a tick that is there.
    pub fn add_purchase(&self, purchase: &Purchase) -> Result<(), AppError> {
        self.db.execute(
            "INSERT OR REPLACE INTO purchase (week, item_key, mark, seen)
             VALUES (?1, ?2, ?3, ?4)",
            params![
                purchase.week.to_string(),
                purchase.key,
                purchase.mark,
                purchase.seen.as_ref().map(Value::to_string)
            ],
        )?;
        Ok(())
    }

    /// Forgets one of the purchases; the tick stays.
    pub fn remove_purchase(&self, purchase: &Purchase) -> Result<(), AppError> {
        self.db.execute(
            "DELETE FROM purchase WHERE week = ?1 AND item_key = ?2 AND mark = ?3",
            params![purchase.week.to_string(), purchase.key, purchase.mark],
        )?;
        Ok(())
    }

    /// Notes which list somebody opened from the plan.
    pub fn set_opened_list(&self, day: Date, week: Date) -> Result<(), AppError> {
        self.db.execute(
            "INSERT OR REPLACE INTO opened_list (id, day, week) VALUES (1, ?1, ?2)",
            [day.to_string(), week.to_string()],
        )?;
        Ok(())
    }

    /// Monday of the list that was opened so the last time on this day.
    pub fn opened_list(&self, day: Date) -> Result<Option<Date>, AppError> {
        Ok(self
            .db
            .prepare_cached("SELECT week FROM opened_list WHERE day = ?1")?
            .query_row([day.to_string()], |row| read_date(row, 0))
            .optional()?)
    }

    // ── sessions ───────────────────────────────────────────────────────────

    /// Remembers a login until `expires` and forgets the expired ones.
    pub fn add_session(&self, digest: &str, now: i64, expires: i64) -> Result<(), AppError> {
        self.db
            .execute("DELETE FROM session WHERE expires <= ?1", [now])?;
        self.db.execute(
            "INSERT INTO session (digest, expires) VALUES (?1, ?2)",
            params![digest, expires],
        )?;
        Ok(())
    }

    pub fn has_session(&self, digest: &str, now: i64) -> Result<bool, AppError> {
        Ok(self
            .db
            .prepare_cached("SELECT 1 FROM session WHERE digest = ?1 AND expires > ?2")?
            .exists(params![digest, now])?)
    }

    pub fn remove_session(&self, digest: &str) -> Result<(), AppError> {
        self.db
            .execute("DELETE FROM session WHERE digest = ?1", [digest])?;
        Ok(())
    }
}

fn read_meal(row: &Row<'_>) -> rusqlite::Result<Meal> {
    Ok(Meal {
        id: row.get(0)?,
        data: MealData {
            name: row.get(1)?,
            servings: row.get(2)?,
            minutes: row.get(3)?,
            kids_eat: row.get(4)?,
            ingredients: row.get(5)?,
            steps: row.get(6)?,
        },
        revision: row.get(7)?,
        slug: row.get(8)?,
        photo: row.get(9)?,
        tip: row.get(10)?,
        edited: row.get(11)?,
        traits: read_traits(row, 12)?,
        taste: tastes::read_taste(row, 15)?,
        meatless: row.get(16)?,
    })
}

/// From three columns, the first of them at `column`.
fn read_traits(row: &Row<'_>, column: usize) -> rusqlite::Result<Traits> {
    Ok(Traits {
        group: row.get(column)?,
        base: row.get(column + 1)?,
        protein: row.get(column + 2)?,
    })
}

fn check_portions(portions: u32) -> Result<(), AppError> {
    if !(1..=MOST_PORTIONS).contains(&portions) {
        return Err(AppError::invalid(format!(
            "Počet porcí musí být 1 až {MOST_PORTIONS}."
        )));
    }
    Ok(())
}

/// With single spaces and none around.
fn spaced(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The food that somebody typed.
fn named(name: &str) -> Result<Food, AppError> {
    let name = name.trim();
    let food = Food::named(name).filter(|_| name.chars().count() <= PANTRY_NAME_CHARS);
    food.ok_or_else(|| {
        AppError::invalid(format!(
            "Název suroviny musí mít 1 až {PANTRY_NAME_CHARS} znaků."
        ))
    })
}

/// Fails when a change made from an old revision changed no meal.
fn meal_changed(changed: usize) -> Result<(), AppError> {
    if changed == 0 {
        return Err(AppError::conflict("Recept mezitím upravil někdo jiný."));
    }
    Ok(())
}

fn read_date(row: &Row<'_>, column: usize) -> rusqlite::Result<Date> {
    let text: String = row.get(column)?;
    text.parse()
        .map_err(|error| unreadable(column, Box::new(error)))
}

fn read_optional_date(row: &Row<'_>, column: usize) -> rusqlite::Result<Option<Date>> {
    match row.get_ref(column)? {
        ValueRef::Null => Ok(None),
        _ => read_date(row, column).map(Some),
    }
}

/// From five columns, the first of them at `column`; none when the food is there
/// until somebody removes it.
fn read_bought_for(row: &Row<'_>, column: usize) -> rusqlite::Result<Option<BoughtFor>> {
    let until = read_optional_date(row, column + 1)?;
    until
        .map(|until| {
            Ok(BoughtFor {
                since: read_date(row, column)?,
                until,
                supply: Supply {
                    dinners: row.get(column + 2)?,
                    amounts: read_amounts(row, column + 3)?,
                    measured: row.get(column + 4)?,
                },
            })
        })
        .transpose()
}

fn read_amounts(row: &Row<'_>, column: usize) -> rusqlite::Result<Amounts> {
    read_json(row, column)
}

fn written(amounts: &Amounts) -> Result<String, AppError> {
    written_json(amounts)
}

fn read_json<T: DeserializeOwned>(row: &Row<'_>, column: usize) -> rusqlite::Result<T> {
    let text: String = row.get(column)?;
    serde_json::from_str(&text).map_err(|error| unreadable(column, Box::new(error)))
}

fn written_json(value: &impl Serialize) -> Result<String, AppError> {
    serde_json::to_string(value).map_err(|error| AppError::Internal(error.to_string()))
}

fn pantry_changed() -> AppError {
    AppError::conflict("Seznam Doma mezitím změnil někdo jiný. Teď vidíte, co v něm je.")
}

fn unreadable(column: usize, error: Box<dyn std::error::Error + Send + Sync>) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(column, Type::Text, error)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_answered_is_on_the_disk() {
        let store = Store::in_memory().expect("in-memory database");
        let level = "PRAGMA synchronous";
        let level: i64 = store
            .db
            .query_row(level, [], |row| row.get(0))
            .expect("a level");
        // FULL
        assert_eq!(level, 2);
    }
}
