//! What is at home and for which dinners it lasts.
//!
//! Food moved from shopping was bought for a number of dinners. It is gone once
//! so many dinners that need it are over, whichever they are: when dinners
//! change their days or are called off, what was not eaten waits for the next
//! one. What is ticked and not moved yet is at home as well, but only for the
//! dinners of its week. Which dinner takes what is worked out from the plan
//! every time; `settle` writes down what is left when more is moved here.

use std::collections::{BTreeMap, HashMap, HashSet};

use jiff::ToSpan;
use jiff::civil::Date;
use serde::Serialize;

use crate::department::Department;
use crate::error::AppError;
use crate::food::{Food, best_name};
use crate::ingredient::{needed_foods, parse_lines};
use crate::store::{BoughtFor, Known, PANTRY_NAME_CHARS, PantryItem, PlanDay, Store, Tick};
use crate::text::{fold, whole_words};

/// How long food that is most likely gone stays in the list.
const SHOWN_AFTER_DAYS: i64 = 14;
/// How long after the dinner it was bought for food that was not eaten waits
/// for another one. Nothing lasts for ever.
const WAITS_DAYS: i64 = 14;

/// A food at home as the page shows it.
#[derive(Debug, Serialize)]
pub struct StockedFood {
    pub id: i64,
    /// To be sent back with a change of the food.
    pub revision: i64,
    pub name: String,
    /// The dinner that uses up what was moved from shopping. Not there when
    /// such a one is not planned.
    pub until: Option<Date>,
    /// How many dinners from today on it is for.
    pub dinners: usize,
    /// It waits for a dinner that is not planned yet, but not for ever.
    pub waits: bool,
    /// That dinner is over, or the food waited for one too long.
    pub likely_gone: bool,
    pub use_up: bool,
}

/// What is most likely gone is there only when it could have kept: nobody looks
/// for the fish of the last week.
pub fn foods(store: &Store, today: Date) -> Result<Vec<StockedFood>, AppError> {
    let oldest = today.saturating_sub(SHOWN_AFTER_DAYS.days());
    let placements = store.placements()?;
    let keeps =
        |item: &PantryItem| Department::placed(&placements, &item.food.key(), &item.name).keeps();
    let mut stocked = Stock::of(store)?.foods;
    stocked.retain(|stocked| {
        let last_day = stocked.last_day();
        last_day >= today || (last_day >= oldest && keeps(&stocked.item))
    });
    stocked.sort_by_cached_key(|stocked| fold(&stocked.item.name));
    Ok(stocked
        .into_iter()
        .map(|stocked| StockedFood {
            until: stocked.last_use(),
            dinners: stocked.uses.iter().filter(|used| **used >= today).count(),
            waits: stocked.item.bought_for.is_some() && stocked.last_use().is_none(),
            likely_gone: stocked.last_day() < today,
            id: stocked.item.id,
            revision: stocked.item.revision,
            name: stocked.item.name,
            use_up: stocked.item.use_up,
        })
        .collect())
}

/// Forgets what `foods` never shows any more.
pub fn forget_gone(store: &Store, today: Date) -> Result<(), AppError> {
    store.forget_pantry_before(today.saturating_sub((WAITS_DAYS + SHOWN_AFTER_DAYS).days()))
}

/// Writes down foods that are there until somebody removes them.
pub fn add<'a>(
    store: &Store,
    names: impl Iterator<Item = &'a str>,
    today: Date,
) -> Result<(), AppError> {
    let stock = Stock::of(store)?;
    for name in names {
        let food = Food::named(name);
        let same = food.and_then(|food| stock.same(&food)?.dinners_left(today));
        store.add_to_pantry(name, same.is_some_and(|left| left > 0))?;
    }
    Ok(())
}

/// Changes a food as the page showed it. When it is `still_there` though it was
/// most likely gone, it does for one more dinner and waits for that as any other
/// food does: nobody comes back to say that it is gone now.
pub fn change(
    store: &Store,
    id: i64,
    revision: i64,
    use_up: Option<bool>,
    still_there: bool,
    today: Date,
) -> Result<(), AppError> {
    let left = still_there.then_some(BoughtFor {
        since: today,
        dinners: 1,
        until: today,
    });
    store.change_pantry(id, revision, use_up, left)
}

