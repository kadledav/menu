//! What is at home and for which dinners it lasts.
//!
//! Every dinner takes what it needs, the first one first, from the amounts that
//! were bought; one that needs more than is left lacks the difference. When
//! dinners change their days or are called off, what was not eaten waits for the
//! next one. What is ticked and not moved here yet is at home as well, but only
//! for the dinners of its week. Which dinner takes what is worked out from the
//! plan every time; `settle` writes down what is left when more is moved here.

use std::collections::{BTreeMap, HashMap};

use jiff::ToSpan;
use jiff::civil::Date;
use serde::Serialize;

use crate::amounts::{Amounts, add as add_amounts, covers, less};
use crate::department::Department;
use crate::error::AppError;
use crate::food::{Food, basic_name, shown_name};
use crate::ingredient::parse_lines;
use crate::need::{Need, is_sold, needs_of};
use crate::store::{BoughtFor, Known, PANTRY_NAME_CHARS, PantryItem, PlanDay, Store, Tick};
use crate::supply::{SOME, Supply, Taken, has_a_spoon};
use crate::text::{fold, whole_words};

/// How long food that is most likely gone stays in the list.
const SHOWN_AFTER_DAYS: i64 = 14;
/// How long after the dinner it was bought for food that was not eaten waits
/// for another one. Nothing lasts for ever.
const WAITS_DAYS: i64 = 14;
/// The same for meat and fish. Nobody cooks a dinner from chicken of the last week,
/// so the list has to ask for another one.
const MEAT_WAITS_DAYS: i64 = 3;
/// The same for what is in the freezer.
const FROZEN_WAITS_DAYS: i64 = 180;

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
    pub frozen: bool,
}

/// What is most likely gone is there only when it could have kept: nobody looks
/// for the fish of the last week, unless nobody cooked it.
pub fn foods(store: &Store, today: Date) -> Result<Vec<StockedFood>, AppError> {
    let oldest = today.saturating_sub(SHOWN_AFTER_DAYS.days());
    let placements = store.placements()?;
    let keeps =
        |item: &PantryItem| Department::placed(&placements, &item.food.key(), &item.name).keeps();
    let mut stocked = Stock::of(store)?.foods;
    stocked.retain(|stocked| {
        let last_day = stocked.shown_until();
        last_day >= today
            || (last_day >= oldest && (keeps(&stocked.item) || stocked.is_wasted(today)))
    });
    stocked.sort_by_cached_key(|stocked| fold(&stocked.item.name));
    Ok(stocked
        .into_iter()
        .map(|stocked| StockedFood {
            until: stocked.last_use().map(|_| stocked.shown_until()),
            dinners: stocked
                .uses
                .iter()
                .filter(|used| used.date >= today)
                .count(),
            waits: stocked.item.bought_for.is_some() && stocked.last_use().is_none(),
            likely_gone: stocked.shown_until() < today,
            id: stocked.item.id,
            revision: stocked.item.revision,
            name: basic_name(&stocked.item.name),
            use_up: stocked.item.use_up,
            frozen: stocked.item.frozen,
        })
        .collect())
}

/// Forgets what `foods` never shows any more.
pub fn forget_gone(store: &Store, today: Date) -> Result<(), AppError> {
    let forgotten = |waits: i64| today.saturating_sub((waits + SHOWN_AFTER_DAYS).days());
    store.forget_pantry_before(forgotten(WAITS_DAYS), forgotten(FROZEN_WAITS_DAYS))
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
        let same = food.and_then(|food| stock.same(&food)?.left_on(today));
        store.add_to_pantry(name, same.is_some_and(|left| !left.is_used_up()))?;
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
    let left = still_there.then(|| BoughtFor {
        since: today,
        supply: Supply::for_dinners(1),
        until: today,
    });
    store.change_pantry(id, revision, use_up, left.as_ref())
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
        .filter_map(|same| shown_name(same.iter().map(String::as_str)));
    let mut found: Vec<String> = best.collect();
    found.sort_by_cached_key(|name| fold(name));
    Ok(found)
}

/// The day that food from the shop counts as bought for, see `BoughtFor::until`: `told` is
/// what was known when somebody bought it, `planned` the last dinner that is to have it
/// by the plan of today. Meat is no fresher for a dinner that was moved.
pub fn day_bought_for(
    placements: &HashMap<String, String>,
    (key, name): (&str, &str),
    told: Option<Date>,
    planned: Option<Date>,
) -> Option<Date> {
    if Department::is_meat(placements, key, name) {
        told.or(planned)
    } else {
        planned.or(told)
    }
}

