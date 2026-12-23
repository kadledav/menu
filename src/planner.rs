//! Tonight's suggestion and the weekly plan: feeds the picker from the store.

use std::collections::HashSet;

use jiff::civil::{Date, Weekday};
use jiff::{ToSpan, Unit};
use serde::{Deserialize, Serialize};

use crate::error::AppError;
use crate::ingredient::parse_lines;
use crate::picker::{Candidate, Wish, pick};
use crate::store::{Meal, PlanDay, Store, Who};
use crate::text::stems;

#[derive(Debug, Serialize)]
pub struct MealBrief {
    pub id: i64,
    pub name: String,
    pub minutes: Option<u32>,
}

#[derive(Debug, Serialize)]
pub struct DayView {
    pub date: Date,
    pub who: Who,
    pub locked: bool,
    pub meal: Option<MealBrief>,
}

#[derive(Debug, Deserialize)]
pub struct SuggestRequest {
    pub date: Date,
    pub who: Who,
    pub max_minutes: Option<u32>,
    pub prefer_at_home: bool,
    #[serde(default)]
    pub exclude: HashSet<i64>,
}

#[derive(Debug, Serialize)]
pub struct Suggestion {
    pub meal: MealBrief,
    /// Days since it was last eaten before the asked date.
    pub days_since: Option<i32>,
    pub at_home: usize,
    pub ingredients: usize,
}

#[derive(Debug, Deserialize)]
pub struct FillRequest {
    pub days: Vec<FillDay>,
    /// Time limit from Monday to Friday.
    pub workday_minutes: Option<u32>,
    pub prefer_at_home: bool,
}

#[derive(Debug, Deserialize)]
pub struct FillDay {
    pub date: Date,
    pub who: Who,
}

pub fn monday_of(date: Date) -> Date {
    date.saturating_sub(i64::from(date.weekday().to_monday_zero_offset()).days())
}

/// The seven days from `monday`. A day not planned yet expects the same
/// people as the same day a week earlier.
pub fn week(store: &Store, monday: Date) -> Result<Vec<DayView>, AppError> {
    let plan = store.plan()?;
    let find = |date: Date| plan.iter().find(|day| day.date == date);
    (0..7)
        .map(|offset| {
            let date = monday.saturating_add(offset.days());
            let day = find(date);
            let usual = || find(date.saturating_sub(7.days())).map_or(Who::Two, |day| day.who);
            Ok(DayView {
                date,
                who: day.map_or_else(usual, |day| day.who),
                locked: day.is_some_and(|day| day.locked),
                meal: match day.and_then(|day| day.meal_id) {
                    Some(id) => Some(brief(&store.meal(id)?)),
                    None => None,
                },
            })
        })
        .collect()
}

pub fn suggest(
    store: &Store,
    request: SuggestRequest,
    random: impl FnMut() -> f64,
) -> Result<Option<Suggestion>, AppError> {
    let meals = store.meals()?;
    let plan = store.plan()?;
    let candidates = candidates(&meals, &plan, &stocked(store)?, request.date);
    let wish = Wish {
        for_kids: request.who == Who::Family,
        max_minutes: request.max_minutes,
        prefer_at_home: request.prefer_at_home,
        exclude: request.exclude,
    };
    let Some(id) = pick(&candidates, &wish, random) else {
        return Ok(None);
    };
    let chosen = candidates.iter().find(|candidate| candidate.meal_id == id);
    let days_since = plan
        .iter()
        .filter(|day| day.meal_id == Some(id) && day.date < request.date)
        .map(|day| days_between(day.date, request.date))
        .min();
    Ok(Some(Suggestion {
        meal: brief(&store.meal(id)?),
        days_since,
        at_home: chosen.map_or(0, |candidate| candidate.at_home),
        ingredients: chosen.map_or(0, |candidate| candidate.ingredients),
    }))
}

/// Plans the given days anew. Locked and past days stay as they are.
pub fn fill(
    store: &Store,
    request: &FillRequest,
    today: Date,
    mut random: impl FnMut() -> f64,
) -> Result<(), AppError> {
    let meals = store.meals()?;
    let stocked = stocked(store)?;
    let mut plan = store.plan()?;
    let is_open = |plan: &[PlanDay], date: Date| {
        date >= today && !plan.iter().any(|day| day.date == date && day.locked)
    };
    let open: Vec<&FillDay> = request
        .days
        .iter()
        .filter(|day| is_open(&plan, day.date))
        .collect();
    // The old picks of these days must not count as "planned nearby".
    plan.retain(|day| !open.iter().any(|open| open.date == day.date));

    for FillDay { date, who } in open {
        let weekend = matches!(date.weekday(), Weekday::Saturday | Weekday::Sunday);
        let wish = Wish {
            for_kids: *who == Who::Family,
            max_minutes: request.workday_minutes.filter(|_| !weekend),
            prefer_at_home: request.prefer_at_home,
            exclude: HashSet::new(),
        };
        let meal_id = if *who == Who::Nobody {
            None
        } else {
            pick(
                &candidates(&meals, &plan, &stocked, *date),
                &wish,
                &mut random,
            )
        };
        let day = PlanDay {
            date: *date,
            who: *who,
            meal_id,
            locked: false,
        };
        store.set_day(&day)?;
        plan.push(day);
    }
    Ok(())
}

/// Names of the food at home, ready for `Ingredient::is_covered_by`.
pub fn stocked(store: &Store) -> Result<Vec<Vec<String>>, AppError> {
    Ok(store
        .pantry()?
        .iter()
        .map(|item| stems(&item.name))
        .collect())
}

fn candidates(
    meals: &[Meal],
    plan: &[PlanDay],
    stocked: &[Vec<String>],
    date: Date,
) -> Vec<Candidate> {
    meals
        .iter()
        .map(|meal| {
            let ingredients = parse_lines(&meal.data.ingredients);
            Candidate {
                meal_id: meal.id,
                minutes: meal.data.minutes,
                kids_eat: meal.data.kids_eat,
                nearest_days: plan
                    .iter()
                    .filter(|day| day.meal_id == Some(meal.id) && day.date != date)
                    .map(|day| days_between(day.date, date).abs())
                    .min(),
                at_home: ingredients
                    .iter()
                    .filter(|i| i.is_covered_by(stocked))
                    .count(),
                ingredients: ingredients.len(),
            }
        })
        .collect()
}

fn days_between(from: Date, to: Date) -> i32 {
    from.until((Unit::Day, to))
        .map_or(i32::MAX, |span| span.get_days())
}

fn brief(meal: &Meal) -> MealBrief {
    MealBrief {
        id: meal.id,
        name: meal.data.name.clone(),
        minutes: meal.data.minutes,
    }
}
