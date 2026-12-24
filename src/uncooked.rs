//! A dinner that was planned and that nobody cooked after all: they ate out, or were
//! tired. It is said the day after or later.
//!
//! Then it was not eaten: nothing of the past reminds of it, and its food is at home as
//! after any dinner that is called off. One phone says so for the household; the last
//! word holds, whichever phone it comes from.
//!
//! Of a dish for two evenings both fall when the first one was not cooked. When the second
//! one was not eaten, the dish is there still, cooked, and good for a day or two.

use jiff::ToSpan;
use jiff::civil::Date;
use serde::Serialize;

use crate::dates::monday_of;
use crate::error::AppError;
use crate::leftover;
use crate::moving::bring;
use crate::offers::is_too_long;
use crate::planner::{find, is_free, refuse_past, revision};
use crate::shopping::{eat, give_back, is_remembered, note_eaten, take_along};
use crate::store::{Fell, FoodBefore, FoodState, Later, PlanDay, Store, Twice, Uncooked, Who};
use crate::twice;

/// A dinner of the past as it is asked about.
#[derive(Debug, Serialize)]
pub struct Evening {
    pub date: Date,
    pub meal_id: i64,
    pub name: String,
    /// The evening of this week that could get it, when it was not cooked.
    pub free: Option<Date>,
    /// Somebody said already that it was not.
    pub is_uncooked: bool,
    /// It was cooked on a day before, so there is no question of cooking.
    pub is_cooked: bool,
    /// The second evening that it was to be cooked for, which falls with it.
    pub again: Option<Date>,
    /// The evening that got it then.
    pub later: Option<Date>,
}

/// The dinner planned for this day, or that was until somebody said that it was not
/// cooked. None for a day without one, for one that is not over, and for one of which
/// nobody knows any more what it took.
pub fn evening(
    store: &Store,
    plan: &[PlanDay],
    date: Date,
    today: Date,
) -> Result<Option<Evening>, AppError> {
    if date >= today || !is_remembered(date, today) {
        return Ok(None);
    }
    let planned = find(plan, date).filter(|day| day.meal_id.is_some());
    let uncooked = match planned {
        Some(_) => None,
        None => store.uncooked(date)?,
    };
    let was_planned = uncooked.as_ref().map(|uncooked| uncooked.planned(0));
    let Some(dinner) = planned.or(was_planned.as_ref()) else {
        return Ok(None);
    };
    let Some(id) = dinner.meal_id else {
        return Ok(None);
    };
    let later = uncooked.as_ref().and_then(|uncooked| uncooked.later);
    let later = later.filter(|later| is_on(plan, later.date, id));
    let mut without = plan.to_vec();
    let mut again = uncooked.as_ref().and_then(|it| Some(it.fell?.date));
    let mut second = without.iter_mut();
    if let Some(second) = second.find(|day| day.twice == Twice::Again(date)) {
        again = Some(second.date);
        second.meal_id = None;
        second.twice = Twice::No;
    }
    Ok(Some(Evening {
        date,
        meal_id: id,
        name: store.meal(id)?.data.name,
        free: free_evening(store, &without, dinner, id, today)?,
        is_uncooked: uncooked.is_some(),
        is_cooked: matches!(dinner.twice, Twice::Again(_)),
        again,
        later: later.map(|later| later.date),
    }))
}

fn is_on(plan: &[PlanDay], date: Date, meal_id: i64) -> bool {
    find(plan, date).is_some_and(|day| day.meal_id == Some(meal_id))
}

/// The next evening of this week without a dinner where this one fits: the children get
/// nothing that they do not eat, and a long one waits for a day with time, when there is
/// any.
fn free_evening(
    store: &Store,
    plan: &[PlanDay],
    dinner: &PlanDay,
    id: i64,
    today: Date,
) -> Result<Option<Date>, AppError> {
    let meal = store.meal(id)?;
    let is_ahead = |day: &PlanDay| day.date >= today && day.meal_id == Some(id);
    if !store.offers_meal(id)? || plan.iter().any(is_ahead) {
        return Ok(None);
    }
    let next_week = monday_of(today).saturating_add(7.days());
    let mut free = Vec::new();
    for date in today.series(1.day()).take_while(|date| *date < next_week) {
        // Whoever was to have it has it later, unless others were planned for then.
        let who = find(plan, date).map_or(dinner.who, |day| day.who);
        let is_possible = is_free(plan, date) && twice::is_good_on(dinner, date);
        if is_possible && (who != Who::Family || meal.data.kids_eat) {
            free.push(date);
        }
    }
    let in_time = free.iter().find(|date| !is_too_long(&meal, **date));
    Ok(in_time.or(free.first()).copied())
}

