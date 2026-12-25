//! "Dáme si to dnes": the dinner of yesterday comes tonight, over whatever is planned.

use super::*;
use crate::changing::{change, put_back};
use crate::moving::Shown;
use crate::planner::{DayChange, change_day};
use crate::twice::{Rest, eat_rest};

impl Home {
    /// One tap, from what the phone shows.
    fn have_tonight(&mut self, offset: i32, meal: i64) -> Option<String> {
        let evening = self.evening(offset).expect("a dinner");
        let over = evening.tonight.expect("it could be had").revision;
        self.have_over(offset, meal, over)
    }

    fn have_over(&mut self, offset: i32, meal: i64, over: i64) -> Option<String> {
        self.send(json!({
            "kind": "uncooked", "date": day(offset), "meal_id": meal,
            "to": day(self.today), "over": over,
        }))
    }

    fn rest(&self, offset: i32, meal: i64) -> Rest {
        let plan = self.store.plan().expect("a plan");
        Rest {
            cooked: day(offset),
            meal_id: meal,
            on: Shown {
                date: day(self.today),
                revision: revision(find(&plan, day(self.today))),
            },
        }
    }

    fn eat(&self, rest: &Rest) -> Result<changing::Done, AppError> {
        let today = day(self.today);
        change(&self.store, today, |store| eat_rest(store, rest, today)).map(|((), done)| done)
    }

    /// The dinners of the week, from Monday.
    fn week(&self) -> [Option<i64>; 7] {
        [0, 1, 2, 3, 4, 5, 6].map(|offset| self.at(offset).1)
    }

    fn state(&self) -> (AtHome, Vec<Basket>, Vec<String>) {
        (self.pantry(), self.baskets(), seen(self))
    }
}

const SOUP: &str = "1 kg brambory\n300 g hovězí maso";
const PASTA: &str = "500 g těstoviny";

#[test]
fn the_dinner_of_tonight_makes_way_and_all_goes_back() {
    for is_put_away in [true, false] {
        let mut home = Home::new();
        let chicken = home.plan(1, CHICKEN);
        let soup = home.plan(2, SOUP);
        let pasta = home.plan(3, PASTA);
        home.shop(0);
        if is_put_away {
            home.put_away(0);
        }
        home.today = 2;
        home.settle();
        let (week, before) = (home.week(), home.state());

        assert_eq!(home.have_tonight(1, chicken), None);
        // To the next free evening, as after a hurry.
        let moved = [
            None,
            None,
            Some(chicken),
            Some(pasta),
            Some(soup),
            None,
            None,
        ];
        assert_eq!(home.week(), moved);
        assert!(home.to_buy(0).is_empty(), "{:?}", home.to_buy(0));
        let evening = home.evening(1).expect("still told of");
        assert_eq!(evening.later, Some(day(2)));
        assert_eq!(evening.tonight, None);
        let told: Vec<_> = evening.moved.iter().map(|it| (it.meal_id, it.to)).collect();
        assert_eq!(told, [(soup, Some(day(4)))]);
        assert!(home.asked().is_empty());

        home.take_back(1, chicken);
        assert_eq!(home.week(), week);
        assert_eq!(home.state(), before);
    }
}

#[test]
fn both_phones_and_a_late_one_say_it_once() {
    let mut home = Home::new();
    let chicken = home.plan(1, CHICKEN);
    let soup = home.plan(2, SOUP);
    home.shop(0);
    home.today = 2;
    let evening = home.evening(1).expect("a dinner");
    let over = evening.tonight.expect("it could be had").revision;
    assert_eq!(home.have_over(1, chicken, over), None);
    let week = home.week();
    assert_eq!(home.have_over(1, chicken, over), None);
    assert_eq!(home.week(), week);
    assert_eq!((week[2], week[3]), (Some(chicken), Some(soup)));
}

#[test]
fn what_somebody_planned_for_tonight_since_does_not_go_away() {
    let mut home = Home::new();
    let chicken = home.plan(1, CHICKEN);
    home.today = 2;
    let evening = home.evening(1).expect("a dinner");
    let over = evening.tonight.expect("it could be had").revision;
    // The phone was without a connection.
    let soup = home.plan(2, SOUP);
    let refused = home.have_over(1, chicken, over).expect("refused");
    assert!(refused.contains("mezitím naplánovaný jinak"), "{refused}");
    assert_eq!(home.at(2).1, Some(soup));
    // A page from before version 0.9 wants only a free evening.
    let refused = home.say(1, chicken, Some(2)).expect("refused");
    assert!(refused.contains("mezitím naplánovaný jinak"), "{refused}");
    assert_eq!(home.at(2).1, Some(soup));
}

