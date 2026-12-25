//! Tonight something else than planned: which dinners of this week could change places
//! with the one of today. The food for them may be bought already.

use jiff::civil::Date;
use serde::Serialize;

use crate::dates::monday_of;
use crate::dish::{Missing, missing_of};
use crate::error::AppError;
use crate::meatless::clash;
use crate::moving::{Move, Shown, move_dinner};
use crate::need::needs_of;
use crate::offers::{Taken, is_too_long, taken};
use crate::planner::{DayView, eaters, find, revision, view};
use crate::stock::Stock;
use crate::store::{Meal, PlanDay, Store, Twice, Who};

/// Two are read at a glance; "Přesunout" has all of them.
const MOST: usize = 2;

#[derive(Debug, Serialize)]
pub struct Swap {
    /// The day the dinner is planned for now.
    pub day: DayView,
    /// Names of what is still to be bought for it, as in `Suggestion::missing`.
    pub missing: Vec<String>,
    /// What a third dinner would lack then, as in `Suggestion::takes`.
    pub takes: Vec<Taken>,
}

/// A dinner of another day with all its food bought already.
#[derive(Debug)]
pub struct Bought {
    pub day: Shown,
    pub meal_id: i64,
    pub minutes: Option<u32>,
    pub is_for_two_evenings: bool,
}

/// The dinners of the rest of this week that could be had today, those with their food at
/// home first.
pub fn swaps(store: &Store, today: Date) -> Result<Vec<Swap>, AppError> {
    let plan = store.plan()?;
    let asked = store.asked_staples()?;
    let mut others = others(store, &plan, today)?;
    others.sort_by_key(|other| {
        let lacks = other.tonight.missing.deciding.len() + other.tonight.takes.len();
        (is_too_long(&other.meal, today), lacks, other.shown.date)
    });
    let shown = others.into_iter().take(MOST).map(|other| {
        Ok(Swap {
            day: view(store, &plan, other.shown.date)?,
            missing: other.tonight.missing.names(&asked),
            takes: other.tonight.takes,
        })
    });
    shown.collect()
}

/// Those of them that need no shopping, basics aside, when those who eat tonight have them.
pub fn bought(store: &Store, today: Date) -> Result<Vec<Bought>, AppError> {
    let mut others = others(store, &store.plan()?, today)?;
    others.retain(|other| {
        other.tonight.missing.deciding.is_empty() && other.tonight.takes.is_empty()
    });
    let bought = others.into_iter().map(|other| Bought {
        day: other.shown,
        meal_id: other.meal.id,
        minutes: other.meal.data.minutes,
        is_for_two_evenings: other.is_for_two_evenings,
    });
    Ok(bought.collect())
}

/// What would be the matter with it if it was tonight.
struct Tonight {
    missing: Missing,
    /// The food that a third dinner has now.
    takes: Vec<Taken>,
}

/// More people may eat tonight than on the day the food was bought for, so this tries it.
fn try_tonight(
    store: &Store,
    plan: &[PlanDay],
    before: &Stock,
    day: Shown,
    today: Date,
) -> Result<Tonight, AppError> {
    let swap = Move {
        from: day,
        to: Shown {
            date: today,
            revision: revision(find(plan, today)),
        },
        nobody_cooks: false,
    };
    store.as_if(|store| {
        move_dinner(store, &swap, today)?;
        let plan = store.plan()?;
        let stock = Stock::planned(store, &plan)?;
        let tonight = needs_of(store, plan.iter().filter(|day| day.date == today))?;
        let is_third = |other: &&PlanDay| other.date > today && other.date != day.date;
        let rest = needs_of(store, plan.iter().filter(is_third))?;
        Ok(Tonight {
            missing: missing_of(&tonight, &stock),
            takes: taken(before, &stock, &rest),
        })
    })
}

/// A dinner that could be had today, and what is still to be bought for it.
struct Other {
    shown: Shown,
    is_for_two_evenings: bool,
    meal: Meal,
    tonight: Tonight,
}

