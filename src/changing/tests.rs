//! What a change of the plan says of itself, and how it is taken back.

use jiff::ToSpan;

use super::*;
use crate::moving::{Move, Shown, move_dinner};
use crate::placing::{Place, place_meal};
use crate::store::MealData;
use crate::twice::{Once, Wish, cook_once, cook_twice};

const MONDAY: Date = Date::constant(2026, 12, 28);

/// Monday is 0, which is today.
fn day(offset: i32) -> Date {
    MONDAY + i64::from(offset).days()
}

struct Week {
    store: Store,
}

impl Week {
    /// Dinners of these names, one after another from Monday. An empty one is a day
    /// without a dinner.
    fn new(dinners: &[&str]) -> Self {
        let week = Self {
            store: Store::in_memory().expect("in-memory database"),
        };
        for (offset, name) in (0..).zip(dinners) {
            if !name.is_empty() {
                let meal = week.add(name);
                week.plan(offset, Some(meal));
            }
        }
        week
    }

    fn add(&self, name: &str) -> i64 {
        let meal = MealData {
            name: name.to_owned(),
            servings: 4,
            minutes: Some(90),
            kids_eat: true,
            ingredients: "500 g masa".to_owned(),
            steps: String::new(),
        };
        self.store.add_meal(&meal).expect("added")
    }

    fn shown(&self, offset: i32) -> Shown {
        Shown {
            date: day(offset),
            revision: revision(find(&self.store.plan().expect("a plan"), day(offset))),
        }
    }

    fn change(&self, make: impl FnOnce(&Store) -> Result<(), AppError>) -> Result<Done, AppError> {
        self.store
            .atomically(|store| change(store, MONDAY, make).map(|((), done)| done))
    }

    fn plan(&self, offset: i32, meal_id: Option<i64>) -> Done {
        let day = PlanDay {
            date: day(offset),
            who: Who::Family,
            meal_id,
            revision: self.shown(offset).revision,
            portions: None,
            twice: Twice::No,
        };
        self.change(|store| store.set_day(&day)).expect("planned")
    }

    fn twice(&self, offset: i32, other_to: Option<i32>) -> Done {
        self.try_twice(offset, other_to).expect("cooked twice")
    }

    fn try_twice(&self, offset: i32, other_to: Option<i32>) -> Result<Done, AppError> {
        let wish = Wish {
            cooked: self.shown(offset),
            again: self.shown(offset + 1),
            other_to: other_to.map(|offset| self.shown(offset)),
        };
        self.change(|store| cook_twice(store, &wish, MONDAY))
    }

    fn shift(&self, from: i32, to: i32) -> Result<Done, AppError> {
        let wish = Move {
            from: self.shown(from),
            to: self.shown(to),
            nobody_cooks: false,
        };
        self.change(|store| move_dinner(store, &wish, MONDAY))
    }

    fn undo(&self, done: &Done) -> Result<Done, AppError> {
        self.change(|store| put_back(store, &done.undo, MONDAY))
    }

    /// The dinners from Monday. An arrow is a dish cooked the day before, or on that many
    /// arrows before; a plus one that is cooked for another evening.
    fn dinners(&self) -> String {
        let plan = self.store.plan().expect("a plan");
        let names = (0..7).map(|offset| {
            let Some((planned, id)) =
                find(&plan, day(offset)).and_then(|day| Some((day, day.meal_id?)))
            else {
                return "-".to_owned();
            };
            let name = self.store.meal(id).expect("a meal").data.name;
            match planned.twice {
                Twice::No => name,
                Twice::Cooked { .. } => format!("{name}+"),
                Twice::Again(cooked) => {
                    let days = crate::dates::days_between(cooked, planned.date);
                    let arrows = "<".repeat(usize::try_from(days).expect("a later day"));
                    format!("{arrows}{name}")
                }
            }
        });
        names.collect::<Vec<_>>().join(" ")
    }
}

#[test]
fn a_dish_is_cooked_for_the_next_evening_and_not_any_more() {
    let week = Week::new(&["guláš"]);
    let done = week.twice(0, None);
    assert_eq!(week.dinners(), "guláš+ <guláš - - - - -");
    week.undo(&done).expect("undone");
    assert_eq!(week.dinners(), "guláš - - - - - -");

    // Whoever takes only the other evening away has the first one as it was.
    week.twice(0, None);
    let done = week.plan(1, None);
    assert_eq!(week.dinners(), "guláš - - - - - -");
    week.undo(&done).expect("undone");
    assert_eq!(week.dinners(), "guláš+ <guláš - - - - -");
}