#[test]
fn an_evening_without_cooking_and_a_full_week_are_no_obstacle() {
    let mut home = Home::new();
    let chicken = home.plan(1, CHICKEN);
    home.set(2, Who::Nobody, None);
    home.today = 2;
    assert_eq!(home.evening(1).expect("a dinner").free, Some(day(3)));
    assert_eq!(home.have_tonight(1, chicken), None);
    assert_eq!(home.at(2), (Who::Family, Some(chicken)));
    home.take_back(1, chicken);
    assert_eq!(home.at(2), (Who::Nobody, None));
    assert_eq!(home.at(1).1, Some(chicken));

    let soup = home.plan(2, SOUP);
    for offset in 3..7 {
        home.plan(offset, PASTA);
    }
    let week = home.week();
    assert_eq!(home.have_tonight(1, chicken), None);
    let moved = home.evening(1).expect("still told of").moved;
    let told: Vec<_> = moved.iter().map(|it| (it.meal_id, it.to)).collect();
    assert_eq!(told, [(soup, None)]);
    home.take_back(1, chicken);
    assert_eq!(home.week(), week);
}

#[test]
fn what_made_way_and_was_moved_on_since_stays_there() {
    let mut home = Home::new();
    let chicken = home.plan(1, CHICKEN);
    let soup = home.plan(2, SOUP);
    home.today = 2;
    assert_eq!(home.have_tonight(1, chicken), None);
    assert_eq!(home.at(3).1, Some(soup));
    home.set(3, Who::Family, None);
    home.set(5, Who::Family, Some(soup));
    // Nor is it told where it went first.
    let evening = home.evening(1).expect("still told of");
    assert_eq!((evening.later, evening.moved.len()), (Some(day(2)), 0));
    home.take_back(1, chicken);
    assert_eq!(home.at(1).1, Some(chicken));
    assert_eq!((home.at(2).1, home.at(5).1), (None, Some(soup)));

    // One that is not theirs any more does not stop the way back.
    let mut home = Home::new();
    let chicken = home.plan(1, CHICKEN);
    let soup = home.plan(2, SOUP);
    home.today = 2;
    assert_eq!(home.have_tonight(1, chicken), None);
    home.store.remove_meal(soup, day(2)).expect("removed");
    home.take_back(1, chicken);
    assert_eq!((home.at(1).1, home.at(2).1), (Some(chicken), None));
}

#[test]
fn a_change_of_the_other_phone_that_was_taken_back_is_none() {
    for is_planned in [true, false] {
        let mut home = Home::new();
        let chicken = home.plan(1, CHICKEN);
        let pasta = home.plan(5, PASTA);
        if is_planned {
            home.plan(2, SOUP);
        }
        home.today = 2;
        let week = home.week();
        assert_eq!(home.have_tonight(1, chicken), None);
        let today = day(2);
        let replace = |store: &Store| {
            let other = DayChange {
                who: Who::Family,
                meal_id: Some(pasta),
                revision: revision(find(&store.plan()?, today)),
                portions: None,
            };
            change_day(store, today, &other, today)
        };
        let (_, done) = change(&home.store, today, replace).expect("replaced");
        assert_eq!(home.at(2).1, Some(pasta));
        put_back(&home.store, &done.undo, today).expect("taken back");
        assert_eq!(home.at(2).1, Some(chicken));
        home.take_back(1, chicken);
        assert_eq!(home.week(), week);
    }
}

#[test]
fn it_is_offered_only_where_it_suits() {
    let mut home = Home::new();
    let hot = home.plan_for(1, Who::Two, "chilli", |meal| meal.kids_eat = false);
    home.plan(2, SOUP);
    home.today = 2;
    // The children eat tonight.
    assert_eq!(home.evening(1).expect("a dinner").tonight, None);
    home.set(2, Who::Two, None);
    assert!(home.evening(1).expect("a dinner").tonight.is_some());
    // It is planned again already.
    home.set(4, Who::Two, Some(hot));
    assert_eq!(home.evening(1).expect("a dinner").tonight, None);
}

#[test]
fn of_a_dish_for_two_evenings_tonight_becomes_the_first() {
    let mut home = Home::new();
    let chicken = home.plan(1, CHICKEN);
    home.again(2, 1, chicken);
    home.shop(0);
    home.today = 2;
    let evening = home.evening(1).expect("a dinner");
    // There is no rest of what is had tonight anyway.
    assert!(!evening.tonight.as_ref().expect("it could be").has_rest);
    assert_eq!(home.have_tonight(1, chicken), None);
    assert_eq!(home.at(2).1, Some(chicken));
    assert_eq!(home.cooked_on(2), None);
    home.take_back(1, chicken);
    assert_eq!(home.cooked_on(2), Some(day(1)));
}

