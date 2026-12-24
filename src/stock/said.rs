//! Food that is at home because somebody says so, not because it was bought here.
//!
//! What they have always, salt and the like, is there until somebody removes it. Of the
//! rest nobody comes to say that it ran out, so it is believed only for some dinners and
//! some days: eggs typed once would keep eggs off every list for ever. After that it is
//! most likely gone, the list asks for it, and one tap says that it is still there.

use std::collections::{HashMap, HashSet};

use jiff::ToSpan;
use jiff::civil::Date;

use super::{SHOWN_AFTER_DAYS, Stock, Stocked, WAITS_DAYS, kept};
use crate::department::Department;
use crate::error::AppError;
use crate::food::{Food, basic_name, shown_name};
use crate::ingredient::parse_lines;
use crate::need::{Need, is_sold, needs_of};
use crate::store::{BoughtFor, PANTRY_NAME_CHARS, Store};
use crate::supply::Supply;
use crate::text::{fold, whole_words};

/// For how many dinners it does, however much they need. A spoon is no such dinner.
const DOES_FOR_DINNERS: u32 = 4;
/// How long rice, pasta and tins are believed to be there, and what is frozen. The rest
/// is for as long as other food waits, `WAITS_DAYS`.
const DURABLE_DAYS: i64 = 60;

/// What it means that somebody says today they have this food. Meat is for one dinner
/// and for no longer than any other meat.
pub fn claim(
    placements: &HashMap<String, String>,
    food: &Food,
    name: &str,
    today: Date,
) -> BoughtFor {
    let key = food.key();
    let department = Department::placed(placements, &key, name);
    let is_meat = Department::is_meat(placements, &key, name);
    let is_durable = department.keeps() || department == Department::Frozen;
    BoughtFor {
        since: today,
        supply: Supply::for_dinners(if is_meat { 1 } else { DOES_FOR_DINNERS }),
        until: match is_durable && !is_meat {
            true => today.saturating_add((DURABLE_DAYS - WAITS_DAYS).days()),
            false => today,
        },
    }
}

impl Stocked {
    /// Does it stand only on what somebody said?
    fn is_said(&self) -> bool {
        let bought_for = self.item.bought_for.as_ref();
        bought_for.is_some_and(|left| left.supply.is_said())
    }

    /// For how many dinners from today on it does, when nobody knows how much it is.
    pub(super) fn said_for(&self, today: Date) -> Option<u32> {
        let left = self.is_said().then(|| self.left_on(today)).flatten()?;
        // What was bought next to it is known better.
        let is_bought = self.shelves.iter().any(|shelf| shelf.last_day() >= today);
        (left.dinners > 0 || !is_bought).then_some(left.dinners)
    }

    /// It was said to be there and is most likely gone, but not for long.
    pub(super) fn is_said_no_more(&self, today: Date) -> bool {
        let shown = self
            .last_day_of_supply()
            .saturating_add(SHOWN_AFTER_DAYS.days());
        self.is_said() && shown >= today
    }
}

impl Stock {
    /// Did somebody say that they have this food, and it is no longer sure? To be asked
    /// where a dinner lacks it. Not about meat: that is bad by then.
    pub fn is_doubted(&self, food: &Food, today: Date) -> bool {
        self.doubted(food, today).is_some()
    }

    fn doubted(&self, food: &Food, today: Date) -> Option<&Stocked> {
        self.foods.iter().find(|stocked| {
            stocked.item.food.does_for(food)
                && !stocked.spoils_soon
                && stocked.is_said_no_more(today)
        })
    }
}

