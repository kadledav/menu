//! A dish that was to be cooked once for two evenings.

use super::*;
use crate::twice;

impl Home {
    /// The dish of the day `cooked` is for that evening, too.
    pub(super) fn again(&self, offset: i32, cooked: i32, meal: i64) {
        let plan = self.store.plan().expect("a plan");
        let second = PlanDay {
            date: day(offset),
            who: Who::Two,
            meal_id: Some(meal),
            revision: revision(find(&plan, day(offset))),
            portions: None,
            twice: Twice::Again(day(cooked)),
        };
        self.store.set_day(&second).expect("planned");
    }

    /// When the dinner of a day was cooked, if that was before.
    pub(super) fn cooked_on(&self, offset: i32) -> Option<Date> {
        let plan = self.store.plan().expect("a plan");
        match find(&plan, day(offset))?.twice {
            Twice::Again(cooked) => Some(cooked),
            Twice::No | Twice::Cooked { .. } => None,
        }
    }

    fn is_asked_how_it_was(&self) -> bool {
        let plan = self.store.plan().expect("a plan");
        let asked = taste::to_ask(&self.store, &plan, day(self.today));
        asked.expect("an answer").is_some()
    }
}

/// Bought for both, Tuesday and Wednesday, and put away.
fn bought_for_two() -> (Home, i64) {
    let mut home = Home::new();
    let meal = home.plan(1, CHICKEN);
    home.again(2, 1, meal);
    home.shop(0);
    home.put_away(0);
    (home, meal)
}

#[test]
fn both_evenings_fall_with_the_first_and_come_back_with_it() {
    let (mut home, meal) = bought_for_two();
    home.today = 2;
    // Nobody is asked how it was before the second evening.
    assert!(!home.is_asked_how_it_was());
    let evening = home.evening(1).expect("a dinner");
    assert_eq!((evening.is_cooked, evening.again), (false, Some(day(2))));
    // The second evening is where it can be cooked now.
    assert_eq!(evening.free, Some(day(2)));

    let before = home.pantry();
    assert_eq!(home.say(1, meal, None), None);
    assert_eq!(home.at(1), (Who::Nobody, None));
    assert_eq!(home.at(2), (Who::Two, None));
    let evening = home.evening(1).expect("still told of");
    assert_eq!((evening.free, evening.again), (Some(day(2)), Some(day(2))));
    // There is all the meat for both.
    let all = home.pantry()["kuřecí prsa"].0.clone();
    assert_eq!(all, [("g".to_owned(), 9000)]);

    home.take_back(1, meal);
    assert_eq!(home.at(1), (Who::Family, Some(meal)));
    assert_eq!(home.at(2), (Who::Two, Some(meal)));
    assert_eq!(home.cooked_on(2), Some(day(1)));
    assert_eq!(home.pantry(), before);
    assert!(home.to_buy(0).is_empty(), "{:?}", home.to_buy(0));
}

#[test]
fn a_dish_for_two_evenings_is_cooked_on_the_second_and_all_goes_back() {
    let (mut home, meal) = bought_for_two();
    home.today = 2;
    home.say(1, meal, None);
    assert_eq!(home.say(1, meal, Some(2)), None);
    assert_eq!(home.at(2), (Who::Two, Some(meal)));
    // It is cooked now, and only for this evening.
    assert_eq!(home.cooked_on(2), None);
    assert!(home.to_buy(0).is_empty(), "{:?}", home.to_buy(0));
    home.take_back(1, meal);
    assert_eq!(home.at(2), (Who::Two, Some(meal)));
    assert_eq!(home.cooked_on(2), Some(day(1)));

    // An evening that somebody planned meanwhile stays so.
    home.say(1, meal, None);
    let soup = home.plan(2, "1 kg brambory");
    home.take_back(1, meal);
    assert_eq!(home.at(1).1, Some(meal));
    assert_eq!(home.at(2).1, Some(soup));
}

#[test]
fn a_second_evening_that_is_over_falls_as_well() {
    let (mut home, meal) = bought_for_two();
    home.today = 3;
    assert_eq!(home.say(1, meal, None), None);
    assert_eq!(home.at(2).1, None);
    assert!(home.evening(2).is_none());
    home.take_back(1, meal);
    assert_eq!(home.cooked_on(2), Some(day(1)));
}

#[test]
fn a_second_evening_that_nobody_ate_is_cooked_still() {
    let (mut home, meal) = bought_for_two();
    home.today = 3;
    assert!(home.is_asked_how_it_was());
    let evening = home.evening(2).expect("a dinner");
    assert_eq!((evening.is_cooked, evening.again), (true, None));
    assert_eq!(evening.free, Some(day(3)));
    let before = home.pantry();
    assert_eq!(home.say(2, meal, None), None);
    let week = crate::planner::week(&home.store, day(0)).expect("a week");
    let told: Vec<_> = week
        .iter()
        .map(|day| (day.is_uncooked, day.cooked_on))
        .collect();
    assert_eq!(told[2], (true, Some(day(1))));
    // Nothing raw comes back, and nobody is asked about it.
    assert_eq!(home.pantry(), before);
    assert!(home.asked().is_empty());
    assert_eq!(home.at(1).1, Some(meal));

    assert_eq!(home.say(2, meal, Some(3)), None);
    assert_eq!(home.cooked_on(3), Some(day(1)));
    assert!(home.to_buy(0).is_empty(), "{:?}", home.to_buy(0));
    twice::mend(&home.store, day(3)).expect("sound");
    assert_eq!(home.at(3).1, Some(meal));
    home.take_back(2, meal);
    assert_eq!(home.cooked_on(2), Some(day(1)));
    assert_eq!(home.at(3).1, None);
    assert_eq!(home.pantry(), before);

    // It is good for three days after it was cooked, no longer.
    home.today = 5;
    assert_eq!(home.evening(2).expect("a dinner").free, None);
    assert!(home.say(2, meal, Some(5)).is_some());
}

#[test]
fn what_was_not_cooked_at_all_was_not_left_for_later_either() {
    let (mut home, meal) = bought_for_two();
    home.today = 3;
    home.say(2, meal, None);
    home.say(1, meal, None);
    let change = json!({ "kind": "cooked", "date": day(2), "meal_id": meal });
    assert!(home.send(change).is_some());
    assert_eq!(home.at(2).1, None);
}