#[test]
fn a_rest_is_eaten_tonight_and_nothing_is_bought_or_taken_for_it() {
    let mut home = Home::new();
    let chicken = home.plan(1, CHICKEN);
    let soup = home.plan(2, SOUP);
    home.shop(0);
    home.put_away(0);
    home.today = 2;
    home.settle();
    let (week, before) = (home.week(), home.state());
    let evening = home.evening(1).expect("a dinner");
    assert!(evening.tonight.expect("it could be had").has_rest);

    let rest = home.rest(1, chicken);
    let done = home.eat(&rest).expect("eaten");
    assert_eq!(
        home.week()[..4],
        [None, Some(chicken), Some(chicken), Some(soup)]
    );
    assert_eq!(home.cooked_on(2), Some(day(1)));
    assert!(home.to_buy(0).is_empty(), "{:?}", home.to_buy(0));
    assert_eq!(home.pantry()["brambory"].0, before.0["brambory"].0);
    assert_eq!(
        home.pantry().contains_key("rýže"),
        before.0.contains_key("rýže")
    );
    let told: Vec<_> = done.moved.iter().map(|it| (it.meal_id, it.to)).collect();
    assert_eq!(told, [(soup, Some(day(3)))]);
    // The other phone had the same idea.
    assert!(home.eat(&rest).is_err());

    change(&home.store, day(2), |store| {
        put_back(store, &done.undo, day(2))
    })
    .expect("back");
    assert_eq!(home.week(), week);
    assert_eq!(home.state(), before);
    assert_eq!(home.cooked_on(2), None);
}

#[test]
fn a_rest_waits_three_days_and_only_once() {
    let mut home = Home::new();
    let chicken = home.plan(0, CHICKEN);
    home.today = 3;
    home.eat(&home.rest(0, chicken))
        .expect("the last day for it");
    // It has its second evening, and that one leaves no other.
    home.today = 4;
    let has_rest = |home: &Home, offset| {
        let tonight = home.evening(offset).expect("a dinner").tonight;
        tonight.is_some_and(|tonight| tonight.has_rest)
    };
    assert!(!has_rest(&home, 0) && !has_rest(&home, 3));
    assert!(home.eat(&home.rest(3, chicken)).is_err());

    let mut home = Home::new();
    let chicken = home.plan(0, CHICKEN);
    home.today = 4;
    assert!(!has_rest(&home, 0));
    assert!(home.eat(&home.rest(0, chicken)).is_err());
}

#[test]
fn guests_of_tonight_stay_whatever_they_have() {
    for is_rest in [false, true] {
        let mut home = Home::new();
        let chicken = home.plan(1, CHICKEN);
        let soup = home.plan(2, SOUP);
        home.today = 2;
        let guests = |home: &Home, offset| {
            let plan = home.store.plan().expect("a plan");
            find(&plan, day(offset)).and_then(|day| day.portions)
        };
        let plan = home.store.plan().expect("a plan");
        let tonight = find(&plan, day(2)).expect("tonight");
        home.store
            .set_day(&PlanDay {
                portions: Some(6),
                ..*tonight
            })
            .expect("guests");
        let moved = if is_rest {
            home.eat(&home.rest(1, chicken)).expect("eaten").moved
        } else {
            assert_eq!(home.have_tonight(1, chicken), None);
            home.evening(1).expect("still told of").moved
        };
        assert_eq!((home.at(2).1, guests(&home, 2)), (Some(chicken), Some(6)));
        // They came along with the other dinner to an evening nobody has touched, and that
        // is said.
        assert_eq!((home.at(3).1, guests(&home, 3)), (Some(soup), Some(6)));
        let people = moved.first().and_then(|moved| moved.people);
        assert_eq!(people.and_then(|people| people.portions), Some(6));
        if !is_rest {
            home.take_back(1, chicken);
            assert_eq!((home.at(2).1, guests(&home, 2)), (Some(soup), Some(6)));
        }
    }
}

#[test]
fn a_late_rest_moves_nothing_that_was_planned_since() {
    let mut home = Home::new();
    let chicken = home.plan(1, CHICKEN);
    home.plan(2, SOUP);
    home.today = 2;
    let rest = home.rest(1, chicken);
    home.plan(2, PASTA);
    let week = home.week();
    let refused = home.eat(&rest).expect_err("refused");
    assert!(matches!(refused, AppError::Conflict(_)), "{refused:?}");
    assert_eq!(home.week(), week);
}

#[test]
fn a_rest_was_cooked_for_those_who_ate_then() {
    let eaten = |is_rest: bool| {
        let mut home = Home::new();
        let chicken = home.plan(1, CHICKEN);
        home.plan(2, SOUP);
        home.plan(4, "1 kg rýže");
        home.shop(0);
        home.put_away(0);
        // Nothing has asked yet what was eaten yesterday.
        home.today = 2;
        if is_rest {
            home.eat(&home.rest(1, chicken)).expect("eaten");
        }
        home.settle();
        home.pantry()["rýže"].0.clone()
    };
    assert_eq!(eaten(true), eaten(false));
}

#[test]
fn a_dish_that_was_removed_does_not_come_back_from_a_full_week() {
    let mut home = Home::new();
    let chicken = home.plan(1, CHICKEN);
    let soup = home.plan(2, SOUP);
    for offset in 3..7 {
        home.plan(offset, PASTA);
    }
    home.today = 2;
    // There was no free evening for the soup.
    assert_eq!(home.have_tonight(1, chicken), None);
    home.store.remove_meal(soup, day(2)).expect("removed");
    home.take_back(1, chicken);
    assert_eq!((home.at(1).1, home.at(2).1), (Some(chicken), None));
}