#[test]
fn cooking_it_once_takes_no_other_dinner_away() {
    let week = Week::new(&["guláš"]);
    week.twice(0, None);
    let shown = Once {
        cooked: week.shown(0),
        again: day(1),
    };
    let once = |today| week.change(|store| cook_once(store, &shown, today));
    let done = once(MONDAY).expect("cooked once");
    assert_eq!(week.dinners(), "guláš - - - - - -");
    week.undo(&done).expect("undone");
    assert_eq!(week.dinners(), "guláš+ <guláš - - - - -");
    assert!(matches!(once(day(2)), Err(AppError::Conflict(_))));

    // The other phone planned something else there, and cooks the dish another evening.
    let salmon = week.add("losos");
    week.plan(1, Some(salmon));
    assert!(matches!(once(MONDAY), Err(AppError::Conflict(_))));
    assert_eq!(week.dinners(), "guláš losos - - - - -");
    week.plan(1, None);
    week.twice(0, None);
    week.shift(1, 2).expect("moved");
    assert!(matches!(once(MONDAY), Err(AppError::Conflict(_))));
    assert_eq!(week.dinners(), "guláš+ - <<guláš - - - -");

    // Or another dish, that is for two evenings as well.
    week.plan(0, Some(salmon));
    week.twice(0, None);
    assert!(matches!(once(MONDAY), Err(AppError::Conflict(_))));
    assert_eq!(week.dinners(), "losos+ <losos - - - - -");
}

#[test]
fn only_a_dinner_that_is_to_be_cooked_is_cooked_for_two_evenings() {
    let week = Week::new(&["guláš", "", "", "ryba"]);
    week.twice(0, None);
    for wrong in [0, 1, 2] {
        assert!(matches!(
            week.try_twice(wrong, None),
            Err(AppError::Conflict(_))
        ));
    }
    let meal = week.add("polévka");
    week.plan(-1, Some(meal));
    week.plan(0, None);
    assert!(matches!(
        week.try_twice(-1, None),
        Err(AppError::Conflict(_))
    ));
    assert_eq!(week.dinners(), "- - - ryba - - -");
}

#[test]
fn a_dinner_in_the_way_goes_only_to_a_free_day() {
    let week = Week::new(&["guláš", "ryba", "rizoto"]);
    assert!(matches!(
        week.try_twice(0, Some(2)),
        Err(AppError::Conflict(_))
    ));
    assert_eq!(week.dinners(), "guláš ryba rizoto - - - -");
}

#[test]
fn what_makes_way_does_not_come_back_with_its_other_evening() {
    // The soup goes before the goulash; its other evening has nowhere to go then.
    let week = Week::new(&["", "guláš", "polévka", "", "ryba"]);
    week.twice(2, None);
    week.shift(3, 5).expect("moved");
    let risotto = week.add("rizoto");
    week.plan(3, Some(risotto));
    assert_eq!(week.dinners(), "- guláš polévka+ rizoto ryba <<<polévka -");
    let done = week.twice(1, Some(0));
    assert_eq!(week.dinners(), "polévka guláš+ <guláš rizoto ryba - -");
    week.undo(&done).expect("undone");
    assert_eq!(week.dinners(), "- guláš polévka+ rizoto ryba <<<polévka -");

    // Nor does it take the day of the dinner that is placed.
    let week = Week::new(&["", "polévka"]);
    week.twice(1, None);
    let wish = Place {
        meal_id: week.add("ryba"),
        on: week.shown(1),
        other_to: Some(week.shown(0)),
        who: None,
    };
    week.change(|store| place_meal(store, &wish, MONDAY))
        .expect("placed");
    assert_eq!(week.dinners(), "polévka+ ryba <<polévka - - - -");
}

#[test]
fn a_dish_that_was_removed_since_does_not_come_back() {
    let week = Week::new(&["guláš"]);
    let meal = find(&week.store.plan().expect("a plan"), day(0)).and_then(|day| day.meal_id);
    week.twice(0, None);
    let done = week.plan(0, None);
    let meal = meal.expect("a dinner");
    week.store.remove_meal(meal, MONDAY).expect("removed");
    assert!(matches!(week.undo(&done), Err(AppError::Conflict(_))));
    assert_eq!(week.dinners(), "- - - - - - -");
}

