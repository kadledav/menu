//! The shopping list of a week: ingredients of the planned meals, added up,
//! and what of it was already bought.

use std::collections::{BTreeMap, HashSet};

use jiff::ToSpan;
use jiff::civil::Date;
use serde::Serialize;

use crate::error::AppError;
use crate::ingredient::{Ingredient, Quantity, Unit, parse_lines};
use crate::planner::stocked;
use crate::store::{Amounts, PANTRY_NAME_CHARS, Store, Tick};
use crate::text::{stems, whole_words};

#[derive(Debug, Serialize)]
pub struct Item {
    pub key: String,
    pub name: String,
    /// "1,5 kg", or "500 g + 2×" when the recipes use different units.
    pub quantity: Option<String>,
    /// The same in numbers; to be sent back with a tick.
    pub need: Amounts,
    /// Empty for something bought that no dinner ahead needs any more.
    pub meals: Vec<String>,
    pub at_home: bool,
    pub bought: bool,
}

/// One ingredient of one dinner, counted for the people who eat.
struct Need {
    date: Date,
    meal: String,
    ingredient: Ingredient,
}

/// What the dinners of the week need from `today` on, and what was bought
/// but is no longer needed.
pub fn list(store: &Store, monday: Date, today: Date) -> Result<Vec<Item>, AppError> {
    let stocked = stocked(store)?;
    let mut ticks: BTreeMap<String, Tick> = store
        .ticks()?
        .into_iter()
        .filter(|tick| tick.week == monday)
        .map(|tick| (tick.key.clone(), tick))
        .collect();
    let mut items = Vec::new();

    for (key, needs) in needs(store, monday)? {
        let ahead = || needs.iter().filter(|need| need.date >= today);
        let Some(first) = ahead().next() else {
            continue;
        };
        let mut meals: Vec<String> = Vec::new();
        for need in ahead() {
            if !meals.contains(&need.meal) {
                meals.push(need.meal.clone());
            }
        }
        let amounts = sum(ahead());
        // Compared from the day of the tick: dinners eaten since then used
        // their part of what was bought.
        let bought = ticks.remove(&key).is_some_and(|tick| {
            let since = needs.iter().filter(|need| need.date >= tick.since);
            covers(&tick.amounts, &by_code(&sum(since)))
        });
        items.push(Item {
            key,
            name: first.ingredient.name.clone(),
            quantity: in_words(&amounts),
            need: by_code(&amounts),
            meals,
            at_home: first.ingredient.is_covered_by(&stocked),
            bought,
        });
    }

    items.extend(ticks.into_values().map(|tick| Item {
        key: tick.key,
        name: tick.name,
        quantity: None,
        need: Amounts::new(),
        meals: Vec::new(),
        at_home: false,
        bought: true,
    }));
    items.sort_by(|a, b| a.key.cmp(&b.key));
    Ok(items)
}

/// Ticks an item. `seen` is the need the page showed, so that is what was
/// bought: when it is not enough any more, nothing is ticked.
pub fn tick(
    store: &Store,
    monday: Date,
    today: Date,
    key: &str,
    seen: &Amounts,
) -> Result<(), AppError> {
    let items = list(store, monday, today)?;
    match items.into_iter().find(|item| item.key == key) {
        Some(item) if item.bought => Ok(()),
        Some(item) if !item.at_home && covers(seen, &item.need) => store.set_tick(&Tick {
            week: monday,
            key: item.key,
            name: item.name,
            amounts: item.need,
            since: today,
        }),
        _ => Err(list_changed()),
    }
}

pub fn untick(store: &Store, monday: Date, key: &str) -> Result<(), AppError> {
    if store.remove_tick(monday, key)? {
        Ok(())
    } else {
        Err(list_changed())
    }
}

fn list_changed() -> AppError {
    AppError::conflict("Nákupní seznam se mezitím změnil. Zkontroluj ho a zkus to znovu.")
}

/// Moves the items with these keys, the ticked ones the page showed, to the
/// food at home. When any of them does not count as bought any more, none is
/// moved. A name without a letter or a digit cannot be kept there, so such an
/// item stays ticked.
pub fn stock_bought(
    store: &Store,
    monday: Date,
    today: Date,
    keys: &HashSet<String>,
) -> Result<(), AppError> {
    let mut items = list(store, monday, today)?;
    items.retain(|item| item.bought && keys.contains(&item.key));
    if items.len() < keys.len() {
        return Err(list_changed());
    }
    for item in items {
        // The first words of a long name still cover the ingredient.
        let name = whole_words(&item.name, PANTRY_NAME_CHARS);
        if !stems(&name).is_empty() {
            store.add_to_pantry(&name)?;
        }
    }
    forget_stocked(store)
}

/// Drops the ticks of food that is at home now. Otherwise the food would
/// look bought again once it is used up.
pub fn forget_stocked(store: &Store) -> Result<(), AppError> {
    let stocked = stocked(store)?;
    for tick in store.ticks()? {
        let food = Ingredient {
            quantity: None,
            name: tick.name,
            note: None,
        };
        if food.is_covered_by(&stocked) {
            store.remove_tick(tick.week, &tick.key)?;
        }
    }
    Ok(())
}

