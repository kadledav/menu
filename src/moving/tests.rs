use std::collections::HashSet;

use jiff::ToSpan;

use super::*;
use crate::changes;
use crate::dates::monday_of;
use crate::offers::Offers;
use crate::shopping::{list, stock_bought};
use crate::store::MealData;

/// A household in the week from Monday 21 December 2026. It is Wednesday.
struct Home {
    store: Store,
    today: Date,
}

impl Home {
    fn new() -> Self {
        Self {
            store: Store::in_memory().expect("in-memory database"),
            today: "2026-12-23".parse().expect("a date"),
        }
    }

    fn day(&self, offset: i32) -> Date {
        self.today + offset.days()
    }

    fn meal(&self, name: &str) -> i64 {
        let meal = MealData {
            name: name.to_owned(),
            servings: 2,
            minutes: None,
            kids_eat: true,
            ingredients: format!("100 g {name}"),
            steps: String::new(),
        };
        self.store.add_meal(&meal).expect("added")
    }

    fn plan(&self, offset: i32, who: Who, meal_id: Option<i64>, portions: Option<u32>) {
        let day = PlanDay {
            date: self.day(offset),
            who,
            meal_id,
            revision: self.shown(offset).revision,
            portions,
            twice: Twice::No,
        };
        self.store.set_day(&day).expect("planned");
    }

    fn shown(&self, offset: i32) -> Shown {
        let plan = self.store.plan().expect("a plan");
        let date = self.day(offset);
        Shown {
            date,
            revision: revision(find(&plan, date)),
        }
    }

    fn wish(&self, from: i32, to: i32) -> Move {
        Move {
            from: self.shown(from),
            to: self.shown(to),
            nobody_cooks: false,
        }
    }

    fn send(&self, wish: &Move) -> Result<(), AppError> {
        self.store
            .atomically(|store| move_dinner(store, wish, self.today))
    }

    /// Who eats, what and for how many.
    fn at(&self, offset: i32) -> (Who, Option<i64>, Option<u32>) {
        let plan = self.store.plan().expect("a plan");
        let day = find(&plan, self.day(offset)).expect("a day");
        (day.who, day.meal_id, day.portions)
    }

    /// Names on the list of the week with that day: to buy, and ticked.
    fn listed(&self, offset: i32) -> (Vec<String>, Vec<String>) {
        let monday = monday_of(self.day(offset));
        let items = list(&self.store, monday, self.today).expect("a list").items;
        let (bought, waiting): (Vec<_>, Vec<_>) = items
            .into_iter()
            .filter(|item| !item.at_home)
            .partition(|item| item.bought);
        let names = |items: Vec<shopping::Item>| items.into_iter().map(|item| item.name).collect();
        (names(waiting), names(bought))
    }

    fn tick(&self, id: &str, offset: i32, name: &str, had: bool) {
        let monday = monday_of(self.day(offset));
        let items = list(&self.store, monday, self.today).expect("a list").items;
        let item = items.iter().find(|item| item.name == name && !item.bought);
        let mut change = serde_json::json!(item.expect("listed"));
        change["id"] = id.into();
        change["kind"] = "tick".into();
        change["week"] = serde_json::json!(monday);
        change["had"] = had.into();
        let refused = changes::make(&self.store, vec![change], self.today).expect("made");
        assert!(refused.is_empty(), "{refused:?}");
    }
}

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

#[test]
fn a_dinner_goes_to_a_free_day_or_changes_places() {
    let home = Home::new();
    let (rice, soup) = (home.meal("rýže"), home.meal("dýně"));
    home.plan(0, Who::Family, Some(rice), Some(7));
    home.plan(2, Who::Two, Some(soup), None);
    // Each evening keeps its people.
    home.send(&home.wish(0, 2)).expect("moved");
    assert_eq!(home.at(0), (Who::Family, Some(soup), Some(7)));
    assert_eq!(home.at(2), (Who::Two, Some(rice), None));
    home.send(&home.wish(2, 0)).expect("moved back");
    assert_eq!(home.at(0), (Who::Family, Some(rice), Some(7)));

    // Nothing is known of tomorrow: the guests come with the dinner.
    home.send(&home.wish(0, 1)).expect("moved");
    assert_eq!(home.at(0), (Who::Family, None, None));
    assert_eq!(home.at(1), (Who::Family, Some(rice), Some(7)));

    // Nobody cooks tomorrow either. On the day after nobody was going to.
    home.plan(3, Who::Nobody, None, None);
    let mut wish = home.wish(1, 3);
    wish.nobody_cooks = true;
    home.send(&wish).expect("moved");
    assert_eq!(home.at(1), (Who::Nobody, None, None));
    assert_eq!(home.at(3), (Who::Family, Some(rice), Some(7)));

    // That would lose a dinner.
    let mut wish = home.wish(3, 2);
    wish.nobody_cooks = true;
    assert!(matches!(home.send(&wish), Err(AppError::Invalid(_))));
    assert!(matches!(
        home.send(&home.wish(2, 2)),
        Err(AppError::Invalid(_))
    ));
    assert_eq!(home.at(2), (Who::Two, Some(soup), None));
}

