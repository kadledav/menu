//! Planning a week by a talk: day by day one offer after another, until
//! somebody agrees. The page keeps the walk and sends what was decided so far
//! with each question; nothing is written into the plan before the end.

use std::collections::{HashMap, HashSet};

use jiff::ToSpan;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::dates::{is_workday, monday_of};
use crate::error::AppError;
use crate::meatless::{HasMeat, clash};
use crate::offers::{MealBrief, NewDishes, Offers, Suggestion, brief};
use crate::picker::Wish;
use crate::planner::{
    DayView, check_week, eaters, find, from_home_for_week, portions_kept, refuse_past, revision,
    settle_day, view, week,
};
use crate::sent::also_null;
use crate::store::{HabitDay, PlanDay, Store, Twice, Who};

/// The days a household plans when it did not choose any yet: Monday to Friday.
const FIRST_CHOSEN: std::ops::Range<i8> = 0..5;

/// What the first screen asks about, with everything answered beforehand.
#[derive(Debug, Serialize)]
pub struct Setup {
    /// The week to start with.
    pub monday: Date,
    pub weeks: Vec<SetupWeek>,
    /// Are there any new dishes to be offered?
    pub has_tips: bool,
    /// Time limit from Monday to Friday, as the last time.
    pub workday_minutes: Option<u32>,
}

#[derive(Debug, Serialize)]
pub struct SetupWeek {
    pub monday: Date,
    pub days: Vec<SetupDay>,
}

#[derive(Debug, Serialize)]
pub struct SetupDay {
    #[serde(flatten)]
    pub now: DayView,
    pub past: bool,
    /// Is it to be planned, unless somebody says otherwise?
    pub chosen: bool,
    /// Who will most likely eat, also when nobody was to cook.
    pub eaters: Who,
}

impl SetupDay {
    /// Is there still something to plan?
    fn is_open(&self) -> bool {
        !self.past && self.now.meal.is_none() && self.now.who != Who::Nobody
    }
}

#[derive(Debug, Deserialize)]
pub struct Start {
    pub monday: Date,
    /// The days to be planned.
    pub days: Vec<StartDay>,
    /// Time limit from Monday to Friday, `Some(None)` when it does not matter. A page
    /// of version 0.5 does not send it.
    #[serde(default, deserialize_with = "also_null")]
    pub workday_minutes: Option<Option<u32>>,
}

#[derive(Debug, Deserialize)]
pub struct StartDay {
    pub date: Date,
    pub who: Who,
}

#[derive(Debug, Deserialize)]
pub struct Question {
    /// The day to offer a meal for, one of `days`.
    pub date: Date,
    /// The days of the walk, except for those left as they are.
    pub days: Vec<WalkDay>,
    /// Meals turned down in this walk.
    pub refused: HashSet<i64>,
    /// Time limit from Monday to Friday.
    pub workday_minutes: Option<u32>,
    pub prefer_at_home: bool,
    pub new_dishes: bool,
}

#[derive(Debug, Deserialize)]
pub struct WalkDay {
    pub date: Date,
    pub who: Who,
    /// What was agreed on.
    pub meal_id: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct Answer {
    pub suggestion: Option<Suggestion>,
    /// When there is nothing to offer: how many of the refused meals would do.
    pub refused_fit: usize,
    /// The evening is to be without meat, and so is what is offered.
    pub is_meatless: bool,
}

#[derive(Debug, Deserialize)]
pub struct Review {
    pub days: Vec<ReviewDay>,
}

#[derive(Debug, Deserialize)]
pub struct ReviewDay {
    pub date: Date,
    pub meal_id: Option<i64>,
}

/// A day of a walk next to the plan as it is now.
#[derive(Debug, Serialize)]
pub struct Reviewed {
    pub now: DayView,
    pub past: bool,
    /// Who will most likely eat, also when nobody was to cook.
    pub eaters: Who,
    /// The meal of the walk; none when it was removed meanwhile.
    pub meal: Option<MealBrief>,
    /// What is the matter with it, when the evening is to be without meat.
    pub clash: Option<HasMeat>,
}

#[derive(Debug, Deserialize)]
pub struct Agreed {
    pub days: Vec<AgreedDay>,
}

#[derive(Debug, Deserialize)]
pub struct AgreedDay {
    pub date: Date,
    pub who: Who,
    pub meal_id: Option<i64>,
    /// The revision of the day the walk started from.
    pub revision: i64,
}

/// A meal planned for two days of one week.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Double {
    pub name: String,
    pub days: [Date; 2],
}