/// Somebody said on the shopping list, by the change `mark`, that they always
/// have the food with this key. Can be taken back by `not_always`.
pub fn always(store: &Store, mark: &str, key: &str, name: &str) -> Result<(), AppError> {
    let food = Food::from_key(key);
    let same = store.pantry()?.into_iter().find(|item| item.food == food);
    let before = same.map_or(Known::Nothing, |item| {
        item.bought_for.map_or(Known::Always, Known::For)
    });
    // Without the note that somebody wrote to it for the shop.
    let plain = name.split(" (").next().unwrap_or(name);
    let name = whole_words(plain, PANTRY_NAME_CHARS);
    store.set_always_home(mark, &name, &food, before)
}

/// Tells whether the change said something of the kind.
pub fn not_always(store: &Store, mark: &str) -> Result<bool, AppError> {
    store.unset_always_home(mark)
}

/// Food that is there until somebody removes it, by name.
pub fn always_there(store: &Store, today: Date) -> Result<Vec<StockedFood>, AppError> {
    let mut foods = foods(store, today)?;
    foods.retain(|food| food.until.is_none() && !food.waits && !food.likely_gone);
    Ok(foods)
}

/// Names of the staples the family's own meals need and that are not at home
/// for good, by name.
pub fn missing_staples(store: &Store) -> Result<Vec<String>, AppError> {
    let stock = Stock::of(store)?;
    let mut names: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for meal in store.meals()? {
        for ingredient in parse_lines(&meal.data.ingredients) {
            let is_missing = |food: Food| {
                food.is_staple() && stock.lasts_until(&food).is_none_or(|day| day < Date::MAX)
            };
            if ingredient.food().is_some_and(is_missing) {
                let same = names.entry(ingredient.key()).or_default();
                same.push(ingredient.name);
            }
        }
    }
    let best = names
        .values()
        .filter_map(|same| best_name(same.iter().map(String::as_str)));
    let mut found: Vec<String> = best.map(str::to_owned).collect();
    found.sort_by_cached_key(|name| fold(name));
    Ok(found)
}

/// Writes down a food moved here from shopping, for so many dinners more and
/// the last of them planned for `until`. To be called when all that is here is
/// settled.
pub fn buy(
    store: &Store,
    name: &str,
    food: &Food,
    dinners: u32,
    until: Date,
    today: Date,
) -> Result<(), AppError> {
    let left = store
        .pantry()?
        .into_iter()
        .find(|item| item.food == *food)
        .and_then(|item| item.bought_for)
        .filter(|left| left.dinners > 0);
    let until = if dinners > 0 {
        // Whoever puts it away has it in hand, however old the plan for it is.
        until.max(today)
    } else {
        // All of it is eaten already.
        until.min(today.saturating_sub(1.day()))
    };
    let together = BoughtFor {
        since: today,
        dinners: dinners.saturating_add(left.map_or(0, |left| left.dinners)),
        until: left.map_or(until, |left| left.until.max(until)),
    };
    store.stock(name, food, together, left.is_some())
}

/// The food at home, to be compared with what dinners need.
#[derive(Debug)]
pub struct Stock {
    foods: Vec<Stocked>,
    /// Dinners that take what is ticked and not moved yet: the day and the key
    /// of the food.
    from_shopping: HashSet<(Date, String)>,
}

#[derive(Debug)]
struct Stocked {
    item: PantryItem,
    /// Days of the dinners that use it, in order and never more of them than
    /// it was bought for. Not followed for food without a date.
    uses: Vec<Date>,
}

impl Stocked {
    /// The day the last of it is eaten, when that is planned.
    fn last_use(&self) -> Option<Date> {
        let bought_for = self.item.bought_for?;
        if bought_for.dinners == 0 {
            return Some(bought_for.until);
        }
        self.uses
            .last()
            .filter(|_| self.uses.len() >= bought_for.dinners as usize)
            .copied()
    }

    /// The last day it does for a dinner; `Date::MAX` for food that is there
    /// until somebody removes it.
    fn last_day(&self) -> Date {
        self.item.bought_for.map_or(Date::MAX, |bought_for| {
            self.last_use()
                .unwrap_or_else(|| bought_for.until.saturating_add(WAITS_DAYS.days()))
        })
    }

    /// For how many more dinners there is some, from this day on; `None` when
    /// it is not counted.
    fn dinners_left(&self, date: Date) -> Option<u32> {
        let bought_for = self.item.bought_for?;
        if self.last_day() < date {
            return Some(0);
        }
        let used = self.uses.iter().filter(|used| **used < date).count();
        Some(bought_for.dinners.saturating_sub(count(used)))
    }

