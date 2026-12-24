//! It got late for the planned dinner: something quick from what is at home comes instead,
//! and the planned one waits for the next free day of the week. All of it at once, there
//! and back.

use std::collections::HashSet;

use jiff::ToSpan;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::changing::{self, DayBefore, Kept, Moved};
use crate::dates::monday_of;
use crate::error::AppError;
use crate::moving::{Move, Shown, move_apart, move_dinner};
use crate::offers::{Effort, MealBrief, Offers, Suggestion, WORKDAY_MINUTES, brief};
use crate::picker::{FromHome, Turn, Wish};
use crate::planner::{DayChange, change_day, find, is_free, refuse_past, revision};
use crate::store::{Meal, PlanDay, Store, Twice, Who};
use crate::swapping;

/// Those that take no longer are all quick enough, so they take turns.
const QUICK_MINUTES: u32 = 30;
/// A dinner of another day has to save at least so much time.
const WORTH_A_SWAP: u32 = 15;
/// It is bought already, so it may take so much longer than a dish from what is at home.
const HARDLY_LONGER: u32 = 10;

#[derive(Debug, Deserialize)]
pub struct Hurry {
    /// Today with its dinner, as the page showed it.
    #[serde(flatten)]
    pub shown: Shown,
    /// What to have instead; without it the app looks for something quick.
    #[serde(default)]
    pub instead: Option<Instead>,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Instead {
    Meal(i64),
    /// The dinner of another day, which gets the one of today.
    Dinner(Shown),
    /// Nobody cooks after all.
    Nobody,
}

#[derive(Debug)]
pub enum Found {
    /// Everything for it is at home.
    Ready(Instead),
    /// Nothing is. This quick one lacks the least.
    Nearest(Option<Box<Suggestion>>),
}

#[derive(Debug, Serialize)]
pub struct Done {
    /// Where the planned dinner went; without it there was no free day and it is not
    /// planned any more.
    pub moved_to: Option<Date>,
    /// The other evening of a dish that is cooked for two, when that is another one now.
    pub moved: Vec<Moved>,
}

/// The planned dinner that the one of today stands in for.
#[derive(Debug, Serialize)]
pub struct Waiting {
    pub meal: MealBrief,
    #[serde(flatten)]
    pub put_off: Done,
}

/// All it takes to have the plan as it was. It is kept for the rest of the evening, for
/// both phones.
#[derive(Debug, Serialize, Deserialize)]
struct Back {
    /// The dinner that was planned for today.
    meal_id: i64,
    /// Where it went, as in `Done`.
    moved_to: Option<Date>,
    moved: Vec<Moved>,
    days: Kept,
    /// The days ahead that had the same dinner before.
    same: Vec<Date>,
    /// What came for this evening before and was not wanted.
    turned_down: Vec<i64>,
}

/// The last hurry of this evening, as it can be taken back now.
struct Last {
    back: Back,
    today: Shown,
    /// What came instead; none when nobody cooks.
    instead: Option<i64>,
    undo: Vec<DayBefore>,
}

/// Looks for something quicker than the planned dinner that needs no shopping: a dinner of
/// this week that is bought already, or another dish when that is clearly quicker. This
/// really puts the planned one off, so that its food counts where it belongs then. To be
/// run by `Store::as_if`.
pub fn find_quick(
    store: &Store,
    wish: &Hurry,
    today: Date,
    random: impl FnMut() -> f64,
) -> Result<Found, AppError> {
    let day = begin(store, wish, today)?;
    let swaps = swaps(store, &day, today)?;
    put_off(store, &day, today)?;

    let mut plan = store.plan()?;
    let ahead = plan.iter().filter(|day| day.date > today);
    let ahead: HashSet<i64> = ahead.filter_map(|day| day.meal_id).collect();
    // The people are still those who were to have the planned one.
    plan.retain(|day| day.date != today);
    plan.push(PlanDay {
        date: today,
        who: day.who,
        meal_id: None,
        revision: 0,
        portions: day.portions,
        twice: Twice::No,
    });
    let mut exclude = ahead;
    exclude.insert(day.dinner.id);
    exclude.extend(&day.turned_down);
    let quicker = |minutes: u32| WORKDAY_MINUTES.min(minutes.saturating_sub(1));
    let wish = Wish {
        for_kids: day.who == Who::Family,
        max_minutes: Some(day.dinner.data.minutes.map_or(WORKDAY_MINUTES, quicker)),
        from_home: FromHome::Rather,
        exclude,
        ..Wish::default()
    };
    let offers = Offers::new(store, plan, today, false)?;
    let is_for_later = |effort: &Effort| -> Result<bool, AppError> {
        Ok(!offers.takes(effort.meal_id, today, day.who)?.is_empty())
    };

    let efforts = offers.efforts(today, &wish);
    let (at_home, mut lacking): (Vec<Effort>, Vec<Effort>) =
        efforts.into_iter().partition(|effort| effort.lacks == 0);
    // Whoever has to shop first has no time for more, nor for anything slower than what
    // is on the page.
    let longest = day
        .shown_minutes
        .map_or(QUICK_MINUTES, |minutes| QUICK_MINUTES.min(minutes));
    lacking.retain(|effort| effort.minutes <= longest);
    let mut ready = Vec::new();
    for effort in at_home {
        if !is_for_later(&effort)? {
            ready.push(effort);
        }
    }
    if let Some(other) = best_swap(&swaps, &ready) {
        return Ok(Found::Ready(Instead::Dinner(other)));
    }
    // One that is clearly quicker goes before a swap, but not all the others with it.
    if let Some(swap) = swaps.iter().map(|(minutes, _)| *minutes).min() {
        ready.retain(|effort| effort.minutes <= swap);
    }
    let quick = ready
        .iter()
        .filter(|effort| effort.minutes <= QUICK_MINUTES && effort.turn != Turn::Repeat);
    let quick: HashSet<i64> = quick.map(|effort| effort.meal_id).collect();
    let shortest = || {
        ready
            .iter()
            .min_by_key(|effort| (effort.turn, effort.minutes))
    };
    if let Some(id) = offers
        .pick_among(&quick, today, &wish, random)
        .or_else(|| shortest().map(|effort| effort.meal_id))
    {
        return Ok(Found::Ready(Instead::Meal(id)));
    }

    lacking.sort_by_key(|effort| {
        (
            effort.out_of_season,
            effort.turn,
            effort.lacks,
            effort.minutes,
        )
    });
    for effort in lacking {
        if !is_for_later(&effort)? {
            let nearest = offers.suggestion(effort.meal_id, today, day.who)?;
            return Ok(Found::Nearest(Some(Box::new(nearest))));
        }
    }
    Ok(Found::Nearest(None))
}

/// Dinners that can change places with the one of today and save enough time, with their
/// minutes.
///
/// A dish for two evenings is only put off, and none comes tonight: more days would change
/// than anybody asked for.
fn swaps(store: &Store, day: &Planned, today: Date) -> Result<Vec<(u32, Shown)>, AppError> {
    if day.again.is_some() {
        return Ok(Vec::new());
    }
    let longest = match day.dinner.data.minutes {
        Some(minutes) => WORKDAY_MINUTES.min(minutes.saturating_sub(WORTH_A_SWAP)),
        None => QUICK_MINUTES,
    };
    let bought = swapping::bought(store, today)?.into_iter();
    let quicker = bought
        .filter(|other| !other.is_for_two_evenings && !day.turned_down.contains(&other.meal_id))
        .filter_map(|other| Some((other.minutes?, other.day)))
        .filter(|(minutes, _)| *minutes <= longest);
    Ok(quicker.collect())
}

/// The swap to have, unless one of the dishes that are `ready` is clearly quicker: of the
/// quick ones that of the nearest day, else the shortest.
fn best_swap(swaps: &[(u32, Shown)], ready: &[Effort]) -> Option<Shown> {
    let ready = ready.iter().filter(|effort| effort.turn != Turn::Repeat);
    let quickest = ready.map(|effort| effort.minutes).min();
    let fast = swaps.iter().filter(|(minutes, _)| {
        quickest.is_none_or(|quickest| *minutes <= quickest + HARDLY_LONGER)
    });
    let best = fast.min_by_key(|(minutes, day)| (QUICK_MINUTES.max(*minutes), day.date));
    best.map(|(_, day)| *day)
}

/// Has this instead of the planned dinner. To be run atomically.
pub fn have_instead(
    store: &Store,
    wish: &Hurry,
    instead: Instead,
    today: Date,
) -> Result<Done, AppError> {
    let day = begin(store, wish, today)?;
    let plan = store.plan()?;
    let is_same = |other: &&PlanDay| other.date > today && other.meal_id == Some(day.dinner.id);
    let same = plan.iter().filter(is_same).map(|other| other.date);
    let same = same.collect();
    let have = |store: &Store| match instead {
        Instead::Dinner(other) => {
            let swap = Move {
                from: other,
                to: day.shown,
                nobody_cooks: false,
            };
            move_dinner(store, &swap, today)
        }
        Instead::Meal(id) => replace(store, &day, day.who, Some(id), today),
        Instead::Nobody => replace(store, &day, Who::Nobody, None, today),
    };
    let ((), done) = changing::part(store, today, have)?;
    let days = Kept::of(store, &done)?;
    let of_dinner = done.moved.into_iter();
    let (moved, first): (Vec<Moved>, Vec<Moved>) = of_dinner
        .filter(|moved| moved.meal_id == day.dinner.id)
        .partition(|moved| moved.again);
    let back = Back {
        meal_id: day.dinner.id,
        moved_to: first.first().and_then(|moved| moved.to),
        moved,
        days,
        same,
        turned_down: day.turned_down,
    };
    store.set_stand_in(today, &back)?;
    Ok(back.put_off())
}

impl Back {
    fn put_off(self) -> Done {
        Done {
            moved_to: self.moved_to,
            moved: self.moved,
        }
    }
}

/// Puts the dinner off and has this one.
fn replace(
    store: &Store,
    day: &Planned,
    who: Who,
    meal_id: Option<i64>,
    today: Date,
) -> Result<(), AppError> {
    put_off(store, day, today)?;
    let change = DayChange {
        who,
        meal_id,
        revision: revision(find(&store.plan()?, today)),
        portions: day.portions,
    };
    change_day(store, today, &change, today).map(|_| ())
}

/// What the dinner of today stands in for, when it came of a hurry.
pub fn waiting(store: &Store, today: Date) -> Result<Option<Waiting>, AppError> {
    let Some(Last { back, .. }) = last(store, today)? else {
        return Ok(None);
    };
    Ok(Some(Waiting {
        meal: brief(&store.meal(back.meal_id)?),
        put_off: back.put_off(),
    }))
}

/// The plan is again as it was before the hurries of this evening, unless somebody changed
/// it meanwhile. `shown` is today as the page showed it. To be run atomically.
pub fn take_back(store: &Store, shown: Shown, today: Date) -> Result<(), AppError> {
    refuse_past(shown.date, today)?;
    match last(store, today)? {
        Some(last) if last.today == shown => put_back(store, &last, today),
        _ => Err(AppError::conflict(
            "Jídelníček mezitím změnil někdo jiný, proto se nic nevrátilo. Teď vidíte, co platí.",
        )),
    }
}

/// The last hurry of this evening, when the plan still is as that left it: what came of it
/// is there today, and the planned dinner is where it was put. The people may have changed.
fn last(store: &Store, today: Date) -> Result<Option<Last>, AppError> {
    let Some(mut back) = store.stand_in::<Back>(today)? else {
        return Ok(None);
    };
    let Some(mut undo) = back.days.undo(store)? else {
        return Ok(None);
    };
    let plan = store.plan()?;
    let Some(now) = find(&plan, today) else {
        return Ok(None);
    };
    if back.moved_to.is_none() {
        if !store.offers_meal(back.meal_id)? {
            return Ok(None);
        }
        // It was called off, but somebody may have planned it again since then.
        let is_again = |day: &&PlanDay| {
            day.date > today
                && day.meal_id == Some(back.meal_id)
                && day.twice == Twice::No
                && !back.same.contains(&day.date)
        };
        if let Some(day) = plan.iter().find(is_again) {
            back.moved_to = Some(day.date);
            undo.push(DayBefore {
                date: day.date,
                who: day.who,
                meal_id: None,
                portions: day.portions,
                cooked_on: None,
                revision: day.revision,
            });
        }
    }
    Ok(Some(Last {
        back,
        today: Shown {
            date: today,
            revision: now.revision,
        },
        instead: now.meal_id,
        undo,
    }))
}

fn put_back(store: &Store, last: &Last, today: Date) -> Result<(), AppError> {
    store.forget_stand_in()?;
    changing::put_back(store, &last.undo, today)
}

/// Today with its dinner, as it is before anything changes.
struct Planned {
    shown: Shown,
    who: Who,
    portions: Option<u32>,
    dinner: Meal,
    /// How long the one on the page takes, which may have come instead of it already.
    shown_minutes: Option<u32>,
    /// The other evening that it is cooked for.
    again: Option<Date>,
    turned_down: Vec<i64>,
}

/// The dinner there is no time for. What came instead of it the last time goes away first.
fn begin(store: &Store, wish: &Hurry, today: Date) -> Result<Planned, AppError> {
    let Some(last) = last(store, today)?.filter(|last| last.today == wish.shown) else {
        return planned(store, wish.shown, today);
    };
    put_back(store, &last, today)?;
    let now = Shown {
        date: today,
        revision: revision(find(&store.plan()?, today)),
    };
    let mut day = planned(store, now, today)?;
    day.turned_down = last.back.turned_down;
    day.turned_down.extend(last.instead);
    if let Some(instead) = last.instead {
        day.shown_minutes = store.meal(instead)?.data.minutes;
    }
    Ok(day)
}

fn changed_meanwhile() -> AppError {
    AppError::conflict(
        "Jídelníček mezitím změnil někdo jiný, proto se nic nezměnilo. Teď vidíte, co platí.",
    )
}

fn planned(store: &Store, shown: Shown, today: Date) -> Result<Planned, AppError> {
    refuse_past(shown.date, today)?;
    if shown.date != today {
        return Err(AppError::invalid("Spěchat se dá jen s dnešní večeří."));
    }
    let plan = store.plan()?;
    let day = find(&plan, today).filter(|day| day.revision == shown.revision);
    let dinner = day.and_then(|day| Some((day, day.meal_id?)));
    let Some((day, meal_id)) = dinner else {
        return Err(changed_meanwhile());
    };
    let again = match day.twice {
        Twice::No => None,
        Twice::Cooked { again, .. } => again,
        Twice::Again(_) => {
            return Err(AppError::invalid(
                "Dnešní večeře už je uvařená, stačí ji ohřát.",
            ));
        }
    };
    let dinner = store.meal(meal_id)?;
    Ok(Planned {
        shown,
        who: day.who,
        portions: day.portions,
        shown_minutes: dinner.data.minutes,
        dinner,
        again,
        turned_down: Vec::new(),
    })
}

/// Moves the dinner of today to the next free day of this week, or drops it when there is
/// none. One for two evenings is cooked on the second of them at the latest, and that one
/// moves on when there is a free day for it.
fn put_off(store: &Store, day: &Planned, today: Date) -> Result<(), AppError> {
    let plan = store.plan()?;
    let free = next_free(&plan, today).into_iter().chain(day.again).min();
    let Some(free) = free else {
        let change = DayChange {
            who: day.who,
            meal_id: None,
            revision: day.shown.revision,
            portions: day.portions,
        };
        return change_day(store, today, &change, today).map(|_| ());
    };
    let away = Move {
        from: day.shown,
        to: Shown {
            date: free,
            revision: revision(find(&plan, free)),
        },
        nobody_cooks: false,
    };
    // No other dinner makes way for the second evening.
    let taken = |day: &&PlanDay| day.date > today && day.meal_id.is_some();
    let taken: Vec<Date> = plan
        .iter()
        .filter(taken)
        .map(|day| day.date)
        .chain([today])
        .collect();
    move_apart(store, &away, &taken, today)
}

/// The next day of this week that waits for a dinner.
fn next_free(plan: &[PlanDay], today: Date) -> Option<Date> {
    (1..7)
        .map(|days| today.saturating_add(days.days()))
        .take_while(|date| monday_of(*date) == monday_of(today))
        .find(|date| is_free(plan, *date))
}

#[cfg(test)]
mod tests;
