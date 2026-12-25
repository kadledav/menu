//! Tonight's suggestion and the weekly plan: feeds the picker from the store.

use std::collections::HashSet;

use jiff::ToSpan;
use jiff::civil::Date;
use serde::de::IgnoredAny;
use serde::{Deserialize, Serialize};

use crate::dates::{is_workday, monday_of};
use crate::error::AppError;
use crate::meatless::{HasMeat, clash};
use crate::offers::{AT_ONCE, MealBrief, NewDishes, Offers, Suggestion, brief};
use crate::picker::{FromHome, Wish};
use crate::store::{PlanDay, Store, Twice, Who};
use crate::twice::good_until;

/// How many weeks back to look for who usually eats on a day.
const USUAL_WEEKS: i64 = 4;

#[derive(Debug, Serialize)]
pub struct DayView {
    pub date: Date,
    pub who: Who,
    pub meal: Option<MealBrief>,
    /// To be sent back with a change of the day.
    pub revision: i64,
    /// For how many it is cooked, when that is another number than usual.
    pub portions: Option<u32>,
    /// It was cooked on this day before; nobody cooks.
    pub cooked_on: Option<Date>,
    /// The last evening it is good for then.
    pub good_until: Option<Date>,
    /// The other evening it is cooked for as well.
    pub again: Option<Date>,
    /// Somebody said that dinner is to be without meat, whatever is planned.
    pub is_meatless: bool,
    /// And the one that is planned is not, or it does not say.
    pub clash: Option<HasMeat>,
    /// The same of the `again` evening.
    pub again_clash: Option<HasMeat>,
    /// A dinner was planned for this day of the past, and nobody cooked it, or with
    /// `cooked_on` nobody ate it. Told only in a week.
    pub is_uncooked: bool,
    /// The name of that dinner.
    pub uncooked_name: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct SuggestRequest {
    pub date: Date,
    pub who: Who,
    pub max_minutes: Option<u32>,
    pub prefer_at_home: bool,
    /// Mainly use up the food marked for it.
    #[serde(default)]
    pub use_up: bool,
    /// A dish the family did not have yet is welcome, too.
    #[serde(default)]
    pub new_dishes: bool,
    #[serde(default)]
    pub exclude: HashSet<i64>,
    /// Is it to be without meat? Sent while somebody is only about to say so; else it is as
    /// they said before.
    #[serde(default)]
    pub is_meatless: Option<bool>,
}

impl SuggestRequest {
    pub fn wish(&self) -> Wish {
        Wish {
            for_kids: self.who == Who::Family,
            max_minutes: self.max_minutes,
            from_home: match self.prefer_at_home {
                true => FromHome::Only,
                false => FromHome::Anything,
            },
            no_long: false,
            use_up: self.use_up,
            exclude: self.exclude.clone(),
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct FillRequest {
    pub days: Vec<FillDay>,
    /// Time limit from Monday to Friday.
    pub workday_minutes: Option<u32>,
    pub prefer_at_home: bool,
    /// The days were chosen on purpose: pick another meal for those that have
    /// one, and cook also when nobody was going to.
    #[serde(default)]
    pub replan: bool,
    /// Pick a dish or two that the family did not have yet.
    #[serde(default)]
    pub new_dishes: bool,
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
    /// The revision of the day the change was made from.
    pub revision: i64,
    /// None for as many as `who` makes.
    #[serde(default)]
    pub portions: Option<u32>,
}

/// The week to look at first: this one, or the next one when that is planned and this one
/// has no dinner left. On Sunday the one of tonight is on the first screen.
pub fn week_ahead(plan: &[PlanDay], today: Date) -> Date {
    let this = monday_of(today);
    let next = this.saturating_add(7.days());
    let is_any = |from: Date, to: Date| {
        let mut dinners = plan.iter().filter(|day| day.meal_id.is_some());
        dinners.any(|day| (from..to).contains(&day.date))
    };
    let is_sunday = today.saturating_add(1.day()) == next;
    let is_over = is_sunday || !is_any(today, next);
    match is_over && is_any(next, next.saturating_add(7.days())) {
        true => next,
        false => this,
    }
}

/// The seven days from `monday`.
pub fn week(store: &Store, monday: Date) -> Result<Vec<DayView>, AppError> {
    let plan = store.plan()?;
    let days = (0..7).map(|offset| {
        let mut day = view(store, &plan, monday.saturating_add(offset.days()))?;
        if day.meal.is_none()
            && let Some(uncooked) = store.uncooked::<IgnoredAny>(day.date)?
        {
            day.is_uncooked = true;
            day.cooked_on = uncooked.cooked_on;
            day.uncooked_name = Some(store.meal(uncooked.meal_id)?.data.name);
        }
        Ok(day)
    });
    days.collect()
}

/// A day not planned yet expects the people who usually eat then.
pub fn view(store: &Store, plan: &[PlanDay], date: Date) -> Result<DayView, AppError> {
    let day = find(plan, date);
    let cooked_on = day.and_then(|day| match day.twice {
        Twice::Again(cooked) => Some(cooked),
        Twice::No | Twice::Cooked { .. } => None,
    });
    let meal = day.and_then(|day| day.meal_id);
    let meal = meal.map(|id| store.meal(id)).transpose()?;
    let again = day.and_then(|day| match day.twice {
        Twice::Cooked { again, .. } => again,
        Twice::No | Twice::Again(_) => None,
    });
    let clash_on = |date: Option<Date>| match (&meal, date) {
        (Some(meal), Some(date)) => clash(store, meal, date),
        _ => Ok(None),
    };
    Ok(DayView {
        date,
        who: match day {
            Some(day) => day.who,
            None => usual_eaters(store, plan, date)?,
        },
        is_meatless: store.is_meatless_evening(date)?,
        clash: clash_on(Some(date))?,
        again_clash: clash_on(again)?,
        meal: meal.as_ref().map(brief),
        revision: revision(day),
        portions: day.and_then(|day| day.portions),
        cooked_on,
        good_until: cooked_on.map(good_until),
        again,
        is_uncooked: false,
        uncooked_name: None,
    })
}

/// Who eats on such a day of the week: those the household decided about when it
/// planned a whole week, else the same as in the last few weeks, else all who live
/// here. One evening without cooking is no habit, so it is passed over.
fn usual_eaters(store: &Store, plan: &[PlanDay], date: Date) -> Result<Who, AppError> {
    let weekday = date.weekday().to_monday_zero_offset();
    let habits = store.habits()?;
    if let Some(habit) = habits.iter().find(|habit| habit.weekday == weekday) {
        return Ok(habit.who);
    }
    let same_days = (1..=USUAL_WEEKS).map(|weeks| date.saturating_sub((7 * weeks).days()));
    let who = same_days
        .filter_map(|date| find(plan, date))
        .map(|day| day.who)
        .find(|who| *who != Who::Nobody);
    let everybody = match store.settings()?.children {
        0 => Who::Two,
        _ => Who::Family,
    };
    Ok(who.unwrap_or(everybody))
}

/// Who eats when there is a dinner that day, also when nobody was to cook.
pub fn eaters(store: &Store, plan: &[PlanDay], date: Date) -> Result<Who, AppError> {
    match find(plan, date).map(|day| day.who) {
        None | Some(Who::Nobody) => usual_eaters(store, plan, date),
        Some(who) => Ok(who),
    }
}

pub fn find(plan: &[PlanDay], date: Date) -> Option<&PlanDay> {
    plan.iter().find(|day| day.date == date)
}

/// Does this evening wait for a dinner? One when nobody cooks does not.
pub fn is_free(plan: &[PlanDay], date: Date) -> bool {
    find(plan, date).is_none_or(|day| day.meal_id.is_none() && day.who != Who::Nobody)
}

pub fn revision(day: Option<&PlanDay>) -> i64 {
    day.map_or(0, |day| day.revision)
}

/// The number of portions that somebody set for the evening. It holds for any
/// meal, as long as the same people eat.
pub fn portions_kept(day: Option<&PlanDay>, who: Who) -> Option<u32> {
    day.filter(|day| day.who == who)?.portions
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
    let before = find(&store.plan()?, date).copied();
    let is_same = |id: &i64| before.is_some_and(|day| day.meal_id == Some(*id));
    if let Some(id) = meal_id
        && !store.offers_meal(id)?
        && !is_same(&id)
    {
        return Err(AppError::conflict(
            "Tohle jídlo už v seznamu není. Vyberte jiné.",
        ));
    }
    settle_day(
        store,
        &PlanDay {
            date,
            who: change.who,
            meal_id,
            revision: change.revision,
            portions: change.portions.filter(|_| change.who != Who::Nobody),
            // Only the people are others.
            twice: match before.filter(|_| meal_id.as_ref().is_some_and(is_same)) {
                Some(day) => day.twice,
                None => Twice::No,
            },
        },
    )?;
    view(store, &store.plan()?, date)
}

/// Writes down a day that a person agreed with. Its meal is one of their own
/// from now on, and that somebody did not feel like it is over.
pub fn settle_day(store: &Store, day: &PlanDay) -> Result<(), AppError> {
    store.set_day(day)?;
    if let Some(id) = day.meal_id {
        store.adopt(id)?;
        store.forget_refusals_of(id)?;
    }
    Ok(())
}

/// Past days are history. Only a page left open over midnight asks for it.
pub fn refuse_past(date: Date, today: Date) -> Result<(), AppError> {
    if date < today {
        return Err(AppError::conflict(
            "Mezitím začal nový den a minulé dny už se nemění. Zkuste to znovu.",
        ));
    }
    Ok(())
}

/// A dinner for one day from the family's own meals, now and then a new dish when those are
/// welcome.
pub fn suggest(
    store: &Store,
    request: &SuggestRequest,
    today: Date,
    random: impl FnMut() -> f64,
) -> Result<Option<Suggestion>, AppError> {
    let mut offers = Offers::new(store, store.plan()?, today, request.new_dishes)?;
    if let Some(is_meatless) = request.is_meatless {
        offers.set_meatless(request.date, is_meatless);
    }
    // As often as there is one among three at once.
    let new = request.new_dishes.then_some(NewDishes {
        taken: 0,
        refused: 0,
        open_days: AT_ONCE,
    });
    let Some(id) = offers.pick(request.date, &request.wish(), new, random) else {
        return Ok(None);
    };
    offers.suggestion(id, request.date, request.who).map(Some)
}

/// Checks the days of a request for one week.
pub fn check_week(monday: Date, days: impl IntoIterator<Item = Date>) -> Result<(), AppError> {
    let mut asked = HashSet::new();
    // Stops at the first wrong one, which bounds the work a request can cause.
    for day in days {
        if monday_of(day) != monday {
            return Err(AppError::invalid("Dny nepatří do tohoto týdne."));
        }
        if !asked.insert(day) {
            return Err(AppError::invalid("Každý den týdne může být jen jednou."));
        }
    }
    Ok(())
}

/// Picks a meal for those of the given days of the week that have none, or for
/// all of them when asked to `replan`; one that nothing else fits keeps its
/// meal. Without that a day when nobody cooks stays so. When any of the days
/// changed since the request was made, none is planned. To be
/// run atomically.
pub fn fill(
    store: &Store,
    monday: Date,
    request: &FillRequest,
    today: Date,
    mut random: impl FnMut() -> f64,
) -> Result<(), AppError> {
    let days = &request.days;
    check_week(monday, days.iter().map(|day| day.date))?;
    let plan = store.plan()?;
    for day in days {
        refuse_past(day.date, today)?;
        if day.revision != revision(find(&plan, day.date)) {
            return Err(AppError::conflict(
                "Jídelníček mezitím změnil někdo jiný, proto se nic nenaplánovalo. Zkuste to znovu.",
            ));
        }
    }
    let is_open = |day: &PlanDay| match day.meal_id {
        _ if request.replan => true,
        Some(_) => false,
        None => day.who != Who::Nobody,
    };
    let open: Vec<&FillDay> = days
        .iter()
        .filter(|day| find(&plan, day.date).is_none_or(is_open))
        .collect();
    // The old picks of these days must not count as "planned nearby".
    let is_kept = |day: &PlanDay| !open.iter().any(|open| open.date == day.date);
    let (plan, old): (Vec<PlanDay>, Vec<PlanDay>) = plan.into_iter().partition(is_kept);

    let mut offers = Offers::new(store, plan, today, request.new_dishes)?;
    let mut wishes: Vec<(&FillDay, Wish)> = open
        .into_iter()
        .map(|day| (day, wish(day, request)))
        .collect();
    // The days with the least choice go first. Otherwise a day that can have
    // anything might take the only meal that suits another one.
    wishes.sort_by_cached_key(|(day, wish)| offers.choice(day.date, wish));
    let cooks = |(day, _): &&(&FillDay, Wish)| day.who != Who::Nobody;
    let mut new = NewDishes {
        taken: 0,
        refused: 0,
        open_days: wishes.iter().filter(cooks).count(),
    };
    for (day, wish) in wishes {
        // The meals picked so far use what is at home, too.
        let meal_id = match day.who {
            Who::Nobody => None,
            Who::Two | Who::Family => {
                let new_dishes = request.new_dishes.then_some(new);
                new.open_days -= 1;
                offers
                    .pick(day.date, &wish, new_dishes, &mut random)
                    .or_else(|| find(&old, day.date).and_then(|day| day.meal_id))
            }
        };
        let day = PlanDay {
            date: day.date,
            who: day.who,
            meal_id,
            revision: day.revision,
            portions: portions_kept(find(&old, day.date), day.who),
            twice: Twice::No,
        };
        store.set_day(&day)?;
        if let Some(id) = meal_id.filter(|id| offers.is_tip(*id)) {
            new.taken += 1;
            store.adopt(id)?;
        }
        offers.plan(day)?;
    }
    Ok(())
}

/// Every day of a week gets a dinner, whatever there is at home.
pub fn from_home_for_week(prefer_at_home: bool) -> FromHome {
    match prefer_at_home {
        true => FromHome::Rather,
        false => FromHome::Anything,
    }
}

fn wish(day: &FillDay, request: &FillRequest) -> Wish {
    Wish {
        for_kids: day.who == Who::Family,
        max_minutes: request.workday_minutes.filter(|_| is_workday(day.date)),
        from_home: from_home_for_week(request.prefer_at_home),
        no_long: true,
        use_up: false,
        exclude: HashSet::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{HabitDay, MealData, Settings};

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
            replan: false,
            new_dishes: false,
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
        let change = |offset: i32, revision| {
            let change = DayChange {
                who: Who::Two,
                meal_id: Some(id),
                revision,
                portions: None,
            };
            change_day(&store, monday + offset.days(), &change, monday)
        };
        change(0, 0).expect("planned");
        change(1, 0).expect("planned");
        let tuesday = monday + 1.day();
        store.remove_meal(id, tuesday).expect("removed");

        let shown: Vec<bool> = week(&store, monday)
            .expect("a week")
            .iter()
            .map(|day| day.meal.is_some())
            .collect();
        assert_eq!(shown, [true, false, false, false, false, false, false]);
        assert!(change(0, 1).is_ok());
        assert!(matches!(change(1, 2), Err(AppError::Conflict(_))));
        assert!(matches!(change(2, 0), Err(AppError::Conflict(_))));
    }

    #[test]
    fn the_week_that_is_over_gives_way_to_the_planned_one() {
        let monday: Date = "2027-01-04".parse().expect("a date");
        let dinner = |offset: i32| PlanDay {
            date: monday + offset.days(),
            who: Who::Two,
            meal_id: Some(1),
            revision: 1,
            portions: None,
            twice: Twice::No,
        };
        let opened = |dinners: &[i32], today: i32| {
            let plan: Vec<PlanDay> = dinners.iter().map(|offset| dinner(*offset)).collect();
            let week = week_ahead(&plan, monday + today.days());
            if week == monday { "this" } else { "next" }
        };
        // Sunday, with a dinner and without.
        assert_eq!(opened(&[2, 6, 7], 6), "next");
        assert_eq!(opened(&[2, 8], 6), "next");
        // Nothing to look at in the next one.
        assert_eq!(opened(&[2, 6], 6), "this");
        assert_eq!(opened(&[2, 6, 14], 6), "this");
        // On Friday, with dinners to come and with none.
        assert_eq!(opened(&[4, 7], 4), "this");
        assert_eq!(opened(&[5, 7], 4), "this");
        assert_eq!(opened(&[3, 7], 4), "next");
        assert_eq!(opened(&[], 4), "this");
    }

    #[test]
    fn one_evening_without_cooking_is_no_habit() {
        let store = Store::in_memory().expect("in-memory database");
        let monday: Date = "2026-12-21".parse().expect("a date");
        let settle = |children| {
            let settings = store.settings().expect("settings");
            let settings = Settings {
                children,
                ..settings
            };
            store.set_settings(&settings).expect("set");
        };
        settle(0);
        let set = |offset: i32, who| {
            let day = PlanDay {
                date: monday + offset.days(),
                who,
                meal_id: None,
                revision: 0,
                portions: None,
                twice: Twice::No,
            };
            store.set_day(&day).expect("set");
        };
        set(0, Who::Family);
        set(1, Who::Nobody);
        set(7, Who::Nobody);
        let expected = |weeks: i64| -> Vec<Who> {
            let week = week(&store, monday + (7 * weeks).days()).expect("a week");
            week.iter().map(|day| day.who).take(3).collect()
        };
        assert_eq!(expected(1), [Who::Nobody, Who::Two, Who::Two]);
        assert_eq!(expected(2), [Who::Family, Who::Two, Who::Two]);
        assert_eq!(expected(5), [Who::Two; 3]);
        // The children eat too, unless it was otherwise lately.
        settle(1);
        assert_eq!(expected(5), [Who::Family; 3]);
        set(2, Who::Two);
        assert_eq!(expected(2), [Who::Family, Who::Family, Who::Two]);
        // What was decided when a week was planned comes before.
        for (weekday, who) in [(0, Who::Two), (1, Who::Family)] {
            let chosen = true;
            let habit = HabitDay {
                weekday,
                chosen,
                who,
            };
            store.set_habit(&habit).expect("set");
        }
        assert_eq!(expected(1), [Who::Nobody, Who::Family, Who::Two]);
        assert_eq!(expected(2), [Who::Two, Who::Family, Who::Two]);
        assert_eq!(expected(6), [Who::Two, Who::Family, Who::Family]);
    }
}