    /// Notes the dinners that use it.
    fn use_on(&mut self, date: Date) {
        if self.item.bought_for.is_some() && self.uses.last() != Some(&date) {
            self.uses.push(date);
        }
    }
}

fn count(items: usize) -> u32 {
    u32::try_from(items).unwrap_or(u32::MAX)
}

/// A ticked item while the dinners take from it.
struct Ticked {
    tick: Tick,
    left: u32,
    /// Dinners of its week that need it and did not take anything yet.
    waiting: u32,
}

impl Ticked {
    fn is_for(&self, food: &str, date: Date) -> bool {
        self.tick.key == food
            && date >= self.tick.since
            && date >= self.tick.week
            && date < self.tick.week.saturating_add(7.days())
    }
}

impl Stock {
    pub fn of(store: &Store) -> Result<Self, AppError> {
        Self::planned(store, &store.plan()?)
    }

    /// As it would be with this plan, its days in any order.
    pub fn planned(store: &Store, plan: &[PlanDay]) -> Result<Self, AppError> {
        let stocked = |item| Stocked {
            item,
            uses: Vec::new(),
        };
        let ticked = |tick: Tick| Ticked {
            left: tick.dinners.unwrap_or(u32::MAX),
            waiting: 0,
            tick,
        };
        let mut stock = Self {
            foods: store.pantry()?.into_iter().map(stocked).collect(),
            from_shopping: HashSet::new(),
        };
        let mut ticks: Vec<Ticked> = store.ticks()?.into_iter().map(ticked).collect();
        let bought = stock.foods.iter().filter_map(|food| food.item.bought_for);
        let since = bought
            .map(|bought_for| bought_for.since)
            .chain(ticks.iter().map(|ticked| ticked.tick.since))
            .min();
        let Some(since) = since else {
            return Ok(stock);
        };

        let mut dinners: Vec<(Date, i64)> = plan
            .iter()
            .filter(|day| day.date >= since)
            .filter_map(|day| Some((day.date, day.meal_id?)))
            .collect();
        dinners.sort_unstable();
        let mut meals: HashMap<i64, Vec<(String, Food)>> = HashMap::new();
        for (date, id) in &dinners {
            if !meals.contains_key(id) {
                let mut foods = needed_foods(&store.meal(*id)?.data.ingredients);
                // The same food for the meat and for the sauce is taken once.
                let mut seen = HashSet::new();
                foods.retain(|food| seen.insert(food.key()));
                let foods = foods.into_iter().map(|food| (food.key(), food));
                meals.insert(*id, foods.collect());
            }
            for (key, _) in &meals[id] {
                if let Some(ticked) = ticks.iter_mut().find(|ticked| ticked.is_for(key, *date)) {
                    ticked.waiting += 1;
                }
            }
        }
        for (date, id) in dinners {
            for (key, food) in &meals[&id] {
                let ticked = ticks.iter_mut().find(|ticked| ticked.is_for(key, date));
                stock.serve(date, key, food, ticked);
            }
        }
        Ok(stock)
    }

    /// Finds the food for a dinner. What is ticked does for no other week, so
    /// all of it goes to the dinners of its own. The ones that are too many for
    /// it take what is in the kitchen, the first of them first.
    fn serve(&mut self, date: Date, key: &str, food: &Food, ticked: Option<&mut Ticked>) {
        let parts = food.parts();
        if let Some(ticked) = ticked {
            let is_enough = ticked.left >= ticked.waiting;
            ticked.waiting -= 1;
            let is_there = |part| self.taken_for(part, date).is_some();
            if ticked.left > 0 && (is_enough || !parts.iter().all(is_there)) {
                ticked.left -= 1;
                self.from_shopping.insert((date, key.to_owned()));
                return;
            }
        }
        for part in &parts {
            if let Some(index) = self.taken_for(part, date) {
                self.foods[index].use_on(date);
            }
        }
    }

    /// What a dinner takes: the very same food first, then what does not run
    /// out.
    fn taken_for(&self, food: &Food, date: Date) -> Option<usize> {
        let is_there = |stocked: &Stocked| {
            let since = stocked.item.bought_for.map(|bought_for| bought_for.since);
            since.is_none_or(|since| since <= date) && date <= stocked.last_day()
        };
        self.foods
            .iter()
            .enumerate()
            .filter(|(_, stocked)| is_there(stocked) && stocked.item.food.does_for(food))
            .min_by_key(|(_, stocked)| {
                (
                    stocked.item.food != *food,
                    stocked.item.bought_for.is_some(),
                    stocked.item.id,
                )
            })
            .map(|(index, _)| index)
    }

