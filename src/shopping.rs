//! The shopping list of a week: ingredients of the planned meals, added up,
//! and what of it was already bought.

use std::collections::{BTreeMap, HashSet};

use jiff::ToSpan;
use jiff::civil::Date;
use serde::Serialize;

use crate::error::AppError;
use crate::food::{Food, best_name};
use crate::ingredient::{Ingredient, Quantity, Unit, parse_lines};
use crate::stock::{self, Stock};
use crate::store::{Amounts, BoughtFor, PANTRY_NAME_CHARS, PlanDay, Store, Tick};
use crate::text::{fold, whole_words};

#[derive(Debug, Serialize)]
pub struct List {
    /// The same food is there twice when the one at home lasts only for some
    /// of the dinners: once to buy and once at home.
    pub items: Vec<Item>,
    /// Meals planned from today on that have no ingredients written down.
    pub without_ingredients: Vec<MealName>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct MealName {
    pub id: i64,
    pub name: String,
}

#[derive(Debug, Serialize)]
pub struct Item {
    pub key: String,
    pub name: String,
    /// "1,5 kg", or "500 g + 2×" when the recipes use different units; rounded
    /// to what can be bought.
    pub quantity: Option<String>,
    /// The same in exact numbers; to be sent back with a tick.
    pub need: Amounts,
    /// Empty for something bought that no dinner ahead needs any more.
    pub meals: Vec<String>,
    pub at_home: bool,
    pub bought: bool,
    /// The dinners `need` is for: from this day on,
    #[serde(skip)]
    since: Date,
    /// the last of them
    #[serde(skip)]
    last_dinner: Date,
    /// and how many they are.
    #[serde(skip)]
    dinners: u32,
}

/// One ingredient of one dinner, counted for the people who eat.
struct Need {
    date: Date,
    meal: String,
    ingredient: Ingredient,
}

/// What the dinners of the week need from `today` on, and what was bought
/// but is no longer needed.
pub fn list(store: &Store, monday: Date, today: Date) -> Result<List, AppError> {
    let stock = Stock::of(store)?;
    let mut ticks: BTreeMap<String, Tick> = store
        .ticks()?
        .into_iter()
        .filter(|tick| tick.week == monday)
        .map(|tick| (tick.key.clone(), tick))
        .collect();
    let needs = needs(store, monday)?;
    let mut items = Vec::new();

    for (key, needs) in &needs {
        let name = best_name(needs.iter().map(|need| need.ingredient.name.as_str()));
        let name = name.unwrap_or_default();
        // Food at home does for the dinners up to some day, the others need more.
        let lasts_until = stock.lasts_until(&Food::from_key(key));
        let is_covered = |need: &Need| lasts_until.is_some_and(|until| need.date <= until);
        let (at_home, to_buy): (Vec<&Need>, Vec<&Need>) = needs
            .iter()
            .filter(|need| need.date >= today)
            .partition(|need| is_covered(need));
        if let (Some(first), Some(last)) = (to_buy.first(), to_buy.last()) {
            // Compared from the day of the tick: dinners eaten since then used
            // their part of what was bought.
            let bought = ticks.remove(key).is_some_and(|tick| {
                let from = tick.since.min(first.date);
                let since = needs
                    .iter()
                    .filter(|need| need.date >= from && !is_covered(need));
                covers(&tick.amounts, &by_code(&sum(since)))
            });
            let since = lasts_until.map_or(today, |until| today.max(until.saturating_add(1.day())));
            items.push(Item {
                bought,
                since,
                last_dinner: last.date,
                dinners: count_dinners(to_buy.iter().copied()),
                ..item(key, name, &to_buy)
            });
        }
        if !at_home.is_empty() {
            items.push(Item {
                at_home: true,
                ..item(key, name, &at_home)
            });
        }
    }

    items.extend(ticks.into_values().map(|tick| Item {
        bought: true,
        ..item(&tick.key, &tick.name, &[])
    }));
    items.sort_by_cached_key(|item| fold(&item.name));
    Ok(List {
        items,
        without_ingredients: without_ingredients(store, monday, today)?,
    })
}

/// An item for these dinners, neither bought nor at home.
fn item(key: &str, name: &str, needs: &[&Need]) -> Item {
    let mut meals: Vec<String> = Vec::new();
    for need in needs {
        if !meals.contains(&need.meal) {
            meals.push(need.meal.clone());
        }
    }
    let amounts = sum(needs.iter().copied());
    Item {
        key: key.to_owned(),
        name: name.to_owned(),
        quantity: in_words(&amounts),
        need: by_code(&amounts),
        meals,
        at_home: false,
        bought: false,
        since: Date::MIN,
        last_dinner: Date::MIN,
        dinners: 0,
    }
}

/// One dinner may need the same food twice: for the meat and for the sauce.
fn count_dinners<'a>(needs: impl Iterator<Item = &'a Need>) -> u32 {
    let days: HashSet<Date> = needs.map(|need| need.date).collect();
    u32::try_from(days.len()).unwrap_or(u32::MAX)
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
    let items = list(store, monday, today)?.items;
    match items
        .into_iter()
        .find(|item| item.key == key && !item.at_home)
    {
        Some(item) if item.bought => Ok(()),
        Some(item) if covers(seen, &item.need) => store.set_tick(&Tick {
            week: monday,
            key: item.key,
            name: item.name,
            amounts: item.need,
            since: item.since,
            last_dinner: Some(item.last_dinner),
            dinners: Some(item.dinners),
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
/// food at home, where they last for the dinners they were bought for. When
/// any of them does not count as bought any more, none is moved. A name
/// without a letter or a digit cannot be kept there, so such an item stays
/// ticked.
pub fn stock_bought(
    store: &Store,
    monday: Date,
    today: Date,
    keys: &HashSet<String>,
) -> Result<(), AppError> {
    let mut items = list(store, monday, today)?.items;
    items.retain(|item| item.bought && keys.contains(&item.key));
    if items.len() < keys.len() {
        return Err(list_changed());
    }
    stock::forget_gone(store, today)?;
    let needs = needs(store, monday)?;
    let at_home = Stock::of(store)?;
    for tick in store.ticks()? {
        if tick.week != monday || !keys.contains(&tick.key) {
            continue;
        }
        let name = whole_words(&tick.name, PANTRY_NAME_CHARS);
        if let Some(food) = Food::named(&tick.name).filter(|_| !name.is_empty()) {
            stock::buy(
                store,
                &name,
                &food,
                bought_for(&tick, &needs, &at_home),
                today,
            )?;
            store.remove_tick(tick.week, &tick.key)?;
        }
    }
    forget_stocked(store)
}

/// The dinners that what was ticked is for: as many as it was ticked for, or
/// more when others share it now.
fn bought_for(tick: &Tick, needs: &BTreeMap<String, Vec<Need>>, at_home: &Stock) -> BoughtFor {
    let food = Food::from_key(&tick.key);
    let planned = needs
        .get(&tick.key)
        .into_iter()
        .flatten()
        .filter(|need| need.date >= tick.since && !at_home.covers(&food, need.date));
    BoughtFor {
        since: tick.since,
        dinners: count_dinners(planned)
            .max(tick.dinners.unwrap_or_default())
            .max(1),
        until: last_dinner(tick, needs),
    }
}

/// The last dinner that what was ticked is for. One that was called off since
/// counts too: the food for it is at home.
fn last_dinner(tick: &Tick, needs: &BTreeMap<String, Vec<Need>>) -> Date {
    let planned = needs
        .get(&tick.key)
        .and_then(|needs| needs.last())
        .map(|need| need.date)
        .filter(|date| *date >= tick.since);
    // Sunday when nothing is known: some dinner of the week it was.
    planned
        .max(tick.last_dinner)
        .unwrap_or_else(|| tick.week.saturating_add(6.days()))
}

/// Drops the ticks of food that is at home now for all the dinners it was
/// ticked for. Otherwise the food would look bought again once it is used up.
pub fn forget_stocked(store: &Store) -> Result<(), AppError> {
    let stock = Stock::of(store)?;
    for tick in store.ticks()? {
        if let Some(until) = stock.lasts_until(&Food::from_key(&tick.key))
            && until >= last_dinner(&tick, &needs(store, tick.week)?)
        {
            store.remove_tick(tick.week, &tick.key)?;
        }
    }
    Ok(())
}

/// Everything the dinners of the week need, past ones too, by ingredient and
/// from the first dinner to the last.
fn needs(store: &Store, monday: Date) -> Result<BTreeMap<String, Vec<Need>>, AppError> {
    let settings = store.settings()?;
    let mut needs: BTreeMap<String, Vec<Need>> = BTreeMap::new();
    for (day, id) in dinners(store, monday)? {
        let meal = store.meal(id)?.data;
        let factor = f64::from(settings.portions(day.who)) / f64::from(meal.servings);
        let ingredients = parse_lines(&meal.ingredients);
        for ingredient in ingredients.into_iter().filter(Ingredient::is_needed) {
            needs.entry(ingredient.key()).or_default().push(Need {
                date: day.date,
                meal: meal.name.clone(),
                ingredient: ingredient.scaled(factor),
            });
        }
    }
    Ok(needs)
}

/// Days of the week with their meals, oldest first.
fn dinners(store: &Store, monday: Date) -> Result<Vec<(PlanDay, i64)>, AppError> {
    let end = monday.saturating_add(7.days());
    Ok(store
        .plan()?
        .into_iter()
        .filter(|day| day.date >= monday && day.date < end)
        .filter_map(|day| Some((day, day.meal_id?)))
        .collect())
}

fn without_ingredients(
    store: &Store,
    monday: Date,
    today: Date,
) -> Result<Vec<MealName>, AppError> {
    let mut found = Vec::new();
    for (day, id) in dinners(store, monday)? {
        let meal = store.meal(id)?.data;
        let named = MealName {
            id,
            name: meal.name,
        };
        if day.date >= today && parse_lines(&meal.ingredients).is_empty() && !found.contains(&named)
        {
            found.push(named);
        }
    }
    Ok(found)
}

fn sum<'a>(needs: impl Iterator<Item = &'a Need>) -> BTreeMap<Unit, f64> {
    let mut amounts = BTreeMap::new();
    for Quantity { amount, unit } in needs.filter_map(|need| need.ingredient.quantity) {
        *amounts.entry(unit).or_default() += amount;
    }
    amounts
}

/// Spoons are not worth a number, but next to one they must not get lost: the
/// packet has to have a bit more in it.
fn in_words(amounts: &BTreeMap<Unit, f64>) -> Option<String> {
    let mut parts: Vec<String> = amounts
        .iter()
        .filter_map(|(&unit, &amount)| Quantity { amount, unit }.to_buy())
        .collect();
    if !parts.is_empty() && parts.len() < amounts.len() {
        parts.push("trochu".to_owned());
    }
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
    use crate::store::{MealData, PantryItem, PlanDay, Who};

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

        /// Plans a meal for four people, in place of another one when there is
        /// one that day; its name ends with "jinak" then.
        fn plan(&self, offset: i32, ingredients: &str) {
            let meals = self.store.meals().expect("meals");
            let mut name = format!("Jídlo {offset}");
            let id = loop {
                match meals.iter().find(|meal| meal.data.name == name) {
                    None => break None,
                    Some(meal) if meal.data.ingredients == ingredients => break Some(meal.id),
                    Some(_) => name.push_str(" jinak"),
                }
            };
            let id = id.unwrap_or_else(|| {
                let meal = MealData {
                    name,
                    servings: 4,
                    minutes: None,
                    kids_eat: true,
                    ingredients: ingredients.to_owned(),
                    steps: String::new(),
                };
                self.store.add_meal(&meal).expect("added")
            });
            let plan = self.store.plan().expect("a plan");
            let planned = plan.iter().find(|day| day.date == self.day(offset));
            let day = PlanDay {
                date: self.day(offset),
                who: Who::Family,
                meal_id: Some(id),
                revision: planned.map_or(0, |day| day.revision),
            };
            self.store.set_day(&day).expect("planned");
        }

        /// (name, quantity, bought) as seen on a day of the week.
        fn list(&self, today: i32) -> Vec<(String, String, bool)> {
            list(&self.store, self.monday, self.day(today))
                .expect("a list")
                .items
                .into_iter()
                .map(|item| (item.name, item.quantity.unwrap_or_default(), item.bought))
                .collect()
        }

        /// (quantity, bought) of what is not at home.
        fn to_buy(&self, today: i32) -> Vec<(String, bool)> {
            list(&self.store, self.monday, self.day(today))
                .expect("a list")
                .items
                .into_iter()
                .filter(|item| !item.at_home)
                .map(|item| (item.quantity.unwrap_or_default(), item.bought))
                .collect()
        }

        fn stock(&self, today: i32, keys: &[&str]) {
            let keys = keys.iter().map(|key| (*key).to_owned()).collect();
            stock_bought(&self.store, self.monday, self.day(today), &keys).expect("moved");
        }

        fn tick(&self, today: i32, key: &str) {
            let today = self.day(today);
            let items = list(&self.store, self.monday, today).expect("a list").items;
            let item = items
                .iter()
                .find(|item| item.key == key && !item.at_home)
                .expect("listed");
            tick(&self.store, self.monday, today, key, &item.need).expect("ticked");
        }
    }

    fn until(item: &PantryItem) -> Date {
        item.bought_for.expect("a date").until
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
    fn food_at_home_lasts_for_the_dinners_it_was_bought_for() {
        let week = Week::new();
        week.plan(1, "1 brokolice");
        week.plan(3, "2 brokolice");
        week.tick(0, "brokolic");
        week.stock(0, &["brokolic"]);
        let pantry = week.store.pantry().expect("a pantry");
        assert_eq!(until(&pantry[0]), week.day(3));
        assert_eq!(week.to_buy(0), []);

        // One more dinner: only that one needs more, and the tick is for it.
        week.plan(5, "1 brokolice");
        assert_eq!(week.to_buy(0), [("1×".to_owned(), false)]);
        week.tick(0, "brokolic");
        // It stays as the days pass and the food at home is eaten.
        for today in 0..6 {
            assert_eq!(week.to_buy(today), [("1×".to_owned(), true)], "{today}");
        }
        // A dinner before it that the food at home does not last for either.
        week.plan(4, "1 brokolice");
        assert_eq!(week.to_buy(0), [("2×".to_owned(), false)]);
        week.tick(2, "brokolic");
        week.stock(2, &["brokolic"]);
        let pantry = week.store.pantry().expect("a pantry");
        assert_eq!((pantry.len(), until(&pantry[0])), (1, week.day(5)));
    }

    #[test]
    fn a_tick_does_not_hide_what_went_bad_at_home() {
        let week = Week::new();
        week.plan(1, "1 brokolice");
        week.tick(0, "brokolic");
        week.stock(0, &["brokolic"]);
        week.plan(3, "1 brokolice");
        week.tick(0, "brokolic");
        assert_eq!(week.to_buy(0), [("1×".to_owned(), true)]);
        let food = &week.store.pantry().expect("a pantry")[0];
        week.store
            .remove_from_pantry(food.id, food.revision)
            .expect("removed");
        // One was ticked, two are needed. Once Tuesday is over, one is enough.
        assert_eq!(week.to_buy(0), [("2×".to_owned(), false)]);
        assert_eq!(week.to_buy(2), [("1×".to_owned(), true)]);
    }

    #[test]
    fn food_for_a_dinner_called_off_keeps_the_day_of_that_dinner() {
        let week = Week::new();
        week.plan(4, "1 brokolice");
        week.tick(0, "brokolic");
        let day = week.store.plan().expect("a plan")[0];
        let nobody = PlanDay {
            who: Who::Nobody,
            meal_id: None,
            ..day
        };
        week.store.set_day(&nobody).expect("called off");
        week.stock(1, &["brokolic"]);
        let pantry = week.store.pantry().expect("a pantry");
        assert_eq!(until(&pantry[0]), week.day(4));
    }

    #[test]
    fn forms_of_one_food_are_one_item_under_its_best_name() {
        let week = Week::new();
        week.plan(0, "300 g mletého masa\n5 vajec\n1 rajče\nčerstvá bazalka");
        week.plan(1, "200 g mleté maso\n1 vejce\n2 rajčata\nbazalka");
        week.plan(2, "600 ml voda, horká\nperlivá voda 1 l");
        let list: Vec<_> = week
            .list(0)
            .into_iter()
            .map(|item| (item.0, item.1))
            .collect();
        let expected = [
            ("bazalka", ""),
            ("mleté maso", "500 g"),
            ("perlivá voda", "1 l"),
            ("rajčata", "3×"),
            ("vejce", "6×"),
        ];
        assert_eq!(list, expected.map(|(n, q)| (n.to_owned(), q.to_owned())));
    }

    #[test]
    fn meals_without_ingredients_are_named_once_and_only_ahead() {
        let week = Week::new();
        week.plan(0, "");
        week.plan(2, " \n");
        week.plan(3, "voda");
        let missing = |today| {
            list(&week.store, week.monday, week.day(today))
                .expect("a list")
                .without_ingredients
                .into_iter()
                .map(|meal| meal.name)
                .collect::<Vec<_>>()
        };
        assert_eq!(missing(0), ["Jídlo 0", "Jídlo 2"]);
        assert_eq!(missing(1), ["Jídlo 2"]);
        assert!(week.list(0).is_empty());
    }

    #[test]
    fn spoons_next_to_a_number_leave_a_hint() {
        let week = Week::new();
        week.plan(0, "200 g máslo\n2 lžíce olej\nsůl\n5 g sůl");
        week.plan(1, "2 lžíce másla\n1 lžička olej");
        let shown = |name: &str, quantity: &str| (name.to_owned(), quantity.to_owned(), false);
        assert_eq!(
            week.list(0),
            [
                shown("máslo", "200 g + trochu"),
                shown("olej", ""),
                shown("sůl", "5 g")
            ]
        );
    }

    #[test]
    fn a_line_with_two_foods_is_at_home_when_both_are() {
        let week = Week::new();
        week.plan(0, "sůl a pepř");
        week.store.add_to_pantry("sůl", false).expect("added");
        assert_eq!(week.to_buy(0).len(), 1);
        week.store
            .add_to_pantry("mletý pepř", false)
            .expect("added");
        assert_eq!(week.to_buy(0), []);
    }

    /// Days of the dinners that ask to buy broccoli.
    fn missing(week: &Week, today: i32) -> Vec<String> {
        let mut found = Vec::new();
        for monday in [week.monday, week.day(7), week.day(14)] {
            let items = list(&week.store, monday, week.day(today))
                .expect("a list")
                .items;
            let to_buy = items.into_iter().filter(|item| !item.at_home);
            found.extend(to_buy.flat_map(|item| item.meals));
        }
        for name in &mut found {
            *name = name.trim_end_matches(" jinak").to_owned();
        }
        found
    }

    #[test]
    fn dinners_that_change_their_days_take_their_food_along() {
        let with_broccoli = |week: &Week, offset| week.plan(offset, "1 brokolice");
        let without = |week: &Week, offset| week.plan(offset, "");
        for broccoli_first in [true, false] {
            // Bought for Monday, which changes places with Friday.
            let week = Week::new();
            with_broccoli(&week, 0);
            week.tick(0, "brokolic");
            week.stock(0, &["brokolic"]);
            if broccoli_first {
                with_broccoli(&week, 4);
                without(&week, 0);
            } else {
                without(&week, 0);
                with_broccoli(&week, 4);
            }
            for today in 0..5 {
                assert!(missing(&week, today).is_empty(), "{today}");
            }
            // Friday uses it up, so another one needs more.
            with_broccoli(&week, 5);
            assert_eq!(missing(&week, 0), ["Jídlo 5"]);
        }

        // Bought for Friday and eaten on Monday instead.
        let week = Week::new();
        with_broccoli(&week, 4);
        week.tick(0, "brokolic");
        week.stock(0, &["brokolic"]);
        without(&week, 4);
        with_broccoli(&week, 0);
        assert!(missing(&week, 0).is_empty());
        with_broccoli(&week, 3);
        assert_eq!(missing(&week, 1), ["Jídlo 3"]);

        // Called off, and cooked in the next week, but not a month later.
        for (offset, is_missing) in [(9, false), (14, false), (15, true)] {
            let week = Week::new();
            with_broccoli(&week, 0);
            week.tick(0, "brokolic");
            week.stock(0, &["brokolic"]);
            without(&week, 0);
            with_broccoli(&week, offset);
            assert_eq!(!missing(&week, 1).is_empty(), is_missing, "{offset}");
        }
    }

    #[test]
    fn a_dinner_moved_before_the_food_was_takes_it_too() {
        // Ticked for Friday, then the dinner moves to Wednesday, then the food
        // is put away. It is put away once.
        let week = Week::new();
        week.plan(4, "1 brokolice");
        week.tick(0, "brokolic");
        week.plan(4, "");
        week.plan(2, "1 brokolice");
        week.stock(0, &["brokolic"]);
        assert_eq!(week.to_buy(0), []);
        assert!(week.store.ticks().expect("ticks").is_empty());
        week.plan(3, "1 brokolice");
        assert_eq!(missing(&week, 0), ["Jídlo 3"]);
    }

    /// Random changes of the plan and random shopping over eight weeks, next to
    /// a kitchen that just counts what lies in it.
    #[test]
    fn the_list_knows_what_lies_in_the_kitchen() {
        const DAYS: i32 = 56;
        let mut shopped = 0;
        for seed in 1..=20_u64 {
            // xorshift
            let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
            let mut random = |below: i32| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                i32::try_from(state % u64::from(below.unsigned_abs())).expect("small")
            };
            let week = Week::new();
            let mut needs = vec![false; 90];
            // Portions of broccoli in the kitchen and the last day they keep.
            let (mut portions, mut keeps) = (0, -1);
            let plan = |needs: &mut Vec<bool>, offset: i32, broccoli: bool| {
                needs[usize::try_from(offset).expect("a day")] = broccoli;
                week.plan(offset, if broccoli { "1 brokolice" } else { "1 mrkev" });
            };
            for today in 0..DAYS {
                for _ in 0..random(3) {
                    let (one, other) = (today + random(14), today + random(14));
                    let at = |needs: &[bool], day: i32| needs[usize::try_from(day).expect("a day")];
                    match random(3) {
                        // Two dinners change places, one edit after the other.
                        0 => {
                            let (first, second) = (at(&needs, one), at(&needs, other));
                            plan(&mut needs, one, second);
                            plan(&mut needs, other, first);
                        }
                        1 => plan(&mut needs, one, false),
                        _ => plan(&mut needs, one, true),
                    }
                }
                if today > keeps {
                    portions = 0;
                }
                let monday = week.day(today - today % 7);
                for start in [monday, monday + 7.days(), monday + 14.days()] {
                    // The first dinners get what there is.
                    let mut left = portions;
                    let mut expected = Vec::new();
                    for offset in today..90 {
                        if !needs[usize::try_from(offset).expect("a day")] {
                            continue;
                        }
                        if left > 0 && offset <= keeps {
                            left -= 1;
                        } else if week.day(offset) >= start && week.day(offset) < start + 7.days() {
                            expected.push(offset);
                        }
                    }
                    let items = list(&week.store, start, week.day(today))
                        .expect("a list")
                        .items;
                    let to_buy = items
                        .into_iter()
                        .find(|item| item.key == "brokolic" && !item.at_home);
                    let listed: Vec<String> = to_buy
                        .into_iter()
                        .flat_map(|item| item.meals)
                        .map(|name| name.trim_end_matches(" jinak").to_owned())
                        .collect();
                    let expected_names: Vec<String> =
                        expected.iter().map(|day| format!("Jídlo {day}")).collect();
                    assert_eq!(listed, expected_names, "seed {seed}, day {today}");

                    if let Some(last) = expected.last()
                        && random(4) == 0
                    {
                        let keys = HashSet::from(["brokolic".to_owned()]);
                        let need = Amounts::from([("ks".to_owned(), 90.0)]);
                        tick(&week.store, start, week.day(today), "brokolic", &need)
                            .expect("ticked");
                        stock_bought(&week.store, start, week.day(today), &keys).expect("moved");
                        keeps = (*last + 14).max(if portions > 0 { keeps } else { -1 });
                        portions += expected.len();
                        shopped += 1;
                        // The other lists are looked at on another day.
                        break;
                    }
                }
                if needs[usize::try_from(today).expect("a day")] {
                    portions = portions.saturating_sub(1);
                }
            }
        }
        assert!(shopped > 150, "{shopped}");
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