/// Somebody says that this dinner was not cooked, and maybe that it is to be had on the
/// evening `to`. When the day had another one by then, or none, there is nothing to take
/// off the past. To be run atomically.
pub fn say(
    store: &Store,
    date: Date,
    meal_id: i64,
    to: Option<Date>,
    today: Date,
) -> Result<(), AppError> {
    if date >= today {
        return Err(AppError::invalid(
            "Tahle večeře ještě nebyla. Když vařit nebudete, přesuňte ji na jiný den.",
        ));
    }
    if !is_remembered(date, today) {
        return Err(AppError::invalid(
            "Tahle večeře už byla moc dávno, proto se nic nezměnilo.",
        ));
    }
    let before = store.food_state()?;
    let is_first = call_off(store, date, meal_id, today)?;
    if let Some(to) = to {
        put_off(store, date, meal_id, to, today)?;
    }
    leftover::note(store, today)?;
    keep_way_back(store, date, before, is_first)
}

/// Tells whether the dinner was planned until now.
fn call_off(store: &Store, date: Date, meal_id: i64, today: Date) -> Result<bool, AppError> {
    let plan = store.plan()?;
    let planned = find(&plan, date).filter(|day| day.meal_id == Some(meal_id));
    let Some(day) = planned else {
        return Ok(false);
    };
    twice::note_cooked(store, today)?;
    note_eaten(store, today)?;
    store.set_day(&PlanDay {
        who: Who::Nobody,
        meal_id: None,
        portions: None,
        twice: Twice::No,
        ..*day
    })?;
    let second = twice::drop_second(store, date)?;
    store.set_uncooked(&Uncooked {
        date,
        meal_id,
        who: day.who,
        portions: day.portions,
        cooked_on: match day.twice {
            Twice::Again(cooked) => Some(cooked),
            Twice::No | Twice::Cooked { .. } => None,
        },
        fell: second.map(|second| Fell {
            date: second.date,
            who: second.who,
            portions: second.portions,
            revision: second.revision + 1,
        }),
        later: None,
        food: None,
    })?;
    for key in give_back(store, date, today)? {
        // There is more of it than somebody may have told of.
        store.remove_left_food(&key)?;
    }
    Ok(true)
}

/// Remembers the food as it was `before` the answer, or before the first part of it when
/// nothing else has changed the food in between.
fn keep_way_back(
    store: &Store,
    date: Date,
    before: FoodState,
    is_first: bool,
) -> Result<(), AppError> {
    let Some(mut uncooked) = store.uncooked(date)? else {
        return Ok(());
    };
    let state = match uncooked.food.take() {
        _ if is_first => Some(before),
        Some(food) if food.after == before.digest()? => Some(food.state),
        _ => None,
    };
    uncooked.food = match state {
        Some(state) => Some(FoodBefore {
            state,
            after: store.food_state()?.digest()?,
        }),
        None => None,
    };
    store.set_uncooked(&uncooked)
}

