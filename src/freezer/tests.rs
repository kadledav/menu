use jiff::civil::Date;
use serde_json::{Value, json};

use super::*;
use crate::changes;
use crate::leftover;
use crate::planner::{find, revision};
use crate::shopping::{list, note_eaten};
use crate::store::{MealData, Settings, Twice, Who};

/// A household of four adults, in the week from Monday 21 December 2026.
struct Home {
    store: Store,
    today: i32,
    sent: u32,
}

fn day(offset: i32) -> Date {
    let monday: Date = "2026-12-21".parse().expect("a date");
    monday + offset.days()
}

const CHICKEN: &str = "600 g kuřecí prsa\n400 g rýže";
const LENTILS: &str = "300 g čočka";

impl Home {
    fn new() -> Self {
        let store = Store::in_memory().expect("in-memory database");
        let settings = Settings {
            adults: 4,
            children: 0,
            child_eats_whole: true,
        };
        store.set_settings(&settings).expect("set");
        Self {
            store,
            today: 0,
            sent: 0,
        }
    }

    /// Plans a dinner of this, or none, and tells its meal.
    fn plan(&self, offset: i32, ingredients: Option<&str>) -> Option<i64> {
        let meal_id = ingredients.map(|ingredients| {
            let name = ingredients.replace('\n', ", ");
            let known = self.store.meals().expect("meals");
            let known = known.iter().find(|meal| meal.data.name == name);
            known.map(|meal| meal.id).unwrap_or_else(|| {
                let meal = MealData {
                    name,
                    servings: 4,
                    minutes: Some(30),
                    kids_eat: true,
                    ingredients: ingredients.to_owned(),
                    steps: String::new(),
                };
                self.store.add_meal(&meal).expect("added")
            })
        });
        let plan = self.store.plan().expect("a plan");
        let change = PlanDay {
            date: day(offset),
            who: Who::Two,
            meal_id,
            revision: revision(find(&plan, day(offset))),
            portions: Some(4),
            twice: Twice::No,
        };
        self.store.set_day(&change).expect("planned");
        leftover::note(&self.store, day(self.today)).expect("noted");
        meal_id
    }

    fn send(&mut self, mut change: Value) {
        self.sent += 1;
        change["id"] = json!(format!("change {}", self.sent));
        let refused = changes::make(&self.store, vec![change], day(self.today)).expect("made");
        assert!(refused.is_empty(), "{refused:?}");
    }

    /// Buys all of the week and puts it away; the meat goes to the freezer.
    fn shop(&mut self, is_frozen: bool) {
        let bought = list(&self.store, day(0), day(self.today)).expect("a list");
        for item in bought.items {
            self.send(json!({
                "kind": "tick", "week": day(0), "key": item.key, "name": item.name,
                "need": item.need, "days": item.days, "already": item.already,
                "since": day(self.today), "stamp": self.store.last_change().expect("a number"),
            }));
        }
        if is_frozen {
            self.freeze();
        }
    }

    fn freeze(&mut self) {
        let stamp = self.store.last_change().expect("a number");
        let key = crate::food::key_of("kuřecí prsa");
        self.send(json!({ "kind": "left", "key": key, "answer": "frozen", "stamp": stamp }));
    }

    fn line(&self) -> Option<Freezer> {
        let plan = self.store.plan().expect("a plan");
        to_take_out(&self.store, &plan, day(self.today)).expect("an answer")
    }

    fn names(&self) -> Vec<String> {
        let foods = self.line().map(|line| line.foods).unwrap_or_default();
        foods.into_iter().map(|food| food.name).collect()
    }

    /// Answers a line, as a phone that shows it.
    fn say(&mut self, line: &Freezer, is_out: bool) {
        let keys: Vec<&str> = line.foods.iter().map(|food| food.key.as_str()).collect();
        self.send(json!({
            "kind": "freezer", "date": line.date, "meal_id": line.meal_id, "keys": keys,
            "out": is_out,
        }));
    }

