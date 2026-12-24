//! The shopping list of a week: ingredients of the planned meals, added up,
//! what somebody added by hand, and what of it was already bought.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use jiff::ToSpan;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::amounts::{Amounts, add, at_least, covers, less};
use crate::dates::{days_between, monday_of};
use crate::department::Department;
use crate::error::AppError;
use crate::food::{self, Food, best_name};
use crate::ingredient::{Quantity, Unit, parse_lines};
use crate::need::{Need, is_sold, needs_of};
use crate::own::{self, Wish};
use crate::stock::{self, Share, Stock};
use crate::store::{
    Brought, Had, HadDinner, OwnItem, PANTRY_NAME_CHARS, PlanDay, Purchase, Store, Tick, Twice,
};
use crate::supply::{SOME, Supply};
use crate::text::{fold, whole_words};

mod eaten;

pub use eaten::{eat, give_back, is_remembered};

/// How long somebody is reminded of ticked things that were not put away. Food
/// bought for a dinner is gone by then.
const REMINDED_DAYS: i32 = 28;

#[derive(Debug, Serialize)]
pub struct List {
    /// The same food is there more than once when a part of it is at home or
    /// bought and more is needed: to buy, bought, had, at home.
    pub items: Vec<Item>,
    /// Meals planned from today on that have no ingredients written down.
    pub without_ingredients: Vec<MealName>,
    /// Names of what the family's own meals need and most kitchens have all the time,
    /// the most used ones first: to be asked once whether this one does. Only when
    /// something is to be bought for dinners.
    pub staples: Vec<String>,
    /// Mondays of the weeks before this one with ticked things that nobody put
    /// away.
    pub not_put_away: Vec<Date>,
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
    /// to what can be bought. Less what of it is bought already.
    pub quantity: Option<String>,
    /// What of it is for dinners, when some of it was added by hand.
    pub dinner_quantity: Option<String>,
    pub department: Department,
    /// What the recipes of the dinners add up to without what is at home, but with
    /// what is bought already.
    pub need: Amounts,
    /// The days of those dinners.
    pub days: Vec<Date>,
    /// Empty for something bought that no dinner ahead needs any more.
    pub meals: Vec<String>,
    /// Is it here, wholly or partly, because of dinners? By its key it is then
    /// moved to the food at home.
    pub for_dinners: bool,
    /// What of it was added by hand.
    pub own: Vec<Wish>,
    /// With the rest of something: what of `need` is bought already.
    pub already: Option<Already>,
    /// The changes that ticked it; to be sent back when it is unticked.
    pub marks: Vec<String>,
    pub at_home: bool,
    /// Ticked, that is bought or `had`.
    pub bought: bool,
    /// Somebody said that this time they have it at home. That holds for the
    /// dinners it was said for and is nothing to be put away.
    pub had: bool,
    /// What of a line to buy belongs to a shopping for tonight only.
    pub tonight: Option<Tonight>,
    /// To buy, though somebody said that they have it. That was some time or some
    /// dinners ago, so they may know better.
    pub maybe_home: bool,
    /// Salt or the like, and nobody was asked yet whether they always have it.
    #[serde(skip)]
    pub is_unasked: bool,
    /// What of `need` this line is about.
    #[serde(skip)]
    part: Amounts,
}

/// The part of a line for the dinner of today and what was added by hand. That
/// has no day, so it is wanted by the next shopping, whatever that is for.
#[derive(Debug, Default, Serialize)]
pub struct Tonight {
    pub need: Amounts,
    /// Today, or none when no dinner of today needs it.
    pub days: Vec<Date>,
    pub meals: Vec<String>,
    pub quantity: Option<String>,
    /// What stays to be bought for other days; none when this is the whole line.
    pub rest: Option<Rest>,
}

#[derive(Debug, Serialize)]
pub struct Rest {
    pub quantity: Option<String>,
    #[serde(skip)]
    part: Amounts,
}

/// A part of a line that somebody ticked before the rest.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Already {
    /// The changes that ticked it.
    #[serde(default)]
    pub marks: Vec<String>,
    pub amounts: Amounts,
    /// For how many of the dinners it is.
    pub dinners: u32,
}

/// What the dinners of the week need from `today` on, what was added by hand,
/// and what was bought but is no longer needed.
pub fn list(store: &Store, monday: Date, today: Date) -> Result<List, AppError> {
    let mut items = for_dinners(store, monday, today)?;
    let own_items = store.own_items()?;
    for is_bought in [false, true] {
        let is_shown = if is_bought {
            own::is_in_basket
        } else {
            own::is_waiting
        };
        let mut by_key: BTreeMap<&str, Vec<&OwnItem>> = BTreeMap::new();
        for item in own_items.iter().filter(|item| is_shown(item)) {
            by_key.entry(&item.key).or_default().push(item);
        }
        for (key, same) in by_key {
            let is_same = |item: &Item| {
                item.key == key && !item.at_home && !item.had && item.bought == is_bought
            };
            let index = items.iter().position(is_same);
            let index = index.unwrap_or_else(|| {
                items.push(Item {
                    bought: is_bought,
                    for_dinners: false,
                    ..item(key, &same[0].name, &[], Wanted::rest)
                });
                items.len() - 1
            });
            let bought = same.iter().flat_map(|own| &own.purchases);
            let bought = bought.filter(|purchase| !purchase.had);
            let marks: BTreeSet<String> = bought.map(|purchase| purchase.mark.clone()).collect();
            let line = &mut items[index];
            line.own = own::wishes(same.into_iter());
            let is_known = |mark: &String| line.marks.contains(mark);
            let marks: Vec<String> = marks.into_iter().filter(|mark| !is_known(mark)).collect();
            line.marks.extend(marks);
        }
    }

    let placements = store.placements()?;
    for item in &mut items {
        item.name = shown_name(item);
        item.quantity = in_words(&item.part, &item.own);
        item.dinner_quantity = match item.own.is_empty() {
            true => None,
            false => in_words(&item.part, &[]),
        };
        item.department = match is_all_in_tins(item) {
            true => Department::placed_in_tins(&placements, &item.key, &item.name),
            false => Department::placed(&placements, &item.key, &item.name),
        };
        item.tonight = with_own(item);
    }
    items.sort_by_cached_key(|item| fold(&item.name));
    let asked = store.asked_staples()?;
    let is_unasked = |food: &Food| !asked.contains(&food.plain().key());
    let mut is_shopping = false;
    for item in &mut items {
        let is_to_buy = !item.at_home && !item.bought && !item.days.is_empty();
        let food = Food::from_key(&item.key);
        is_shopping |= is_to_buy;
        item.is_unasked = is_to_buy && food.is_staple() && is_unasked(&food);
    }
    let mut staples = Vec::new();
    if is_shopping {
        let missing = stock::missing_staples(store)?.into_iter();
        let new = missing.filter(|staple| !asked.contains(&staple.key));
        staples.extend(new.map(|staple| staple.name));
    }
    Ok(List {
        staples,
        items,
        without_ingredients: without_ingredients(store, monday, today)?,
        not_put_away: ticked_weeks(store, today)?
            .into_iter()
            .filter(|week| *week < monday)
            .collect(),
    })
}

/// "2 plechovky", and nobody wants it any other way.
fn is_all_in_tins(item: &Item) -> bool {
    let amounts = || std::iter::once(&item.part).chain(item.own.iter().map(|own| &own.amounts));
    let is_tin = |unit: &String| Unit::from_code(unit).is_some_and(Unit::is_tin);
    amounts().any(|amounts| !amounts.is_empty())
        && item.own.iter().all(|own| !own.amounts.is_empty())
        && amounts().flat_map(Amounts::keys).all(is_tin)
}

/// What of a line is for tonight together with what was added by hand, in words.
fn with_own(item: &mut Item) -> Option<Tonight> {
    if item.at_home || item.bought {
        return None;
    }
    let is_own = !item.own.is_empty();
    let mut tonight = item.tonight.take().or_else(|| {
        is_own.then(|| Tonight {
            rest: item.for_dinners.then(|| Rest {
                quantity: None,
                part: item.part.clone(),
            }),
            ..Tonight::default()
        })
    })?;
    tonight.quantity = match &mut tonight.rest {
        None => item.quantity.clone(),
        Some(rest) => {
            rest.quantity = in_words(&rest.part, &[]);
            in_words(&tonight.need, &item.own)
        }
    };
    Some(tonight)
}

/// The ticks that the one of a food in a week is made of, in order, by the week
/// and the key of the food.
fn marks(store: &Store) -> Result<HashMap<(Date, String), Vec<String>>, AppError> {
    let mut marks: HashMap<(Date, String), Vec<String>> = HashMap::new();
    for purchase in store.purchases()? {
        let same = marks.entry((purchase.week, purchase.key)).or_default();
        same.push(purchase.mark);
    }
    Ok(marks)
}

/// A dinner of the week and a food it needs.
struct Wanted {
    need: Need,
    share: Share,
}

impl Wanted {
    /// What it needs on top of what is at home.
    fn rest(&self) -> Option<Amounts> {
        self.share.rest.clone()
    }

    fn basket(&self) -> Amounts {
        self.share.basket.clone().unwrap_or_default()
    }
}

