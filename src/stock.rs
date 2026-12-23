//! What is at home and for which dinners it lasts.
//!
//! Food moved from shopping was bought for a number of dinners. It is gone once
//! so many dinners that need it are over, whichever they are: when dinners
//! change their days or are called off, what was not eaten waits for the next
//! one. That is worked out from the plan every time, nothing is rewritten.

use jiff::ToSpan;
use jiff::civil::Date;
use serde::Serialize;

use crate::error::AppError;
use crate::food::Food;
use crate::ingredient::needed_foods;
use crate::store::{BoughtFor, PantryItem, PlanDay, Store};
use crate::text::fold;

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
    /// That dinner is over, or the food waited for one too long.
    pub likely_gone: bool,
    pub use_up: bool,
}

pub fn foods(store: &Store, today: Date) -> Result<Vec<StockedFood>, AppError> {
    let oldest = today.saturating_sub(SHOWN_AFTER_DAYS.days());
    let mut stocked = Stock::of(store)?.0;
    stocked.retain(|stocked| stocked.last_day() >= oldest);
    stocked.sort_by_cached_key(|stocked| fold(&stocked.item.name));
    Ok(stocked
        .into_iter()
        .map(|stocked| StockedFood {
            until: stocked.last_use(),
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

/// Writes down a food that is there until somebody removes it.
pub fn add(store: &Store, name: &str, today: Date) -> Result<(), AppError> {
    let same = match Food::named(name) {
        Some(food) => Stock::of(store)?.dinners_left(&food, today) > 0,
        None => false,
    };
    store.add_to_pantry(name, same)
}

/// Writes down a food bought for some dinners. What is left of the same food
/// is added to it.
pub fn buy(
    store: &Store,
    name: &str,
    food: &Food,
    bought_for: BoughtFor,
    today: Date,
) -> Result<(), AppError> {
    let stock = Stock::of(store)?;
    // The food may be moved here later than some of the dinners were, and
    // earlier than the first of them.
    let since = bought_for.since.min(today);
    let left = stock.dinners_left(food, since);
    let earlier = stock
        .same(food)
        .and_then(|stocked| stocked.item.bought_for)
        .filter(|_| left > 0);
    let together = BoughtFor {
        since,
        dinners: bought_for.dinners.saturating_add(left),
        until: earlier.map_or(bought_for.until, |earlier| {
            earlier.until.max(bought_for.until)
        }),
    };
    let same = stock.dinners_left(food, today) > 0;
    store.stock(name, food, together, same)
}

/// The food at home, to be compared with what dinners need.
#[derive(Debug)]
pub struct Stock(Vec<Stocked>);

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

    /// For how many more dinners there is some, from this day on.
    fn dinners_left(&self, date: Date) -> u32 {
        let Some(bought_for) = self.item.bought_for.filter(|_| date <= self.last_day()) else {
            return 0;
        };
        let used = self.uses.iter().filter(|used| **used < date).count();
        bought_for
            .dinners
            .saturating_sub(u32::try_from(used).unwrap_or(u32::MAX))
    }

    /// Notes the dinners that use it.
    fn use_on(&mut self, date: Date) {
        if self.item.bought_for.is_some() && self.uses.last() != Some(&date) {
            self.uses.push(date);
        }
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
        let mut stock = Self(store.pantry()?.into_iter().map(stocked).collect());
        let first = stock.0.iter().filter_map(|stocked| stocked.item.bought_for);
        let Some(first) = first.map(|bought_for| bought_for.since).min() else {
            return Ok(stock);
        };
        let mut dinners: Vec<(Date, i64)> = plan
            .iter()
            .filter(|day| day.date >= first)
            .filter_map(|day| Some((day.date, day.meal_id?)))
            .collect();
        dinners.sort_unstable();
        for (date, meal) in dinners {
            for food in needed_foods(&store.meal(meal)?.data.ingredients) {
                for part in food.parts() {
                    if let Some(stocked) = stock.taken_for(&part, date) {
                        stocked.use_on(date);
                    }
                }
            }
        }
        Ok(stock)
    }

    /// What a dinner takes: the very same food first, then what does not run
    /// out.
    fn taken_for(&mut self, food: &Food, date: Date) -> Option<&mut Stocked> {
        self.0
            .iter_mut()
            .filter(|stocked| {
                let since = stocked.item.bought_for.map(|bought_for| bought_for.since);
                since.is_none_or(|since| since <= date) && date <= stocked.last_day()
            })
            .filter(|stocked| stocked.item.food.does_for(food))
            .min_by_key(|stocked| {
                (
                    stocked.item.food != *food,
                    stocked.item.bought_for.is_some(),
                    stocked.item.id,
                )
            })
    }

    fn same(&self, food: &Food) -> Option<&Stocked> {
        self.0.iter().find(|stocked| stocked.item.food == *food)
    }

    fn dinners_left(&self, food: &Food, date: Date) -> u32 {
        self.same(food)
            .map_or(0, |stocked| stocked.dinners_left(date))
    }

    /// The last day the food at home does for a dinner that needs `food`;
    /// `Date::MAX` for food that is there until somebody removes it.
    pub fn lasts_until(&self, food: &Food) -> Option<Date> {
        let of_part = |part: &Food| {
            self.0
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

    /// Names of what a dinner that needs these foods would use up of the food
    /// that is to be used up.
    pub fn used_up_by(&self, foods: &[Food], date: Date) -> Vec<String> {
        let parts: Vec<Food> = foods.iter().flat_map(Food::parts).collect();
        self.0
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
            };
            self.store.set_day(&day).expect("planned");
        }

        /// Broccoli for one dinner.
        fn buy(&self, until: i64, today: i64) {
            let bought_for = BoughtFor {
                since: day(today),
                dinners: 1,
                until: day(until),
            };
            let broccoli = food("brokolice");
            buy(&self.store, "brokolice", &broccoli, bought_for, day(today)).expect("bought");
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
        add(&kitchen.store, "rýže", day(-2)).expect("added");
        let stock = kitchen.stock();
        assert!(stock.covers(&food("brokolice"), day(0)));
        assert!(!stock.covers(&food("brokolice"), day(1)));
        assert!(stock.covers(&food("rýže"), day(1000)));

        let rice = ("rýže".to_owned(), None, false, false);
        for (offset, gone) in [(0, false), (1, true), (14, true)] {
            assert_eq!(
                kitchen.shown(offset),
                [row(Some(0), gone, false), rice.clone()]
            );
        }
        assert_eq!(kitchen.shown(15), [rice]);
        // Forgotten for good some time later.
        for (offset, foods) in [(28, 2), (29, 1)] {
            forget_gone(&kitchen.store, day(offset)).expect("forgotten");
            assert_eq!(kitchen.store.pantry().expect("a pantry").len(), foods);
        }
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
        assert_eq!(kitchen.shown(7), [row(Some(6), true, false)]);
        // Without another dinner it is given up in the end.
        kitchen.call_off(6);
        for (offset, shown) in [
            (14, Some(false)),
            (15, Some(true)),
            (28, Some(true)),
            (29, None),
        ] {
            let gone = kitchen.shown(offset).first().map(|row| row.2);
            assert_eq!(gone, shown, "{offset}");
        }
    }

    #[test]
    fn a_dinner_takes_the_very_same_food_first() {
        let kitchen = Kitchen::new();
        let one = |name: &str| {
            let bought_for = BoughtFor {
                since: day(0),
                dinners: 1,
                until: day(5),
            };
            buy(&kitchen.store, name, &food(name), bought_for, day(0)).expect("bought");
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
        add(&kitchen.store, "Brokolice", day(8)).expect("added");
        assert_eq!(state(), (None, 5));
        kitchen.buy(12, 8);
        add(&kitchen.store, "brokolici", day(8)).expect("added");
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
            .change_pantry(id, 1, Some(true), false)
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