    /// Writes down what is left of the counted food today, so that the dinners
    /// before do not matter any more.
    pub fn settle(&self, store: &Store, today: Date) -> Result<(), AppError> {
        for stocked in &self.foods {
            if let Some(bought_for) = stocked.item.bought_for
                && let Some(left) = stocked.dinners_left(today)
            {
                let until = if left > 0 {
                    bought_for.until
                } else {
                    stocked.last_day()
                };
                let left = BoughtFor {
                    since: today,
                    dinners: left,
                    until,
                };
                store.settle_pantry(stocked.item.id, left)?;
            }
        }
        Ok(())
    }

    fn same(&self, food: &Food) -> Option<&Stocked> {
        self.foods.iter().find(|stocked| stocked.item.food == *food)
    }

    /// The last day the food at home does for a dinner that needs `food`;
    /// `Date::MAX` for food that is there until somebody removes it.
    pub fn lasts_until(&self, food: &Food) -> Option<Date> {
        let of_part = |part: &Food| {
            self.foods
                .iter()
                .filter(|stocked| stocked.item.food.does_for(part))
                .map(Stocked::last_day)
                .max()
        };
        // Of foods written together all have to be there.
        food.parts()
            .iter()
            .map(of_part)
            .collect::<Option<Vec<_>>>()?
            .into_iter()
            .min()
    }

    pub fn covers(&self, food: &Food, date: Date) -> bool {
        self.lasts_until(food).is_some_and(|until| date <= until)
    }

    /// Does the planned dinner of that day take this food, by its key, from
    /// what is ticked?
    pub fn is_from_shopping(&self, key: &str, date: Date) -> bool {
        self.from_shopping.contains(&(date, key.to_owned()))
    }