/// Is it meat that waited too long since the day it was bought for? It is not counted
/// together with fresh one, or it would pass for fresh, too.
pub fn is_too_old(
    placements: &HashMap<String, String>,
    (key, name): (&str, &str),
    bought_for: Date,
    today: Date,
) -> bool {
    Department::is_meat(placements, key, name)
        && bought_for.saturating_add(MEAT_WAITS_DAYS.days()) < today
}

/// Writes down a food moved here from shopping: as much as `supply` says, and the
/// last of its dinners is planned for `until`. To be called when all that is here
/// is settled.
pub fn buy(
    store: &Store,
    name: &str,
    food: &Food,
    supply: &Supply,
    until: Date,
    today: Date,
) -> Result<(), AppError> {
    let placements = store.placements()?;
    let left = store
        .pantry()?
        .into_iter()
        .find(|item| item.food == *food && keeps_until(item, &placements) >= today)
        .and_then(|item| item.bought_for)
        .filter(|left| left.supply.is_any());
    if left.is_some() && is_too_old(&placements, (&food.key(), name), until, today) {
        return Ok(());
    }
    let is_meat = Department::is_meat(&placements, &food.key(), name);
    let until = if supply.is_used_up() {
        // All of it is eaten already.
        until.min(today.saturating_sub(1.day()))
    } else {
        // Whoever puts it away has it in hand, however old the plan for it is. But that
        // makes no meat any fresher.
        if is_meat { until } else { until.max(today) }
    };
    // What is eaten makes nothing fresher: that may have been from the freezer.
    let is_more = left.as_ref().is_some_and(|left| !left.supply.is_used_up());
    let mut together = BoughtFor {
        since: today,
        supply: supply.clone(),
        until,
    };
    if let Some(left) = &left {
        together.supply.add(&left.supply);
        if is_more {
            together.until = left.until.max(until);
        }
    }
    store.stock(name, food, &together, is_more)
}

/// The food at home and in the baskets, and what the planned dinners take of it.
#[derive(Debug)]
pub struct Stock {
    foods: Vec<Stocked>,
    /// By the day of the dinner and the key of the food.
    shares: HashMap<(Date, String), Share>,
    /// What was ticked before those dinners took any of it.
    ticks: Vec<Ticked>,
}

/// What is ticked and the last day it does for a dinner of its week.
#[derive(Debug, Clone)]
struct Ticked {
    tick: Tick,
    keeps_until: Date,
}

impl Ticked {
    fn new(tick: Tick, placements: &HashMap<String, String>) -> Self {
        let last_dinner = tick
            .last_dinner
            .filter(|_| Department::is_meat(placements, &tick.key, &tick.name));
        Self {
            keeps_until: last_dinner.map_or(Date::MAX, |last| {
                last.saturating_add(MEAT_WAITS_DAYS.days())
            }),
            tick,
        }
    }
}

/// Bought food that no planned dinner takes.
#[derive(Debug)]
pub struct Left {
    pub key: String,
    pub name: String,
    /// It is marked to be used up already.
    pub use_up: bool,
}

/// Where a dinner has a food from. All the amounts are in the units of the recipe.
#[derive(Debug, Clone)]
pub struct Share {
    /// What it takes of the food at home.
    pub home: Amounts,
    /// What it needs on top of that and of what somebody said they have; none when
    /// that is everything.
    pub rest: Option<Amounts>,
    /// What it takes of what is ticked for its week, when it does.
    pub basket: Option<Amounts>,
    /// What is still to be bought, when anything is; empty for just some of the food.
    pub lacks: Option<Amounts>,
    /// What somebody said they have for this dinner.
    pub had: Option<Amounts>,
}

impl Share {
    /// When there is nothing for the dinner.
    fn none(need: &Need) -> Self {
        Self {
            home: Amounts::new(),
            rest: Some(need.amounts.clone()),
            basket: None,
            lacks: Some(need.amounts.clone()),
            had: None,
        }
    }

    fn all_home(need: &Need) -> Self {
        Self {
            home: need.amounts.clone(),
            rest: None,
            lacks: None,
            ..Self::none(need)
        }
    }

    /// How much of it is at home or in the basket?
    pub fn here(&self) -> Amounts {
        let mut here = self.home.clone();
        add_amounts(&mut here, &self.basket.clone().unwrap_or_default());
        here
    }
}

#[derive(Debug, Clone)]
struct Stocked {
    item: PantryItem,
    /// The last day it is worth anything, eaten or not; `Date::MAX` for food that
    /// is there until somebody removes it.
    keeps_until: Date,
    /// Meat or fish: neither lasts nor is forgotten when nobody cooks it.
    spoils_soon: bool,
    /// The dinners that take of it, in order. Not followed for food without a
    /// date.
    uses: Vec<Use>,
}

