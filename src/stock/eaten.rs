//! Food that a dinner took and that is there after all, because nobody cooked it.
//!
//! Once `Stock::settle` has written down what is left, the plan alone does not bring the
//! food back. So what each dinner took is noted with it, and only that comes back: with
//! the day it was bought for, so meat is no fresher for it.

use jiff::civil::Date;

use super::{Stock, Stocked, is_too_old, keeps_from, keeps_until, kept};
use crate::amounts::Amounts;
use crate::department::Department;
use crate::error::AppError;
use crate::food::Food;
use crate::store::{BoughtFor, Eaten, Kept, PantryItem, Part, Store};

impl Stock {
    /// What the dinners before today took of the food at home.
    pub(super) fn eaten_before(&self, today: Date) -> impl Iterator<Item = Eaten> {
        // Meat that nobody cooked is not settled, so nothing of it has to come back.
        let foods = self.foods.iter().filter(move |food| !food.is_wasted(today));
        foods.flat_map(move |food| food.eaten_before(today))
    }
}

impl Stocked {
    fn eaten_before(&self, today: Date) -> Vec<Eaten> {
        let days = self.days();
        let days = days.range(..today);
        days.filter_map(|day| self.eaten_on(*day)).collect()
    }

    fn eaten_on(&self, day: Date) -> Option<Eaten> {
        let bought_for = self.item.bought_for.as_ref()?;
        let after = self.uses.iter().find(|used| used.date == day);
        let supply = match after {
            Some(used) => self.left_on(day)?.without(&used.left),
            None => bought_for.supply.all_gone(),
        };
        let kept = self.shelves.iter().filter_map(|shelf| shelf.part_for(day));
        let kept: Vec<Kept> = kept.collect();
        (supply.is_any() || !kept.is_empty()).then(|| Eaten {
            day,
            key: self.item.food.key(),
            name: self.item.name.clone(),
            week: None,
            part: Part {
                supply,
                kept,
                until: bought_for.until,
                use_up: self.item.use_up,
                frozen: self.item.frozen,
                gone: false,
                lacked: Amounts::new(),
            },
        })
    }
}

fn known(store: &Store, key: &str) -> Result<Option<PantryItem>, AppError> {
    let mut pantry = store.pantry()?.into_iter();
    Ok(pantry.find(|item| item.food.key() == key))
}

