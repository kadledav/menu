//! The shopping list of a week: ingredients of the planned meals, added up,
//! what somebody added by hand, and what of it was already bought.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use jiff::ToSpan;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::amounts::{Amounts, add, at_least, covers, less};
use crate::dates::{days_between, monday_of};
use crate::department::Department;
use crate::error::AppError;
use crate::food::{Food, best_name};
use crate::ingredient::{Ingredient, Quantity, Unit, parse_lines};
use crate::own::{self, Wish};
use crate::stock::{self, Stock};
use crate::store::{OwnItem, PANTRY_NAME_CHARS, PlanDay, Purchase, Store, Tick};
use crate::text::{fold, whole_words};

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
    /// Names of what is to be bought though most kitchens have it all the time.
    /// Empty once somebody said what they have.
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
    /// What the recipes of the dinners add up to, with what is bought already.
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

/// One ingredient of one dinner, counted for the people who eat.
struct Need {
    date: Date,
    meal: String,
    ingredient: Ingredient,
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
                    ..item(key, &same[0].name, &[])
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
        item.department = Department::placed(&placements, &item.key, &item.name);
        item.tonight = with_own(item);
    }
    items.sort_by_cached_key(|item| fold(&item.name));
    let staples = if store.are_staples_known()? {
        Vec::new()
    } else {
        items
            .iter()
            .filter(|item| !item.at_home && !item.bought && !item.days.is_empty())
            .filter(|item| Food::from_key(&item.key).is_staple())
            .map(|item| item.name.clone())
            .collect()
    };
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

/// The ticks that the one of a food in a week is made of.
#[derive(Debug, Default)]
struct Marks {
    bought: Vec<String>,
    had: Vec<String>,
}

impl Marks {
    /// Did nobody buy any of it?
    fn is_had(&self) -> bool {
        self.bought.is_empty() && !self.had.is_empty()
    }

    /// Those that a tap on the line takes back: what was bought first, and what
    /// somebody had stays so.
    fn shown(&self) -> Vec<String> {
        match self.is_had() {
            true => self.had.clone(),
            false => self.bought.clone(),
        }
    }

    fn all(&self) -> Vec<String> {
        [self.bought.as_slice(), &self.had].concat()
    }
}

/// By the week and the key of the food.
fn marks(store: &Store) -> Result<HashMap<(Date, String), Marks>, AppError> {
    let mut marks: HashMap<(Date, String), Marks> = HashMap::new();
    for purchase in store.purchases()? {
        let same = marks.entry((purchase.week, purchase.key)).or_default();
        let kind = match purchase.had {
            true => &mut same.had,
            false => &mut same.bought,
        };
        kind.push(purchase.mark);
    }
    Ok(marks)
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
        if !to_buy.is_empty() {
            let all = item(key, name, &to_buy);
            let is_tonight =
                |need: &&&Need| need.date == today && !stock.is_from_shopping(key, today);
            let tonight: Vec<&Need> = to_buy.iter().filter(is_tonight).copied().collect();
            match ticks.remove(key) {
                None => items.push(Item {
                    tonight: part_for(&tonight, &all.need),
                    ..all
                }),
                Some(tick) => {
                    let marks = marks_of(key);
                    // Compared from the day of the tick: dinners eaten since then
                    // used their part of what was bought.
                    let since = needs
                        .iter()
                        .filter(|need| need.date >= tick.since && !is_covered(need));
                    let (eaten, _): (Vec<&Need>, Vec<&Need>) =
                        since.clone().partition(|need| need.date < today);
                    let have = less(&tick.amounts, &sum(eaten.into_iter()));
                    if covers(&tick.amounts, &sum(since)) {
                        items.push(Item {
                            bought: true,
                            had: marks.is_had(),
                            marks: marks.shown(),
                            ..all
                        });
                    } else {
                        items.push(Item {
                            part: less(&all.need, &have),
                            // Not divided any further.
                            tonight: part_for(&tonight, &Amounts::new()),
                            already: Some(Already {
                                marks: marks.all(),
                                amounts: have.clone(),
                                dinners: tick.dinners.unwrap_or_default(),
                            }),
                            ..all
                        });
                        if !have.is_empty() {
                            items.push(Item {
                                bought: true,
                                had: marks.is_had(),
                                marks: marks.shown(),
                                part: have,
                                ..item(key, name, &to_buy)
                            });
                        }
                    }
                }
            }
        }
        if !at_home.is_empty() {
            items.push(Item {
                at_home: true,
                ..item(key, name, &at_home)
            });
        }
    }

    for tick in ticks.into_values() {
        let marks = marks_of(&tick.key);
        // What they only had is of no use without a dinner.
        if !marks.is_had() {
            items.push(Item {
                bought: true,
                marks: marks.shown(),
                ..item(&tick.key, &tick.name, &[])
            });
        }
    }
    Ok(items)
}