#[derive(Debug, Clone)]
struct Use {
    date: Date,
    /// How much there is after that dinner.
    left: Supply,
    /// Does it do for the dinner whatever that needs?
    is_whatever: bool,
}

/// The last day a food is worth anything, eaten or not.
fn keeps_until(item: &PantryItem, placements: &HashMap<String, String>) -> Date {
    let Some(bought_for) = &item.bought_for else {
        return Date::MAX;
    };
    let waits = if item.frozen {
        FROZEN_WAITS_DAYS
    } else if Department::is_meat(placements, &item.food.key(), &item.name) && !item.use_up {
        MEAT_WAITS_DAYS
    } else {
        WAITS_DAYS
    };
    bought_for.until.saturating_add(waits.days())
}

impl Stocked {
    fn new(item: PantryItem, placements: &HashMap<String, String>) -> Self {
        Self {
            keeps_until: keeps_until(&item, placements),
            spoils_soon: Department::is_meat(placements, &item.food.key(), &item.name),
            item,
            uses: Vec::new(),
        }
    }

    /// Is it meat that no dinner came for? Somebody may still have it.
    fn is_wasted(&self, today: Date) -> bool {
        self.spoils_soon && self.keeps_until < today && self.last_use().is_none()
    }

    /// The day the last of it is eaten, when that is planned. What rounding left may
    /// still be less to buy for a later dinner, but does for none.
    fn last_use(&self) -> Option<Date> {
        let bought_for = self.item.bought_for.as_ref()?;
        if bought_for.supply.is_used_up() {
            return Some(bought_for.until);
        }
        let mut uses = self.uses.iter();
        uses.find(|used| used.left.is_used_up())
            .map(|used| used.date)
    }

    /// The last day it does for a dinner.
    fn last_day(&self) -> Date {
        self.last_use().unwrap_or(self.keeps_until)
    }

    /// The last day a dinner may have any of it, also when that is just what rounding
    /// left. What a planned dinner still takes is not gone.
    fn shown_until(&self) -> Date {
        let last = self.uses.last().map(|last| last.date);
        last.max(Some(self.last_day())).unwrap_or(self.keeps_until)
    }

    /// How much of it is there for the dinners from this day on; `None` when it is
    /// not counted.
    fn left_on(&self, date: Date) -> Option<Supply> {
        let bought_for = self.item.bought_for.as_ref()?;
        if self.keeps_until < date {
            return Some(Supply::default());
        }
        let last = self.uses.iter().rev().find(|used| used.date < date);
        Some(last.map_or(&bought_for.supply, |last| &last.left).clone())
    }

    /// Gives a dinner what it asks for, or a part of it.
    fn take(&mut self, date: Date, asked: &Amounts) -> Amounts {
        let Some(bought_for) = &self.item.bought_for else {
            return asked.clone();
        };
        let last = self.uses.last();
        let is_first = last.is_none_or(|last| last.date != date);
        if last.is_some_and(|last| !is_first && last.is_whatever) {
            return asked.clone();
        }
        let mut left = last.map_or(&bought_for.supply, |last| &last.left).clone();
        let (taken, is_whatever) = match left.take(asked, is_first) {
            Taken::Whatever => (asked.clone(), true),
            Taken::Amounts(taken) => (taken, false),
        };
        if !taken.is_empty() {
            self.uses.retain(|used| used.date != date);
            self.uses.push(Use {
                date,
                left,
                is_whatever,
            });
        }
        taken
    }
}

/// What is ticked for a week while its dinners take from it.
struct Basket {
    tick: Tick,
    keeps_until: Date,
    /// What the dinners of the week that did not take anything yet need.
    waiting: Amounts,
    waiting_dinners: u32,
    /// Does it have some for each of those dinners?
    is_for_all: bool,
    left: Amounts,
    left_dinners: u32,
}

impl Basket {
    fn new(ticked: Ticked, needs: &[Need]) -> Self {
        let Ticked { tick, keeps_until } = ticked;
        let mut basket = Self {
            keeps_until,
            waiting: Amounts::new(),
            waiting_dinners: 0,
            is_for_all: false,
            left: tick.amounts.clone(),
            left_dinners: tick.dinners.unwrap_or(u32::MAX),
            tick,
        };
        for need in needs {
            if basket.is_for(need) {
                add_amounts(&mut basket.waiting, &need.amounts);
                basket.waiting_dinners += 1;
            }
        }
        basket.is_for_all = basket.waiting_dinners <= basket.left_dinners;
        basket
    }