/// All of them. Only when either of the days gets what suits it: the children eat it, and
/// there is no meat when there is not to be any.
fn others(store: &Store, plan: &[PlanDay], today: Date) -> Result<Vec<Other>, AppError> {
    let stock = Stock::planned(store, plan)?;
    let suits = |meal: Option<i64>, who: Who, date: Date| -> Result<bool, AppError> {
        let Some(meal) = meal.map(|id| store.meal(id)).transpose()? else {
            return Ok(true);
        };
        let is_eaten = who != Who::Family || meal.data.kids_eat;
        Ok(is_eaten && clash(store, &meal, date)?.is_none())
    };
    let planned_today = find(plan, today).and_then(|day| day.meal_id);
    let who = eaters(store, plan, today)?;
    let is_ahead = |date: Date| date > today && monday_of(date) == monday_of(today);

    let mut others = Vec::new();
    for day in plan.iter().filter(|day| is_ahead(day.date)) {
        // What is not cooked yet cannot be had tonight.
        let is_again = matches!(day.twice, Twice::Again(_));
        let other = day.meal_id.filter(|_| !is_again);
        let Some(id) = other.filter(|id| planned_today != Some(*id)) else {
            continue;
        };
        if !suits(Some(id), who, today)? || !suits(planned_today, day.who, day.date)? {
            continue;
        }
        let shown = Shown {
            date: day.date,
            revision: day.revision,
        };
        others.push(Other {
            shown,
            is_for_two_evenings: day.twice != Twice::No,
            meal: store.meal(id)?,
            tonight: try_tonight(store, plan, &stock, shown, today)?,
        });
    }
    Ok(others)
}

#[cfg(test)]
mod tests {
    use jiff::ToSpan;

    use super::*;
    use crate::store::MealData;
    use crate::{shopping, stock};

    /// Wednesday.
    const TODAY: Date = jiff::civil::date(2026, 12, 23);

    struct Home(Store);

    impl Home {
        fn new() -> Self {
            Self(Store::in_memory().expect("in-memory database"))
        }

        fn plan(&self, offset: i32, who: Who, name: &str, change: impl Fn(&mut MealData)) {
            let mut meal = MealData {
                name: name.to_owned(),
                servings: 2,
                minutes: Some(30),
                kids_eat: true,
                ingredients: format!("300 g {name}\n1 lžíce olej"),
                steps: String::new(),
            };
            change(&mut meal);
            let day = PlanDay {
                date: TODAY + offset.days(),
                who,
                meal_id: Some(self.0.add_meal(&meal).expect("added")),
                revision: 0,
                portions: None,
                twice: Twice::No,
            };
            self.0.set_day(&day).expect("planned");
        }

        fn has(&self, name: &str) {
            stock::say(&self.0, std::iter::once(name), TODAY).expect("written down");
        }

        /// The names of the meals and what is missing for them.
        fn swaps(&self) -> Vec<(String, Vec<String>)> {
            let swaps = swaps(&self.0, TODAY).expect("swaps").into_iter();
            swaps
                .map(|swap| (swap.day.meal.expect("a dinner").name, swap.missing))
                .collect()
        }
    }