/// Writes down foods that somebody typed. Staples are there until somebody removes them:
/// that is what is meant by them.
pub fn say<'a>(
    store: &Store,
    names: impl Iterator<Item = &'a str>,
    today: Date,
) -> Result<(), AppError> {
    let stock = Stock::of(store)?;
    let placements = store.placements()?;
    for name in names {
        let Some(food) = Food::named(name).filter(|food| !food.is_staple()) else {
            keep_always(store, [name].into_iter(), today)?;
            continue;
        };
        let left = stock.same(&food).and_then(|same| {
            let bought_for = same.item.bought_for.as_ref()?;
            let left = same.left_on(today).filter(|left| !left.is_used_up())?;
            Some((&same.item, left, bought_for.until))
        });
        let mut said = claim(&placements, &food, name, today);
        if let Some((item, left, until)) = &left {
            match kept::of_bought(left, *until) {
                // It is known better than what they say now.
                Some(bought) => {
                    let mut kept = item.kept.clone();
                    let is_meat = Department::is_meat(&placements, &food.key(), name);
                    kept::add(&mut kept, bought, is_meat);
                    store.settle_kept(item.id, &kept)?;
                }
                None => {
                    said.supply.dinners = said.supply.dinners.max(left.dinners);
                    said.until = said.until.max(*until);
                }
            }
        }
        store.say_in_pantry(name, &said, left.is_some())?;
    }
    Ok(())
}

/// Writes down foods that are there until somebody removes them.
pub fn keep_always<'a>(
    store: &Store,
    names: impl Iterator<Item = &'a str>,
    today: Date,
) -> Result<(), AppError> {
    let stock = Stock::of(store)?;
    for name in names {
        let food = Food::named(name);
        let same = food
            .as_ref()
            .and_then(|food| stock.same(food)?.left_on(today));
        store.add_to_pantry(name, same.is_some_and(|left| !left.is_used_up()))?;
        if let Some(food) = food.filter(Food::is_staple) {
            store.note_staple_asked(&food.plain().key())?;
        }
    }
    Ok(())
}

/// Somebody said on the shopping list, by the change `mark`, that a food at home has to
/// be bought. `stamp` is the number of the last change in the list they saw: what was
/// put away later they did not mean, and when there is nothing else they are told. Can be
/// taken back by `Store::take_back_at_home`. To be called when all that is here is settled.
pub fn run_out(
    store: &Store,
    mark: &str,
    key: &str,
    stamp: i64,
    today: Date,
) -> Result<(), AppError> {
    let needed = Food::from_key(key);
    let mut fresh = None;
    let mut is_changed = false;
    for Stocked { item, .. } in Stock::of(store)?.foods.iter().filter(|stocked| {
        let mut parts = needed.parts().into_iter();
        stocked.last_day() >= today && parts.any(|part| stocked.item.food.does_for(&part))
    }) {
        if store.is_put_away_after(&item.food.key(), stamp)? {
            fresh = Some(basic_name(&item.name));
        } else {
            is_changed = true;
            store.change_home(mark, &item.food, |store| {
                store.remove_from_pantry(item.id, item.revision)
            })?;
        }
    }
    if is_changed {
        return Ok(());
    }
    if let Some(name) = fresh {
        return Err(AppError::invalid(format!(
            "„{name}“ je mezitím v\u{a0}novém nákupu, takže „Koupit“ neplatí. Co z\u{a0}toho \
             nemáte, odeberte v\u{a0}Doma."
        )));
    }
    // Another phone said so, too, and only one of them may take it back.
    store.change_home(mark, &needed, |_| Ok(()))
}

/// Somebody said on the shopping list, by the change `mark`, that the food of this line
/// is still there: for all the dinners of the line, the last one on `last`. Can be taken
/// back by `Store::take_back_at_home`. To be called when all that is here is settled.
pub fn still_there(
    store: &Store,
    mark: &str,
    (key, name): (&str, &str),
    last: Option<Date>,
    today: Date,
) -> Result<(), AppError> {
    let needed = Food::from_key(key);
    let stock = Stock::of(store)?;
    let known = stock.doubted(&needed, today).map(|known| &known.item);
    let (food, name) = match known {
        Some(item) => (item.food.clone(), item.name.clone()),
        // Bought meanwhile, or there for good.
        None if stock.covers(&needed, today) => return Ok(()),
        None => (needed, whole_words(name, PANTRY_NAME_CHARS)),
    };
    let ahead = store.plan()?;
    let ahead = ahead
        .iter()
        .filter(|day| day.date >= today && last.is_some_and(|last| day.date <= last));
    let mut dinners = needs_of(store, ahead)?;
    dinners.retain(|need| food.does_for(&Food::from_key(&need.key)));
    let mut said = claim(&store.placements()?, &food, &name, today);
    if let Some(last) = dinners.last() {
        said.until = said.until.max(last.date.saturating_sub(WAITS_DAYS.days()));
    }
    let uses_it_up = |need: &Need| need.amounts.keys().any(|unit| is_sold(unit));
    // A spoon uses nothing up, but something has to be left for the last one.
    let last = dinners.pop();
    dinners.retain(uses_it_up);
    dinners.extend(last);
    let evenings = dinners
        .iter()
        .map(|need| if need.again().is_empty() { 1 } else { 2 });
    let dinners = evenings.sum();
    said.supply.dinners = said.supply.dinners.max(dinners);
    store.change_home(mark, &food, |store| {
        store.say_in_pantry(&name, &said, known.is_some())
    })
}