#[test]
fn the_dinner_that_is_in_the_way_is_moved_or_dropped() {
    let week = Week::new(&["guláš", "ryba", "rizoto"]);
    let done = week.twice(0, Some(3));
    assert_eq!(week.dinners(), "guláš+ <guláš rizoto ryba - - -");
    assert_eq!(done.moved.len(), 1);
    assert_eq!(
        (done.moved[0].name.as_str(), done.moved[0].to),
        ("ryba", Some(day(3)))
    );
    week.undo(&done).expect("undone");
    assert_eq!(week.dinners(), "guláš ryba rizoto - - - -");
    let done = week.twice(0, None);
    assert_eq!(week.dinners(), "guláš+ <guláš rizoto - - - -");
    assert_eq!(done.moved[0].to, None);
    week.undo(&done).expect("undone");
    assert_eq!(week.dinners(), "guláš ryba rizoto - - - -");
}

#[test]
fn the_other_evening_goes_with_the_dish() {
    // To where the next evening is free, from there back, and by undo.
    let week = Week::new(&["guláš"]);
    week.twice(0, None);
    let done = week.shift(0, 3).expect("moved");
    assert_eq!(week.dinners(), "- - - guláš+ <guláš - -");
    week.undo(&done).expect("undone");
    assert_eq!(week.dinners(), "guláš+ <guláš - - - - -");

    // The next one is taken: a free one soon after does as well.
    let week = Week::new(&["guláš", "", "ryba", "rizoto"]);
    week.twice(0, None);
    let done = week.shift(0, 2).expect("moved");
    assert_eq!(week.dinners(), "ryba - guláš+ rizoto <<guláš - -");
    week.undo(&done).expect("undone");
    assert_eq!(week.dinners(), "guláš+ <guláš ryba rizoto - - -");

    // No free one: they change places.
    let week = Week::new(&["guláš", "", "ryba", "rizoto", "čočka", "pizza"]);
    week.twice(0, None);
    let done = week.shift(0, 2).expect("moved");
    assert_eq!(week.dinners(), "ryba rizoto guláš+ <guláš čočka pizza -");
    week.undo(&done).expect("undone");
    assert_eq!(week.dinners(), "guláš+ <guláš ryba rizoto čočka pizza -");

    // It does not matter which of the two dinners somebody moves.
    let week = Week::new(&["guláš", "", "ryba"]);
    week.twice(0, None);
    week.shift(0, 2).expect("moved");
    assert_eq!(week.dinners(), "ryba - guláš+ <guláš - - -");
    week.shift(0, 2).expect("moved");
    assert_eq!(week.dinners(), "guláš+ <guláš ryba - - - -");

    // Two such dishes change places with both their evenings.
    let week = Week::new(&["guláš", "", "polévka"]);
    week.twice(0, None);
    week.twice(2, None);
    let done = week.shift(2, 0).expect("moved");
    assert_eq!(week.dinners(), "polévka+ <polévka guláš+ <guláš - - -");
    week.undo(&done).expect("undone");
    assert_eq!(week.dinners(), "guláš+ <guláš polévka+ <polévka - - -");
}

#[test]
fn a_dish_moved_to_its_other_evening_is_eaten_after_it() {
    let week = Week::new(&["guláš"]);
    week.twice(0, None);
    let done = week.shift(0, 1).expect("moved");
    assert_eq!(week.dinners(), "- guláš+ <guláš - - - -");
    week.undo(&done).expect("undone");
    assert_eq!(week.dinners(), "guláš+ <guláš - - - - -");
}

#[test]
fn the_other_evening_alone_goes_only_where_the_dish_is_good() {
    let week = Week::new(&["", "guláš", "", "ryba"]);
    week.twice(1, None);
    let done = week.shift(2, 3).expect("moved");
    assert_eq!(week.dinners(), "- guláš+ ryba <<guláš - - -");
    week.undo(&done).expect("undone");
    assert_eq!(week.dinners(), "- guláš+ <guláš ryba - - -");
    for wrong in [0, 5, 6] {
        assert!(matches!(week.shift(2, wrong), Err(AppError::Invalid(_))));
    }
    assert_eq!(week.dinners(), "- guláš+ <guláš ryba - - -");
}