    fn is_for(&self, need: &Need) -> bool {
        self.tick.key == need.key
            && need.date >= self.tick.since
            && need.date >= self.tick.week
            && need.date < self.tick.week.saturating_add(7.days())
            && need.date <= self.keeps_until
    }

    fn spoils_soon(&self) -> bool {
        self.keeps_until < Date::MAX
    }

    /// Is there a spoon of it, when the dinner needs one?
    fn has_spoons(&self, need: &Need) -> bool {
        let mut spoons = need.amounts.keys().filter(|unit| !is_sold(unit));
        spoons.all(|unit| self.tick.amounts.contains_key(unit))
    }

    /// What the dinner has to ask for elsewhere. What is ticked does for no other
    /// week, so all of it goes to the dinners of its own; what is too much for it
    /// the first of them take from the kitchen, of meat the last ones.
    fn too_much(&self, need: &Need) -> Amounts {
        // Which piece of meat was eaten must not depend on what is planned later: only
        // one of them is still good.
        let waiting = if self.spoils_soon() {
            &need.amounts
        } else {
            &self.waiting
        };
        let more = less(waiting, &self.left);
        let mut asked = need.asked();
        asked.retain(|unit, amount| {
            if unit == SOME {
                let mut spoons = need.amounts.clone();
                spoons.retain(|unit, _| !is_sold(unit));
                return self.left_dinners < self.waiting_dinners
                    || !self.has_spoons(need)
                    || !(self.is_for_all || covers(&self.left, &spoons));
            }
            let more = more.get(unit).copied().unwrap_or_default();
            *amount = amount.min(more);
            more > 0.0
        });
        asked
    }

    /// Gives the dinner this, or as much of it as there is. Returns what it gave
    /// and what is missing.
    fn take(&mut self, need: &Need, rest: &Amounts) -> (Option<Amounts>, Option<Amounts>) {
        let has_a_spoon = has_a_spoon(&self.left);
        let mut missing = less(rest, &self.left);
        let taken = less(rest, &missing);
        self.left = less(&self.left, &taken);
        let has_any = has_a_spoon || taken.keys().any(|unit| is_sold(unit));
        let has_spoons = has_any || (self.is_for_all && self.has_spoons(need));
        if has_spoons {
            // Nobody buys more oil because of one more spoon of it.
            missing.retain(|unit, _| is_sold(unit));
        }
        // Of what was bought by an amount and is eaten there is not just some, either.
        let is_eaten = !has_spoons && self.tick.amounts.keys().any(|unit| is_sold(unit));
        let is_lacking = !missing.is_empty() || (rest.is_empty() && is_eaten);
        let missing = is_lacking.then_some(missing);
        let is_any = !taken.is_empty() || missing.is_none();
        self.left_dinners = self.left_dinners.saturating_sub(is_any.into());
        (is_any.then_some(taken), missing)
    }

    /// Once all are served: whoever lacks only a spoon is one of the dinners it was
    /// bought for, when it took a part of the spoons or one of them did not take
    /// anything.
    fn give_a_spoon(&mut self, share: &mut Share) {
        let is_spoon = |lacks: &Amounts| !lacks.keys().any(|unit| is_sold(unit));
        let is_new = share.basket.is_none();
        if (!is_new || self.left_dinners > 0) && share.lacks.as_ref().is_some_and(is_spoon) {
            self.left_dinners = self.left_dinners.saturating_sub(is_new.into());
            add_amounts(
                share.basket.get_or_insert_default(),
                &share.lacks.take().unwrap_or_default(),
            );
        }
    }

    fn pass(&mut self, need: &Need) {
        self.waiting = less(&self.waiting, &need.amounts);
        self.waiting_dinners -= 1;
    }
}

impl Stock {
    pub fn of(store: &Store) -> Result<Self, AppError> {
        Self::planned(store, &store.plan()?)
    }