/// What these dinners of today need, as a part of `all` that the line is for.
fn part_for(today: &[&Need], all: &Amounts) -> Option<Tonight> {
    let whole = item("", "", today);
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

/// Mondays of the weeks with bought things that nobody put away, from the
/// oldest that anybody still cares about.
fn ticked_weeks(store: &Store, today: Date) -> Result<BTreeSet<Date>, AppError> {
    let marks = marks(store)?;
    let mut ticks = store.ticks()?;
    ticks.retain(|tick| {
        let marks = marks.get(&(tick.week, tick.key.clone()));
        !marks.is_some_and(Marks::is_had) && days_between(tick.week, today) <= REMINDED_DAYS
    });
    Ok(ticks.into_iter().map(|tick| tick.week).collect())
}

/// Somebody opened the list of a week from the plan. Two people who shop
/// together then have the same one under the tab, for the rest of that day.
pub fn open(store: &Store, monday: Date, day: Date, today: Date) -> Result<(), AppError> {
    let is_over = monday.saturating_add(6.days()) < today;
    if day == today && !is_over {
        store.set_opened_list(today, monday)?;
    }
    Ok(())
}

/// Monday of the list that somebody opened today from the plan; otherwise of
/// the nearest week with something left to buy for its dinners; then of the one
/// nearest to today with ticked things that nobody put away; or of this one.
pub fn nearest_week(store: &Store, today: Date) -> Result<Date, AppError> {
    if let Some(opened) = store.opened_list(today)? {
        return Ok(opened);
    }
    let planned = store.plan()?.into_iter();
    let planned = planned.filter(|day| day.date >= today && day.meal_id.is_some());
    let weeks: BTreeSet<Date> = planned.map(|day| monday_of(day.date)).collect();
    for monday in weeks {
        let items = for_dinners(store, monday, today)?;
        if items.iter().any(|item| !item.at_home && !item.bought) {
            return Ok(monday);
        }
    }
    let this = monday_of(today);
    let ticked = ticked_weeks(store, today)?.into_iter();
    Ok(ticked
        .min_by_key(|week| days_between(this, *week).abs())
        .unwrap_or(this))
}

/// An item for these dinners, neither bought nor at home.
fn item(key: &str, name: &str, needs: &[&Need]) -> Item {
    let mut meals: Vec<String> = Vec::new();
    for need in needs {
        if !meals.contains(&need.meal) {
            meals.push(need.meal.clone());
        }
    }
    let need = sum(needs.iter().copied());
    Item {
        key: key.to_owned(),
        name: name.to_owned(),
        quantity: None,
        dinner_quantity: None,
        department: Department::Other,
        part: need.clone(),
        need,
        days: days_of(needs),
        meals,
        for_dinners: true,
        own: Vec::new(),
        already: None,
        marks: Vec::new(),
        at_home: false,
        bought: false,
        had: false,
        tonight: None,
    }
}

/// The best of the names it has; a note written by hand must not get lost.
fn shown_name(item: &Item) -> String {
    let own = || item.own.iter().map(|wish| wish.name.as_str());
    let noted = own().find(|name| name.ends_with(')'));
    let dinners = (!item.days.is_empty()).then_some(item.name.as_str());
    let best = noted.or_else(|| best_name(dinners.into_iter().chain(own())));
    best.unwrap_or(&item.name).to_owned()
}

fn is_at_home(stock: &Stock, key: &str, need: &Need) -> bool {
    !stock.is_from_shopping(key, need.date) && stock.covers(&Food::from_key(key), need.date)
}

/// In order. One dinner may need the same food twice: for the meat and for the
/// sauce.
fn days_of(needs: &[&Need]) -> Vec<Date> {
    let days: BTreeSet<Date> = needs.iter().map(|need| need.date).collect();
    days.into_iter().collect()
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
    pub already: Option<Already>,
    /// The day of the list on the phone. It was bought then or later.
    #[serde(default)]
    pub since: Option<Date>,
    /// It was not bought: they had it at home. Everything else is the same, but
    /// nobody carries it home and puts it away.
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
    let stock = Stock::of(store)?;
    recount(store, monday, today, seen, mark, &stock)
}

/// The same with what was at home by `home`: a tick counted again must not take
/// for its own what was there for other dinners.
fn recount(
    store: &Store,
    monday: Date,
    today: Date,
    seen: &Seen,
    mark: &str,
    home: &Stock,
) -> Result<(), AppError> {
    if count_in(store, monday, today, seen, home)? {
        store.add_purchase(&Purchase {
            week: monday,
            key: seen.key.clone(),
            mark: mark.to_owned(),
            seen: Some(
                serde_json::to_value(seen)
                    .map_err(|error| AppError::Internal(error.to_string()))?,
            ),
            had: seen.had,
        })?;
    }
    Ok(())
}

/// Counts it to what is bought for the week. Says whether any of it is there.
fn count_in(
    store: &Store,
    monday: Date,
    today: Date,
    seen: &Seen,
    home: &Stock,
) -> Result<bool, AppError> {
    let stock = Stock::of(store)?;
    let needs = needs(store, monday)?;
    let needs = needs.get(&seen.key).map_or(&[][..], Vec::as_slice);
    let was_seen = |need: &Need| seen.days.contains(&need.date);
    let is_there = |need: &Need| need.date >= today && is_at_home(home, &seen.key, need);
    let at_home = needs.iter().filter(|need| was_seen(need) && is_there(need));
    // Also dinners that came later: nobody told what they were cooked from.
    let is_after = |need: &Need| seen.since.is_some_and(|since| need.date >= since);
    let is_untold = |need: &Need| {
        need.date < today
            && !stock.is_from_shopping(&seen.key, need.date)
            && (was_seen(need) || is_after(need))
    };
    let eaten = needs.iter().filter(|need| is_untold(need));

    // The days it may still be for.
    let mut open = seen.days.clone();
    let is_over = |need: &Need| need.date < today || is_there(need);
    open.retain(|day| !needs.iter().any(|need| need.date == *day && is_over(need)));
    open.sort_unstable();
    let others: Vec<&Need> = eaten.clone().filter(|need| !was_seen(need)).collect();
    open.drain(..days_of(&others).len().min(open.len()));

    settle(store, today)?;
    let mut ticks = store.ticks()?.into_iter();
    let before = ticks.find(|tick| tick.week == monday && tick.key == seen.key);
    let already = seen.already.as_ref();
    // Is all that is bought something this phone knew of? Then this is on top.
    let purchases = purchases_of(store, monday, &seen.key)?;
    let is_known = |mark| already.is_some_and(|already| already.marks.contains(mark));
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
    let already = already.map(|already| &already.amounts);
    let already = already.cloned().unwrap_or_default();
    let mut put_away = sum(at_home);
    if !is_kept {
        put_away = less(&put_away, &already);
    }
    // What was bought now, without what is gone or came home in another way.
    let mut have = less(&seen.need, &already);
    have = less(&less(&have, &put_away), &sum(eaten));
    if open.is_empty() || (have.is_empty() && !seen.need.is_empty()) {
        return Ok(false);
    }
    if let Some(before) = &before {
        if is_kept {
            add(&mut have, &before.amounts);
        } else if is_there_yet {
            // Somebody else ticked the part before as well. This is on top of what
            // is left of that part.
            let gone = less(&already, &before.amounts);
            add(&mut have, &less(&already, &gone));
        }
    }

    let items = for_dinners(store, monday, today)?;
    let mut same = items.into_iter().filter(|item| item.key == seen.key);
    let (amounts, days) = match same.find(|item| !item.at_home) {
        Some(item) if item.bought => return Ok(true),
        Some(item) if covers(&have, &item.need) => (buyable(&item.need), item.days),
        Some(_) => {
            let mut have = buyable(&have);
            if let Some(before) = before.filter(|_| !is_kept) {
                if covers(&before.amounts, &have) {
                    // The very same purchase, ticked on two phones.
                    return Ok(true);
                }
                at_least(&mut have, &before.amounts);
            }
            let is_ahead = |need: &&Need| need.date >= today && !is_there(need);
            let ahead: Vec<&Need> = needs.iter().filter(is_ahead).collect();
            let days = days_enough_for(&have, &ahead);
            (have, days)
        }
        // Bought for a dinner that was called off or that has changed.
        None => (buyable(&have), open.clone()),
    };
    let last_dinner = days.last().or(open.last()).copied();
    store.set_tick(&Tick {
        week: monday,
        key: seen.key.clone(),
        name: best_name(needs.iter().map(|need| need.ingredient.name.as_str()))
            .unwrap_or(&seen.name)
            .to_owned(),
        amounts,
        since: today,
        last_dinner,
        dinners: Some(count(&days)),
    })?;
    Ok(true)
}

/// The ticks that the one of this food in this week is made of, in order.
fn purchases_of(store: &Store, monday: Date, key: &str) -> Result<Vec<Purchase>, AppError> {
    let mut purchases = store.purchases()?;
    purchases.retain(|purchase| purchase.week == monday && purchase.key == key);
    Ok(purchases)
}

/// The first dinners that there is enough for.
fn days_enough_for(have: &Amounts, needs: &[&Need]) -> Vec<Date> {
    let mut days = days_of(needs);
    while let Some(last) = days.last() {
        let first = needs.iter().copied().filter(|need| need.date <= *last);
        if covers(have, &sum(first)) {
            break;
        }
        days.pop();
    }
    days
}

/// Takes back the ticks that somebody saw. What another phone ticked too, or
/// before the rest, stays bought: it is counted again as if it came now. Tells
/// whether there was any.
pub fn untick(
    store: &Store,
    monday: Date,
    today: Date,
    key: &str,
    marks: &HashSet<String>,
) -> Result<bool, AppError> {
    let (taken, left): (Vec<Purchase>, Vec<Purchase>) = purchases_of(store, monday, key)?
        .into_iter()
        .partition(|purchase| marks.contains(&purchase.mark));
    if taken.is_empty() {
        return Ok(false);
    }
    if left.iter().any(|purchase| purchase.seen.is_none()) {
        // From before version 0.4: nobody knows how much of it that one was.
        for purchase in &taken {
            store.remove_purchase(purchase)?;
        }
        return Ok(true);
    }
    let home = settle(store, today)?;
    store.remove_tick(monday, key)?;
    for purchase in left {
        if let Some(seen) = purchase.seen {
            let seen: Seen = serde_json::from_value(seen)
                .map_err(|error| AppError::Internal(error.to_string()))?;
            recount(store, monday, today, &seen, &purchase.mark, &home)?;
        }
    }
    Ok(true)
}

/// Moves the items with these keys, the ticked ones the page showed, to the
/// food at home, where they last for the dinners they were bought for. When
/// any of them does not count as bought any more, none is moved. What cannot be
/// kept there stays ticked: a name without a letter or a digit, and food that
/// is not enough for a single dinner until the rest of it is bought.
pub fn stock_bought(
    store: &Store,
    monday: Date,
    today: Date,
    keys: &HashSet<String>,
) -> Result<(), AppError> {
    let mut items = for_dinners(store, monday, today)?;
    let waits = |key: &str, items: &[Item]| {
        items
            .iter()
            .any(|item| item.key == key && !item.at_home && !item.bought)
    };
    let unfinished: HashSet<String> = keys
        .iter()
        .filter(|key| waits(key, &items))
        .cloned()
        .collect();
    items.retain(|item| item.bought && !item.had && keys.contains(&item.key));
    if items.len() < keys.len() {
        return Err(AppError::conflict(
            "Nákupní seznam se mezitím změnil. Zkontroluj ho a zkus to znovu.",
        ));
    }
    stock::forget_gone(store, today)?;
    put_home(store, monday, today, keys, &unfinished)?;
    forget_stocked(store)
}

/// The dinner of this day is about to leave its week, where alone the ticks
/// count. What is ticked for it is at home from now on and waits for the dinner
/// wherever it goes, together with the rest of the same tick.
pub fn take_along(store: &Store, date: Date, today: Date) -> Result<(), AppError> {
    let monday = monday_of(date);
    let stock = Stock::of(store)?;
    let mut keys = HashSet::new();
    for tick in store.ticks()? {
        if tick.week == monday && stock.is_from_shopping(&tick.key, date) {
            keys.insert(tick.key);
        }
    }
    let items = for_dinners(store, monday, today)?.into_iter();
    let waiting = items.filter(|item| !item.at_home && !item.bought);
    let unfinished = waiting.map(|item| item.key).collect();
    put_home(store, monday, today, &keys, &unfinished)
}

/// Moves what is ticked under these keys to the food at home. More of the
/// `unfinished` is still to be bought.
fn put_home(
    store: &Store,
    monday: Date,
    today: Date,
    keys: &HashSet<String>,
    unfinished: &HashSet<String>,
) -> Result<(), AppError> {
    let stock = settle(store, today)?;
    let needs = needs(store, monday)?;
    for tick in store.ticks()? {
        if tick.week != monday || !keys.contains(&tick.key) {
            continue;
        }
        let is_unfinished = unfinished.contains(&tick.key);
        let known = tick.dinners.unwrap_or_default();
        let name = whole_words(&tick.name, PANTRY_NAME_CHARS);
        let Some(food) =
            Food::named(&tick.name).filter(|_| !name.is_empty() && !(is_unfinished && known == 0))
        else {
            continue;
        };
        // For as many dinners as it was ticked for, or more when others share
        // it now and there is enough for them.
        let planned: Vec<&Need> = needs
            .get(&tick.key)
            .into_iter()
            .flatten()
            .filter(|need| !is_unfinished && need.date >= today)
            .filter(|need| !is_at_home(&stock, &tick.key, need))
            .collect();
        let planned = days_of(&planned);
        // One that was called off since counts too: the food for it is at home.
        // Sunday when nothing is known: some dinner of the week it was.
        let until = planned
            .last()
            .copied()
            .max(tick.last_dinner)
            .unwrap_or_else(|| tick.week.saturating_add(6.days()));
        stock::buy(
            store,
            &name,
            &food,
            count(&planned).max(known),
            until,
            today,
        )?;
        for purchase in purchases_of(store, tick.week, &tick.key)? {
            // One from before version 0.4 has no name of its own.
            if !purchase.mark.is_empty() {
                store.note_put_away(&purchase.mark, &name, today)?;
            }
        }
        store.remove_tick(tick.week, &tick.key)?;
    }
    Ok(())
}

/// Writes down what is left today of all that was bought, before any of it
/// changes: what was eaten stays eaten then, and from what it was. Returns the
/// stock as it was.
fn settle(store: &Store, today: Date) -> Result<Stock, AppError> {
    let stock = Stock::of(store)?;
    stock.settle(store, today)?;
    // Baskets that nobody put away for months have many ticks in a few weeks.
    let mut weeks = BTreeMap::new();
    for mut tick in store.ticks()? {
        let needs = match weeks.entry(tick.week) {
            Entry::Occupied(known) => known.into_mut(),
            Entry::Vacant(new) => new.insert(needs(store, tick.week)?),
        };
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
            Some(dinners) => dinners.saturating_sub(count(&days_of(&eaten))),
            // Not known; when no dinner needs it any more, one was called off.
            None if taken.is_empty() => 1,
            None => count(&days_of(&ahead)),
        });
        for (unit, amount) in sum(eaten.into_iter()) {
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
        let portions = settings.portions_on(&day);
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

fn sum<'a>(needs: impl Iterator<Item = &'a Need>) -> Amounts {
    let mut amounts = Amounts::new();
    for quantity in needs.filter_map(|need| need.ingredient.quantity) {
        *amounts.entry(quantity.unit.code().to_owned()).or_default() += quantity.amount;
    }
    amounts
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
mod tests {
    use super::*;
    use crate::food::key_of;
    use crate::moving::{Move, Shown, move_dinner};
    use crate::planner::{find, revision};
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
                portions: planned.and_then(|day| day.portions),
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

        /// Moves a dinner as one of the pages does. Tells whether there was one.
        fn move_dinner(&self, today: i32, from: i32, to: i32) -> bool {
            let plan = self.store.plan().expect("a plan");
            let shown = |offset| Shown {
                date: self.day(offset),
                revision: revision(find(&plan, self.day(offset))),
            };
            let is_dinner = find(&plan, self.day(from)).is_some_and(|day| day.meal_id.is_some());
            if from == to || !is_dinner {
                return false;
            }
            let wish = Move {
                from: shown(from),
                to: shown(to),
                nobody_cooks: false,
            };
            move_dinner(&self.store, &wish, self.day(today)).expect("moved");
            true
        }

        /// For how many the dinner of a day is cooked.
        fn cook_for(&self, offset: i32, portions: u32) {
            let plan = self.store.plan().expect("a plan");
            let day = find(&plan, self.day(offset)).expect("a day");
            let portions = Some(portions);
            self.store
                .set_day(&PlanDay { portions, ..*day })
                .expect("set");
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
    fn seen(item: &Item, today: Date) -> Seen {
        Seen {
            key: item.key.clone(),
            name: item.name.clone(),
            need: item.need.clone(),
            days: item.days.clone(),
            already: item.already.clone(),
            since: Some(today),
            had: false,
        }
    }

    /// The same when the phone shows only what is for tonight.
    fn for_tonight(item: &Item, tonight: &Tonight, today: Date) -> Seen {
        Seen {
            need: tonight.need.clone(),
            days: tonight.days.clone(),
            ..seen(item, today)
        }
    }

    fn buy(store: &Store, monday: Date, today: Date, item: &Item) {
        tick(store, monday, today, &seen(item, today), "tick").expect("ticked");
    }

    /// Unticks a line that shows all its ticks.
    fn take_back(store: &Store, monday: Date, today: Date, key: &str) {
        let purchases = purchases_of(store, monday, key).expect("purchases");
        let marks = purchases.into_iter().map(|purchase| purchase.mark);
        untick(store, monday, today, key, &marks.collect()).expect("unticked");
    }

    fn until(item: &PantryItem) -> Date {
        item.bought_for.expect("a date").until
    }

    /// What is to be bought, as a phone shows it.
    fn to_tick(week: &Week, key: &str) -> Seen {
        let items = list(&week.store, week.monday, week.monday).expect("a list");
        let is_it = |item: &&Item| item.key == key && !item.at_home && !item.bought;
        let item = items.items.iter().find(is_it).expect("to buy");
        seen(item, week.monday)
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
        tick(
            &week.store,
            week.monday,
            week.monday,
            &to_tick(&week, "ryz"),
            "part",
        )
        .expect("ticked");
        // The same evening needs more now.
        week.plan(1, "300 g rýže");
        tick(
            &week.store,
            week.monday,
            week.monday,
            &to_tick(&week, "ryz"),
            "rest",
        )
        .expect("ticked");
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
                tick(&week.store, week.monday, week.monday, seen, mark).expect("ticked");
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
        let dinners = dinners(&week.store, week.monday).expect("dinners");
        let shown = dinners.into_iter().flat_map(|(day, id)| {
            let meal = week.store.meal(id).expect("a meal");
            let portions = Some(settings.portions_on(&day));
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

    impl Household {
        const DAYS: i32 = 42;

        fn new(seed: u64) -> Self {
            Self {
                week: Week::new(),
                random: Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1),
                today: 0,
                needs: vec![false; 100],
                portions: 0,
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
            tick(&self.week.store, start, today, item, &mark).expect("ticked");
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
            if let Some((start, item)) = self.pay(monday) {
                self.send(start, &item);
            }
        }

        /// It lies there though the list asks for it. From now on it counts, but
        /// nobody has it to put away.
        fn find_at_home(&mut self, monday: i32) {
            if let Some((start, item)) = self.pay(monday) {
                self.send(start, &Seen { had: true, ..item });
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
                    self.send(start, &for_tonight(item, tonight, today));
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
            let item = seen(item.expect("listed"), today);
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
            Some((start, seen(item.expect("listed"), today)))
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

        /// It was not bought after all.
        fn untick(&mut self, monday: i32) {
            let start = self.week.day(monday);
            if let Some(tick) = self.ticks().into_iter().find(|tick| tick.week == start) {
                self.portions -= self.unspent(&tick).0;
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
            // With a phone that tells late the same may be bought twice, and what is
            // not sure is rather asked for again.
            if self.has_untold_shopping {
                return Ok(());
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
                    match self
                        .random
                        .below(26 + 7 * i32::from(self.has_untold_shopping))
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
                        21..24 => {
                            let weeks = self.random.below(3);
                            self.find_at_home(self.monday(weeks));
                        }
                        24 | 25 => self.shop_for_tonight(),
                        26..29 => self.tell(),
                        31.. => {
                            let weeks = self.random.below(3);
                            self.tick_by_mistake(self.monday(weeks));
                        }
                        29.. => {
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
                }
                self.today += 1;
            }
            Ok(())
        }
    }

    /// Two weeks of pasta by weight, for another number of people every evening.
    /// Counts what was brought home for each of the weeks.
    struct Pasta {
        week: Week,
        random: Random,
        today: i32,
        /// Grams for the dinner of each day.
        needs: [i64; 14],
        /// Grams that are there, by the week they were ticked in.
        there: [i64; 2],
        /// Ticks that can be taken back: nothing of them was eaten.
        fresh: Vec<(usize, String, i64)>,
        ticked: u32,
    }

    impl Pasta {
        fn new(seed: u64) -> Self {
            Self {
                week: Week::new(),
                random: Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1),
                today: 0,
                needs: [0; 14],
                there: [0; 2],
                fresh: Vec::new(),
                ticked: 0,
            }
        }

        fn monday(&self, part: usize) -> Date {
            self.week.day(if part == 0 { 0 } else { 7 })
        }

        fn item(&self, part: usize) -> Option<Item> {
            let today = self.week.day(self.today);
            let items = list(&self.week.store, self.monday(part), today).expect("a list");
            items.items.into_iter().find(|item| !item.bought)
        }

        fn grams(need: &Amounts) -> i64 {
            #[expect(clippy::cast_possible_truncation, reason = "small whole numbers")]
            quantities(need)
                .values()
                .map(|amount| amount.round() as i64)
                .sum()
        }

        /// Ticks the line of a week, or its part for tonight.
        fn shop(&mut self, part: usize, only_tonight: bool, had: bool) {
            let today = self.week.day(self.today);
            let Some(item) = self.item(part) else {
                return;
            };
            let seen = match item.tonight.as_ref().filter(|_| only_tonight) {
                Some(tonight) if tonight.rest.is_some() => for_tonight(&item, tonight, today),
                _ => seen(&item, today),
            };
            // What the line says: less than is needed when a part is bought.
            let grams = if seen.need == item.need {
                Self::grams(&item.part)
            } else {
                Self::grams(&seen.need)
            };
            self.ticked += 1;
            let mark = format!("tick {}", self.ticked);
            let seen = Seen { had, ..seen };
            tick(&self.week.store, self.monday(part), today, &seen, &mark).expect("ticked");
            self.there[part] += grams;
            self.fresh.push((part, mark, grams));
        }

        fn untick(&mut self) {
            if self.fresh.is_empty() {
                return;
            }
            let count = i32::try_from(self.fresh.len()).expect("few");
            let index = usize::try_from(self.random.below(count)).expect("an index");
            let (part, mark, grams) = self.fresh.remove(index);
            let (monday, today) = (self.monday(part), self.week.day(self.today));
            let store = &self.week.store;
            untick(store, monday, today, "testovin", &[mark].into()).expect("unticked");
            self.there[part] -= grams;
        }

        fn check(&self) -> Result<(), String> {
            for part in 0..2 {
                let days = 7 * part..7 * (part + 1);
                let today = usize::try_from(self.today).expect("a day");
                let needed: i64 = days
                    .filter(|day| *day >= today)
                    .map(|day| self.needs[day])
                    .sum();
                let asked = self.item(part).map_or(0, |item| Self::grams(&item.part));
                let there = self.there[part];
                if asked + there < needed {
                    return Err(format!(
                        "week {part}: {there} g there, {asked} of {needed} asked"
                    ));
                }
                if asked > needed {
                    return Err(format!("week {part}: {asked} asked, {needed} needed"));
                }
            }
            Ok(())
        }

        fn live(mut self) -> Result<(), String> {
            while self.today < 14 {
                for _ in 0..self.random.below(6) {
                    let left = 14 - self.today;
                    let one = self.today + self.random.below(left);
                    let day = usize::try_from(one).expect("a day");
                    let part = day / 7;
                    match self.random.below(14) {
                        0..3 => {
                            let is_new = self.needs[day] == 0;
                            self.week.plan(one, "200 g těstoviny");
                            if is_new {
                                self.week.cook_for(one, 4);
                                self.needs[day] = 200;
                            }
                        }
                        3 => {
                            self.week.plan(one, "");
                            self.needs[day] = 0;
                        }
                        4..7 if self.needs[day] > 0 => {
                            let portions = self.random.below(9) + 1;
                            self.week.cook_for(one, portions.unsigned_abs());
                            self.needs[day] = 50 * i64::from(portions);
                        }
                        // Within the week: what goes to another one is put away,
                        // and nobody knows how much that was.
                        7 | 8 => self.swap(one),
                        9 | 10 => self.shop(part, false, false),
                        11 => self.shop(part, false, true),
                        12 => self.shop(part, true, false),
                        _ => self.untick(),
                    }
                    self.check()
                        .map_err(|error| format!("day {}: {error}", self.today))?;
                }
                let day = usize::try_from(self.today).expect("a day");
                let part = day / 7;
                if self.needs[day] > 0 {
                    self.shop(part, true, false);
                    if self.there[part] < self.needs[day] {
                        return Err(format!("day {day}: NOT ENOUGH TO EAT"));
                    }
                    self.there[part] -= self.needs[day];
                    self.fresh.retain(|(week, ..)| *week != part);
                }
                self.today += 1;
            }
            Ok(())
        }

        /// The evenings keep their people, so the amounts stay where they are
        /// when both have pasta.
        fn swap(&mut self, one: i32) {
            let other = one - one % 7 + self.random.below(7);
            if other < self.today || !self.week.move_dinner(self.today, one, other) {
                return;
            }
            let settings = self.week.store.settings().expect("settings");
            for (day, id) in
                dinners(&self.week.store, self.week.day(one - one % 7)).expect("dinners")
            {
                let index = usize::try_from(offset_of(&self.week, day.date)).expect("a day");
                let meal = self.week.store.meal(id).expect("a meal");
                let is_pasta = !meal.data.ingredients.is_empty();
                #[expect(clippy::cast_possible_truncation, reason = "small whole numbers")]
                let portions = settings.portions_on(&day) as i64;
                self.needs[index] = if is_pasta { 50 * portions } else { 0 };
            }
            for day in [one, other] {
                let plan = self.week.store.plan().expect("a plan");
                if find(&plan, self.week.day(day)).is_none_or(|day| day.meal_id.is_none()) {
                    self.needs[usize::try_from(day).expect("a day")] = 0;
                }
            }
        }
    }

    fn weigh(seeds: std::ops::RangeInclusive<u64>) {
        let failed: Vec<String> = seeds
            .filter_map(|seed| {
                let lived = Pasta::new(seed).live();
                lived.err().map(|error| format!("seed {seed}, {error}"))
            })
            .collect();
        assert!(failed.is_empty(), "{} failed: {failed:#?}", failed.len());
    }

    #[test]
    fn guests_are_never_short_of_pasta() {
        weigh(1..=40);
    }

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
            scope.spawn(|| weigh(1..=10_000));
        });
    }
}
