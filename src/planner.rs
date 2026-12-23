//! Tonight's suggestion and the weekly plan: feeds the picker from the store.

use std::collections::HashSet;

use jiff::civil::{Date, Weekday};
use jiff::{ToSpan, Unit};
use serde::{Deserialize, Serialize};

use crate::error::AppError;
use crate::ingredient::parse_lines;
use crate::picker::{Candidate, Wish, choice, pick};
use crate::store::{Meal, PlanDay, Store, Who};
use crate::text::stems;

#[derive(Debug, Serialize)]
pub struct MealBrief {
    pub id: i64,
    pub name: String,
    pub minutes: Option<u32>,
    /// Version of its photo, when it has one.
    pub photo: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct DayView {
    pub date: Date,
    pub who: Who,
    pub locked: bool,
    pub meal: Option<MealBrief>,
    /// To be sent back with a change of the day.
    pub revision: i64,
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
    /// The revision of the day the request was made from.
    pub revision: i64,
}

#[derive(Debug, Deserialize)]
pub struct DayChange {
    pub who: Who,
    pub meal_id: Option<i64>,
    pub locked: bool,
    /// The revision of the day the change was made from.
    pub revision: i64,
}

pub fn monday_of(date: Date) -> Date {
    date.saturating_sub(i64::from(date.weekday().to_monday_zero_offset()).days())
}

/// The seven days from `monday`.
pub fn week(store: &Store, monday: Date) -> Result<Vec<DayView>, AppError> {
    let plan = store.plan()?;
    (0..7)
        .map(|offset| view(store, &plan, monday.saturating_add(offset.days())))
        .collect()
}

/// A day not planned yet expects the same people as the same day a week
/// earlier.
fn view(store: &Store, plan: &[PlanDay], date: Date) -> Result<DayView, AppError> {
    let day = find(plan, date);
    let usual = || find(plan, date.saturating_sub(7.days())).map_or(Who::Two, |day| day.who);
    Ok(DayView {
        date,
        who: day.map_or_else(usual, |day| day.who),
        locked: day.is_some_and(|day| day.locked),
        meal: match day.and_then(|day| day.meal_id) {
            Some(id) => Some(brief(&store.meal(id)?)),
            None => None,
        },
        revision: revision(day),
    })
}

fn find(plan: &[PlanDay], date: Date) -> Option<&PlanDay> {
    plan.iter().find(|day| day.date == date)
}

fn revision(day: Option<&PlanDay>) -> i64 {
    day.map_or(0, |day| day.revision)
}

/// Sets one day as a person chose it. To be run atomically.
pub fn change_day(
    store: &Store,
    date: Date,
    change: &DayChange,
    today: Date,
) -> Result<DayView, AppError> {
    refuse_past(date, today)?;
    let meal_id = change.meal_id.filter(|_| change.who != Who::Nobody);
    if let Some(id) = meal_id
        && !store.offers_meal(id)?
        && find(&store.plan()?, date).and_then(|day| day.meal_id) != Some(id)
    {
        return Err(AppError::conflict(
            "Tohle jídlo už v seznamu není. Vyber jiné.",
        ));
    }
    store.set_day(&PlanDay {
        date,
        who: change.who,
        meal_id,
        locked: change.locked,
        revision: change.revision,
    })?;
    view(store, &store.plan()?, date)
}

/// Past days are history. Only a page left open over midnight asks for it.
fn refuse_past(date: Date, today: Date) -> Result<(), AppError> {
    if date < today {
        return Err(AppError::conflict(
            "Mezitím začal nový den a minulé dny už se nemění. Zkus to znovu.",
        ));
    }
    Ok(())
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

/// Plans the given days of the week anew; locked days stay as they are. When
/// any of the days changed since the request was made, none is planned. To be
/// run atomically.
pub fn fill(
    store: &Store,
    monday: Date,
    request: &FillRequest,
    today: Date,
    mut random: impl FnMut() -> f64,
) -> Result<(), AppError> {
    // First of all, it bounds the work a request can cause.
    let mut asked = HashSet::new();
    let days = &request.days;
    if days.len() > 7 || !days.iter().all(|day| asked.insert(day.date)) {
        return Err(AppError::invalid("Každý den týdne může být jen jednou."));
    }
    if days.iter().any(|day| monday_of(day.date) != monday) {
        return Err(AppError::invalid("Dny nepatří do tohoto týdne."));
    }
    let mut plan = store.plan()?;
    for day in days {
        refuse_past(day.date, today)?;
        if day.revision != revision(find(&plan, day.date)) {
            return Err(AppError::conflict(
                "Jídelníček mezitím změnil někdo jiný, proto se nic nenaplánovalo. Zkus to znovu.",
            ));
        }
    }
    let open: Vec<&FillDay> = days
        .iter()
        .filter(|day| !find(&plan, day.date).is_some_and(|day| day.locked))
        .collect();
    // The old picks of these days must not count as "planned nearby".
    plan.retain(|day| !open.iter().any(|open| open.date == day.date));

    let meals = store.meals()?;
    let stocked = stocked(store)?;
    let mut wishes: Vec<(&FillDay, Wish)> = open
        .into_iter()
        .map(|day| (day, wish(day, request)))
        .collect();
    // The days with the least choice go first. Otherwise a day that can have
    // anything might take the only meal that suits another one.
    wishes.sort_by_cached_key(|(day, wish)| {
        choice(&candidates(&meals, &plan, &stocked, day.date), wish)
    });
    for (day, wish) in wishes {
        let candidates = candidates(&meals, &plan, &stocked, day.date);
        let day = PlanDay {
            date: day.date,
            who: day.who,
            meal_id: match day.who {
                Who::Nobody => None,
                Who::Two | Who::Family => pick(&candidates, &wish, &mut random),
            },
            locked: false,
            revision: day.revision,
        };
        store.set_day(&day)?;
        plan.push(day);
    }
    Ok(())
}

fn wish(day: &FillDay, request: &FillRequest) -> Wish {
    let weekend = matches!(day.date.weekday(), Weekday::Saturday | Weekday::Sunday);
    Wish {
        for_kids: day.who == Who::Family,
        max_minutes: request.workday_minutes.filter(|_| !weekend),
        prefer_at_home: request.prefer_at_home,
        exclude: HashSet::new(),
    }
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
        photo: meal.photo.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::MealData;

    /// Plans a week with one day for the family, who eat only the last of the
    /// meals; returns the meals by day.
    fn plan_week(meals: i64, family_day: i32, mut seed: u64) -> Vec<Option<i64>> {
        let store = Store::in_memory().expect("in-memory database");
        for number in 1..=meals {
            let meal = MealData {
                name: format!("Jídlo {number}"),
                servings: 4,
                minutes: None,
                kids_eat: number == meals,
                ingredients: String::new(),
                steps: String::new(),
            };
            store.add_meal(&meal).expect("added");
        }
        let monday: Date = "2026-12-21".parse().expect("a date");
        let day = |offset: i32| FillDay {
            date: monday + offset.days(),
            who: if offset == family_day {
                Who::Family
            } else {
                Who::Two
            },
            revision: 0,
        };
        let request = FillRequest {
            days: (0..7).map(day).collect(),
            workday_minutes: None,
            prefer_at_home: false,
        };
        let random = || {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 11) as f64 / (1_u64 << 53) as f64
        };
        fill(&store, monday, &request, monday, random).expect("planned");
        let week = week(&store, monday).expect("a week");
        week.iter()
            .map(|day| day.meal.as_ref().map(|meal| meal.id))
            .collect()
    }

    #[test]
    fn the_only_meal_for_children_is_kept_for_the_family() {
        for seed in 0..300 {
            for family_day in 0..7 {
                let plan = plan_week(8, family_day, seed);
                let different: HashSet<_> = plan.iter().flatten().collect();
                assert_eq!(different.len(), 7, "seed {seed}: {plan:?}");
            }
        }
        // Without enough meals some repeat, but no day stays empty.
        assert!(plan_week(3, 6, 1).iter().all(Option::is_some));
    }

    #[test]
    fn a_removed_meal_stays_in_the_past_and_where_it_already_is() {
        let store = Store::in_memory().expect("in-memory database");
        let meal = MealData {
            name: "Rizoto".to_owned(),
            servings: 4,
            minutes: None,
            kids_eat: true,
            ingredients: String::new(),
            steps: String::new(),
        };
        let id = store.add_meal(&meal).expect("added");
        let monday: Date = "2026-12-21".parse().expect("a date");
        let change = |offset: i32, locked, revision| {
            let change = DayChange {
                who: Who::Two,
                meal_id: Some(id),
                locked,
                revision,
            };
            change_day(&store, monday + offset.days(), &change, monday)
        };
        change(0, true, 0).expect("planned");
        change(1, true, 0).expect("planned");
        let tuesday = monday + 1.day();
        store.remove_meal(id, tuesday).expect("removed");

        let shown: Vec<bool> = week(&store, monday)
            .expect("a week")
            .iter()
            .map(|day| day.meal.is_some())
            .collect();
        assert_eq!(shown, [true, false, false, false, false, false, false]);
        assert!(change(0, false, 1).is_ok());
        assert!(matches!(change(1, true, 2), Err(AppError::Conflict(_))));
        assert!(matches!(change(2, true, 0), Err(AppError::Conflict(_))));
    }
}