#[test]
fn without_the_dish_nobody_eats_it_again() {
    let week = Week::new(&["guláš", "", "ryba"]);
    let fish = find(&week.store.plan().expect("a plan"), day(2)).and_then(|day| day.meal_id);
    for instead in [None, fish] {
        week.twice(0, None);
        let done = week.plan(0, instead);
        assert!(!week.dinners().contains("guláš"), "{}", week.dinners());
        week.undo(&done).expect("undone");
        assert_eq!(week.dinners(), "guláš+ <guláš ryba - - - -");
        week.plan(1, None);
    }
}

#[test]
fn nothing_is_put_back_over_the_change_of_somebody_else() {
    let week = Week::new(&["guláš", "ryba"]);
    let done = week.twice(0, None);
    let pizza = week.add("pizza");
    week.plan(1, Some(pizza));
    assert!(matches!(week.undo(&done), Err(AppError::Conflict(_))));
    assert_eq!(week.dinners(), "guláš pizza - - - - -");
}

/// An older page sends only what it knows of: who eats, and the dish it shows.
#[test]
fn a_page_that_knows_nothing_of_two_evenings_breaks_none() {
    let week = Week::new(&["guláš"]);
    week.twice(0, None);
    let meal = find(&week.store.plan().expect("a plan"), day(0)).and_then(|day| day.meal_id);
    for offset in [0, 1] {
        let sent = crate::planner::DayChange {
            who: Who::Two,
            meal_id: meal,
            revision: week.shown(offset).revision,
            portions: None,
        };
        let change = |store: &Store| {
            crate::planner::change_day(store, day(offset), &sent, MONDAY).map(|_| ())
        };
        week.change(change).expect("changed");
        assert_eq!(week.dinners(), "guláš+ <guláš - - - - -");
    }
}

#[test]
fn how_it_was_somebody_is_asked_once_after_both_evenings() {
    let week = Week::new(&["guláš"]);
    week.twice(0, None);
    let is_asked = |offset| {
        let plan = week.store.plan().expect("a plan");
        let asked = crate::taste::to_ask(&week.store, &plan, day(offset)).expect("known");
        asked.is_some()
    };
    assert_eq!([1, 2, 3].map(is_asked), [false, true, false]);
}

#[test]
fn only_a_few_days_are_put_back_at_once() {
    let week = Week::new(&["guláš"]);
    let before = |offset: i32| DayBefore {
        date: day(offset),
        who: Who::Two,
        meal_id: None,
        portions: None,
        cooked_on: None,
        revision: week.shown(offset).revision,
    };
    let undo = |days: Vec<DayBefore>| week.change(|store| put_back(store, &days, MONDAY));
    let is_invalid = |days| matches!(undo(days), Err(AppError::Invalid(_)));
    assert!(is_invalid((0..15).map(before).collect()));
    assert!(is_invalid(vec![before(0), before(0)]));
    assert_eq!(week.dinners(), "guláš - - - - - -");
    undo((0..14).map(before).collect()).expect("put back");
    assert_eq!(week.dinners(), "- - - - - - -");
}

/// As the README says.
#[test]
fn food_that_went_home_with_a_dinner_of_another_week_stays_there() {
    let week = Week::new(&[""]);
    let rice = MealData {
        name: "Rizoto".to_owned(),
        servings: 4,
        minutes: Some(30),
        kids_eat: true,
        ingredients: "300 g rýže".to_owned(),
        steps: String::new(),
    };
    let rice = week.store.add_meal(&rice).expect("added");
    week.plan(1, Some(rice));
    let item = || {
        let list = shopping::list(&week.store, MONDAY, MONDAY).expect("a list");
        list.items.into_iter().next().expect("the rice")
    };
    let seen = serde_json::from_value(serde_json::json!(item())).expect("a line");
    shopping::tick(&week.store, MONDAY, MONDAY, &seen, "a tick").expect("ticked");
    assert!(item().bought && !item().at_home);
    let done = week.shift(1, 8).expect("moved");
    assert_eq!(week.store.pantry().expect("foods").len(), 1);
    week.undo(&done).expect("put back");
    assert_eq!(week.dinners(), "- Rizoto - - - - -");
    assert!(item().at_home && !item().bought);
}
