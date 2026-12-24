//! The shopping list of a week: ingredients of the planned meals, added up,
//! and what of it was already bought.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use jiff::ToSpan;
use jiff::civil::Date;
use serde::Serialize;

use crate::dates::monday_of;
use crate::error::AppError;
use crate::food::{Food, best_name};
use crate::ingredient::{Ingredient, Quantity, Unit, parse_lines};
use crate::stock::{self, Stock};
use crate::store::{Amounts, PANTRY_NAME_CHARS, PlanDay, Store, Tick};
use crate::text::{fold, whole_words};

#[derive(Debug, Serialize)]
pub struct List {
    /// The same food is there twice when the one at home lasts only for some
    /// of the dinners: once to buy and once at home.
    pub items: Vec<Item>,
    /// Meals planned from today on that have no ingredients written down.
    pub without_ingredients: Vec<MealName>,
    /// Names of what is to be bought though most kitchens have it all the time.
    /// Empty once somebody said what they have.
    pub staples: Vec<String>,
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
    /// The same as the recipes add up to; to be sent back with a tick.
    pub need: Amounts,
    /// Empty for something bought that no dinner ahead needs any more.
    pub meals: Vec<String>,
    pub at_home: bool,
    pub bought: bool,
    /// `need` rounded as in `quantity`: what somebody who ticks it has bought.
    #[serde(skip)]
    buyable: Amounts,
    /// The last of the dinners `need` is for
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
        // Food at home does for the dinners up to some day. The others need more,
        // and so do those that count on what is ticked.
        let is_covered = |need: &Need| is_at_home(&stock, key, need);
        let (at_home, to_buy): (Vec<&Need>, Vec<&Need>) = needs
            .iter()
            .filter(|need| need.date >= today)
            .partition(|need| is_covered(need));
        if let Some(last) = to_buy.last() {
            // Compared from the day of the tick: dinners eaten since then used
            // their part of what was bought.
            let bought = ticks.remove(key).is_some_and(|tick| {
                let since = needs
                    .iter()
                    .filter(|need| need.date >= tick.since && !is_covered(need));
                covers(&tick.amounts, &by_code(&sum(since)))
            });
            items.push(Item {
                bought,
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
    let staples = if store.are_staples_known()? {
        Vec::new()
    } else {
        items
            .iter()
            .filter(|item| !item.at_home && !item.bought)
            .filter(|item| Food::from_key(&item.key).is_staple())
            .map(|item| item.name.clone())
            .collect()
    };
    Ok(List {
        staples,
        items,
        without_ingredients: without_ingredients(store, monday, today)?,
    })
}

/// Monday of the nearest week with something left to buy, or of this one when
/// there is none.
pub fn nearest_week(store: &Store, today: Date) -> Result<Date, AppError> {
    let planned = store.plan()?.into_iter();
    let planned = planned.filter(|day| day.date >= today && day.meal_id.is_some());
    let weeks: BTreeSet<Date> = planned.map(|day| monday_of(day.date)).collect();
    for monday in weeks {
        let items = list(store, monday, today)?.items;
        if items.iter().any(|item| !item.at_home && !item.bought) {
            return Ok(monday);
        }
    }
    Ok(monday_of(today))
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
        buyable: by_code(&buyable(&amounts)),
        meals,
        at_home: false,
        bought: false,
        last_dinner: Date::MIN,
        dinners: 0,
    }
}

fn is_at_home(stock: &Stock, key: &str, need: &Need) -> bool {
    !stock.is_from_shopping(key, need.date) && stock.covers(&Food::from_key(key), need.date)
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
        Some(item) if covers(seen, &item.need) => {
            settle(store, today)?;
            store.set_tick(&Tick {
                week: monday,
                key: item.key,
                name: item.name,
                amounts: item.buyable,
                since: today,
                last_dinner: Some(item.last_dinner),
                dinners: Some(item.dinners),
            })
        }
        _ => Err(list_changed()),
    }
}

pub fn untick(store: &Store, monday: Date, today: Date, key: &str) -> Result<(), AppError> {
    settle(store, today)?;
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
    let stock = settle(store, today)?;
    let needs = needs(store, monday)?;
    for tick in store.ticks()? {
        if tick.week != monday || !keys.contains(&tick.key) {
            continue;
        }
        let name = whole_words(&tick.name, PANTRY_NAME_CHARS);
        let Some(food) = Food::named(&tick.name).filter(|_| !name.is_empty()) else {
            continue;
        };
        // For as many dinners as it was ticked for, or more when others share
        // it now.
        let planned: Vec<&Need> = needs
            .get(&tick.key)
            .into_iter()
            .flatten()
            .filter(|need| need.date >= today && !is_at_home(&stock, &tick.key, need))
            .collect();
        let dinners = count_dinners(planned.iter().copied()).max(tick.dinners.unwrap_or_default());
        // One that was called off since counts too: the food for it is at home.
        // Sunday when nothing is known: some dinner of the week it was.
        let until = planned
            .last()
            .map(|need| need.date)
            .max(tick.last_dinner)
            .unwrap_or_else(|| tick.week.saturating_add(6.days()));
        stock::buy(store, &name, &food, dinners, until, today)?;
        store.remove_tick(tick.week, &tick.key)?;
    }
    forget_stocked(store)
}

/// Writes down what is left today of all that was bought, before any of it
/// changes: what was eaten stays eaten then, and from what it was. Returns the
/// stock as it was.
fn settle(store: &Store, today: Date) -> Result<Stock, AppError> {
    let stock = Stock::of(store)?;
    stock.settle(store, today)?;
    for mut tick in store.ticks()? {
        let needs = needs(store, tick.week)?;
        let taken =
            |need: &&Need| need.date >= tick.since && stock.is_from_shopping(&tick.key, need.date);
        let taken: Vec<&Need> = needs
            .get(&tick.key)
            .into_iter()
            .flatten()
            .filter(taken)
            .collect();
        let (eaten, ahead): (Vec<&Need>, Vec<&Need>) =
            taken.iter().partition(|need| need.date < today);
        tick.dinners = Some(match tick.dinners {
            Some(dinners) => dinners.saturating_sub(count_dinners(eaten.iter().copied())),
            // Not known; when no dinner needs it any more, one was called off.
            None if taken.is_empty() => 1,
            None => count_dinners(ahead.into_iter()),
        });
        for (unit, amount) in by_code(&sum(eaten.into_iter())) {
            if let Some(bought) = tick.amounts.get_mut(&unit) {
                *bought = (*bought - amount).max(0.0);
            }
        }
        tick.since = today;
        store.set_tick(&tick)?;
    }
    Ok(stock)
}

/// Drops the ticks of food that is at home now until somebody removes it.
pub fn forget_stocked(store: &Store) -> Result<(), AppError> {
    let stock = Stock::of(store)?;
    for tick in store.ticks()? {
        if stock.lasts_until(&Food::from_key(&tick.key)) == Some(Date::MAX) {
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
        let portions = settings.portions(day.who);
        let ingredients = parse_lines(&meal.ingredients);
        for ingredient in ingredients.into_iter().filter(Ingredient::is_needed) {
            needs.entry(ingredient.key()).or_default().push(Need {
                date: day.date,
                meal: meal.name.clone(),
                ingredient: ingredient.for_portions(portions, meal.servings),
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

fn buyable(amounts: &BTreeMap<Unit, f64>) -> BTreeMap<Unit, f64> {
    amounts
        .iter()
        .map(|(&unit, &amount)| (unit, Quantity { amount, unit }.buyable().amount))
        .collect()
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
    use crate::food::key_of;
    use crate::recipe::recipe;
    use crate::store::{MealData, PantryItem, PlanDay, Settings, Who};

    /// A week from Monday 21 December 2026.
    struct Week {
        store: Store,
        monday: Date,
    }

    impl Week {
        /// Four people who eat a whole portion each.
        fn new() -> Self {
            Self::of(2, 2, true)
        }

        fn of(adults: u32, children: u32, child_eats_whole: bool) -> Self {
            let store = Store::in_memory().expect("in-memory database");
            let home = Settings {
                adults,
                children,
                child_eats_whole,
            };
            store.set_settings(&home).expect("set");
            Self {
                store,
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
    fn what_was_bought_is_as_much_as_the_list_said() {
        let week = Week::new();
        week.plan(0, "1 cibule\n1 lžíce olej");
        week.plan(1, "1/2 cibule");
        week.tick(0, "cibul");
        week.tick(0, "olej");
        let list = |onions: &str, bought| {
            let oil = ("olej".to_owned(), String::new(), true);
            vec![("cibule".to_owned(), onions.to_owned(), bought), oil]
        };
        assert_eq!(week.list(0), list("2×", true));
        // One and a half were needed, two were bought.
        week.plan(1, "1 cibule");
        assert_eq!(week.list(0), list("2×", true));
        week.plan(1, "1 1/2 cibule");
        assert_eq!(week.list(0), list("3×", false));
    }

    /// Amounts as the recipes of all dinners of the week show them, one line each.
    fn cooked(week: &Week) -> Vec<Quantity> {
        let settings = week.store.settings().expect("settings");
        let dinners = dinners(&week.store, week.monday).expect("dinners");
        let shown = dinners.into_iter().flat_map(|(day, id)| {
            let meal = week.store.meal(id).expect("a meal");
            let portions = Some(settings.portions(day.who));
            let stock = Stock::of(&week.store).expect("a stock");
            recipe(meal, portions, Vec::new(), &stock, day.date).scaled
        });
        shown
            .map(|line| amount_of(&line.quantity.expect("an amount")))
            .collect()
    }

    /// Reads an amount as a page shows it.
    fn amount_of(shown: &str) -> Quantity {
        let mut line = format!("{shown} jídlo").replace('×', " ks");
        for (sign, decimals) in [('¼', ",25"), ('½', ",5"), ('¾', ",75")] {
            line = line.replace(sign, decimals);
        }
        if line.starts_with(',') {
            line.insert(0, '0');
        }
        let parsed = parse_lines(&line).remove(0);
        parsed.quantity.expect("an amount")
    }

    #[test]
    fn the_list_says_as_much_as_the_recipe_for_three() {
        for (line, in_recipe, to_buy) in [
            ("1,5 kg maso", "1,15 kg", "1,15 kg"),
            ("250 g mouka", "190 g", "190 g"),
            ("5 g droždí", "4 g", "4 g"),
            ("150 ml smetana", "110 ml", "110 ml"),
            ("1,5 l mléko", "1,15 l", "1,15 l"),
            ("2 cibule", "1½×", "2×"),
            ("3 cibule", "2×", "2×"),
        ] {
            let week = Week::of(2, 1, true);
            week.plan(0, line);
            assert_eq!(cooked(&week), [amount_of(in_recipe)], "{line}");
            assert_eq!(week.to_buy(0), [(to_buy.to_owned(), false)], "{line}");
        }
    }

    #[test]
    fn eggs_for_two_dinners_are_enough_for_both_recipes() {
        let key = key_of("vejce");
        let week = Week::of(2, 1, true);
        week.plan(0, "2 vejce");
        week.plan(1, "2 vejce");
        assert_eq!(cooked(&week), [amount_of("2×"), amount_of("2×")]);
        assert_eq!(week.to_buy(0), [("4×".to_owned(), false)]);
        // Ticked, there are two left for Tuesday when Monday is over.
        week.tick(0, &key);
        assert_eq!(week.to_buy(0), [("4×".to_owned(), true)]);
        assert_eq!(week.to_buy(1), [("2×".to_owned(), true)]);
        week.tick(1, &key);
        assert_eq!(week.to_buy(1), [("2×".to_owned(), true)]);
        week.stock(1, &[&key]);
        assert_eq!(week.to_buy(1), []);
    }

    #[test]
    fn the_list_is_never_less_than_the_recipes_together() {
        const AMOUNTS: [&str; 16] = [
            "0,5", "1", "2", "3", "4,5", "5", "7", "10", "15", "51", "99", "125", "333", "750",
            "1005", "1500",
        ];
        const FOODS: [&str; 7] = [
            "g mouka",
            "ml mléko",
            "ks vejce",
            "ks cibule",
            "stroužku česnek",
            "lžíce olej",
            "špetky sůl",
        ];
        for (adults, children, child_eats_whole) in [
            (1, 0, true),
            (2, 0, true),
            (2, 1, false),
            (2, 1, true),
            (2, 2, false),
            (2, 2, true),
            (2, 3, true),
            (3, 4, true),
        ] {
            for (food, at) in FOODS
                .iter()
                .flat_map(|food| (0..AMOUNTS.len()).map(move |at| (food, at)))
            {
                let other = AMOUNTS[(at + 5) % AMOUNTS.len()];
                // Alone, twice, and with another amount.
                for amounts in [&[AMOUNTS[at]][..], &[AMOUNTS[at]; 2], &[AMOUNTS[at], other]] {
                    let week = Week::of(adults, children, child_eats_whole);
                    for (day, amount) in (0..).zip(amounts) {
                        week.plan(day, &format!("{amount} {food}"));
                    }
                    let case = format!("{amounts:?} {food} for {adults} + {children}");
                    let mut items = list(&week.store, week.monday, week.day(0))
                        .expect("a list")
                        .items;
                    assert_eq!(items.len(), 1, "{case}");
                    let item = items.remove(0);
                    let cooked = cooked(&week);
                    assert_eq!(cooked.len(), amounts.len(), "{case}");
                    let code = cooked[0].unit.code();
                    let sum: f64 = cooked.iter().map(|quantity| quantity.amount).sum();
                    let sum = Amounts::from([(code.to_owned(), sum)]);
                    // Both what a tick stores and what the page says; spoons
                    // have no number there.
                    assert!(
                        covers(&item.buyable, &sum),
                        "{case}: {:?}, {sum:?}",
                        item.buyable
                    );
                    if let Some(shown) = item.quantity {
                        let Quantity { amount, unit } = amount_of(&shown);
                        let listed = Amounts::from([(unit.code().to_owned(), amount)]);
                        assert!(covers(&listed, &sum), "{case}: {shown}, {sum:?}");
                    }
                }
            }
        }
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
        // One was ticked, two are needed. Tuesday eats that one.
        assert_eq!(week.to_buy(0), [("2×".to_owned(), false)]);
        assert_eq!(week.to_buy(2), [("1×".to_owned(), false)]);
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

    /// What the page of a week says on a day about broccoli: the dinners that
    /// need more of it, and is that bought?
    fn asked(week: &Week, monday: i32, today: i32) -> (Vec<i32>, bool) {
        let items = list(&week.store, week.day(monday), week.day(today)).expect("a list");
        let item = items
            .items
            .into_iter()
            .find(|item| item.key == "brokolic" && !item.at_home);
        let days = item.as_ref().map_or(Vec::new(), |item| {
            let number = |name: &String| name.split(' ').nth(1).expect("a day").parse();
            item.meals
                .iter()
                .map(|name| number(name).expect("a day"))
                .collect()
        });
        (days, item.is_some_and(|item| item.bought))
    }

    #[test]
    fn food_ticked_for_one_week_leaves_that_of_another_alone() {
        let keys = HashSet::from(["brokolic".to_owned()]);
        let tick_week = |week: &Week, monday: i32, today: i32| {
            let need = Amounts::from([("ks".to_owned(), 9.0)]);
            let (monday, today) = (week.day(monday), week.day(today));
            tick(&week.store, monday, today, "brokolic", &need).expect("ticked");
        };
        let move_week = |week: &Week, monday: i32, today: i32| {
            stock_bought(&week.store, week.day(monday), week.day(today), &keys).expect("moved");
        };
        // Sunday and the next Wednesday, both bought on Saturday. Only the food
        // for the next week is put away: at once, or when Sunday is over.
        for moved in [5, 7] {
            let week = Week::new();
            week.plan(6, "1 brokolice");
            week.plan(9, "1 brokolice");
            tick_week(&week, 0, 5);
            tick_week(&week, 7, 5);
            move_week(&week, 7, moved);
            if moved == 5 {
                assert_eq!(asked(&week, 0, 5), (vec![6], true));
            }
            assert_eq!(asked(&week, 7, moved), (vec![], false), "{moved}");
            let foods = stock::foods(&week.store, week.day(moved)).expect("foods");
            assert_eq!(foods[0].until, Some(week.day(9)));
            // What was forgotten is put away later and changes nothing.
            move_week(&week, 0, 7);
            assert_eq!(asked(&week, 7, 7), (vec![], false));
            week.plan(10, "1 brokolice");
            assert_eq!(asked(&week, 7, 7), (vec![10], false));
        }

        // Bought for Monday, eaten and never put away. On Friday there are two
        // more dinners this week and one in the next, bought for that one.
        let week = Week::new();
        week.plan(0, "1 brokolice");
        tick_week(&week, 0, 0);
        for offset in [5, 6, 9] {
            week.plan(offset, "1 brokolice");
        }
        tick_week(&week, 7, 4);
        move_week(&week, 7, 4);
        assert_eq!(asked(&week, 0, 4), (vec![6], false));
        assert_eq!(asked(&week, 7, 4), (vec![9], false));
    }

    /// xorshift
    struct Random(u64);

    impl Random {
        fn below(&mut self, limit: i32) -> i32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            i32::try_from((self.0 >> 11) % u64::from(limit.unsigned_abs())).expect("small")
        }
    }

    /// A household that changes its plan, shops for several weeks and puts the
    /// food away when it likes, next to a count of what really lies there.
    struct Household {
        week: Week,
        random: Random,
        today: i32,
        /// Does the dinner of the day need broccoli?
        needs: Vec<bool>,
        portions: usize,
    }

    impl Household {
        const DAYS: i32 = 42;

        fn new(seed: u64) -> Self {
            Self {
                week: Week::new(),
                random: Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1),
                today: 0,
                needs: vec![false; 100],
                portions: 0,
            }
        }

        fn needs(&self, offset: i32) -> bool {
            self.needs[usize::try_from(offset).expect("a day")]
        }

        fn plan(&mut self, offset: i32, broccoli: bool) {
            self.needs[usize::try_from(offset).expect("a day")] = broccoli;
            let ingredients = if broccoli { "1 brokolice" } else { "1 mrkev" };
            self.week.plan(offset, ingredients);
        }

        /// The Monday of this week or one of those around it.
        fn monday(&self, weeks: i32) -> i32 {
            self.today - self.today % 7 + 7 * weeks
        }

        fn stock(&self) -> Stock {
            Stock::of(&self.week.store).expect("a stock")
        }

        /// How much of what was ticked for a week no dinner took so far, and
        /// how much of that no dinner is going to take.
        fn unspent(&self, tick: &Tick) -> (usize, usize) {
            let stock = self.stock();
            let taken = |range: std::ops::Range<i32>| {
                range
                    .map(|offset| self.week.day(offset))
                    .filter(|day| *day >= tick.since && *day < tick.week + 7.days())
                    .filter(|day| *day >= tick.week && stock.is_from_shopping("brokolic", *day))
                    .count()
            };
            let left = tick.dinners.expect("known") as usize - taken(0..self.today);
            (left, left - taken(self.today..100))
        }

        fn ticks(&self) -> Vec<Tick> {
            self.week.store.ticks().expect("ticks")
        }

        /// Buys what the list asks for.
        fn shop(&mut self, monday: i32) {
            let (dinners, bought) = asked(&self.week, monday, self.today);
            if dinners.is_empty() || bought {
                return;
            }
            let start = self.week.day(monday);
            let here = self.ticks().into_iter().find(|tick| tick.week == start);
            let here = here.map_or(0, |tick| self.unspent(&tick).0);
            let need = Amounts::from([("ks".to_owned(), 90.0)]);
            tick(
                &self.week.store,
                start,
                self.week.day(self.today),
                "brokolic",
                &need,
            )
            .expect("ticked");
            self.portions += dinners.len() - here;
        }

        fn put_away(&mut self, monday: i32) {
            if asked(&self.week, monday, self.today).1 {
                let keys = HashSet::from(["brokolic".to_owned()]);
                let (start, today) = (self.week.day(monday), self.week.day(self.today));
                stock_bought(&self.week.store, start, today, &keys).expect("moved");
            }
        }

        /// It was not bought after all.
        fn untick(&mut self, monday: i32) {
            let start = self.week.day(monday);
            if let Some(tick) = self.ticks().into_iter().find(|tick| tick.week == start) {
                self.portions -= self.unspent(&tick).0;
                untick(
                    &self.week.store,
                    start,
                    self.week.day(self.today),
                    "brokolic",
                )
                .expect("unticked");
            }
        }

        /// What waited for a dinner too long is thrown away.
        fn throw_away(&mut self) {
            let today = self.week.day(self.today);
            let pantry = self.week.store.pantry().expect("a pantry");
            let Some(left) = pantry.first().and_then(|item| item.bought_for) else {
                return;
            };
            if left.dinners > 0 && left.until + 14.days() < today {
                let stock = self.stock();
                let taken = (0..self.today)
                    .map(|offset| self.week.day(offset))
                    .filter(|day| *day >= left.since && *day <= left.until + 14.days())
                    .filter(|day| self.needs(offset_of(&self.week, *day)))
                    .filter(|day| !stock.is_from_shopping("brokolic", *day))
                    .count();
                settle(&self.week.store, today).expect("settled");
                self.portions -= (left.dinners as usize).saturating_sub(taken);
            }
        }

        /// Compares the lists with what lies in the kitchen.
        fn check(&self) -> Result<(), String> {
            let stock = self.stock();
            let mut asking = Vec::new();
            for weeks in 0..4 {
                let monday = self.monday(weeks);
                let (dinners, bought) = asked(&self.week, monday, self.today);
                let from_shopping =
                    |day: &i32| stock.is_from_shopping("brokolic", self.week.day(*day));
                let missing: Vec<i32> = dinners
                    .iter()
                    .copied()
                    .filter(|day| !from_shopping(day))
                    .collect();
                if bought && !missing.is_empty() {
                    return Err(format!("FALSELY BOUGHT {missing:?}"));
                }
                if !bought && missing.is_empty() && !dinners.is_empty() {
                    return Err(format!("BOUGHT AND ASKED {dinners:?}"));
                }
                asking.extend(missing);
            }
            // For no day ahead there is less than the lists count on.
            let mut needed = 0;
            for day in (self.today..self.monday(4)).filter(|day| self.needs(*day)) {
                needed += 1;
                let asked = asking.iter().filter(|asked| **asked <= day).count();
                if asked + self.portions < needed {
                    return Err(format!("MISSING by day {day}: {asked} asked of {needed}"));
                }
            }
            // Nothing is asked for that is there, unless it is too old by then or
            // ticked for a dinner that was called off: that shows as bought.
            let pantry = self.week.store.pantry().expect("a pantry");
            let keeps = pantry.first().and_then(|item| item.bought_for);
            let keeps = keeps.filter(|left| left.dinners > 0);
            let in_time =
                |day: &i32| keeps.is_none_or(|left| self.week.day(*day) <= left.until + 14.days());
            let needed = (self.today..self.monday(4))
                .filter(|day| self.needs(*day) && in_time(day))
                .count();
            let idle: usize = self.ticks().iter().map(|tick| self.unspent(tick).1).sum();
            // Nor does what is ticked for a dinner after that day help before.
            let later = (self.today..self.monday(4))
                .filter(|day| !in_time(day))
                .filter(|day| stock.is_from_shopping("brokolic", self.week.day(*day)))
                .count();
            let idle = idle + later;
            let asked = asking.iter().filter(|day| in_time(day)).count();
            if asked > needed.saturating_sub(self.portions.saturating_sub(idle)) {
                return Err(format!("AGAIN {asked} asked of {needed}, {idle} idle"));
            }
            Ok(())
        }

        fn live(mut self) -> Result<(), String> {
            while self.today < Self::DAYS {
                self.throw_away();
                for _ in 0..self.random.below(5) {
                    let (one, other) = (
                        self.today + self.random.below(18),
                        self.today + self.random.below(18),
                    );
                    match self.random.below(17) {
                        // Two dinners change places, one edit after the other.
                        0..4 => {
                            let (first, second) = (self.needs(one), self.needs(other));
                            self.plan(one, second);
                            self.plan(other, first);
                        }
                        4 | 5 => self.plan(one, false),
                        6..10 => self.plan(one, true),
                        10..14 => {
                            let weeks = self.random.below(3);
                            self.shop(self.monday(weeks));
                        }
                        14 => {
                            let weeks = self.random.below(3);
                            self.untick(self.monday(weeks));
                        }
                        _ => {
                            let weeks = self.random.below(5) - 2;
                            let monday = self.monday(weeks);
                            if monday >= 0 {
                                self.put_away(monday);
                            }
                        }
                    }
                    self.check().map_err(|error| {
                        format!("day {}, {} there: {error}", self.today, self.portions)
                    })?;
                }
                if self.needs(self.today) {
                    self.shop(self.monday(0));
                    if self.portions == 0 {
                        return Err(format!("day {}: NOTHING TO EAT", self.today));
                    }
                    self.portions -= 1;
                }
                self.today += 1;
            }
            Ok(())
        }
    }

    fn offset_of(week: &Week, day: Date) -> i32 {
        week.monday.until(day).expect("a span").get_days()
    }

    fn live(seeds: std::ops::RangeInclusive<u64>) {
        let failed: Vec<String> = seeds
            .filter_map(|seed| {
                let lived = Household::new(seed).live();
                lived.err().map(|error| format!("seed {seed}, {error}"))
            })
            .collect();
        assert!(failed.is_empty(), "{} failed: {failed:#?}", failed.len());
    }

    #[test]
    fn the_list_knows_what_lies_in_the_kitchen() {
        live(1..=12);
    }

    #[test]
    #[ignore = "takes minutes; to be run with --release after a change of these rules"]
    fn the_list_knows_what_lies_in_the_kitchen_of_many() {
        std::thread::scope(|scope| {
            for part in 0..6 {
                scope.spawn(move || live(part * 1000 + 1..=(part + 1) * 1000));
            }
        });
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