    /// As it would be with this plan, its days in any order.
    pub fn planned(store: &Store, plan: &[PlanDay]) -> Result<Self, AppError> {
        let placements = store.placements()?;
        let pantry = store.pantry()?.into_iter();
        let foods = pantry.map(|item| Stocked::new(item, &placements)).collect();
        let ticks = store.ticks()?.into_iter();
        let mut stock = Self {
            foods,
            shares: HashMap::new(),
            ticks: ticks.map(|tick| Ticked::new(tick, &placements)).collect(),
        };
        let had = store.had()?;
        let had = had.iter().flat_map(|had| {
            let dinners = had.dinners.iter();
            dinners.map(|dinner| ((dinner.date, dinner.meal_id, had.key.as_str()), dinner))
        });
        let had: HashMap<_, _> = had.collect();
        let bought = stock.foods.iter();
        let since = bought
            .filter_map(|food| Some(food.item.bought_for.as_ref()?.since))
            .chain(stock.ticks.iter().map(|ticked| ticked.tick.since))
            .chain(had.values().map(|dinner| dinner.date))
            .min();
        // Without any of these there is only food that is never followed.
        let mut days: Vec<&PlanDay> = plan
            .iter()
            .filter(|day| since.is_some_and(|since| day.date >= since))
            .collect();
        days.sort_unstable_by_key(|day| day.date);
        let had_by = |need: &Need| {
            let dinner = had.get(&(need.date, need.meal_id, need.key.as_str()));
            dinner.map(|dinner| &dinner.on_top_of)
        };
        let all = needs_of(store, days.into_iter())?;
        // What they have themselves takes nothing of what was bought.
        let needs: Vec<Need> = all
            .iter()
            .map(|need| match had_by(need) {
                Some(there) => need.at_most(there),
                None => need.clone(),
            })
            .filter(|need| !need.asked().is_empty())
            .collect();
        let ticks = stock.ticks.iter().cloned();
        let mut baskets: Vec<Basket> = ticks.map(|tick| Basket::new(tick, &needs)).collect();
        for need in &needs {
            let basket = baskets.iter_mut().find(|basket| basket.is_for(need));
            stock.serve(need, basket);
        }
        for need in &needs {
            let basket = baskets.iter_mut().find(|basket| basket.is_for(need));
            if let (Some(basket), Some(share)) =
                (basket, stock.shares.get_mut(&(need.date, need.key.clone())))
            {
                basket.give_a_spoon(share);
            }
        }
        for need in all.iter().filter(|need| had_by(need).is_some()) {
            stock.serve_had(need);
        }
        Ok(stock)
    }

    /// Finds the food for a dinner.
    fn serve(&mut self, need: &Need, basket: Option<&mut Basket>) {
        let food = Food::from_key(&need.key);
        let is_older_at_home = |basket: &Basket| {
            let mut fitting = self.fitting(&food, need.date).into_iter();
            fitting.any(|index| self.foods[index].keeps_until <= basket.keeps_until)
        };
        let asked = match &basket {
            // The meat that is bad first is eaten first.
            Some(basket) if !basket.spoils_soon() || !is_older_at_home(basket) => {
                basket.too_much(need)
            }
            _ => need.asked(),
        };
        let mut given = self.take(&food, need.date, &asked);
        if need.is_vague() && given.keys().any(|unit| is_sold(unit)) {
            // Who has some of it by an amount has a spoon of it, too.
            given.insert(SOME.to_owned(), 1.0);
        }
        let home = need.part(&given);
        let rest = Some(less(&need.amounts, &home));
        let rest = rest.filter(|_| !less(&need.asked(), &given).is_empty());
        let (basket, lacks) = match (basket, &rest) {
            (Some(basket), Some(rest)) => {
                let taken = basket.take(need, rest);
                basket.pass(need);
                taken
            }
            (Some(basket), None) => {
                basket.pass(need);
                (None, None)
            }
            (None, rest) => (None, rest.clone()),
        };
        let share = Share {
            home,
            rest,
            basket,
            lacks,
            had: None,
        };
        self.shares.insert((need.date, need.key.clone()), share);
    }

    /// What the food at home gives to a dinner that asks for this. What is there of
    /// foods written together as one does for them once; of the rest all have to be
    /// there, and nothing is taken of one without the others.
    fn take(&mut self, food: &Food, date: Date, asked: &Amounts) -> Amounts {
        let parts = food.parts();
        let mut whole = self.fitting(&parts[0], date);
        whole.retain(|index| {
            let there = &self.foods[*index].item.food;
            parts.iter().all(|part| there.does_for(part))
        });
        let mut given = self.take_of(&whole, date, asked);
        let rest = less(asked, &given);
        if parts.len() > 1 && !rest.is_empty() {
            let before = self.foods.clone();
            let take_each = |stock: &mut Self, asked: Amounts| {
                parts.iter().fold(asked, |asked, part| {
                    stock.take_of(&stock.fitting(part, date), date, &asked)
                })
            };
            let all_have = take_each(self, rest);
            self.foods = before;
            add_amounts(&mut given, &take_each(self, all_have));
        }
        given
    }

    fn take_of(&mut self, foods: &[usize], date: Date, asked: &Amounts) -> Amounts {
        let mut missing = asked.clone();
        for index in foods {
            if missing.is_empty() {
                break;
            }
            let taken = self.foods[*index].take(date, &missing);
            missing = less(&missing, &taken);
        }
        less(asked, &missing)
    }