/// Everything the dinners of the week need, past ones too, by ingredient.
fn needs(store: &Store, monday: Date) -> Result<BTreeMap<String, Vec<Need>>, AppError> {
    let settings = store.settings()?;
    let end = monday.saturating_add(7.days());
    let mut needs: BTreeMap<String, Vec<Need>> = BTreeMap::new();
    for day in store.plan()? {
        let Some(id) = day.meal_id.filter(|_| day.date >= monday && day.date < end) else {
            continue;
        };
        let meal = store.meal(id)?.data;
        let factor = f64::from(settings.portions(day.who)) / f64::from(meal.servings);
        for ingredient in parse_lines(&meal.ingredients) {
            needs.entry(ingredient.key()).or_default().push(Need {
                date: day.date,
                meal: meal.name.clone(),
                ingredient: ingredient.scaled(factor),
            });
        }
    }
    Ok(needs)
}

fn sum<'a>(needs: impl Iterator<Item = &'a Need>) -> BTreeMap<Unit, f64> {
    let mut amounts = BTreeMap::new();
    for Quantity { amount, unit } in needs.filter_map(|need| need.ingredient.quantity) {
        *amounts.entry(unit).or_default() += amount;
    }
    amounts
}

fn in_words(amounts: &BTreeMap<Unit, f64>) -> Option<String> {
    let parts: Vec<String> = amounts
        .iter()
        .map(|(&unit, &amount)| Quantity { amount, unit }.to_string())
        .collect();
    (!parts.is_empty()).then(|| parts.join(" + "))
}

fn by_code(amounts: &BTreeMap<Unit, f64>) -> Amounts {
    amounts
        .iter()
        .map(|(unit, amount)| (unit.code().to_owned(), *amount))
        .collect()
}

/// Is there enough of everything? Units cannot be compared with each other.
fn covers(bought: &Amounts, need: &Amounts) -> bool {
    // Sums made in a different order may differ in the last digits.
    const ROUNDING: f64 = 1.000_001;
    need.iter().all(|(unit, amount)| {
        bought
            .get(unit)
            .is_some_and(|bought| *amount <= bought * ROUNDING)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{MealData, PlanDay, Who};

    /// A week from Monday 21 December 2026.
    struct Week {
        store: Store,
        monday: Date,
    }

    impl Week {
        fn new() -> Self {
            Self {
                store: Store::in_memory().expect("in-memory database"),
                monday: "2026-12-21".parse().expect("a date"),
            }
        }

        fn day(&self, offset: i32) -> Date {
            self.monday + offset.days()
        }

        /// Plans a new meal for four people.
        fn plan(&self, offset: i32, ingredients: &str) {
            let meal = MealData {
                name: format!("Jídlo {offset}"),
                servings: 4,
                minutes: None,
                kids_eat: true,
                ingredients: ingredients.to_owned(),
                steps: String::new(),
            };
            let day = PlanDay {
                date: self.day(offset),
                who: Who::Family,
                meal_id: Some(self.store.add_meal(&meal).expect("added")),
                locked: true,
                revision: 0,
            };
            self.store.set_day(&day).expect("planned");
        }

        /// (name, quantity, bought) as seen on a day of the week.
        fn list(&self, today: i32) -> Vec<(String, String, bool)> {
            list(&self.store, self.monday, self.day(today))
                .expect("a list")
                .into_iter()
                .map(|item| (item.name, item.quantity.unwrap_or_default(), item.bought))
                .collect()
        }

        fn tick(&self, today: i32, key: &str) {
            let today = self.day(today);
            let items = list(&self.store, self.monday, today).expect("a list");
            let item = items.iter().find(|item| item.key == key).expect("listed");
            tick(&self.store, self.monday, today, key, &item.need).expect("ticked");
        }
    }

    fn flour(quantity: &str, bought: bool) -> Vec<(String, String, bool)> {
        vec![("mouka".to_owned(), quantity.to_owned(), bought)]
    }

    #[test]
    fn a_tick_stays_as_the_days_pass() {
        let week = Week::new();
        week.plan(0, "200 g mouka");
        week.plan(3, "300 g mouka");
        week.tick(0, "mouk");
        assert_eq!(week.list(0), flour("500 g", true));
        assert_eq!(week.list(1), flour("300 g", true));
        // Monday's part is eaten, so there is not enough for one more dinner,
        // although 500 g was bought and 500 g is needed.
        week.plan(4, "200 g mouka");
        assert_eq!(week.list(1), flour("500 g", false));
        week.tick(1, "mouk");
        assert_eq!(week.list(1), flour("500 g", true));
    }

    #[test]
    fn a_tick_of_a_past_dinner_can_still_be_moved() {
        let week = Week::new();
        week.plan(0, "200 g mouka");
        week.tick(0, "mouk");
        // The next day, and in the week after.
        for today in [1, 8] {
            assert_eq!(week.list(today), flour("", true));
        }
        let keys = HashSet::from(["mouk".to_owned()]);
        stock_bought(&week.store, week.monday, week.day(8), &keys).expect("moved");
        assert_eq!(week.list(8), []);
        assert_eq!(week.store.pantry().expect("a pantry")[0].name, "mouka");
    }

    #[test]
    fn enough_means_every_unit_and_forgives_rounding() {
        let amounts = |parts: &[(&str, f64)]| -> Amounts {
            parts.iter().map(|(u, a)| ((*u).to_owned(), *a)).collect()
        };
        let bought = amounts(&[("g", 0.1 + 0.2), ("ks", 2.0)]);
        assert!(covers(&bought, &amounts(&[("g", 0.3)])));
        assert!(covers(&bought, &amounts(&[])));
        assert!(covers(
            &amounts(&[("g", 0.3)]),
            &amounts(&[("g", 0.1 + 0.2)])
        ));
        assert!(!covers(&bought, &amounts(&[("g", 0.3), ("ks", 3.0)])));
        assert!(!covers(&bought, &amounts(&[("ml", 1.0)])));
        assert!(!covers(&amounts(&[]), &amounts(&[("g", 1.0)])));
    }
}