/// What all the dinners of the week need, past ones too, by the food and from the
/// first dinner to the last.
fn wanted(
    store: &Store,
    stock: &Stock,
    monday: Date,
) -> Result<BTreeMap<String, Vec<Wanted>>, AppError> {
    let mut wanted: BTreeMap<String, Vec<Wanted>> = BTreeMap::new();
    for need in needs_of(store, days_of_week(store, monday)?.iter())? {
        let share = stock.share(&need);
        let same = wanted.entry(need.key.clone()).or_default();
        same.push(Wanted { need, share });
    }
    Ok(wanted)
}

/// The items without those added by hand, not named and placed yet.
fn for_dinners(store: &Store, monday: Date, today: Date) -> Result<Vec<Item>, AppError> {
    let stock = Stock::of(store)?;
    let mut ticks: BTreeMap<String, Tick> = store
        .ticks()?
        .into_iter()
        .filter(|tick| tick.week == monday)
        .map(|tick| (tick.key.clone(), tick))
        .collect();
    let mut marks = marks(store)?;
    let mut marks_of = |key: &str| marks.remove(&(monday, key.to_owned())).unwrap_or_default();
    let mut had = store.had()?;
    had.retain(|had| had.week == monday);
    let mut items = Vec::new();

    for (key, wanted) in &wanted(store, &stock, monday)? {
        let names = wanted.iter().flat_map(|wanted| &wanted.need.names);
        let name = &food::shown_name(names.map(String::as_str)).unwrap_or_default();
        let (ahead, over): (Vec<&Wanted>, Vec<&Wanted>) =
            wanted.iter().partition(|wanted| wanted.need.date >= today);
        let which = |is_it: fn(&Share) -> bool| -> Vec<&Wanted> {
            let ahead = ahead.iter().filter(|wanted| is_it(&wanted.share));
            ahead.copied().collect()
        };
        let others = which(|share| share.rest.is_some());
        let all = item(key, name, &others, Wanted::rest);
        let tick = match others.is_empty() {
            true => None,
            false => ticks.remove(key),
        };
        // What dinners eaten since the tick took is gone.
        let have = tick.as_ref().map(|tick| {
            let eaten = over.iter().map(|wanted| wanted.basket());
            less(&tick.amounts, &sum(eaten))
        });
        // Meat that is too old for some of them does only for those that take it.
        let is_good = |wanted: &&&Wanted| {
            let tick = tick.as_ref();
            tick.is_none_or(|tick| stock.is_basket_good(tick, wanted.need.date))
        };
        let good_for: Vec<&Wanted> = others.iter().filter(is_good).copied().collect();
        let already = tick.as_ref().zip(have.clone()).map(|(tick, have)| {
            if good_for.len() == others.len() {
                return (have, tick.dinners.unwrap_or_default());
            }
            let takers = good_for.iter().filter(|good| good.share.basket.is_some());
            let taken = sum(takers.clone().map(|wanted| wanted.basket()));
            (taken, u32::try_from(takers.count()).unwrap_or(u32::MAX))
        });
        let short = others.iter().filter(|wanted| wanted.share.lacks.is_some());
        if short.clone().next().is_some() {
            let tonight: Vec<&Wanted> = short
                .clone()
                .filter(|wanted| wanted.need.date == today)
                .copied()
                .collect();
            let is_lacking = |unit: &String| {
                let mut lacks = short.clone().flat_map(|wanted| &wanted.share.lacks);
                lacks.any(|lacks| lacks.contains_key(unit))
            };
            let all = Item {
                maybe_home: stock.is_doubted(&Food::from_key(key), today),
                ..all
            };
            items.push(match already {
                Some((already, dinners)) => Item {
                    // Without the spoons that come along with what is bought.
                    part: {
                        let mut part = less(&all.need, &already);
                        part.retain(|unit, _| is_sold(unit) || is_lacking(unit));
                        part
                    },
                    // Not divided any further.
                    tonight: part_for(&tonight, &Amounts::new()),
                    already: Some(Already {
                        marks: marks_of(key),
                        amounts: already,
                        dinners,
                    }),
                    ..all
                },
                None => Item {
                    tonight: part_for(&tonight, &all.need),
                    ..all
                },
            });
            if let Some(have) = have.filter(|have| !have.is_empty()) {
                let already = items.last().and_then(|item| item.already.as_ref());
                items.push(Item {
                    bought: true,
                    marks: already.map_or(Vec::new(), |already| already.marks.clone()),
                    part: have,
                    ..item(key, name, &good_for, Wanted::rest)
                });
            }
        } else if tick.is_some() {
            items.push(Item {
                bought: true,
                marks: marks_of(key),
                ..all
            });
        }
        // What somebody only said they have is on its own.
        let had_ones = which(|share| share.had.is_some());
        if !had_ones.is_empty() {
            let said = had.iter().filter(|had| had.key == *key);
            items.push(Item {
                bought: true,
                had: true,
                marks: said.map(|had| had.mark.clone()).collect(),
                ..item(key, name, &had_ones, |wanted| wanted.share.had.clone())
            });
        }
        let at_home =
            which(|share| !share.home.is_empty() || (share.rest.is_none() && share.had.is_none()));
        if !at_home.is_empty() {
            items.push(Item {
                at_home: true,
                ..item(key, name, &at_home, |wanted| {
                    Some(wanted.share.home.clone())
                })
            });
        }
    }

    for tick in ticks.into_values() {
        items.push(Item {
            bought: true,
            marks: marks_of(&tick.key),
            ..item(&tick.key, &tick.name, &[], Wanted::rest)
        });
    }
    Ok(items)
}

/// What these dinners of today need, as a part of `all` that the line is for.
fn part_for(today: &[&Wanted], all: &Amounts) -> Option<Tonight> {
    let whole = item("", "", today, Wanted::rest);
    // As much as is brought home when somebody buys just that.
    let bought = buyable(&whole.need);
    let is_all = whole.need.is_empty() || covers(&bought, all);
    (!today.is_empty()).then(|| Tonight {
        need: whole.need,
        days: whole.days,
        meals: whole.meals,
        quantity: None,
        rest: (!is_all).then(|| Rest {
            quantity: None,
            part: less(all, &bought),
        }),
    })
}

/// Is there still something to buy for the dinners of the week?
fn is_anything_missing(store: &Store, monday: Date, today: Date) -> Result<bool, AppError> {
    let items = for_dinners(store, monday, today)?;
    Ok(items.iter().any(|item| !item.at_home && !item.bought))
}

/// Mondays of the weeks with bought things that nobody put away, from the
/// oldest that anybody still cares about.
fn ticked_weeks(store: &Store, today: Date) -> Result<BTreeSet<Date>, AppError> {
    let mut ticks = store.ticks()?;
    ticks.retain(|tick| days_between(tick.week, today) <= REMINDED_DAYS);
    Ok(ticks.into_iter().map(|tick| tick.week).collect())
}

/// Somebody opened the list of a week from the plan. Their phone stays with it that
/// day; the other one opens it, too, once this week lacks nothing.
pub fn open(store: &Store, monday: Date, day: Date, today: Date) -> Result<(), AppError> {
    let is_over = monday.saturating_add(6.days()) < today;
    if day == today && !is_over {
        store.set_opened_list(today, monday)?;
    }
    Ok(())
}

/// Monday of the list that somebody opened today from the plan, unless it is a later
/// one while this week still lacks something; otherwise of the nearest week with
/// something left to buy for its dinners; then of the one
/// nearest to today with ticked things that nobody put away; or of this one.
pub fn nearest_week(store: &Store, today: Date) -> Result<Date, AppError> {
    let this = monday_of(today);
    if let Some(opened) = store.opened_list(today)?
        && (opened <= this || !is_anything_missing(store, this, today)?)
    {
        return Ok(opened);
    }
    let planned = store.plan()?.into_iter();
    let planned = planned.filter(|day| day.date >= today && day.meal_id.is_some());
    let weeks: BTreeSet<Date> = planned.map(|day| monday_of(day.date)).collect();
    for monday in weeks {
        if is_anything_missing(store, monday, today)? {
            return Ok(monday);
        }
    }
    let ticked = ticked_weeks(store, today)?.into_iter();
    Ok(ticked
        .min_by_key(|week| days_between(this, *week).abs())
        .unwrap_or(this))
}

/// An item for these dinners, neither bought nor at home, about what `part` says of
/// each of them.
fn item(
    key: &str,
    name: &str,
    dinners: &[&Wanted],
    part: impl Fn(&Wanted) -> Option<Amounts>,
) -> Item {
    let mut meals: Vec<String> = Vec::new();
    for Wanted { need, .. } in dinners {
        if !meals.contains(&need.meal) {
            meals.push(need.meal.clone());
        }
    }
    let need = sum(dinners.iter().filter_map(|wanted| part(wanted)));
    Item {
        key: key.to_owned(),
        name: name.to_owned(),
        quantity: None,
        dinner_quantity: None,
        department: Department::Other,
        part: need.clone(),
        need,
        days: days_of(dinners),
        meals,
        for_dinners: true,
        own: Vec::new(),
        already: None,
        marks: Vec::new(),
        at_home: false,
        bought: false,
        had: false,
        tonight: None,
        maybe_home: false,
        is_unasked: false,
    }
}