    fn to_buy(&self) -> Vec<String> {
        let week = day(self.today - self.today % 7);
        let items = list(&self.store, week, day(self.today)).expect("a list");
        let items = items.items.into_iter();
        let to_buy = items.filter(|item| !item.bought && !item.at_home && !item.had);
        to_buy.map(|item| item.name).collect()
    }

    fn asked(&self) -> Vec<String> {
        let foods = leftover::to_ask(&self.store, day(self.today)).expect("foods");
        foods.into_iter().flatten().map(|food| food.name).collect()
    }
}

#[test]
fn only_frozen_meat_for_tomorrow_is_to_be_taken_out() {
    let mut home = Home::new();
    home.plan(2, Some(CHICKEN));
    home.shop(true);
    assert!(home.line().is_none(), "the day after tomorrow");
    home.today = 1;
    assert_eq!(home.names(), ["kuřecí prsa"]);
    home.today = 2;
    assert!(home.line().is_none(), "too late");

    let mut home = Home::new();
    home.plan(1, Some(CHICKEN));
    assert!(home.line().is_none(), "nothing is at home");
    home.shop(false);
    assert!(home.line().is_none(), "it is fresh");
    home.freeze();
    assert_eq!(home.names(), ["kuřecí prsa"]);
}

#[test]
fn what_is_bought_frozen_is_known_by_its_name() {
    let mut home = Home::new();
    home.plan(1, Some("600 g mražené filé z tresky\n300 g mražený hrášek"));
    assert!(home.line().is_none());
    // In the basket and in the kitchen.
    home.shop(false);
    assert_eq!(home.names().len(), 1);
    crate::shopping::bring_home(
        &home.store,
        &home
            .line()
            .expect("a line")
            .foods
            .into_iter()
            .map(|food| food.key)
            .collect(),
        day(0),
    )
    .expect("put away");
    assert_eq!(home.names().len(), 1);

    // These go to the oven as they are.
    let mut home = Home::new();
    home.plan(1, Some("450 g mražené rybí prsty"));
    home.shop(false);
    assert!(home.line().is_none());
}

#[test]
fn two_phones_take_it_out_once() {
    let mut home = Home::new();
    home.plan(1, Some(CHICKEN));
    home.shop(true);
    let line = home.line().expect("a line");
    home.say(&line, true);
    assert!(home.line().is_none());
    home.say(&line, true);
    assert!(home.line().is_none());
    assert!(home.to_buy().is_empty());
    // Taken back by either.
    home.say(&line, false);
    assert_eq!(home.names(), ["kuřecí prsa"]);
    home.say(&line, false);
    assert_eq!(home.names(), ["kuřecí prsa"]);
}

#[test]
fn the_line_follows_the_dinner() {
    let mut home = Home::new();
    home.plan(1, Some(CHICKEN));
    home.shop(true);
    home.plan(1, Some(LENTILS));
    assert!(home.line().is_none());
    home.plan(1, Some("500 g kuřecí prsa"));
    assert_eq!(home.names(), ["kuřecí prsa"]);
    home.plan(1, None);
    assert!(home.line().is_none());
    // Put off by a day, it waits in the freezer for that.
    home.plan(2, Some(CHICKEN));
    assert!(home.line().is_none());
    home.today = 1;
    assert_eq!(home.names(), ["kuřecí prsa"]);
}

#[test]
fn what_is_out_in_vain_is_not_frozen() {
    let mut home = Home::new();
    home.plan(1, Some(CHICKEN));
    home.shop(true);
    let line = home.line().expect("a line");
    home.say(&line, true);
    assert!(home.asked().is_empty());
    // Somebody has to say what becomes of it, and it does only for a few days.
    home.plan(1, Some(LENTILS));
    assert_eq!(home.asked(), ["kuřecí prsa"]);
    home.plan(3, Some(CHICKEN));
    assert!(!home.to_buy().contains(&"kuřecí prsa".to_owned()));
    home.today = 2;
    assert!(home.line().is_none(), "it is out already");
    home.plan(3, None);
    home.plan(5, Some(CHICKEN));
    home.today = 3;
    assert!(home.to_buy().contains(&"kuřecí prsa".to_owned()));

    // The way back of the plan brings all of it back.
    home.today = 0;
    home.plan(5, None);
    home.plan(1, Some(CHICKEN));
    assert!(home.asked().is_empty() && home.line().is_none());
    home.plan(1, None);
    home.say(&line, false);
    home.today = 5;
    home.plan(6, Some(CHICKEN));
    assert_eq!(home.names(), ["kuřecí prsa"]);
}

