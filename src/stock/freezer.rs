//! Meat and fish that wait in the freezer. Somebody has to take them out the day before
//! the dinner, and then they are as good as fresh: when that dinner is not cooked, they
//! wait only their few days.

use jiff::ToSpan;
use jiff::civil::Date;
use serde::Serialize;

use super::{Stock, WAITS_DAYS, kept};
use crate::dates::monday_of;
use crate::error::AppError;
use crate::food::basic_name;
use crate::store::{BoughtFor, PantryItem, PlanDay, Store, TakenOut, Twice};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Frozen {
    pub name: String,
    pub key: String,
}

impl Stock {
    /// What the dinner of this day has from the freezer and has to thaw.
    pub fn to_thaw(&self, date: Date) -> Vec<Frozen> {
        let at_home = self.foods.iter();
        let at_home = at_home.filter(|food| food.is_frozen_meat && food.days().contains(&date));
        let at_home = at_home.map(|food| (food.item.food.key(), &food.item.name));
        // What is bought frozen is in the freezer before anybody puts it away here.
        let is_taken = |key: &str| {
            let share = self.shares.get(&(date, key.to_owned()));
            share.is_some_and(|share| share.basket.is_some())
        };
        let ticked = self.ticks.iter();
        let week = monday_of(date);
        let ticked = ticked.filter(|it| it.is_frozen_meat && it.tick.week == week);
        let ticked = ticked.map(|it| (it.tick.key.clone(), &it.tick.name));
        let ticked = ticked.filter(|(key, _)| is_taken(key));
        let mut foods: Vec<Frozen> = at_home
            .chain(ticked)
            .map(|(key, name)| Frozen {
                name: basic_name(name),
                key,
            })
            .collect();
        foods.sort_unstable();
        foods.dedup();
        foods
    }
}

/// Is the dinner that this was taken out for not planned any more?
fn is_in_vain(out: &TakenOut, plan: &[PlanDay]) -> bool {
    let is_it = |day: &PlanDay| {
        let is_cooked = !matches!(day.twice, Twice::Again(_));
        is_cooked && day.date == out.date && day.meal_id == Some(out.meal_id)
    };
    !plan.iter().any(is_it)
}

/// The food as it is by now: what was taken out for a dinner that is not planned any more
/// is not in the freezer, and counts as bought for that day. Worked out every time, so
/// that it is all as before once the dinner comes back.
pub(super) fn as_it_is(mut item: PantryItem, out: &[TakenOut], plan: &[PlanDay]) -> PantryItem {
    let key = item.food.key();
    let of_it = out.iter().filter(|out| out.key == key);
    let last = of_it
        .filter(|out| is_in_vain(out, plan))
        .max_by_key(|out| out.date);
    if let (true, Some(out)) = (item.frozen, last) {
        item.frozen = false;
        item.kept = kept::thawed(std::mem::take(&mut item.kept), out.date, true);
        item.bought_for = item.bought_for.map(|left| BoughtFor {
            until: out.date,
            ..left
        });
    }
    item
}

/// Food is taken out for the dinner of the next day. The phone may tell so late.
pub fn is_time_to_thaw(dinner: Date, today: Date) -> bool {
    (oldest(today)..=today.saturating_add(1.day())).contains(&dinner)
}

fn oldest(today: Date) -> Date {
    today.saturating_sub(WAITS_DAYS.days())
}

/// Forgets what was taken out so long ago that nobody takes it back any more. To be called
/// when all that is here is settled.
pub(super) fn forget_old(store: &Store, today: Date) -> Result<(), AppError> {
    let oldest = oldest(today);
    let mut out = store.taken_out()?;
    out.retain(|out| out.date < oldest);
    if out.is_empty() {
        return Ok(());
    }
    let plan = store.plan()?;
    for item in store.pantry()?.into_iter().filter(|item| item.frozen) {
        let key = item.food.key();
        if out
            .iter()
            .any(|out| out.key == key && is_in_vain(out, &plan))
        {
            store.mark_in_pantry(item.id, item.use_up, false)?;
        }
    }
    out.iter().try_for_each(|out| store.forget_taken_out(out))
}