/// The best of the names it has; a note written by hand must not get lost.
fn shown_name(item: &Item) -> String {
    let own = || item.own.iter().map(|wish| wish.name.as_str());
    let noted = own().find(|name| name.ends_with(')'));
    let dinners = (!item.days.is_empty()).then_some(item.name.as_str());
    let best = noted.or_else(|| best_name(dinners.into_iter().chain(own())));
    best.map_or_else(|| food::basic_name(&item.name), str::to_owned)
}

fn days_of(dinners: &[&Wanted]) -> Vec<Date> {
    dinners.iter().map(|wanted| wanted.need.date).collect()
}

fn count(days: &[Date]) -> u32 {
    u32::try_from(days.len()).unwrap_or(u32::MAX)
}

/// An item for dinners as a phone showed it when somebody ticked it, maybe long
/// before the phone could tell.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Seen {
    pub key: String,
    pub name: String,
    #[serde(default)]
    pub need: Amounts,
    #[serde(default)]
    pub days: Vec<Date>,
    /// Names of the meals of those days. An old page does not say them.
    #[serde(default)]
    pub meals: Option<Vec<String>>,
    pub already: Option<Already>,
    /// The day of the list on the phone. It was bought then or later.
    #[serde(default)]
    pub since: Option<Date>,
    /// The number of the last change that was in that list.
    #[serde(default)]
    pub stamp: i64,
    /// It was not bought: this time they have it at home for these dinners.
    #[serde(default)]
    pub had: bool,
}

/// Notes that somebody bought what `seen` says, whatever happened meanwhile:
///
/// - What another phone ticked too is bought once, until both take it back.
/// - What of it was eaten or put away meanwhile is not bought again for other
///   dinners.
/// - When more is needed now, the rest stays to be bought.
/// - What no dinner needs any more is bought all the same.
pub fn tick(
    store: &Store,
    monday: Date,
    today: Date,
    seen: &Seen,
    mark: &str,
) -> Result<(), AppError> {
    if seen.had {
        return note_had(store, monday, seen, mark);
    }
    if !count_in(store, monday, today, seen)? {
        // Nothing is left of it, but it was bought, unlike one that was taken back.
        return store.note_brought(&Brought {
            week: monday,
            key: seen.key.clone(),
            amounts: Amounts::new(),
            days: BTreeSet::new(),
            marks: BTreeSet::from([mark.to_owned()]),
            day: today,
            number: store.last_change()?,
        });
    }
    store.add_purchase(&Purchase {
        week: monday,
        key: seen.key.clone(),
        mark: mark.to_owned(),
        seen: Some(
            serde_json::to_value(seen).map_err(|error| AppError::Internal(error.to_string()))?,
        ),
    })
}

/// Writes down that they have it for the dinners of a line. Of those that had a part
/// of it already it is only the rest. A meal that came to one of the days since then
/// is none of them.
fn note_had(store: &Store, monday: Date, seen: &Seen, mark: &str) -> Result<(), AppError> {
    let mut wanted = wanted(store, &Stock::of(store)?, monday)?;
    let wanted = wanted.remove(&seen.key).unwrap_or_default().into_iter();
    let is_shown = |need: &Need| {
        let meals = seen.meals.as_ref();
        seen.days.contains(&need.date) && meals.is_none_or(|meals| meals.contains(&need.meal))
    };
    let shown = wanted.filter(|wanted| is_shown(&wanted.need));
    let dinners = shown.map(|wanted| HadDinner {
        date: wanted.need.date,
        meal_id: wanted.need.meal_id,
        on_top_of: wanted.share.here(),
        twice: !wanted.need.again().is_empty(),
    });
    let had = Had {
        mark: mark.to_owned(),
        week: monday,
        key: seen.key.clone(),
        dinners: dinners.collect(),
    };
    match had.dinners.is_empty() {
        true => Ok(()),
        false => store.add_had(&had),
    }
}

fn ticked(store: &Store, monday: Date, key: &str) -> Result<Option<Tick>, AppError> {
    let mut ticks = store.ticks()?.into_iter();
    Ok(ticks.find(|tick| tick.week == monday && tick.key == key))
}

/// Counts it to what is bought for the week. Says whether any of it is there.
fn count_in(store: &Store, monday: Date, today: Date, seen: &Seen) -> Result<bool, AppError> {
    let mut stock = settle(store, today)?;
    if stock.lasts_until(&Food::from_key(&seen.key)) == Some(Date::MAX) {
        return Ok(false);
    }
    // The dinners that the phone saw, however late it tells and wherever they are now.
    let seen_for = seen.days.iter().max().copied().max(seen.since);
    let placements = store.placements()?;
    let food = (seen.key.as_str(), seen.name.as_str());
    let is_too_old = |day: Date| stock::is_too_old(&placements, food, day, today);
    let is_old = seen_for.is_some_and(is_too_old);
    let basket = ticked(store, monday, &seen.key)?;
    let is_on_old = basket.is_some_and(|tick| tick.last_dinner.is_some_and(is_too_old));
    if is_on_old && !is_old {
        // Nobody takes the old meat for the new one: it leaves the basket first.
        put_home(store, monday, today, &HashSet::from([seen.key.clone()]))?;
        stock = settle(store, today)?;
    }
    let mut wanted = wanted(store, &stock, monday)?;
    let wanted = wanted.remove(&seen.key).unwrap_or_default();
    let (over, ahead): (Vec<&Wanted>, Vec<&Wanted>) =
        wanted.iter().partition(|wanted| wanted.need.date < today);
    let was_seen = |day: Date| seen.days.contains(&day);
    // Also dinners that came later: nobody told what they were cooked from.
    let is_after = |day: Date| seen.since.is_some_and(|since| day >= since);
    let cooked = over.iter().filter(|wanted| {
        let day = wanted.need.date;
        was_seen(day) || is_after(day)
    });
    let is_untold = |wanted: &&&Wanted| wanted.share.lacks.is_some();
    let eaten: Vec<&Wanted> = cooked.clone().filter(is_untold).copied().collect();
    let already = seen.already.as_ref();
    let is_other = |day: Date| !is_old && is_too_old(day);
    let home = brought_meanwhile(store, monday, seen, is_other)?;

    // The days it may still be for.
    let mut open = seen.days.clone();
    open.retain(|day| !days_of(&over).contains(day));
    // Next to what was ticked already it may be just some of the food, without an amount.
    let on_top = match already {
        Some(already) => less(&seen.need, &already.amounts),
        None => seen.need.clone(),
    };
    if on_top.is_empty() {
        // By the amounts nobody can tell.
        open.retain(|day| !home.days.contains(day));
    }
    open.sort_unstable();
    let others = eaten.iter().filter(|wanted| !was_seen(wanted.need.date));
    open.drain(..others.count().min(open.len()));

    let before = ticked(store, monday, &seen.key)?;
    // Is all that is bought something this phone knew of? Then this is on top.
    let purchases = purchases_of(store, monday, &seen.key)?;
    let is_known = |mark| already.is_some_and(|already| already.marks.contains(mark));
    // What is eaten makes nothing fresher, as in `stock::buy`.
    let is_any_left = |tick: &&Tick| !supply_of(tick, &[]).is_used_up();
    let last_before = before.as_ref().filter(is_any_left);
    let last_before = last_before.and_then(|tick| tick.last_dinner);
    let is_kept = before.is_some() && purchases.iter().all(|other| is_known(&other.mark));
    let is_left = |mark: &String| purchases.iter().any(|other| other.mark == *mark);
    let is_there_yet = already.is_some_and(|already| already.marks.iter().all(is_left));
    if let Some(already) = already.filter(|_| !(is_kept && is_there_yet)) {
        // Without those that the part before was for, but for what is left of it.
        let kept = before.as_ref().filter(|_| is_kept);
        let kept = kept.and_then(|tick| tick.dinners).unwrap_or_default();
        let most = seen.days.len().saturating_sub(already.dinners as usize) + kept as usize;
        // The same dinners may have come to need more than the part before.
        let is_more = !less(&seen.need, &already.amounts).is_empty();
        let most = if is_more { most.max(1) } else { most };
        open.drain(..open.len().saturating_sub(most));
    }
    let marks_before = already.map_or(&[][..], |already| &already.marks);
    let already = already.map(|already| &already.amounts);
    let already = already.cloned().unwrap_or_default();
    let lacked = sum(eaten.iter().filter_map(|wanted| wanted.share.lacks.clone()));
    let mut have = if is_kept {
        let gone = add_up(&lacked, &less(&home.known, &already));
        less(&less(&seen.need, &already), &gone)
    } else {
        // Somebody else may have ticked the very same: what was eaten of that is gone,
        // too. It came first from the part before.
        let from_basket = sum(cooked.map(|wanted| wanted.basket()));
        let gone = add_up(&add_up(&lacked, &from_basket), &home.known);
        // Unless somebody took a part of that one back.
        let is_somewhere = |mark: &String| is_left(mark) || home.marks.contains(mark);
        let is_whole = marks_before.iter().all(is_somewhere);
        match (is_there_yet, is_whole) {
            (true, _) => less(&seen.need, &gone),
            (_, true) => less(&less(&seen.need, &already), &less(&gone, &already)),
            _ => less(&less(&seen.need, &already), &gone),
        }
    };
    have = less(&have, &home.unknown);
    if open.is_empty() || (have.is_empty() && !on_top.is_empty()) {
        return Ok(false);
    }
    // What of it is eaten already was bought by an amount, too: then a spoon that is
    // left does not do for a dinner that needs more.
    for unit in seen.need.keys().filter(|unit| is_sold(unit)) {
        have.entry(unit.clone()).or_default();
    }
    // Only what was bought now is rounded up, not half an onion left of the last time.
    have = buyable(&have);
    if let Some(before) = before.as_ref().filter(|_| is_kept) {
        add(&mut have, &before.amounts);
    }

    let is_on_fresh = before.is_some() && !is_on_old;
    let items = for_dinners(store, monday, today)?;
    let is_it = |item: &Item| item.key == seen.key && !item.at_home && !item.had;
    let days = match items.into_iter().find(is_it) {
        Some(item) if item.bought => return Ok(true),
        Some(item) => {
            if let Some(before) = before.filter(|_| !is_kept) {
                if covers(&before.amounts, &have) {
                    // The very same purchase, ticked on two phones.
                    return Ok(true);
                }
                at_least(&mut have, &before.amounts);
            }
            match covers(&have, &item.need) {
                true => item.days,
                false => days_enough_for(&have, &ahead),
            }
        }
        // Bought for a dinner that was called off or that has changed.
        None => open.clone(),
    };
    if is_old && is_on_fresh {
        return Ok(false);
    }
    let last_dinner = stock::day_bought_for(
        &placements,
        food,
        seen_for.map(|day| last_before.map_or(day, |before| before.max(day))),
        days.last().or(open.last()).copied(),
    );
    let names = wanted.iter().flat_map(|wanted| &wanted.need.names);
    store.set_tick(&Tick {
        week: monday,
        key: seen.key.clone(),
        name: food::shown_name(names.map(String::as_str)).unwrap_or_else(|| seen.name.clone()),
        amounts: have,
        since: today,
        last_dinner,
        dinners: Some(count(&days)),
    })?;
    Ok(true)
}