#[test]
fn it_can_go_back_to_the_freezer() {
    let mut home = Home::new();
    home.plan(1, Some(CHICKEN));
    home.shop(true);
    let line = home.line().expect("a line");
    home.say(&line, true);
    home.plan(1, None);
    home.freeze();
    assert!(home.asked().is_empty());
    home.today = 6;
    home.plan(6, Some(CHICKEN));
    assert!(home.to_buy().is_empty());
}

#[test]
fn it_is_not_frozen_again_once_nobody_knows() {
    let mut home = Home::new();
    home.plan(1, Some(CHICKEN));
    home.shop(true);
    let line = home.line().expect("a line");
    // The phone tells it only after the dinner was called off.
    home.plan(1, None);
    home.say(&line, true);
    assert_eq!(home.asked(), ["kuřecí prsa"]);
    home.today = 21;
    note_eaten(&home.store, day(21)).expect("noted");
    assert!(home.store.taken_out().expect("foods").is_empty());
    home.plan(22, Some(CHICKEN));
    assert!(home.to_buy().contains(&"kuřecí prsa".to_owned()));
}

#[test]
fn a_dinner_that_was_not_cooked_leaves_it_thawed() {
    let mut home = Home::new();
    let meal = home.plan(1, Some(CHICKEN));
    home.shop(true);
    let line = home.line().expect("a line");
    home.say(&line, true);
    home.today = 2;
    note_eaten(&home.store, day(2)).expect("noted");
    home.send(json!({ "kind": "uncooked", "date": day(1), "meal_id": meal }));
    assert_eq!(home.asked(), ["kuřecí prsa"]);
    home.plan(3, Some(CHICKEN));
    assert!(home.to_buy().is_empty() && home.line().is_none());
    home.plan(3, None);
    home.plan(6, Some(CHICKEN));
    assert_eq!(home.to_buy(), ["kuřecí prsa"]);
}

#[test]
fn a_dish_for_two_evenings_is_taken_out_once() {
    let mut home = Home::new();
    let meal = home.plan(1, Some(CHICKEN));
    let again = |offset: i32, cooked: i32| {
        let plan = home.store.plan().expect("a plan");
        let second = PlanDay {
            date: day(offset),
            who: Who::Two,
            meal_id: meal,
            revision: revision(find(&plan, day(offset))),
            portions: None,
            twice: Twice::Again(day(cooked)),
        };
        home.store.set_day(&second).expect("planned");
    };
    again(2, 1);
    home.shop(true);
    assert_eq!(home.names(), ["kuřecí prsa"]);
    // For the second evening nobody thaws anything.
    home.today = 1;
    assert!(home.names().is_empty());
}

#[test]
fn nothing_is_taken_out_for_a_day_that_is_far() {
    let mut home = Home::new();
    let meal = home.plan(1, Some(CHICKEN));
    home.shop(true);
    home.today = 20;
    note_eaten(&home.store, day(20)).expect("noted");
    let say = |date: Date, is_out: bool| {
        let key = crate::food::key_of("kuřecí prsa");
        let change = json!({
            "id": format!("{date} {is_out}"), "kind": "freezer", "date": date, "meal_id": meal,
            "keys": [key], "out": is_out,
        });
        let refused = changes::make(&home.store, vec![change], day(20)).expect("made");
        (refused.len(), home.store.taken_out().expect("foods").len())
    };
    for date in [day(22), day(5), "9999-12-31".parse().expect("a date")] {
        assert_eq!(say(date, true), (1, 0), "{date}");
        assert_eq!(say(date, false), (1, 0), "{date}");
    }
    // The next evening, and a phone that tells it late.
    assert_eq!(say(day(21), true), (0, 1));
    assert_eq!(say(day(6), true), (0, 2));
}