    /// Names of what a dinner that needs these foods would use up of the food
    /// that is to be used up.
    pub fn used_up_by(&self, foods: &[Food], date: Date) -> Vec<String> {
        let parts: Vec<Food> = foods.iter().flat_map(Food::parts).collect();
        self.foods
            .iter()
            .filter(|stocked| stocked.item.use_up && date <= stocked.last_day())
            .filter(|stocked| parts.iter().any(|part| stocked.item.food.does_for(part)))
            .map(|stocked| stocked.item.name.clone())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{MealData, Who};

    fn day(offset: i64) -> Date {
        let friday: Date = "2026-12-25".parse().expect("a date");
        friday + offset.days()
    }

    fn food(name: &str) -> Food {
        Food::named(name).expect("a food")
    }

    /// A kitchen where a dinner with broccoli can be planned for a day.
    struct Kitchen {
        store: Store,
        gratin: i64,
    }

    impl Kitchen {
        fn new() -> Self {
            let store = Store::in_memory().expect("in-memory database");
            let gratin = MealData {
                name: "Zapékaná brokolice".to_owned(),
                servings: 4,
                minutes: None,
                kids_eat: true,
                ingredients: "1 čerstvá brokolice\n100 g sýr".to_owned(),
                steps: String::new(),
            };
            let gratin = store.add_meal(&gratin).expect("added");
            Self { store, gratin }
        }

        fn plan(&self, offset: i64) {
            self.set(offset, Some(self.gratin));
        }

        fn call_off(&self, offset: i64) {
            self.set(offset, None);
        }

        fn set(&self, offset: i64, meal_id: Option<i64>) {
            let plan = self.store.plan().expect("a plan");
            let revision = plan.iter().find(|planned| planned.date == day(offset));
            let day = PlanDay {
                date: day(offset),
                who: Who::Family,
                meal_id,
                revision: revision.map_or(0, |planned| planned.revision),
                portions: None,
            };
            self.store.set_day(&day).expect("planned");
        }

        /// Broccoli for one dinner.
        fn buy(&self, until: i64, today: i64) {
            let (until, today) = (day(until), day(today));
            self.stock().settle(&self.store, today).expect("settled");
            let broccoli = food("brokolice");
            buy(&self.store, "brokolice", &broccoli, 1, until, today).expect("bought");
        }

        fn add(&self, name: &str, today: i64) {
            add(&self.store, [name].into_iter(), day(today)).expect("added");
        }

        /// (name, until, likely gone, to be used up) as shown on a day.
        fn shown(&self, today: i64) -> Vec<(String, Option<Date>, bool, bool)> {
            foods(&self.store, day(today))
                .expect("foods")
                .into_iter()
                .map(|food| (food.name, food.until, food.likely_gone, food.use_up))
                .collect()
        }

        fn stock(&self) -> Stock {
            Stock::of(&self.store).expect("a stock")
        }
    }

    fn row(
        until: Option<i64>,
        likely_gone: bool,
        use_up: bool,
    ) -> (String, Option<Date>, bool, bool) {
        ("brokolice".to_owned(), until.map(day), likely_gone, use_up)
    }

    #[test]
    fn food_bought_for_a_dinner_fades_away_after_it() {
        let kitchen = Kitchen::new();
        kitchen.plan(0);
        kitchen.buy(0, -2);
        kitchen.add("rýže", -2);
        let stock = kitchen.stock();
        assert!(stock.covers(&food("brokolice"), day(0)));
        assert!(!stock.covers(&food("brokolice"), day(1)));
        assert!(stock.covers(&food("rýže"), day(1000)));

        let rice = ("rýže".to_owned(), None, false, false);
        // Nobody asks whether the broccoli of last week is still there.
        assert_eq!(kitchen.shown(0), [row(Some(0), false, false), rice.clone()]);
        assert_eq!(kitchen.shown(1), [rice]);
        // Forgotten for good some time later.
        for (offset, foods) in [(28, 2), (29, 1)] {
            forget_gone(&kitchen.store, day(offset)).expect("forgotten");
            assert_eq!(kitchen.store.pantry().expect("a pantry").len(), foods);
        }
    }

    /// (name, dinners it is for, waits, likely gone) as shown on a day.
    fn asked(store: &Store, today: i64) -> Vec<(String, usize, bool, bool)> {
        foods(store, day(today))
            .expect("foods")
            .into_iter()
            .map(|food| (food.name, food.dinners, food.waits, food.likely_gone))
            .collect()
    }

    #[test]
    fn only_what_keeps_is_asked_about_when_it_is_likely_gone() {
        let store = Store::in_memory().expect("in-memory database");
        for name in ["ryby", "těstoviny", "krabička z komory"] {
            buy(&store, name, &food(name), 1, day(0), day(-2)).expect("bought");
        }
        // Where the household put it counts, too.
        let key = food("krabička z komory").key();
        store.place(&key, "pantry").expect("placed");
        let names = |today| -> Vec<String> {
            let gone = asked(&store, today).into_iter().filter(|food| food.3);
            gone.map(|food| food.0).collect()
        };
        assert_eq!(names(14), [] as [&str; 0]);
        assert_eq!(names(15), ["krabička z komory", "těstoviny"]);
        assert_eq!(names(28), ["krabička z komory", "těstoviny"]);
        assert_eq!(names(29), [] as [&str; 0]);
    }

    #[test]
    fn what_is_still_there_does_for_one_more_dinner_and_not_for_ever() {
        let store = Store::in_memory().expect("in-memory database");
        let pasta = |servings| MealData {
            name: format!("Těstoviny {servings}"),
            servings,
            minutes: None,
            kids_eat: true,
            ingredients: "200 g těstoviny".to_owned(),
            steps: String::new(),
        };
        let meal = store.add_meal(&pasta(4)).expect("added");
        let plan = |offset| {
            let day = PlanDay {
                date: day(offset),
                who: Who::Two,
                meal_id: Some(meal),
                revision: 0,
                portions: None,
            };
            store.set_day(&day).expect("planned");
        };
        buy(&store, "těstoviny", &food("těstoviny"), 1, day(0), day(-2)).expect("bought");
        plan(0);
        let gone = foods(&store, day(3)).expect("foods").remove(0);
        assert!(gone.likely_gone);
        let confirm = |revision, today| change(&store, gone.id, revision, None, true, day(today));
        confirm(gone.revision, 3).expect("changed");
        // Nothing is planned: it waits, though not for ever.
        assert_eq!(asked(&store, 3), [("těstoviny".to_owned(), 0, true, false)]);
        let covers = |offset| {
            let stock = Stock::of(&store).expect("a stock");
            stock.covers(&food("těstoviny"), day(offset))
        };
        assert!(covers(3 + WAITS_DAYS));
        assert!(!covers(4 + WAITS_DAYS));
        // The next dinner uses it, the one after that does not.
        plan(5);
        plan(7);
        assert_eq!(
            asked(&store, 3),
            [("těstoviny".to_owned(), 1, false, false)]
        );
        assert!(covers(5));
        assert!(!covers(6));
        assert!(asked(&store, 6)[0].3);
        // Two phones asked at once: only one was shown what is true.
        assert!(matches!(
            confirm(gone.revision, 6),
            Err(AppError::Conflict(_))
        ));
    }

    #[test]
    fn what_was_not_eaten_waits_for_another_dinner() {
        let kitchen = Kitchen::new();
        kitchen.plan(0);
        kitchen.buy(0, -2);
        kitchen.call_off(0);
        // It is still there, and nobody knows for how long.
        assert_eq!(kitchen.shown(3), [row(None, false, false)]);
        assert!(kitchen.stock().covers(&food("brokolice"), day(14)));
        assert!(!kitchen.stock().covers(&food("brokolice"), day(15)));
        kitchen.plan(6);
        assert_eq!(kitchen.shown(3), [row(Some(6), false, false)]);
        assert!(!kitchen.stock().covers(&food("brokolice"), day(7)));
        // Without another dinner it is given up in the end.
        kitchen.call_off(6);
        for (offset, shown) in [(14, 1), (15, 0)] {
            assert_eq!(kitchen.shown(offset).len(), shown, "{offset}");
        }
    }

    #[test]
    fn a_dinner_takes_the_very_same_food_first() {
        let kitchen = Kitchen::new();
        let one = |name: &str| {
            buy(&kitchen.store, name, &food(name), 1, day(5), day(0)).expect("bought");
        };
        one("tvrdý sýr");
        one("sýr");
        kitchen.plan(1);
        let stock = kitchen.stock();
        assert_eq!(stock.lasts_until(&food("tvrdý sýr")), Some(day(19)));
        // One did for that dinner, the other does for the next one.
        kitchen.plan(2);
        kitchen.plan(3);
        let stock = kitchen.stock();
        assert_eq!(stock.lasts_until(&food("sýr")), Some(day(2)));
    }

    #[test]
    fn more_is_added_to_what_is_left_and_the_date_never_comes_back() {
        let kitchen = Kitchen::new();
        let state = || {
            let pantry = kitchen.store.pantry().expect("a pantry");
            assert_eq!(pantry.len(), 1);
            let bought_for = pantry[0].bought_for;
            (
                bought_for.map(|bought_for| (bought_for.dinners, bought_for.until)),
                pantry[0].revision,
            )
        };
        for offset in [1, 2, 3] {
            kitchen.plan(offset);
        }
        kitchen.buy(2, 0);
        assert_eq!(state(), (Some((1, day(2))), 1));
        kitchen.buy(1, 0);
        assert_eq!(state(), (Some((2, day(2))), 2));
        // One of the two was eaten on the first day.
        kitchen.buy(3, 2);
        assert_eq!(state(), (Some((2, day(3))), 3));
        // Nothing is left of these.
        kitchen.buy(9, 8);
        assert_eq!(state(), (Some((1, day(9))), 4));
        kitchen.add("Brokolice", 8);
        assert_eq!(state(), (None, 5));
        kitchen.buy(12, 8);
        kitchen.add("brokolici", 8);
        assert_eq!(state(), (None, 5));
    }

    #[test]
    fn the_flag_belongs_to_one_purchase() {
        let kitchen = Kitchen::new();
        kitchen.plan(1);
        kitchen.buy(1, 0);
        let id = kitchen.store.pantry().expect("a pantry")[0].id;
        kitchen
            .store
            .change_pantry(id, 1, Some(true), None)
            .expect("marked");
        let stock = kitchen.stock();
        let meal = [food("sýr"), food("čerstvá brokolice")];
        assert_eq!(stock.used_up_by(&meal, day(1)), ["brokolice"]);
        assert!(stock.used_up_by(&meal, day(2)).is_empty());
        assert!(stock.used_up_by(&meal[..1], day(1)).is_empty());

        // More of it while it is still there: the old one still waits.
        kitchen.plan(3);
        kitchen.buy(3, 1);
        assert_eq!(kitchen.shown(1), [row(Some(3), false, true)]);
        // Bought again after it was gone.
        kitchen.plan(9);
        kitchen.buy(9, 6);
        assert_eq!(kitchen.shown(6), [row(Some(9), false, false)]);
    }
}