/// Puts back what a dinner took. Tells whether it changed anything: not when they have the
/// food all the time, somebody took it away meanwhile, or it is old meat next to fresh
/// one. To be called when all that is here is settled.
pub fn give_back(store: &Store, eaten: &Eaten, today: Date) -> Result<bool, AppError> {
    let Eaten {
        key, name, part, ..
    } = eaten;
    let placements = store.placements()?;
    let Some(item) = known(store, key)? else {
        if eaten.week.is_none() {
            return Ok(false);
        }
        let bought_for = BoughtFor {
            since: today,
            supply: part.supply.clone(),
            until: part.until,
        };
        store.stock(name, &Food::from_key(key), &bought_for, false)?;
        return Ok(true);
    };
    let Some(before) = &item.bought_for else {
        return Ok(false);
    };
    let is_meat = Department::is_meat(&placements, key, name);
    let mut kept = item.kept.clone();
    kept.retain(|kept| keeps_from(kept.until, &item, &placements) >= today);
    let is_good = keeps_until(&item, &placements) >= today;
    let is_left = is_good && !before.supply.is_used_up();
    let is_any_left = is_left || !kept.is_empty();
    let is_old = !part.frozen && is_too_old(&placements, (key, name), part.until, today);
    if is_any_left && is_old {
        return Ok(false);
    }
    // As when fresh food is bought next to frozen one.
    if item.frozen && !part.frozen {
        kept = kept::thawed(kept, today, is_meat);
    }
    let bought = (is_left && before.supply.dinners > 0)
        .then(|| kept::of_bought(&part.supply, part.until))
        .flatten();
    let mut left = BoughtFor {
        since: today,
        ..before.clone()
    };
    match bought {
        // Somebody only said that the rest is there, see `kept`.
        Some(bought) => kept::add(&mut kept, bought, is_meat),
        None if !part.supply.is_any() => {}
        None => {
            if !is_good && before.until != part.until {
                left.supply = before.supply.all_gone();
            }
            left.supply.add(&part.supply);
            left.until = match is_left {
                true => before.until.max(part.until),
                false => part.until,
            };
        }
    }
    for part in &part.kept {
        kept::add(&mut kept, part.clone(), is_meat);
    }
    store.settle_pantry(item.id, &left)?;
    store.settle_kept(item.id, &kept)?;
    let (use_up, frozen) = match is_any_left {
        true => (item.use_up || part.use_up, item.frozen && part.frozen),
        false => (part.use_up, part.frozen),
    };
    store.mark_in_pantry(item.id, use_up, frozen)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use jiff::ToSpan;

    use super::*;
    use crate::supply::Supply;

    fn day(offset: i32) -> Date {
        let friday: Date = "2026-12-25".parse().expect("a date");
        friday + offset.days()
    }

    fn grams(amount: f64, measured: u32) -> Supply {
        Supply {
            dinners: 0,
            amounts: HashMap::from([("g".to_owned(), amount)])
                .into_iter()
                .collect(),
            measured,
        }
    }

    /// Chicken for the dinner of yesterday, in the freezer or not.
    fn chicken(frozen: bool) -> Eaten {
        Eaten {
            day: day(-1),
            key: Food::named("kuřecí prsa").expect("a food").key(),
            name: "kuřecí prsa".to_owned(),
            week: None,
            part: Part {
                supply: grams(400.0, 1),
                kept: Vec::new(),
                until: day(-1),
                use_up: false,
                frozen,
                gone: false,
                lacked: Amounts::new(),
            },
        }
    }

    /// A kitchen with this much of it, bought for the day.
    fn kitchen(supply: Supply, until: Date, frozen: bool) -> Store {
        let store = Store::in_memory().expect("in-memory database");
        let left = BoughtFor {
            since: day(0),
            supply,
            until,
        };
        let food = Food::named("kuřecí prsa").expect("a food");
        store
            .stock("kuřecí prsa", &food, &left, false)
            .expect("bought");
        let id = known(&store, &food.key()).expect("read").expect("there").id;
        store.mark_in_pantry(id, false, frozen).expect("marked");
        store
    }

    /// How much is there, until when and whether in the freezer.
    fn there(store: &Store) -> (f64, Date, bool) {
        let item = store.pantry().expect("a pantry").remove(0);
        let left = item.bought_for.expect("a date");
        let kept: f64 = item.kept.iter().map(|kept| kept.amounts["g"]).sum();
        (left.supply.amounts["g"] + kept, left.until, item.frozen)
    }

    #[test]
    fn what_was_eaten_comes_back_as_it_was() {
        for frozen in [false, true] {
            let store = kitchen(grams(0.0, 0), day(-1), frozen);
            assert!(give_back(&store, &chicken(frozen), day(0)).expect("returned"));
            assert_eq!(there(&store), (400.0, day(-1), frozen));
        }
    }

    #[test]
    fn fresh_meat_next_to_frozen_one_does_not_wait_for_months() {
        let store = kitchen(grams(600.0, 2), day(-9), true);
        assert!(give_back(&store, &chicken(false), day(0)).expect("returned"));
        assert_eq!(there(&store), (1000.0, day(-1), false));
    }

    #[test]
    fn old_meat_does_not_come_back_as_a_part_of_fresh_one() {
        let store = kitchen(grams(500.0, 1), day(6), false);
        assert!(!give_back(&store, &chicken(false), day(5)).expect("no trouble"));
        assert_eq!(there(&store), (500.0, day(6), false));
    }

    #[test]
    fn what_was_bought_stays_apart_from_what_somebody_only_said() {
        let store = kitchen(Supply::for_dinners(1), day(0), false);
        assert!(give_back(&store, &chicken(false), day(0)).expect("returned"));
        let item = store.pantry().expect("a pantry").remove(0);
        assert_eq!(item.kept[0].amounts["g"], 400.0);
        assert_eq!(item.bought_for.expect("a date").supply.dinners, 1);
    }
}