    fn named(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_owned()).collect()
    }

    #[test]
    fn dinners_of_this_week_with_their_food_at_home_come_first() {
        let home = Home::new();
        assert!(home.swaps().is_empty());
        // Yesterday and the next week are of no use.
        home.plan(-1, Who::Two, "mrkev", |_| ());
        home.plan(5, Who::Two, "dýně", |_| ());
        assert!(home.swaps().is_empty());

        home.plan(1, Who::Two, "rýže", |_| ());
        home.plan(2, Who::Two, "losos", |_| ());
        home.plan(3, Who::Two, "květák", |_| ());
        home.has("losos");
        let expected = [
            ("losos".to_owned(), vec![]),
            ("rýže".to_owned(), named(&["rýže"])),
        ];
        assert_eq!(home.swaps(), expected);
        // The same whether there is a dinner today or not.
        home.plan(0, Who::Two, "tofu", |_| ());
        assert_eq!(home.swaps(), expected);
        // Once they were asked whether they always have oil, and have not.
        stock::note_asked(&home.0, None).expect("noted");
        assert_eq!(home.swaps()[0].1, ["olej"]);
    }

    #[test]
    fn it_counts_for_those_who_eat_tonight() {
        let home = Home::new();
        home.plan(1, Who::Two, "rýže", |_| ());
        let monday = monday_of(TODAY);
        for item in shopping::list(&home.0, monday, TODAY)
            .expect("a list")
            .items
        {
            let seen = serde_json::from_value(serde_json::json!(item)).expect("a line");
            shopping::tick(&home.0, monday, TODAY, &seen, "a tick").expect("ticked");
        }
        home.plan(0, Who::Two, "tofu", |_| ());
        assert_eq!(home.swaps(), [("rýže".to_owned(), vec![])]);
        let day = home.0.plan().expect("the plan")[0];
        let guests = PlanDay {
            portions: Some(7),
            ..day
        };
        home.0.set_day(&guests).expect("planned");
        assert_eq!(home.swaps(), [("rýže".to_owned(), named(&["rýže"]))]);
        // More was bought, but a part of it is for a third dinner.
        let more = |meal: &mut MealData| meal.ingredients = "900 g rýže".to_owned();
        home.plan(2, Who::Two, "nákyp", more);
        for (index, item) in shopping::list(&home.0, monday, TODAY)
            .expect("a list")
            .items
            .iter()
            .enumerate()
        {
            let seen = serde_json::from_value(serde_json::json!(item)).expect("a line");
            shopping::tick(&home.0, monday, TODAY, &seen, &format!("more {index}"))
                .expect("ticked");
        }
        let rice = swaps(&home.0, TODAY)
            .expect("swaps")
            .into_iter()
            .find(|swap| swap.day.date == TODAY + 1.day())
            .expect("the rice");
        assert!(rice.missing.is_empty(), "{:?}", rice.missing);
        let taken = Taken {
            name: "rýže".to_owned(),
            date: Some(TODAY + 2.days()),
        };
        assert_eq!(rice.takes, [taken]);
        // One that takes nothing from anybody goes before it.
        home.plan(3, Who::Two, "losos", |_| ());
        home.has("losos");
        assert_eq!(home.swaps()[0].0, "losos");
    }

    #[test]
    fn what_is_not_cooked_yet_cannot_be_had_tonight() {
        let home = Home::new();
        home.plan(1, Who::Two, "guláš", |_| ());
        let plan = home.0.plan().expect("a plan");
        let other = PlanDay {
            date: TODAY + 2.days(),
            twice: Twice::Again(TODAY + 1.day()),
            revision: 0,
            ..plan[0]
        };
        home.0.set_day(&other).expect("planned");
        let days: Vec<Date> = swaps(&home.0, TODAY)
            .expect("swaps")
            .iter()
            .map(|swap| swap.day.date)
            .collect();
        assert_eq!(days, [TODAY + 1.day()]);
    }

    #[test]
    fn nobody_gets_what_they_do_not_eat_and_no_goulash_in_a_hurry() {
        let home = Home::new();
        home.plan(0, Who::Family, "tofu", |_| ());
        home.plan(1, Who::Two, "losos", |meal| meal.kids_eat = false);
        home.plan(2, Who::Two, "guláš", |meal| meal.minutes = Some(150));
        home.plan(3, Who::Family, "rýže", |_| ());
        home.has("guláš");
        let names = |home: &Home| -> Vec<String> {
            home.swaps().into_iter().map(|(name, _)| name).collect()
        };
        assert_eq!(names(&home), ["rýže", "guláš"]);

        // What is for the two tonight is not for the children on Saturday.
        let home = Home::new();
        home.plan(0, Who::Two, "tofu", |meal| meal.kids_eat = false);
        home.plan(1, Who::Two, "losos", |_| ());
        home.plan(3, Who::Family, "rýže", |_| ());
        assert_eq!(names(&home), ["losos"]);
    }
}