#[test]
fn what_the_other_phone_changed_is_not_moved() {
    let home = Home::new();
    let (rice, soup) = (home.meal("rýže"), home.meal("dýně"));
    home.plan(0, Who::Two, Some(rice), None);
    let shown = home.wish(0, 1);
    let conflicts = |wish: &Move| matches!(home.send(wish), Err(AppError::Conflict(_)));
    // Somebody planned the day it was to go to.
    home.plan(1, Who::Two, Some(soup), None);
    assert!(conflicts(&shown));
    // Two phones move the same dinner, each elsewhere: it is moved once.
    let (first, second) = (home.wish(0, 2), home.wish(0, 3));
    home.send(&first).expect("moved");
    assert!(conflicts(&second));
    assert!(conflicts(&first));
    // There is nothing to move.
    assert!(conflicts(&home.wish(0, 3)));
    // Nor is there a way into the past or out of it.
    assert!(conflicts(&home.wish(1, -1)));
    assert!(conflicts(&home.wish(-1, 1)));
    let plan = home.store.plan().expect("a plan");
    let dinners = plan.iter().filter_map(|day| day.meal_id);
    assert_eq!(dinners.collect::<Vec<_>>(), [soup, rice]);
}

#[test]
fn the_shopping_follows_the_dinner() {
    // Within the week, and to the next one, where the ticks of this one do not
    // count; ticked, had at home, and put away already.
    for to in [2, 6] {
        for how in ["bought", "had", "put away"] {
            let home = Home::new();
            let (rice, soup) = (home.meal("rýže"), home.meal("dýně"));
            home.plan(0, Who::Two, Some(rice), None);
            home.plan(1, Who::Two, Some(soup), None);
            home.tick("a", 0, "rýže", how == "had");
            if how == "put away" {
                let monday = monday_of(home.today);
                let keys = HashSet::from(["ryz".to_owned()]);
                stock_bought(&home.store, monday, home.today, &keys).expect("moved");
            }
            home.send(&home.wish(0, to)).expect("moved");
            let case = format!("{how}, {to}");
            assert_eq!(home.listed(0).0, names(&["dýně"]), "{case}");
            assert!(!home.listed(to).0.contains(&"rýže".to_owned()), "{case}");
            // Back again.
            home.send(&home.wish(to, 0)).expect("moved back");
            assert_eq!(home.listed(0).0, names(&["dýně"]), "{case}");
            // Another dinner of it has to be bought for.
            home.plan(3, Who::Two, Some(rice), None);
            assert_eq!(home.listed(0).0, names(&["dýně", "rýže"]), "{case}");
        }
    }
    // What is not bought is asked for in the week it is needed in.
    let home = Home::new();
    let rice = home.meal("rýže");
    home.plan(0, Who::Two, Some(rice), None);
    home.send(&home.wish(0, 6)).expect("moved");
    assert_eq!(home.listed(0), (vec![], vec![]));
    assert_eq!(home.listed(6), (names(&["rýže"]), vec![]));
}

#[test]
fn a_moved_dinner_rests_from_the_day_it_is_eaten() {
    let home = Home::new();
    let rice = home.meal("rýže");
    home.plan(0, Who::Two, Some(rice), None);
    home.send(&home.wish(0, 4)).expect("moved");
    let plan = home.store.plan().expect("a plan");
    let offers = Offers::new(&home.store, plan, home.today, false).expect("offers");
    let days = |offset| {
        offers
            .suggestion(rice, home.day(offset), Who::Two)
            .expect("known")
            .days_since
    };
    assert_eq!((days(2), days(14)), (None, Some(10)));
}
