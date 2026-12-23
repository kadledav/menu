//! What is at home and for which dinners it lasts.

use jiff::ToSpan;
use jiff::civil::Date;
use serde::Serialize;

use crate::error::AppError;
use crate::food::Food;
use crate::store::{PantryItem, Store};
use crate::text::fold;

/// How long food that is most likely gone stays in the list.
const SHOWN_AFTER_DAYS: i64 = 14;

/// A food at home as the page shows it.
#[derive(Debug, Serialize)]
pub struct StockedFood {
    pub id: i64,
    /// To be sent back with a change of the food.
    pub revision: i64,
    pub name: String,
    /// The last dinner it was bought for, when it was moved from shopping.
    pub until: Option<Date>,
    /// That dinner is over.
    pub likely_gone: bool,
    pub use_up: bool,
}

pub fn foods(store: &Store, today: Date) -> Result<Vec<StockedFood>, AppError> {
    let oldest = oldest_shown(today);
    let mut items = store.pantry()?;
    items.retain(|item| item.until.is_none_or(|until| until >= oldest));
    items.sort_by_cached_key(|item| fold(&item.name));
    Ok(items
        .into_iter()
        .map(|item| StockedFood {
            id: item.id,
            revision: item.revision,
            name: item.name,
            until: item.until,
            likely_gone: item.until.is_some_and(|until| until < today),
            use_up: item.use_up,
        })
        .collect())
}

/// Forgets what `foods` does not show any more.
pub fn forget_gone(store: &Store, today: Date) -> Result<(), AppError> {
    store.forget_pantry_before(oldest_shown(today))
}

fn oldest_shown(today: Date) -> Date {
    today.saturating_sub(SHOWN_AFTER_DAYS.days())
}

/// The food at home, to be compared with what dinners need.
#[derive(Debug)]
pub struct Stock(Vec<PantryItem>);

impl Stock {
    pub fn of(store: &Store) -> Result<Self, AppError> {
        Ok(Self(store.pantry()?))
    }

    /// The last day the food at home does for a dinner that needs `food`;
    /// `Date::MAX` for food that is there until somebody removes it.
    pub fn lasts_until(&self, food: &Food) -> Option<Date> {
        self.0
            .iter()
            .filter(|item| item.food.does_for(food))
            .map(|item| item.until.unwrap_or(Date::MAX))
            .max()
    }

    pub fn covers(&self, food: &Food, date: Date) -> bool {
        self.lasts_until(food).is_some_and(|until| date <= until)
    }

    /// Names of what a dinner that needs these foods would use up of the food
    /// that is to be used up.
    pub fn used_up_by(&self, foods: &[Food], date: Date) -> Vec<String> {
        self.0
            .iter()
            .filter(|item| item.use_up && item.until.is_none_or(|until| date <= until))
            .filter(|item| foods.iter().any(|food| item.food.does_for(food)))
            .map(|item| item.name.clone())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(offset: i64) -> Date {
        let friday: Date = "2026-12-25".parse().expect("a date");
        friday + offset.days()
    }

    fn food(name: &str) -> Food {
        Food::named(name).expect("a food")
    }

    /// (name, likely gone, to be used up) as shown on a day.
    fn shown(store: &Store, today: Date) -> Vec<(String, bool, bool)> {
        foods(store, today)
            .expect("foods")
            .into_iter()
            .map(|food| (food.name, food.likely_gone, food.use_up))
            .collect()
    }

    fn row(name: &str, likely_gone: bool, use_up: bool) -> (String, bool, bool) {
        (name.to_owned(), likely_gone, use_up)
    }

    #[test]
    fn food_bought_for_a_dinner_fades_away_after_it() {
        let store = Store::in_memory().expect("in-memory database");
        store
            .stock_until("brokolice", &food("brokolice"), day(0), day(-2))
            .expect("stocked");
        store.add_to_pantry("rýže", day(-2)).expect("added");
        let stock = Stock::of(&store).expect("a stock");
        assert!(stock.covers(&food("brokolice"), day(0)));
        assert!(!stock.covers(&food("brokolice"), day(1)));
        assert!(stock.covers(&food("rýže"), day(1000)));

        let rice = row("rýže", false, false);
        for (offset, gone) in [(0, false), (1, true), (14, true)] {
            assert_eq!(
                shown(&store, day(offset)),
                [row("brokolice", gone, false), rice.clone()]
            );
        }
        assert_eq!(shown(&store, day(15)), [rice]);
        // Forgotten for good only then.
        forget_gone(&store, day(14)).expect("forgotten");
        assert_eq!(store.pantry().expect("a pantry").len(), 2);
        forget_gone(&store, day(15)).expect("forgotten");
        assert_eq!(store.pantry().expect("a pantry").len(), 1);
    }

    #[test]
    fn the_date_moves_forward_and_goes_away_but_never_comes_back() {
        let store = Store::in_memory().expect("in-memory database");
        let state = || {
            let pantry = store.pantry().expect("a pantry");
            assert_eq!(pantry.len(), 1);
            (pantry[0].until, pantry[0].revision)
        };
        let buy = |offset| {
            store
                .stock_until("brokolice", &food("brokolice"), day(offset), day(0))
                .expect("stocked");
            state()
        };
        assert_eq!(buy(2), (Some(day(2)), 1));
        assert_eq!(buy(1), (Some(day(2)), 1));
        assert_eq!(buy(3), (Some(day(3)), 2));
        store.add_to_pantry("Brokolice", day(0)).expect("added");
        assert_eq!(state(), (None, 3));
        assert_eq!(buy(5), (None, 3));
        store.add_to_pantry("brokolici", day(0)).expect("added");
        assert_eq!(state(), (None, 3));
    }

    #[test]
    fn the_flag_belongs_to_one_purchase() {
        let store = Store::in_memory().expect("in-memory database");
        let buy = |until, today| {
            store
                .stock_until("brokolice", &food("brokolice"), until, today)
                .expect("stocked");
        };
        buy(day(1), day(0));
        let id = store.pantry().expect("a pantry")[0].id;
        store
            .change_pantry(id, 1, Some(true), false)
            .expect("marked");
        let stock = Stock::of(&store).expect("a stock");
        let meal = [food("sýr"), food("čerstvá brokolice")];
        assert_eq!(stock.used_up_by(&meal, day(1)), ["brokolice"]);
        assert!(stock.used_up_by(&meal, day(2)).is_empty());
        assert!(stock.used_up_by(&meal[..1], day(1)).is_empty());

        // More of it while it is still there: the old one still waits.
        buy(day(3), day(1));
        assert_eq!(shown(&store, day(1)), [row("brokolice", false, true)]);
        // Bought again after it was gone.
        buy(day(9), day(6));
        assert_eq!(shown(&store, day(6)), [row("brokolice", false, false)]);
    }
}