/// What is at home of the line that a phone ticked, and the phone did not hear of.
#[derive(Default)]
struct Meanwhile {
    /// What the ticks brought that the phone knew, together with others.
    known: Amounts,
    unknown: Amounts,
    /// The days all that was for, and the ticks it was made of.
    days: BTreeSet<Date>,
    marks: BTreeSet<String>,
}

/// Another phone may have bought the very same and put it away, or a dinner took it
/// along to another week. It is bought once. What was for a day that `is_other` says is
/// not what the phone tells of.
fn brought_meanwhile(
    store: &Store,
    monday: Date,
    seen: &Seen,
    is_other: impl Fn(Date) -> bool,
) -> Result<Meanwhile, AppError> {
    let mut meanwhile = Meanwhile::default();
    let already = seen.already.as_ref();
    let is_known = |mark: &String| already.is_some_and(|already| already.marks.contains(mark));
    for brought in store.brought(monday, &seen.key)? {
        // It was ticked in that list, so it was put away later.
        if brought.marks.iter().any(is_known) {
            if !brought.days.last().is_some_and(|day| is_other(*day)) {
                add(&mut meanwhile.known, &brought.amounts);
                meanwhile.days.extend(brought.days);
            }
            meanwhile.marks.extend(brought.marks);
            continue;
        }
        let is_in_list = brought.number <= seen.stamp;
        if is_in_list || !seen.days.iter().any(|day| brought.days.contains(day)) {
            continue;
        }
        add(&mut meanwhile.unknown, &brought.amounts);
        meanwhile.days.extend(brought.days);
    }
    Ok(meanwhile)
}

/// The ticks that the one of this food in this week is made of, in order.
fn purchases_of(store: &Store, monday: Date, key: &str) -> Result<Vec<Purchase>, AppError> {
    let mut purchases = store.purchases()?;
    purchases.retain(|purchase| purchase.week == monday && purchase.key == key);
    Ok(purchases)
}

/// The first dinners that there is enough for.
fn days_enough_for(have: &Amounts, ahead: &[&Wanted]) -> Vec<Date> {
    let mut left = have.clone();
    let mut days = Vec::new();
    for wanted in ahead {
        let Some(rest) = wanted.rest() else { continue };
        if !covers(&left, &rest) {
            break;
        }
        left = less(&left, &rest);
        days.push(wanted.need.date);
    }
    days
}

/// Takes back the ticks that somebody saw, and that they had it. What another phone
/// ticked too, or before the rest, stays bought: it is counted again as if it came
/// now. Tells whether there was any.
pub fn untick(
    store: &Store,
    monday: Date,
    today: Date,
    key: &str,
    marks: &HashSet<String>,
) -> Result<bool, AppError> {
    let mut had = store.had()?;
    had.retain(|had| had.key == key && marks.contains(&had.mark));
    if had.iter().any(|had| had.week == monday) {
        // The dinners of another week said by the same change stay as they are.
        had.retain(|had| had.week == monday);
    }
    if !had.is_empty() {
        // Dinners of the past did not take anything from the kitchen for that.
        settle(store, today)?;
        had.iter().try_for_each(|had| store.remove_had(had))?;
    }
    let (taken, left): (Vec<Purchase>, Vec<Purchase>) = purchases_of(store, monday, key)?
        .into_iter()
        .partition(|purchase| marks.contains(&purchase.mark));
    if taken.is_empty() {
        return Ok(!had.is_empty());
    }
    if left.iter().any(|purchase| purchase.seen.is_none()) {
        store.forget_eaten(key)?;
        // From before version 0.4: nobody knows how much of it that one was.
        for purchase in &taken {
            store.remove_purchase(purchase)?;
        }
        return Ok(true);
    }
    settle(store, today)?;
    // Nobody bought it, so it does not come back from a dinner that was not cooked, either.
    let eaten = store.take_eaten_of(monday, key)?;
    let basket = || -> Result<Amounts, AppError> {
        let tick = ticked(store, monday, key)?;
        Ok(tick.map_or_else(Amounts::new, |tick| tick.amounts))
    };
    let before = basket()?;
    if let ([last], [_, ..]) = (&taken[..], &left[..])
        && take_off(store, monday, today, last, &left)?
    {
        store.remove_purchase(last)?;
    } else {
        store.remove_tick(monday, key)?;
        for purchase in &left {
            if let Some(seen) = &purchase.seen {
                let seen = read_seen(seen)?;
                tick(store, monday, today, &seen, &purchase.mark)?;
            }
        }
    }
    let unticked = eaten::Unticked {
        before,
        after: basket()?,
        taken: bought_by(&taken)?,
        left: bought_by(&left)?.unwrap_or_default(),
    };
    eaten::take_elsewhere(store, &unticked, eaten, today)?;
    Ok(true)
}

/// How much these ticks were together. Those that knew of the same ones before them were
/// the very same purchase, ticked on two phones. `None` when one of them does not tell.
fn bought_by(purchases: &[Purchase]) -> Result<Option<Amounts>, AppError> {
    let mut parts: BTreeMap<Vec<String>, Amounts> = BTreeMap::new();
    for purchase in purchases {
        let Some(seen) = &purchase.seen else {
            return Ok(None);
        };
        let seen = read_seen(seen)?;
        let (known, already) = seen
            .already
            .map_or_else(Default::default, |already| (already.marks, already.amounts));
        let part = buyable(&less(&seen.need, &already));
        at_least(parts.entry(known).or_default(), &part);
    }
    Ok(Some(sum(parts.into_values())))
}

/// Takes the last tick of a line off when it was on top of all the others: nothing
/// has to be counted again then. Tells whether it could.
fn take_off(
    store: &Store,
    monday: Date,
    today: Date,
    last: &Purchase,
    others: &[Purchase],
) -> Result<bool, AppError> {
    let seen = last.seen.as_ref().map(read_seen).transpose()?;
    let Some((seen, already)) = seen.and_then(|seen| {
        let already = seen.already.clone()?;
        Some((seen, already))
    }) else {
        return Ok(false);
    };
    let is_known = |other: &Purchase| already.marks.contains(&other.mark);
    if seen.need.is_empty() || !others.iter().all(is_known) {
        return Ok(false);
    }
    let Some(mut tick) = ticked(store, monday, &last.key)? else {
        return Ok(false);
    };
    let last_part = less(&seen.need, &already.amounts);
    for (unit, amount) in &mut tick.amounts {
        *amount = (*amount - last_part.get(unit).copied().unwrap_or_default()).max(0.0);
    }
    let wanted = wanted(store, &Stock::of(store)?, monday)?;
    let ahead = wanted.get(&last.key).into_iter().flatten();
    let ahead: Vec<&Wanted> = ahead.filter(|wanted| wanted.need.date >= today).collect();
    let is_empty = tick.amounts.values().all(|amount| *amount <= 0.0);
    let does_for = match is_empty {
        true => 0,
        false => count(&days_enough_for(&tick.amounts, &ahead)).max(1),
    };
    tick.dinners = tick.dinners.map(|dinners| dinners.min(does_for));
    store.set_tick(&tick)?;
    Ok(true)
}