/// This week and the next one, and the one with `asked` when it comes later.
pub fn setup(store: &Store, asked: Option<Date>, today: Date) -> Result<Setup, AppError> {
    let this = monday_of(today);
    let next = this.saturating_add(7.days());
    let asked = asked.map(monday_of).filter(|monday| *monday >= this);
    let mut mondays = vec![this, next];
    mondays.extend(asked.filter(|monday| *monday > next));

    let habits = habits(store)?;
    let weeks = mondays
        .into_iter()
        .map(|monday| setup_week(store, &habits, monday, today))
        .collect::<Result<Vec<_>, _>>()?;
    let is_over = !weeks[0].days.iter().any(|day| day.chosen);
    Ok(Setup {
        monday: asked
            .filter(|monday| *monday > this)
            .unwrap_or(if is_over { next } else { this }),
        weeks,
        has_tips: store.counts()?.tips > 0,
        workday_minutes: store.workday_minutes()?,
    })
}

fn setup_week(
    store: &Store,
    habits: &HashMap<i8, HabitDay>,
    monday: Date,
    today: Date,
) -> Result<SetupWeek, AppError> {
    let plan = store.plan()?;
    let day = |now: DayView| -> Result<SetupDay, AppError> {
        let weekday = now.date.weekday().to_monday_zero_offset();
        let habit = habits.get(&weekday);
        let mut day = SetupDay {
            past: now.date < today,
            chosen: habit.map_or(FIRST_CHOSEN.contains(&weekday), |habit| habit.chosen),
            // Whoever is written down for the day comes before the habit.
            eaters: eaters(store, &plan, now.date)?,
            now,
        };
        day.chosen &= day.is_open();
        Ok(day)
    };
    let days = week(store, monday)?.into_iter().map(day);
    Ok(SetupWeek {
        monday,
        days: days.collect::<Result<_, _>>()?,
    })
}

fn habits(store: &Store) -> Result<HashMap<i8, HabitDay>, AppError> {
    let habits = store.habits()?.into_iter();
    Ok(habits.map(|habit| (habit.weekday, habit)).collect())
}

/// Remembers for the next time which days were chosen, who eats and how much time
/// there is. A day that
/// could not be chosen, being past or planned, says nothing about the habit.
/// To be run atomically.
pub fn start(store: &Store, start: &Start, today: Date) -> Result<(), AppError> {
    let monday = monday_of(start.monday);
    check_week(monday, start.days.iter().map(|day| day.date))?;
    for day in &start.days {
        if day.who == Who::Nobody {
            return Err(nobody_eats());
        }
        refuse_past(day.date, today)?;
    }
    for day in setup_week(store, &habits(store)?, monday, today)?.days {
        let chosen = start.days.iter().find(|start| start.date == day.now.date);
        if day.is_open() {
            store.set_habit(&HabitDay {
                weekday: day.now.date.weekday().to_monday_zero_offset(),
                chosen: chosen.is_some(),
                who: chosen.map_or(day.eaters, |chosen| chosen.who),
            })?;
        }
    }
    if let Some(minutes) = start.workday_minutes {
        store.set_workday_minutes(minutes)?;
    }
    Ok(())
}

/// The next offer for a day of the walk.
pub fn offer(
    store: &Store,
    question: &Question,
    today: Date,
    mut random: impl FnMut() -> f64,
) -> Result<Answer, AppError> {
    let date = question.date;
    check_week(monday_of(date), question.days.iter().map(|day| day.date))?;
    let day = question
        .days
        .iter()
        .find(|day| day.date == date)
        .ok_or_else(|| AppError::invalid("Tenhle den se neplánuje."))?;
    if day.who == Who::Nobody {
        return Err(nobody_eats());
    }
    refuse_past(date, today)?;

    let others = || question.days.iter().filter(|day| day.date != date);
    let is_open = |day: &&WalkDay| day.meal_id.is_none() && day.who != Who::Nobody;
    let stored = store.plan()?;
    let planned: HashMap<Date, i64> = stored
        .iter()
        .filter_map(|day| Some((day.date, day.meal_id?)))
        .collect();
    let before = planned.get(&date);
    // The days of the walk are as they were agreed on, not as they are stored.
    let in_walk: HashSet<Date> = question.days.iter().map(|day| day.date).collect();
    let mut plan = stored;
    plan.retain(|day| !in_walk.contains(&day.date));
    plan.extend(others().map(|day| PlanDay {
        date: day.date,
        who: day.who,
        meal_id: day.meal_id,
        revision: 0,
        portions: None,
        twice: Twice::No,
    }));
    let offers = Offers::new(store, plan, today, question.new_dishes)?;

    let taken: HashSet<i64> = others().filter_map(|day| day.meal_id).collect();
    let limit = |date| question.workday_minutes.filter(|_| is_workday(date));
    let wish = |day: &WalkDay, max_minutes, exclude| Wish {
        for_kids: day.who == Who::Family,
        max_minutes,
        from_home: from_home_for_week(question.prefer_at_home),
        no_long: false,
        use_up: false,
        exclude,
    };
    let no: HashSet<i64> = &taken | &question.refused;
    // Left for another day when there is a choice: the only meal that suits it,
    // the one it has in the plan until somebody decides about it, and the one
    // this day had when somebody wanted to change it.
    let mut spared = no.clone();
    spared.extend(before);
    for other in others().filter(is_open) {
        spared.extend(planned.get(&other.date));
        let wish = wish(other, limit(other.date), no.clone());
        spared.extend(offers.only_fitting(other.date, &wish));
    }
    let new = question.new_dishes.then(|| {
        let tips = |ids: &HashSet<i64>| ids.iter().filter(|id| offers.is_tip(**id)).count();
        NewDishes {
            taken: tips(&taken),
            refused: tips(&question.refused),
            open_days: others().filter(is_open).count() + 1,
        }
    });
    let mut pick = |max_minutes, exclude: &HashSet<i64>| {
        let wish = wish(day, max_minutes, exclude.clone());
        offers.pick(date, &wish, new, &mut random)
    };
    // A longer meal is better than none, the time is on the card.
    let found = pick(limit(date), &spared)
        .or_else(|| pick(limit(date), &no))
        .or_else(|| pick(None, &no));
    let is_meatless = store.is_meatless_evening(date)?;
    Ok(match found {
        Some(id) => Answer {
            suggestion: Some(offers.suggestion(id, date, day.who)?),
            refused_fit: 0,
            is_meatless,
        },
        None => Answer {
            suggestion: None,
            refused_fit: offers.fitting(date, &wish(day, None, taken)),
            is_meatless,
        },
    })
}