/// The dinner that was not cooked on `date` gets another evening. When it has one
/// already, the other phone was faster.
fn put_off(store: &Store, date: Date, meal_id: i64, to: Date, today: Date) -> Result<(), AppError> {
    refuse_past(to, today)?;
    let plan = store.plan()?;
    let is_ahead = |day: &PlanDay| day.date >= today && day.meal_id == Some(meal_id);
    let known = store.uncooked(date)?.filter(|it| it.meal_id == meal_id);
    // Without it the dinner was moved or called off before the day was over.
    let Some(uncooked) = known.filter(|_| !plan.iter().any(is_ahead)) else {
        return Ok(());
    };
    if !is_free(&plan, to) || !store.offers_meal(meal_id)? {
        return Err(AppError::conflict(
            "Ten den už je mezitím naplánovaný jinak, večeře se na něj nepřidala.",
        ));
    }
    let target = find(&plan, to);
    let dinner = uncooked.planned(0);
    twice::refuse_wrong_evening(&dinner, to)?;
    bring(store, &dinner, to, target, today)?;
    store.set_uncooked(&Uncooked {
        later: Some(Later {
            date: to,
            revision: revision(find(&store.plan()?, to)),
            people: target.map(|day| (day.who, day.portions)),
        }),
        ..uncooked
    })
}

/// It was cooked after all. While nothing else has changed the food, all that is known of
/// it is as before somebody said the opposite. Otherwise the dinner takes its food from
/// what is there now, so the list may ask for some of it once too often, but forgets
/// nothing. The evening that got the dinner is as before, too, unless it was changed since.
/// To be run atomically.
pub fn take_back(store: &Store, date: Date, meal_id: i64, today: Date) -> Result<(), AppError> {
    let known = store.uncooked(date)?.filter(|it| it.meal_id == meal_id);
    let plan = store.plan()?;
    let Some(uncooked) = known else {
        if is_remembered(date, today) || is_on(&plan, date, meal_id) {
            return Ok(());
        }
        return Err(AppError::invalid(
            "Tahle večeře už byla moc dávno, proto se nic nevrátilo.",
        ));
    };
    if let Some(later) = uncooked.later
        && later.date < today
        && is_on(&plan, later.date, meal_id)
    {
        return Err(AppError::conflict(format!(
            "Tuhle večeři jste už měli {}. {}., proto se nic nevrátilo.",
            later.date.day(),
            later.date.month()
        )));
    }
    if uncooked
        .cooked_on
        .is_some_and(|cooked| !is_on(&plan, cooked, meal_id))
    {
        return Err(AppError::conflict(
            "Tohle jídlo se nakonec neuvařilo ani na první večer, proto se nic nevrátilo.",
        ));
    }
    let is_untouched = |later: &Later| {
        later.date >= today
            && find(&plan, later.date).is_some_and(|day| day.revision == later.revision)
    };
    let later = uncooked.later.filter(is_untouched);
    let now = store.food_state()?.digest()?;
    let food = uncooked.food.as_ref().filter(|food| food.after == now);
    if let Some(food) = food {
        store.put_back_food(&food.state)?;
    } else {
        note_eaten(store, today)?;
        if let Some(later) = later {
            take_along(store, later.date, date, today)?;
        }
    }
    if let Some(later) = later {
        free(store, later)?;
    }
    store.set_day(&uncooked.planned(revision(find(&plan, date))))?;
    put_back_second(store, &uncooked, later)?;
    // What was cooked before took its food then.
    if food.is_none() && uncooked.cooked_on.is_none() {
        store.forget_eaten_on(date)?;
        eat(store, date, today)?;
    }
    store.remove_uncooked(date)?;
    leftover::note(store, today)
}

/// The second evening is planned again, unless it was changed since by anybody else than
/// the dinner that went there and has just left it.
fn put_back_second(
    store: &Store,
    uncooked: &Uncooked,
    later: Option<Later>,
) -> Result<(), AppError> {
    let Some(fell) = uncooked.fell else {
        return Ok(());
    };
    let now = revision(find(&store.plan()?, fell.date));
    let is_left = later.is_some_and(|later| later.date == fell.date);
    if now != fell.revision && !is_left {
        return Ok(());
    }
    let second = uncooked.planned_again(now);
    second.map_or(Ok(()), |day| store.set_day(&day))
}

/// The evening that got the dinner is as it was before.
fn free(store: &Store, later: Later) -> Result<(), AppError> {
    match later.people {
        Some((who, portions)) => store.set_day(&PlanDay {
            date: later.date,
            who,
            meal_id: None,
            revision: later.revision,
            portions,
            twice: Twice::No,
        }),
        None => store.unplan(later.date, later.revision),
    }
}

#[cfg(test)]
mod tests;