/// Moves the items with these keys, the ticked ones the page showed, to the
/// food at home, as much of each as was bought. When any of them does not count
/// as bought any more, none is moved. What cannot be kept there stays ticked: a
/// name without a letter or a digit.
pub fn stock_bought(
    store: &Store,
    monday: Date,
    today: Date,
    keys: &HashSet<String>,
) -> Result<(), AppError> {
    let mut items = for_dinners(store, monday, today)?;
    items.retain(|item| item.bought && !item.had);
    // The page may be of an older version. A food that had one key with this one is on the
    // list by its own name, if at all.
    let is_there = |key: &String| items.iter().any(|item| item.key == *key);
    let today_of = |key: &String| {
        let mut keys = food::keys_today(key, food::ANY_SCHEMA).into_iter();
        keys.find(is_there).unwrap_or_else(|| key.clone())
    };
    let keys: &HashSet<String> = &keys.iter().map(today_of).collect();
    items.retain(|item| keys.contains(&item.key));
    if items.len() < keys.len() {
        return Err(AppError::conflict(
            "Nákupní seznam se mezitím změnil. Zkontrolujte ho a zkuste to znovu.",
        ));
    }
    stock::forget_gone(store, today)?;
    put_home(store, monday, today, keys)?;
    forget_stocked(store)
}

/// The dinners of these two days are about to change places. What somebody said they
/// have for them goes along. Ticks count only in their own week: when a dinner is
/// about to leave it, what is ticked for it is at home from now on, together with
/// the rest of the same tick, and does for the dinner wherever it goes.
pub fn take_along(store: &Store, one: Date, other: Date, today: Date) -> Result<(), AppError> {
    if monday_of(one) != monday_of(other) {
        for date in [one, other] {
            let monday = monday_of(date);
            let wanted = wanted(store, &Stock::of(store)?, monday)?;
            let is_taking =
                |wanted: &Wanted| wanted.need.date == date && wanted.share.basket.is_some();
            let taking = wanted
                .into_iter()
                .filter(|(_, of)| of.iter().any(is_taking));
            put_home(store, monday, today, &taking.map(|(key, _)| key).collect())?;
        }
    }
    move_had(store, one, other)
}

/// What is ticked under these keys, in any week, is at home from now on.
pub fn bring_home(store: &Store, keys: &HashSet<String>, today: Date) -> Result<(), AppError> {
    let ticks = store.ticks()?.into_iter();
    let ticks = ticks.filter(|tick| keys.contains(&tick.key));
    let weeks: BTreeSet<Date> = ticks.map(|tick| tick.week).collect();
    weeks
        .into_iter()
        .try_for_each(|monday| put_home(store, monday, today, keys))
}

/// What somebody said they have goes along with its dinners.
fn move_had(store: &Store, one: Date, other: Date) -> Result<(), AppError> {
    let had = store.had()?;
    had.iter().try_for_each(|had| store.remove_had(had))?;
    // The same change may be about dinners of more weeks.
    let mut moved: Vec<Had> = Vec::new();
    for Had {
        mark, key, dinners, ..
    } in had
    {
        for mut dinner in dinners {
            dinner.date = match dinner.date {
                date if date == one => other,
                date if date == other => one,
                date => date,
            };
            let week = monday_of(dinner.date);
            let is_same = |had: &&mut Had| had.mark == mark && had.week == week && had.key == key;
            match moved.iter_mut().find(is_same) {
                Some(same) => same.dinners.push(dinner),
                None => moved.push(Had {
                    mark: mark.clone(),
                    week,
                    key: key.clone(),
                    dinners: vec![dinner],
                }),
            }
        }
    }
    moved.iter().try_for_each(|had| store.add_had(had))
}

/// Moves what is ticked under these keys to the food at home.
fn put_home(
    store: &Store,
    monday: Date,
    today: Date,
    keys: &HashSet<String>,
) -> Result<(), AppError> {
    let stock = settle(store, today)?;
    let placements = store.placements()?;
    let mut wanted = wanted(store, &stock, monday)?;
    for tick in store.ticks()? {
        if tick.week != monday || !keys.contains(&tick.key) {
            continue;
        }
        let name = whole_words(&tick.name, PANTRY_NAME_CHARS);
        let Some(food) = Food::named(&tick.name).filter(|_| !name.is_empty()) else {
            continue;
        };
        let mut takers = wanted.remove(&tick.key).unwrap_or_default();
        takers.retain(|wanted| wanted.need.date >= today && wanted.share.basket.is_some());
        // One that was called off since counts too: the food for it is at home.
        // Sunday when nothing is known: some dinner of the week it was.
        let last_taker = takers.last().map(|wanted| wanted.need.date);
        let until = stock::day_bought_for(
            &placements,
            (&tick.key, &tick.name),
            tick.last_dinner,
            tick.last_dinner.max(last_taker),
        );
        let until = until.unwrap_or_else(|| tick.week.saturating_add(6.days()));
        let supply = supply_of(&tick, &takers);
        stock::put_away(store, &tick, (&name, &food), &supply, until, today)?;
        note_brought(store, &tick, &name, today)?;
        store.remove_tick(tick.week, &tick.key)?;
    }
    Ok(())
}

/// What a tick is at home, where these dinners take it.
fn supply_of(tick: &Tick, takers: &[Wanted]) -> Supply {
    let all = u32::try_from(takers.len()).unwrap_or(u32::MAX);
    // For as many dinners as it was ticked for, or more when others share it now.
    let dinners = all.max(tick.dinners.unwrap_or_default());
    let mut amounts = tick.amounts.clone();
    amounts.retain(|unit, _| is_sold(unit));
    let some = if amounts.is_empty() {
        dinners
    } else {
        // Those that need just some of it, and nobody wrote that this is missing.
        let has_some = |wanted: &&Wanted| {
            let lacks = wanted.share.lacks.as_ref();
            wanted.need.is_vague()
                && lacks.is_none_or(|lacks| lacks.keys().all(|unit| is_sold(unit)))
        };
        u32::try_from(takers.iter().filter(has_some).count()).unwrap_or(u32::MAX)
    };
    if some > 0 {
        amounts.insert(SOME.to_owned(), some.into());
    }
    Supply {
        dinners: 0,
        amounts,
        measured: dinners,
    }
}

/// Remembers a tick that is at home now: for a phone that takes it back, and for
/// one that tells late that it bought the same.
fn note_brought(store: &Store, tick: &Tick, name: &str, today: Date) -> Result<(), AppError> {
    let mut brought = Brought {
        week: tick.week,
        key: tick.key.clone(),
        amounts: tick.amounts.clone(),
        days: BTreeSet::new(),
        marks: BTreeSet::new(),
        day: today,
        number: 0,
    };
    for purchase in purchases_of(store, tick.week, &tick.key)? {
        // One from before version 0.4 has no name of its own.
        if purchase.mark.is_empty() {
            continue;
        }
        store.note_put_away(&purchase.mark, name, today)?;
        if let Some(seen) = &purchase.seen {
            brought.days.extend(read_seen(seen)?.days);
        }
        brought.marks.insert(purchase.mark);
    }
    let Some(mark) = brought.marks.first() else {
        return Ok(());
    };
    // Lists from now on are told from those that still have it in the basket.
    store.note_change(
        &format!("put away {mark} {} {}", tick.week, tick.key),
        today,
    )?;
    brought.number = store.last_change()?;
    store.note_brought(&brought)
}

fn read_seen(seen: &Value) -> Result<Seen, AppError> {
    Seen::deserialize(seen).map_err(|error| AppError::Internal(error.to_string()))
}

/// To be called before a change of what the dinners of the past needed as well: the
/// household or a recipe. They took what they took.
pub fn note_eaten(store: &Store, today: Date) -> Result<(), AppError> {
    settle(store, today)?;
    Ok(())
}

/// Writes down what is left today of all that was bought, before any of it
/// changes: what was eaten stays eaten then, and from what it was. Returns the
/// stock as it was.
fn settle(store: &Store, today: Date) -> Result<Stock, AppError> {
    let stock = Stock::of(store)?;
    settle_as(store, &stock, today)?;
    eaten::forget_old(store, today)?;
    Ok(stock)
}