    /// The foods that do for a dinner: the very same one first, then what does not
    /// run out.
    fn fitting(&self, food: &Food, date: Date) -> Vec<usize> {
        let is_there = |stocked: &Stocked| {
            let since = stocked.item.bought_for.as_ref().map(|left| left.since);
            since.is_none_or(|since| since <= date) && date <= stocked.keeps_until
        };
        let mut fitting: Vec<usize> = (0..self.foods.len())
            .filter(|index| {
                let stocked = &self.foods[*index];
                is_there(stocked) && stocked.item.food.does_for(food)
            })
            .collect();
        fitting.sort_unstable_by_key(|index| {
            let item = &self.foods[*index].item;
            (item.food != *food, item.bought_for.is_some(), item.id)
        });
        fitting
    }

    /// The rest of a food for a dinner that somebody said they have.
    fn serve_had(&mut self, need: &Need) {
        let id = (need.date, need.key.clone());
        let part = self.shares.remove(&id);
        let share = if self.lasts_until(&Food::from_key(&need.key)) == Some(Date::MAX) {
            Share::all_home(need)
        } else if let Some(part) = part {
            let mut had = less(&need.amounts, &part.home);
            had = less(&had, &part.rest.clone().unwrap_or_default());
            Share {
                had: Some(had).filter(|had| !had.is_empty()),
                ..part
            }
        } else {
            Share {
                rest: None,
                lacks: None,
                had: Some(need.amounts.clone()),
                ..Share::none(need)
            }
        };
        self.shares.insert(id, share);
    }

    /// Where a planned dinner has a food from.
    pub fn share(&self, need: &Need) -> Share {
        let known = self.shares.get(&(need.date, need.key.clone()));
        if let Some(known) = known {
            return known.clone();
        }
        // From before anything that is followed was bought.
        match self.lasts_until(&Food::from_key(&need.key)) == Some(Date::MAX) {
            true => Share::all_home(need),
            false => Share::none(need),
        }
    }