/// Food that was always there until somebody said that it has to be bought is there
/// always again once it was. Tells whether it was so with this one, or with both when two
/// are bought as one: "sůl a pepř".
pub(super) fn is_always_again(store: &Store, bought: &Food) -> Result<bool, AppError> {
    let parts = bought.parts();
    let mut before = store.always_before()?;
    before.retain(|(_, food)| parts.iter().any(|part| food.does_for(part)));
    for (name, food) in &before {
        store.add_to_pantry(name, false)?;
        store.forget_before(food)?;
    }
    let is_back = |part: &Food| before.iter().any(|(_, food)| food.does_for(part));
    Ok(parts.iter().all(is_back))
}

/// Salt or another food that most kitchens have all the time and this one does not, as
/// far as anybody knows.
#[derive(Debug)]
pub struct Staple {
    /// Equal for oil and oil for frying.
    pub key: String,
    pub name: String,
}

/// The staples the family's own meals need and that are not at home for good, the most
/// used ones first.
pub fn missing_staples(store: &Store) -> Result<Vec<Staple>, AppError> {
    let stock = Stock::of(store)?;
    let mut names: HashMap<String, (usize, Vec<String>)> = HashMap::new();
    for meal in store.meals()? {
        let mut of_meal = HashSet::new();
        for ingredient in parse_lines(&meal.data.ingredients) {
            let is_missing = |food: &Food| {
                food.is_staple() && stock.lasts_until(food).is_none_or(|day| day < Date::MAX)
            };
            // Nobody could write down a longer one, so the list goes on asking for it.
            if ingredient.name.chars().count() > PANTRY_NAME_CHARS {
                continue;
            }
            if let Some(food) = ingredient.food().filter(is_missing) {
                let key = food.plain().key();
                let (used, same) = names.entry(key.clone()).or_default();
                *used += usize::from(of_meal.insert(key));
                same.push(ingredient.name);
            }
        }
    }
    let mut found: Vec<(usize, Staple)> = names
        .into_iter()
        .filter_map(|(key, (used, names))| {
            // "Olej", not "olej na smažení".
            let is_plain = |name: &&String| Food::named(name).is_some_and(|food| food.key() == key);
            let plain: Vec<&String> = names.iter().filter(is_plain).collect();
            let shown = match plain.is_empty() {
                true => shown_name(names.iter().map(String::as_str)),
                false => shown_name(plain.into_iter().map(String::as_str)),
            };
            Some((used, Staple { key, name: shown? }))
        })
        .collect();
    found.sort_by_cached_key(|(used, staple)| (std::cmp::Reverse(*used), fold(&staple.name)));
    Ok(found.into_iter().map(|(_, staple)| staple).collect())
}

/// Nobody asks again whether they always have these staples; without names, whether
/// they have any that is missing now.
pub fn note_asked(store: &Store, names: Option<&[String]>) -> Result<(), AppError> {
    let keys: Vec<String> = match names {
        Some(names) => {
            let foods = names.iter().filter_map(|name| Food::named(name));
            foods.map(|food| food.plain().key()).collect()
        }
        None => {
            let missing = missing_staples(store)?.into_iter();
            missing.map(|staple| staple.key).collect()
        }
    };
    keys.iter().try_for_each(|key| store.note_staple_asked(key))
}