/// What became of the days of a walk meanwhile.
pub fn review(store: &Store, review: &Review, today: Date) -> Result<Vec<Reviewed>, AppError> {
    let Some(first) = review.days.first() else {
        return Ok(Vec::new());
    };
    check_week(
        monday_of(first.date),
        review.days.iter().map(|day| day.date),
    )?;
    let plan = store.plan()?;
    review
        .days
        .iter()
        .map(|day| {
            let meal = match day.meal_id {
                Some(id) if store.offers_meal(id)? => Some(store.meal(id)?),
                _ => None,
            };
            Ok(Reviewed {
                now: view(store, &plan, day.date)?,
                past: day.date < today,
                eaters: eaters(store, &plan, day.date)?,
                clash: match &meal {
                    Some(meal) => clash(store, meal, day.date)?,
                    None => None,
                },
                meal: meal.as_ref().map(brief),
            })
        })
        .collect()
}

/// Writes the agreed days into the plan, all or none. Answers what is in the
/// week twice now, once by this walk: two phones may have planned different
/// days. To be run atomically.
pub fn save(store: &Store, agreed: &Agreed, today: Date) -> Result<Vec<Double>, AppError> {
    let Some(first) = agreed.days.first() else {
        return Ok(Vec::new());
    };
    let days = &agreed.days;
    check_week(monday_of(first.date), days.iter().map(|day| day.date))?;
    let plan = store.plan()?;
    for day in days {
        refuse_past(day.date, today)?;
        let now = find(&plan, day.date);
        if day.revision != revision(now) {
            return Err(AppError::conflict(
                "Jídelníček mezitím změnil někdo jiný, proto se zatím nic neuložilo.",
            ));
        }
        if let Some(id) = day.meal_id
            && !store.offers_meal(id)?
        {
            return Err(AppError::conflict(
                "Jedno z jídel už v seznamu není, proto se zatím nic neuložilo.",
            ));
        }
    }
    for day in days {
        settle_day(
            store,
            &PlanDay {
                date: day.date,
                who: day.who,
                meal_id: day.meal_id.filter(|_| day.who != Who::Nobody),
                revision: day.revision,
                portions: portions_kept(find(&plan, day.date), day.who),
                twice: Twice::No,
            },
        )?;
    }
    doubles(store, days)
}

fn doubles(store: &Store, saved: &[AgreedDay]) -> Result<Vec<Double>, AppError> {
    let Some(monday) = saved.first().map(|day| monday_of(day.date)) else {
        return Ok(Vec::new());
    };
    let mut others: HashMap<i64, Date> = HashMap::new();
    for day in store.plan()? {
        let is_ours = saved.iter().any(|saved| saved.date == day.date);
        // Food cooked before is there twice on purpose.
        let is_again = matches!(day.twice, Twice::Again(_));
        if let Some(id) = day.meal_id.filter(|_| !is_ours && !is_again)
            && monday_of(day.date) == monday
        {
            others.insert(id, day.date);
        }
    }
    let mut doubles = Vec::new();
    for day in saved.iter().filter(|day| day.who != Who::Nobody) {
        if let Some((id, other)) = day.meal_id.and_then(|id| Some((id, *others.get(&id)?))) {
            doubles.push(Double {
                name: store.meal(id)?.data.name,
                days: [day.date.min(other), day.date.max(other)],
            });
        }
    }
    Ok(doubles)
}

fn nobody_eats() -> AppError {
    AppError::invalid("Když se nevaří, není co navrhovat.")
}

#[cfg(test)]
mod tests;