    /// Writes down what is left of the counted food today, so that the dinners
    /// before do not matter any more.
    pub fn settle(&self, store: &Store, today: Date) -> Result<(), AppError> {
        // Meat that nobody cooked stays as it is, to be told from what was eaten.
        for stocked in self.foods.iter().filter(|food| !food.is_wasted(today)) {
            if let Some(bought_for) = &stocked.item.bought_for
                && let Some(supply) = stocked.left_on(today)
            {
                let until = if supply.is_used_up() {
                    stocked.last_day()
                } else {
                    bought_for.until
                };
                let left = BoughtFor {
                    since: today,
                    supply,
                    until,
                };
                store.settle_pantry(stocked.item.id, &left)?;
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

    /// Is there some of the food that day?
    pub fn covers(&self, food: &Food, date: Date) -> bool {
        self.lasts_until(food).is_some_and(|until| date <= until)
    }

    /// Is what is ticked still good for a dinner of that day? Not when it is meat that
    /// was bought for days long before.
    pub fn is_basket_good(&self, tick: &Tick, date: Date) -> bool {
        let is_it = |ticked: &&Ticked| ticked.tick.week == tick.week && ticked.tick.key == tick.key;
        let known = self.ticks.iter().find(is_it);
        known.is_none_or(|ticked| date <= ticked.keeps_until)
    }

    /// Would what is there that day do for a dinner that asks for this and is not
    /// planned yet?
    pub fn would_do(&self, food: &Food, asked: &Amounts, date: Date) -> bool {
        self.covers(food, date)
            && food.parts().iter().all(|part| {
                let mut missing = asked.clone();
                for stocked in &self.foods {
                    if date > stocked.last_day() || !stocked.item.food.does_for(part) {
                        continue;
                    }
                    let taken = match stocked.left_on(date) {
                        None => Taken::Whatever,
                        Some(mut left) => left.take(&missing, true),
                    };
                    missing = match taken {
                        Taken::Whatever => Amounts::new(),
                        Taken::Amounts(taken) => less(&missing, &taken),
                    };
                }
                missing.is_empty()
            })
    }

    /// Bought food that is left when all the planned dinners took theirs. What was for a
    /// day long gone is not asked about, nor is what waits in the freezer.
    pub fn left_over(&self, today: Date) -> Vec<Left> {
        let is_recent = |last_dinner: Date| last_dinner >= today.saturating_sub(1.day());
        let at_home = self.foods.iter().filter(|stocked| {
            let bought_for = stocked.item.bought_for.as_ref();
            let recent = bought_for.filter(|left| is_recent(left.until));
            let last = stocked.uses.last().map(|last| &last.left);
            let left = recent.map(|bought_for| last.unwrap_or(&bought_for.supply));
            !stocked.item.frozen && left.is_some_and(|left| !left.is_little())
        });
        let mut left: Vec<Left> = at_home
            .map(|stocked| Left {
                key: stocked.item.food.key(),
                name: basic_name(&stocked.item.name),
                use_up: stocked.item.use_up,
            })
            .collect();
        for Ticked { tick, .. } in &self.ticks {
            // Without its last dinner nothing is known of the plans for it.
            let is_left =
                tick.last_dinner.is_some_and(is_recent) && !self.left_in_basket(tick).is_little();
            if is_left && !left.iter().any(|known| known.key == tick.key) {
                left.push(Left {
                    key: tick.key.clone(),
                    name: basic_name(&tick.name),
                    use_up: false,
                });
            }
        }
        left
    }

    /// How much of what is ticked the dinners of its week leave.
    fn left_in_basket(&self, tick: &Tick) -> Supply {
        let week = tick.week..tick.week.saturating_add(7.days());
        let is_taker =
            |date: Date, key: &str| key == tick.key && date >= tick.since && week.contains(&date);
        let shares = self.shares.iter();
        let shares = shares.filter(|((date, key), _)| is_taker(*date, key));
        let taken: Vec<&Amounts> = shares
            .filter_map(|(_, share)| share.basket.as_ref())
            .collect();
        let eaten = u32::try_from(taken.len()).unwrap_or(u32::MAX);
        let dinners = tick.dinners.unwrap_or(u32::MAX).saturating_sub(eaten);
        let mut amounts = tick.amounts.clone();
        amounts.retain(|unit, _| is_sold(unit));
        if amounts.is_empty() {
            return Supply::for_dinners(dinners);
        }
        for part in taken {
            amounts = less(&amounts, part);
        }
        Supply {
            dinners: 0,
            amounts,
            measured: dinners,
        }
    }

    /// Names of what a dinner that needs these foods would use up of the food
    /// that is to be used up.
    pub fn used_up_by(&self, foods: &[Food], date: Date) -> Vec<String> {
        let parts: Vec<Food> = foods.iter().flat_map(Food::parts).collect();
        self.foods
            .iter()
            .filter(|stocked| stocked.item.use_up && date <= stocked.last_day())
            .filter(|stocked| parts.iter().any(|part| stocked.item.food.does_for(part)))
            .map(|stocked| basic_name(&stocked.item.name))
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

    /// Broccoli for one dinner.
    fn one_piece() -> Supply {
        Supply {
            dinners: 0,
            amounts: [("ks".to_owned(), 1.0)].into(),
            measured: 1,
        }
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
                ingredients: "1 čerstvá brokolice\n1 sýr".to_owned(),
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
            buy(
                &self.store,
                "brokolice",
                &broccoli,
                &one_piece(),
                until,
                today,
            )
            .expect("bought");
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

    #[test]
    fn meat_that_is_too_old_does_not_count_together_with_fresh_one() {
        let store = Store::in_memory().expect("in-memory database");
        let salmon = Supply {
            dinners: 0,
            amounts: [("g".to_owned(), 300.0)].into(),
            measured: 1,
        };
        let put_away = |until| {
            let losos = food("losos");
            buy(&store, "losos", &losos, &salmon, day(until), day(0)).expect("bought");
        };
        let there = || {
            let bought_for = store.pantry().expect("a pantry").remove(0).bought_for;
            let bought_for = bought_for.expect("bought for a dinner");
            (bought_for.supply.amounts["g"], bought_for.until)
        };
        put_away(1);
        // Four days after its dinner, from the basket of the week before.
        put_away(-4);
        assert_eq!(there(), (300.0, day(1)));
        put_away(-3);
        assert_eq!(there(), (600.0, day(1)));
    }

    #[test]
    fn what_was_eaten_from_the_freezer_makes_no_meat_fresher() {
        let store = Store::in_memory().expect("in-memory database");
        let salmon = Supply {
            dinners: 0,
            amounts: [("g".to_owned(), 300.0)].into(),
            measured: 1,
        };
        let losos = food("losos");
        let eaten = BoughtFor {
            since: day(20),
            supply: Supply {
                measured: 0,
                amounts: [("g".to_owned(), 5.0)].into(),
                ..salmon.clone()
            },
            until: day(20),
        };
        store
            .stock("losos", &losos, &eaten, false)
            .expect("stocked");
        buy(&store, "losos", &losos, &salmon, day(15), day(15)).expect("bought");
        let there = store.pantry().expect("a pantry").remove(0).bought_for;
        assert_eq!(there.expect("bought for a dinner").until, day(15));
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
        for name in ["ryby", "brokolice", "těstoviny", "krabička z komory"] {
            buy(&store, name, &food(name), &one_piece(), day(0), day(-2)).expect("bought");
        }
        let cook = MealData {
            name: "Ryby".to_owned(),
            servings: 4,
            minutes: None,
            kids_eat: true,
            ingredients: "1 ryby".to_owned(),
            steps: String::new(),
        };
        let cook = store.add_meal(&cook).expect("added");
        // Where the household put it counts, too.
        let key = food("krabička z komory").key();
        store.place(&key, "pantry").expect("placed");
        let names = |today| -> Vec<String> {
            let gone = asked(&store, today).into_iter().filter(|food| food.3);
            gone.map(|food| food.0).collect()
        };
        // Fish that nobody cooked may be there or not.
        assert_eq!(names(3), [] as [&str; 0]);
        assert_eq!(names(4), ["ryby"]);
        // A look into the kitchen on the way changes nothing.
        let stock = Stock::of(&store).expect("a stock");
        stock.settle(&store, day(10)).expect("settled");
        assert_eq!(names(14), ["ryby"]);
        assert_eq!(names(15), ["krabička z komory", "ryby", "těstoviny"]);
        // Once it was eaten, nobody looks for it.
        let dinner = PlanDay {
            date: day(0),
            who: Who::Family,
            meal_id: Some(cook),
            revision: 0,
            portions: None,
        };
        store.set_day(&dinner).expect("planned");
        assert_eq!(names(4), [] as [&str; 0]);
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
            ingredients: "1 těstoviny".to_owned(),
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
        buy(
            &store,
            "těstoviny",
            &food("těstoviny"),
            &one_piece(),
            day(0),
            day(-2),
        )
        .expect("bought");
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
    fn meat_waits_for_days_and_from_the_freezer_for_months() {
        let store = Store::in_memory().expect("in-memory database");
        let chicken = food("kuřecí prsa");
        let lasts = || {
            let stock = Stock::of(&store).expect("a stock");
            stock.lasts_until(&chicken).expect("some of it")
        };
        let shop = |until, today| {
            let stock = Stock::of(&store).expect("a stock");
            stock.settle(&store, day(today)).expect("settled");
            let (until, today) = (day(until), day(today));
            buy(&store, "kuřecí prsa", &chicken, &one_piece(), until, today).expect("bought");
        };
        shop(0, -1);
        assert_eq!(lasts(), day(MEAT_WAITS_DAYS));
        let id = store.pantry().expect("a pantry")[0].id;
        // Somebody wants to use it up soon, so they know of it.
        store.mark_in_pantry(id, true, false).expect("marked");
        assert_eq!(lasts(), day(WAITS_DAYS));
        store.mark_in_pantry(id, false, true).expect("marked");
        assert_eq!(lasts(), day(FROZEN_WAITS_DAYS));
        let shown = &foods(&store, day(100)).expect("foods")[0];
        assert!(shown.frozen && shown.waits && !shown.likely_gone);
        forget_gone(&store, day(100)).expect("forgotten");
        assert_eq!(store.pantry().expect("a pantry").len(), 1);
        forget_gone(&store, day(FROZEN_WAITS_DAYS + SHOWN_AFTER_DAYS + 1)).expect("forgotten");
        assert!(store.pantry().expect("a pantry").is_empty());

        // What was too old is not added to what is bought.
        shop(0, -1);
        shop(8, 7);
        let known = store.pantry().expect("a pantry");
        let bought_for = known[0].bought_for.as_ref().expect("a date");
        assert_eq!(
            (bought_for.supply.amounts["ks"], bought_for.until),
            (1.0, day(8))
        );
        // Where the household looks for it counts, too.
        store.place(&chicken.key(), "frozen").expect("placed");
        assert_eq!(lasts(), day(8 + WAITS_DAYS));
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
            buy(
                &kitchen.store,
                name,
                &food(name),
                &one_piece(),
                day(5),
                day(0),
            )
            .expect("bought");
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
            let bought_for = pantry[0].bought_for.as_ref();
            (
                bought_for.map(|bought_for| (bought_for.supply.amounts["ks"], bought_for.until)),
                pantry[0].revision,
            )
        };
        for offset in [1, 2, 3] {
            kitchen.plan(offset);
        }
        kitchen.buy(2, 0);
        assert_eq!(state(), (Some((1.0, day(2))), 1));
        kitchen.buy(1, 0);
        assert_eq!(state(), (Some((2.0, day(2))), 2));
        // One of the two was eaten on the first day.
        kitchen.buy(3, 2);
        assert_eq!(state(), (Some((2.0, day(3))), 3));
        // Nothing is left of these.
        kitchen.buy(9, 8);
        assert_eq!(state(), (Some((1.0, day(9))), 4));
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