/// The same with the stock as some plan says.
fn settle_as(store: &Store, stock: &Stock, today: Date) -> Result<(), AppError> {
    stock.settle(store, today)?;
    // Baskets that nobody put away for months have many ticks in a few weeks.
    let mut weeks = BTreeMap::new();
    for mut tick in store.ticks()? {
        let wanted = match weeks.entry(tick.week) {
            Entry::Occupied(known) => known.into_mut(),
            Entry::Vacant(new) => new.insert(wanted(store, stock, tick.week)?),
        };
        let takers = wanted.get(&tick.key).into_iter().flatten();
        let takers = takers.filter(|wanted| wanted.share.basket.is_some());
        let (eaten, ahead): (Vec<&Wanted>, Vec<&Wanted>) =
            takers.partition(|wanted| wanted.need.date < today);
        tick.dinners = Some(match tick.dinners {
            Some(dinners) => dinners.saturating_sub(count(&days_of(&eaten))),
            // Not known; when no dinner needs it any more, one was called off.
            None if eaten.is_empty() && ahead.is_empty() => 1,
            None => count(&days_of(&ahead)),
        });
        eaten::note(store, &tick, &eaten)?;
        for (unit, amount) in sum(eaten.iter().map(|wanted| wanted.basket())) {
            if let Some(bought) = tick.amounts.get_mut(&unit) {
                *bought = (*bought - amount).max(0.0);
            }
        }
        tick.since = today;
        store.set_tick(&tick)?;
    }
    Ok(())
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

/// The planned days of the week, oldest first.
fn days_of_week(store: &Store, monday: Date) -> Result<Vec<PlanDay>, AppError> {
    let end = monday.saturating_add(7.days());
    let mut days = store.plan()?;
    days.retain(|day| day.date >= monday && day.date < end);
    Ok(days)
}

fn without_ingredients(
    store: &Store,
    monday: Date,
    today: Date,
) -> Result<Vec<MealName>, AppError> {
    let mut found = Vec::new();
    for day in days_of_week(store, monday)? {
        let is_cooked = day.date >= today && !matches!(day.twice, Twice::Again(_));
        let Some(id) = day.meal_id.filter(|_| is_cooked) else {
            continue;
        };
        let meal = store.meal(id)?.data;
        let named = MealName {
            id,
            name: meal.name,
        };
        if parse_lines(&meal.ingredients).is_empty() && !found.contains(&named) {
            found.push(named);
        }
    }
    Ok(found)
}

fn sum(parts: impl Iterator<Item = Amounts>) -> Amounts {
    parts.fold(Amounts::new(), |sum, part| add_up(&sum, &part))
}

fn add_up(one: &Amounts, other: &Amounts) -> Amounts {
    let mut sum = one.clone();
    add(&mut sum, other);
    sum
}

/// In the order of the units, not of their names.
fn quantities(amounts: &Amounts) -> BTreeMap<Unit, f64> {
    let known = amounts
        .iter()
        .filter_map(|(code, amount)| Some((Unit::from_code(code)?, *amount)));
    known.collect()
}

/// What the dinners need, rounded up to what is sold, and what was added by hand,
/// as it was written. Together they make a number that nobody could shop by, so
/// it is rounded up once more. Spoons for a dinner are not worth a number, but
/// next to one they must not get lost: the packet has to have a bit more in it.
/// So it is with something added without a number.
fn in_words(part: &Amounts, own: &[Wish]) -> Option<String> {
    let mut total = Amounts::new();
    let mut is_bit_more = false;
    for (unit, amount) in quantities(part) {
        let quantity = Quantity { amount, unit };
        if quantity.to_buy().is_some() {
            total.insert(unit.code().to_owned(), quantity.buyable().amount);
        } else {
            is_bit_more = true;
        }
    }
    let for_dinners = total.clone();
    for wish in own {
        add(&mut total, &wish.amounts);
    }
    let mut parts: Vec<String> = quantities(&total)
        .into_iter()
        .map(|(unit, amount)| {
            let quantity = Quantity { amount, unit };
            // Is it a sum of both?
            let is_sum = for_dinners
                .get(unit.code())
                .is_some_and(|part| *part < amount);
            let shown = if is_sum { quantity.handy() } else { quantity };
            shown.to_string()
        })
        .collect();
    if parts.is_empty() {
        return None;
    }
    if is_bit_more {
        parts.push("trochu".to_owned());
    }
    let words = parts.join(" + ");
    Some(if own.iter().any(|wish| wish.amounts.is_empty()) {
        format!("{words} a víc")
    } else {
        words
    })
}

fn buyable(amounts: &Amounts) -> Amounts {
    let rounded = quantities(amounts).into_iter().map(|(unit, amount)| {
        let bought = Quantity { amount, unit }.buyable();
        (unit.code().to_owned(), bought.amount)
    });
    rounded.collect()
}

#[cfg(test)]
mod kitchen_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::food::key_of;
    use crate::moving::{Move, Shown, move_dinner};
    use crate::placing::{Place, place_meal};
    use crate::planner::{find, revision};
    use crate::recipe::{Kitchen, recipe};
    use crate::store::{HabitDay, MealData, PantryItem, PlanDay, Settings, Who};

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
            self.set(offset, Some(self.meal(offset, ingredients)));
        }

        fn meal(&self, offset: i32, ingredients: &str) -> i64 {
            let meals = self.store.meals().expect("meals");
            let mut name = format!("Jídlo {offset}");
            let id = loop {
                match meals.iter().find(|meal| meal.data.name == name) {
                    None => break None,
                    Some(meal) if meal.data.ingredients == ingredients => break Some(meal.id),
                    Some(_) => name.push_str(" jinak"),
                }
            };
            id.unwrap_or_else(|| {
                let meal = MealData {
                    name,
                    servings: 4,
                    minutes: None,
                    kids_eat: true,
                    ingredients: ingredients.to_owned(),
                    steps: String::new(),
                };
                self.store.add_meal(&meal).expect("added")
            })
        }

        fn set(&self, offset: i32, meal_id: Option<i64>) {
            let plan = self.store.plan().expect("a plan");
            let planned = plan.iter().find(|day| day.date == self.day(offset));
            let day = PlanDay {
                date: self.day(offset),
                who: Who::Family,
                meal_id,
                revision: planned.map_or(0, |day| day.revision),
                portions: planned.and_then(|day| day.portions),
                twice: Twice::No,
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

        fn is_dinner(&self, offset: i32) -> bool {
            let plan = self.store.plan().expect("a plan");
            find(&plan, self.day(offset)).is_some_and(|day| day.meal_id.is_some())
        }

        /// A day as the page shows it.
        fn shown(&self, offset: i32) -> Shown {
            let plan = self.store.plan().expect("a plan");
            let date = self.day(offset);
            let revision = revision(find(&plan, date));
            Shown { date, revision }
        }

        /// Plans a meal from its recipe. The dinner that is there goes to a free day,
        /// or it is dropped.
        fn place(&self, today: i32, offset: i32, ingredients: &str, other_to: Option<i32>) {
            let wish = Place {
                meal_id: self.meal(offset, ingredients),
                on: self.shown(offset),
                other_to: other_to.map(|offset| self.shown(offset)),
                who: None,
            };
            place_meal(&self.store, &wish, self.day(today)).expect("placed");
        }

        /// Moves a dinner as one of the pages does. Tells whether there was one.
        fn move_dinner(&self, today: i32, from: i32, to: i32) -> bool {
            if from == to || !self.is_dinner(from) {
                return false;
            }
            let wish = Move {
                from: self.shown(from),
                to: self.shown(to),
                nobody_cooks: false,
            };
            move_dinner(&self.store, &wish, self.day(today)).expect("moved");
            true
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
            buy(&self.store, self.monday, today, item);
        }
    }

    /// What a phone that shows the item sends when somebody ticks it.
    fn seen(store: &Store, item: &Item, today: Date) -> Seen {
        Seen {
            key: item.key.clone(),
            name: item.name.clone(),
            need: item.need.clone(),
            days: item.days.clone(),
            meals: Some(item.meals.clone()),
            already: item.already.clone(),
            since: Some(today),
            stamp: store.last_change().expect("a number"),
            had: false,
        }
    }

    /// The same when the phone shows only what is for tonight.
    fn for_tonight(store: &Store, item: &Item, tonight: &Tonight, today: Date) -> Seen {
        Seen {
            need: tonight.need.clone(),
            days: tonight.days.clone(),
            ..seen(store, item, today)
        }
    }

    fn buy(store: &Store, monday: Date, today: Date, item: &Item) {
        let mark = format!("tick {}", store.last_change().expect("a number"));
        tell(store, monday, today, &seen(store, item, today), &mark);
    }

    /// The server hears of it now.
    fn tell(store: &Store, monday: Date, today: Date, seen: &Seen, mark: &str) {
        assert!(store.note_change(mark, today).expect("noted"));
        tick(store, monday, today, seen, mark).expect("ticked");
    }

    /// Unticks a line that shows all its ticks.
    fn take_back(store: &Store, monday: Date, today: Date, key: &str) {
        let purchases = purchases_of(store, monday, key).expect("purchases");
        let marks = purchases.into_iter().map(|purchase| purchase.mark);
        untick(store, monday, today, key, &marks.collect()).expect("unticked");
    }

    fn until(item: &PantryItem) -> Date {
        item.bought_for.as_ref().expect("a date").until
    }

    /// What is to be bought, as a phone shows it.
    fn to_tick(week: &Week, key: &str) -> Seen {
        let items = list(&week.store, week.monday, week.monday).expect("a list");
        let is_it = |item: &&Item| item.key == key && !item.at_home && !item.bought;
        let item = items.items.iter().find(is_it).expect("to buy");
        seen(&week.store, item, week.monday)
    }

    #[test]
    fn baskets_of_two_weeks_are_counted_down_each_by_its_own_dinners() {
        let mut week = Week::new();
        week.plan(1, "100 g rýže");
        week.plan(8, "200 g rýže");
        let first = week.monday;
        week.tick(0, "ryz");
        week.monday = first + 7.days();
        buy(
            &week.store,
            week.monday,
            first,
            &list(&week.store, week.monday, first).expect("a list").items[0],
        );
        settle(&week.store, first + 2.days()).expect("settled");
        let left = week.store.ticks().expect("ticks").into_iter();
        let left: Vec<_> = left.map(|tick| (tick.week, tick.dinners)).collect();
        assert_eq!(left, [(first, Some(0)), (week.monday, Some(1))]);
    }

    #[test]
    fn a_rest_stays_bought_without_the_part_before_it() {
        let week = Week::new();
        week.plan(1, "100 g rýže");
        tell(
            &week.store,
            week.monday,
            week.monday,
            &to_tick(&week, "ryz"),
            "part",
        );
        // The same evening needs more now.
        week.plan(1, "300 g rýže");
        tell(
            &week.store,
            week.monday,
            week.monday,
            &to_tick(&week, "ryz"),
            "rest",
        );
        assert_eq!(week.to_buy(0), [("300 g".to_owned(), true)]);

        let part = HashSet::from(["part".to_owned()]);
        assert!(untick(&week.store, week.monday, week.monday, "ryz", &part).expect("unticked"));
        assert_eq!(
            week.to_buy(0),
            [("100 g".to_owned(), false), ("200 g".to_owned(), true)]
        );
    }

    #[test]
    fn a_rest_counts_on_top_of_a_part_that_two_phones_ticked() {
        for part in ["100 g rýže", "200 g rýže"] {
            let week = Week::new();
            let buy = |seen: &Seen, mark| {
                tell(&week.store, week.monday, week.monday, seen, mark);
            };
            week.plan(1, part);
            let first = to_tick(&week, "ryz");
            buy(&first, "one");
            week.plan(1, "300 g rýže");
            let rest = to_tick(&week, "ryz");
            // The other phone had no connection when it bought the first part. The
            // one with the rest has not heard of that yet.
            buy(&first, "other");
            buy(&rest, "rest");
            assert_eq!(week.to_buy(0), [("300 g".to_owned(), true)], "{part}");
            // Both bought the rest: it is still there only once.
            buy(&rest, "rest too");
            week.plan(1, "400 g rýže");
            assert_eq!(
                week.to_buy(0),
                [("100 g".to_owned(), false), ("300 g".to_owned(), true)],
                "{part}"
            );
        }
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
        // One more: two of the three are bought.
        week.plan(1, "1 1/2 cibule");
        let mut more = list("1×", false);
        more.extend(list("2×", true));
        more.remove(1);
        assert_eq!(week.list(0), more);
        week.tick(0, "cibul");
        assert_eq!(week.list(0), list("3×", true));
    }

    /// Amounts as the recipes of all dinners of the week show them, one line each.
    fn cooked(week: &Week) -> Vec<Quantity> {
        let settings = week.store.settings().expect("settings");
        let days = days_of_week(&week.store, week.monday).expect("days");
        let shown = days.into_iter().flat_map(|day| {
            let meal = day.meal_id.expect("a dinner");
            let meal = week.store.meal(meal).expect("a meal");
            let portions = Some(settings.portions_on(&day));
            let kitchen = Kitchen {
                stock: &Stock::of(&week.store).expect("a stock"),
                date: day.date,
                needs: &[],
                is_as_planned: true,
            };
            recipe(meal, portions, Vec::new(), &kitchen).scaled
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
                    let ticked = buyable(&item.need);
                    assert!(covers(&ticked, &sum), "{case}: {ticked:?}, {sum:?}");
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
        let parts = [flour("200 g", false), flour("300 g", true)].concat();
        assert_eq!(week.list(1), parts);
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
        let one = |bought| ("1×".to_owned(), bought);
        assert_eq!(week.to_buy(0), [one(false), one(true)]);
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
        let one = |bought| ("1×".to_owned(), bought);
        assert_eq!(week.to_buy(0), [one(false), one(true)]);
        assert_eq!(week.to_buy(2), [one(false)]);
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
    fn vegetables_in_tins_are_not_among_the_fresh_ones() {
        let week = Week::new();
        let department = |name: &str| {
            let items = list(&week.store, week.monday, week.day(0)).expect("a list");
            let mut items = items.items.into_iter();
            let item = items.find(|item| item.key == key_of(name));
            item.expect("listed").department
        };
        let tins = "1 plechovka ananas\n2 konzervy rajčata\n1 sklenice okurky";
        week.plan(0, &format!("{tins}\n3 papriky"));
        assert_eq!(department("ananas"), Department::Pantry);
        assert_eq!(department("rajčata"), Department::Pantry);
        assert_eq!(department("okurky"), Department::Pantry);
        assert_eq!(department("papriky"), Department::Produce);
        // Fresh ones for another dinner, or just some that somebody typed.
        week.plan(1, "500 g rajčata");
        assert_eq!(department("rajčata"), Department::Produce);
        let typed = |text| own::add_typed(&week.store, text, text, week.day(0)).expect("typed");
        typed("1 plechovka ananas");
        assert_eq!(department("ananas"), Department::Pantry);
        typed("ananas");
        assert_eq!(department("ananas"), Department::Produce);
        // The household knows best.
        week.store
            .place(&key_of("okurky"), "produce")
            .expect("placed");
        assert_eq!(department("okurky"), Department::Produce);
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
            let offsets = item.days.iter().map(|day| offset_of(week, *day));
            offsets.collect()
        });
        (days, item.is_some_and(|item| item.bought))
    }

    #[test]
    fn food_ticked_for_one_week_leaves_that_of_another_alone() {
        let keys = HashSet::from(["brokolic".to_owned()]);
        let tick_week = |week: &Week, monday: i32, today: i32| {
            let (monday, today) = (week.day(monday), week.day(today));
            let items = list(&week.store, monday, today).expect("a list").items;
            let item = items
                .iter()
                .find(|item| item.key == "brokolic" && !item.at_home)
                .expect("listed");
            buy(&week.store, monday, today, item);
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
        /// How many dinners of the past were cooked from what is ticked, by the Monday.
        eaten: HashMap<i32, usize>,
        /// What a phone without a connection bought and could not tell yet: the
        /// Monday of the list and the line as it showed it.
        untold: Option<(i32, Seen)>,
        /// How much of that is still there.
        untold_left: usize,
        /// Does a phone sometimes lose its connection?
        has_untold_shopping: bool,
        /// How many ticks there were.
        ticked: u32,
    }

    /// Does the dinner of that day take broccoli from what is ticked?
    fn is_from_basket(week: &Week, stock: &Stock, day: Date) -> bool {
        let plan = week.store.plan().expect("a plan");
        let needs = needs_of(&week.store, find(&plan, day).into_iter()).expect("needs");
        let need = needs.iter().find(|need| need.key == "brokolic");
        need.is_some_and(|need| stock.share(need).basket.is_some())
    }

    /// How many dinners the broccoli does for: one takes one piece.
    fn pieces(supply: &Supply) -> usize {
        let left = supply.amounts.get("ks").copied().unwrap_or_default();
        (0..).take_while(|count| f64::from(*count) < left).count()
    }

    impl Household {
        const DAYS: i32 = 42;

        fn new(seed: u64) -> Self {
            let week = Week::new();
            // One broccoli for each dinner, whoever plans it and how.
            for weekday in 0..7 {
                let habit = HabitDay {
                    weekday,
                    chosen: true,
                    who: Who::Family,
                };
                week.store.set_habit(&habit).expect("set");
            }
            Self {
                week,
                random: Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1),
                today: 0,
                needs: vec![false; 100],
                portions: 0,
                eaten: HashMap::new(),
                untold: None,
                untold_left: 0,
                has_untold_shopping: false,
                ticked: 0,
            }
        }

        /// Sends a tick, each under a name of its own.
        fn send(&mut self, start: Date, item: &Seen) -> String {
            self.ticked += 1;
            let mark = format!("tick {}", self.ticked);
            let today = self.week.day(self.today);
            tell(&self.week.store, start, today, item, &mark);
            mark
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
                    .filter(|day| *day >= tick.week && is_from_basket(&self.week, &stock, *day))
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
            if let Some((start, item)) = self.pay(monday) {
                self.send(start, &item);
            }
        }

        /// Buys only what the dinner of today needs, if it needs anything.
        fn shop_for_tonight(&mut self) {
            let (start, today) = (self.week.day(self.monday(0)), self.week.day(self.today));
            let items = list(&self.week.store, start, today).expect("a list").items;
            let item = items.iter().find(|item| item.key == "brokolic");
            match item.and_then(|item| Some((item, item.tonight.as_ref()?))) {
                Some((item, tonight)) if tonight.rest.is_some() => {
                    self.portions += 1;
                    self.send(start, &for_tonight(&self.week.store, item, tonight, today));
                }
                Some(_) => self.shop(self.monday(0)),
                None => {}
            }
        }

        /// Two dinners change places in one step. Nothing is lost on the way.
        fn move_dinner(&mut self, one: i32, other: i32) {
            if self.week.move_dinner(self.today, one, other) {
                let (first, second) = (self.needs(one), self.needs(other));
                self.needs[usize::try_from(one).expect("a day")] = second;
                self.needs[usize::try_from(other).expect("a day")] = first;
            }
        }

        /// Somebody plans a meal from its recipe. The dinner of that day goes to the
        /// other one when that is free.
        fn place(&mut self, one: i32, other: i32, broccoli: bool) {
            let is_free = one != other && !self.week.is_dinner(other);
            let other_to = (is_free && self.week.is_dinner(one)).then_some(other);
            let ingredients = if broccoli { "1 brokolice" } else { "1 mrkev" };
            self.week.place(self.today, one, ingredients, other_to);
            if other_to.is_some() {
                self.needs[usize::try_from(other).expect("a day")] = self.needs(one);
            }
            self.needs[usize::try_from(one).expect("a day")] = broccoli;
        }

        /// Nothing is cooked that day after all.
        fn drop_dinner(&mut self, offset: i32) {
            self.week.set(offset, None);
            self.needs[usize::try_from(offset).expect("a day")] = false;
        }

        fn is_untold(&self, monday: i32) -> bool {
            self.untold
                .as_ref()
                .is_some_and(|(week, _)| *week == monday)
        }

        /// The same on a phone without a connection.
        fn shop_untold(&mut self, monday: i32) {
            let before = self.portions;
            if self.untold.is_none()
                && let Some((_, item)) = self.pay(monday)
            {
                self.untold = Some((monday, item));
                self.untold_left = self.portions - before;
            }
        }

        /// The connection is back.
        fn tell(&mut self) {
            if let Some((monday, item)) = self.untold.take() {
                self.send(self.week.day(monday), &item);
            }
        }

        /// Somebody ticks a line that was not bought and takes it back. What
        /// the other phone bought, and may tell of meanwhile, must stay.
        fn tick_by_mistake(&mut self, monday: i32) {
            let (dinners, bought) = asked(&self.week, monday, self.today);
            if dinners.is_empty() || bought {
                return;
            }
            let (start, today) = (self.week.day(monday), self.week.day(self.today));
            let items = list(&self.week.store, start, today).expect("a list").items;
            let item = items.iter().find(|item| item.key == "brokolic");
            let item = seen(&self.week.store, item.expect("listed"), today);
            let told = self.random.below(3);
            if told == 0 {
                self.tell();
            }
            let mark = self.send(start, &item);
            if told == 1 {
                self.tell();
            }
            let store = &self.week.store;
            untick(store, start, today, "brokolic", &[mark].into()).expect("unticked");
        }

        /// Brings home what the list asks for.
        fn pay(&mut self, monday: i32) -> Option<(Date, Seen)> {
            let (dinners, bought) = asked(&self.week, monday, self.today);
            if dinners.is_empty() || bought {
                return None;
            }
            let start = self.week.day(monday);
            let here = self.ticks().into_iter().find(|tick| tick.week == start);
            let here = here.map_or(0, |tick| self.unspent(&tick).0);
            let today = self.week.day(self.today);
            let items = list(&self.week.store, start, today).expect("a list").items;
            let item = items.iter().find(|item| item.key == "brokolic");
            self.portions += dinners.len() - here;
            Some((start, seen(&self.week.store, item.expect("listed"), today)))
        }

        fn put_away(&mut self, monday: i32) {
            let (start, today) = (self.week.day(monday), self.week.day(self.today));
            let items = list(&self.week.store, start, today).expect("a list").items;
            if items
                .iter()
                .any(|item| item.key == "brokolic" && item.bought && !item.had)
            {
                let keys = HashSet::from(["brokolic".to_owned()]);
                stock_bought(&self.week.store, start, today, &keys).expect("moved");
            }
        }

        /// It was not bought after all. Then the dinners that were cooked from it took
        /// what else was there.
        fn untick(&mut self, monday: i32) {
            let start = self.week.day(monday);
            if let Some(tick) = self.ticks().into_iter().find(|tick| tick.week == start) {
                self.portions -= self.unspent(&tick).0;
                let eaten = self.eaten.remove(&monday).unwrap_or_default();
                self.portions = self.portions.saturating_sub(eaten);
                take_back(
                    &self.week.store,
                    start,
                    self.week.day(self.today),
                    "brokolic",
                );
            }
        }

        /// What waited for a dinner too long is thrown away.
        fn throw_away(&mut self) {
            let today = self.week.day(self.today);
            let pantry = self.week.store.pantry().expect("a pantry");
            let Some(left) = pantry.into_iter().next().and_then(|item| item.bought_for) else {
                return;
            };
            if !left.supply.is_used_up() && left.until + 14.days() < today {
                let stock = self.stock();
                let taken = (0..self.today)
                    .map(|offset| self.week.day(offset))
                    .filter(|day| *day >= left.since && *day <= left.until + 14.days())
                    .filter(|day| self.needs(offset_of(&self.week, *day)))
                    .filter(|day| !is_from_basket(&self.week, &stock, *day))
                    .count();
                settle(&self.week.store, today).expect("settled");
                self.portions -= pieces(&left.supply).saturating_sub(taken);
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
                    |day: &i32| is_from_basket(&self.week, &stock, self.week.day(*day));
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
            // With a phone that tells late the same may be bought twice, and what is
            // not sure is rather asked for again.
            if self.has_untold_shopping {
                return Ok(());
            }
            // Nothing is asked for that is there, unless it is too old by then or
            // ticked for a dinner that was called off: that shows as bought.
            let pantry = self.week.store.pantry().expect("a pantry");
            let keeps = pantry.into_iter().next().and_then(|item| item.bought_for);
            let keeps = keeps.filter(|left| !left.supply.is_used_up());
            let in_time = |day: &i32| {
                keeps
                    .as_ref()
                    .is_none_or(|left| self.week.day(*day) <= left.until + 14.days())
            };
            let needed = (self.today..self.monday(4))
                .filter(|day| self.needs(*day) && in_time(day))
                .count();
            let idle: usize = self.ticks().iter().map(|tick| self.unspent(tick).1).sum();
            // Nor does what is ticked for a dinner after that day help before.
            let later = (self.today..self.monday(4))
                .filter(|day| !in_time(day))
                .filter(|day| is_from_basket(&self.week, &stock, self.week.day(*day)))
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
                    match self
                        .random
                        .below(29 + 7 * i32::from(self.has_untold_shopping))
                    {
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
                        17..21 => self.move_dinner(one, other),
                        21 | 22 => self.shop_for_tonight(),
                        23..26 => {
                            let broccoli = self.random.below(3) > 0;
                            self.place(one, other, broccoli);
                        }
                        26..29 => self.drop_dinner(one),
                        29..32 => self.tell(),
                        34.. => {
                            let weeks = self.random.below(3);
                            self.tick_by_mistake(self.monday(weeks));
                        }
                        32.. => {
                            let weeks = self.random.below(3);
                            self.shop_untold(self.monday(weeks));
                        }
                        _ => {
                            let weeks = self.random.below(5) - 2;
                            let monday = self.monday(weeks);
                            if monday >= 0 {
                                self.put_away(monday);
                            }
                        }
                    }
                    let ticked: HashSet<Date> = self.ticks().iter().map(|it| it.week).collect();
                    let week = &self.week;
                    self.eaten
                        .retain(|monday, _| ticked.contains(&week.day(*monday)));
                    self.check().map_err(|error| {
                        format!("day {}, {} there: {error}", self.today, self.portions)
                    })?;
                }
                if self.needs(self.today) {
                    // Who comes home with the food cooks from it, told or not.
                    if self.is_untold(self.monday(0)) && self.untold_left > 0 {
                        self.untold_left -= 1;
                    } else {
                        self.shop(self.monday(0));
                    }
                    if self.portions == 0 {
                        return Err(format!("day {}: NOTHING TO EAT", self.today));
                    }
                    self.portions -= 1;
                    let today = self.week.day(self.today);
                    if is_from_basket(&self.week, &self.stock(), today) {
                        *self.eaten.entry(self.monday(0)).or_default() += 1;
                    }
                }
                self.today += 1;
            }
            Ok(())
        }
    }

    // PANTRY SIMULATION

    fn offset_of(week: &Week, day: Date) -> i32 {
        week.monday.until(day).expect("a span").get_days()
    }

    fn live(seeds: std::ops::RangeInclusive<u64>, has_untold_shopping: bool) {
        let failed: Vec<String> = seeds
            .filter_map(|seed| {
                let household = Household {
                    has_untold_shopping,
                    ..Household::new(seed)
                };
                let lived = household.live();
                lived.err().map(|error| format!("seed {seed}, {error}"))
            })
            .collect();
        assert!(failed.is_empty(), "{} failed: {failed:#?}", failed.len());
    }

    #[test]
    fn the_list_knows_what_lies_in_the_kitchen() {
        live(1..=12, false);
    }

    #[test]
    fn a_tick_that_comes_late_claims_no_more_than_was_bought() {
        live(1..=12, true);
    }

    #[test]
    #[ignore = "takes minutes; to be run with --release after a change of these rules"]
    fn the_list_knows_what_lies_in_the_kitchen_of_many() {
        std::thread::scope(|scope| {
            for part in 0..6 {
                scope.spawn(move || live(part * 1000 + 1..=(part + 1) * 1000, part % 2 == 1));
            }
        });
    }
}
