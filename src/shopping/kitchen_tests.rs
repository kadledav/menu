//! What was bought and what is still to be bought, by the amounts, whatever happens
//! to the dinners meanwhile. Everything goes the way the phones and the pages do it.

use std::collections::HashSet;

use jiff::ToSpan;
use jiff::civil::Date;
use serde_json::{Value, json};

use super::{Item, list, note_eaten, stock_bought};
use crate::changes;
use crate::changing::{self, DayBefore, put_back};
use crate::error::AppError;
use crate::moving::{Move, Shown, move_dinner};
use crate::need::needs_of;
use crate::placing::{Place, place_meal};
use crate::planner::{find, portions_kept, revision};
use crate::recipe::{Kitchen, recipe};
use crate::stock::{self, Stock};
use crate::store::{Editor, MealData, PlanDay, Settings, Store, Twice, Who};
use crate::today;
use crate::twice::{self, cook_twice};

mod facts;
mod household;
mod said;
mod taken_back;
mod two_evenings;
mod years;

/// A family of two adults and two children who eat as much as they do. Days are
/// counted from Monday 21 December 2026, and it is that day unless said otherwise.
struct Home {
    store: Store,
    today: i32,
    sent: u32,
}

impl Home {
    fn new() -> Self {
        let store = Store::in_memory().expect("in-memory database");
        let home = Self {
            store,
            today: 0,
            sent: 0,
        };
        home.settle(2, 2);
        home
    }

    fn settle(&self, adults: u32, children: u32) {
        let settings = Settings {
            adults,
            children,
            child_eats_whole: true,
        };
        note_eaten(&self.store, Self::day(self.today)).expect("noted");
        self.store.set_settings(&settings).expect("set");
    }

    fn day(offset: i32) -> Date {
        let monday: Date = "2026-12-21".parse().expect("a date");
        monday + offset.days()
    }

    /// A recipe for four.
    fn meal(&self, ingredients: &str) -> i64 {
        let name = ingredients.replace('\n', ", ");
        let meals = self.store.meals().expect("meals").into_iter();
        let mut known = meals.filter(|meal| meal.data.name == name);
        let known = known.next();
        known.map_or_else(
            || {
                let meal = MealData {
                    name,
                    servings: 4,
                    minutes: None,
                    kids_eat: true,
                    ingredients: ingredients.to_owned(),
                    steps: String::new(),
                };
                self.store.add_meal(&meal).expect("added")
            },
            |meal| meal.id,
        )
    }

    fn planned(&self, offset: i32) -> Option<PlanDay> {
        find(&self.store.plan().expect("a plan"), Self::day(offset)).copied()
    }

    fn plan(&self, offset: i32, who: Who, ingredients: &str) {
        let before = self.planned(offset);
        let day = PlanDay {
            date: Self::day(offset),
            who,
            meal_id: (!ingredients.is_empty()).then(|| self.meal(ingredients)),
            revision: revision(before.as_ref()),
            portions: portions_kept(before.as_ref(), who),
            twice: Twice::No,
        };
        self.change(|store| store.set_day(&day));
    }

    /// A change of the plan as the server makes it.
    fn change(&self, change: impl FnOnce(&Store) -> Result<(), AppError>) -> Vec<DayBefore> {
        self.try_change(change).expect("changed")
    }

    /// The same, when the server may refuse it.
    fn try_change(
        &self,
        change: impl FnOnce(&Store) -> Result<(), AppError>,
    ) -> Result<Vec<DayBefore>, AppError> {
        let today = Self::day(self.today);
        let done = self
            .store
            .atomically(|store| changing::change(store, today, change))?;
        Ok(done.1.undo)
    }

    /// Cooks the dinner of a day for the next evening, too. What is there now goes to
    /// another day, or it is dropped.
    fn twice(&self, offset: i32, other_to: Option<i32>) -> Vec<DayBefore> {
        let wish = twice::Wish {
            cooked: self.shown(offset),
            again: self.shown(offset + 1),
            other_to: other_to.map(|offset| self.shown(offset)),
        };
        self.change(|store| cook_twice(store, &wish, Self::day(self.today)))
    }

    fn put_back(&self, days: &[DayBefore]) {
        self.change(|store| put_back(store, days, Self::day(self.today)));
    }

    fn cook_for(&self, offset: i32, portions: u32) {
        let day = self.planned(offset).expect("a day");
        let portions = Some(portions);
        self.change(|store| store.set_day(&PlanDay { portions, ..day }));
    }

    /// Changes the recipe of the dinner of a day, on all the days it is planned for.
    fn edit(&self, offset: i32, ingredients: &str) {
        let id = self.planned(offset).and_then(|day| day.meal_id);
        let mut meal = self.store.meal(id.expect("a dinner")).expect("a meal");
        meal.data.ingredients = ingredients.to_owned();
        note_eaten(&self.store, Self::day(self.today)).expect("noted");
        self.store
            .change_meal(meal.id, meal.revision, &meal.data, Editor::Person)
            .expect("changed");
    }

    /// A day as the page shows it.
    fn shown(&self, offset: i32) -> Shown {
        Shown {
            date: Self::day(offset),
            revision: revision(self.planned(offset).as_ref()),
        }
    }

    /// Plans a meal from its recipe. The dinner that is there goes to another day, or
    /// it is dropped.
    fn place(&self, offset: i32, ingredients: &str, other_to: Option<i32>) -> Vec<DayBefore> {
        let wish = Place {
            meal_id: self.meal(ingredients),
            on: self.shown(offset),
            other_to: other_to.map(|offset| self.shown(offset)),
            who: None,
        };
        self.change(|store| place_meal(store, &wish, Self::day(self.today)))
    }

    fn swap(&self, one: i32, other: i32) -> Vec<DayBefore> {
        self.try_swap(one, other).expect("moved")
    }

    /// The same, when one of them may be what was cooked before: that is good only for some days.
    fn try_swap(&self, one: i32, other: i32) -> Result<Vec<DayBefore>, AppError> {
        let wish = Move {
            from: self.shown(one),
            to: self.shown(other),
            nobody_cooks: false,
        };
        self.try_change(|store| move_dinner(store, &wish, Self::day(self.today)))
    }

    fn items(&self, week: i32) -> Vec<Item> {
        list(&self.store, Self::day(7 * week), Self::day(self.today))
            .expect("a list")
            .items
    }

    /// Lines such as "rýže 200 g BUY".
    fn lines(&self, week: i32) -> Vec<String> {
        let line = |item: Item| {
            let state = match (item.at_home, item.had, item.bought) {
                (true, ..) => "HOME",
                (_, true, _) => "HAD",
                (_, _, true) => "BASKET",
                _ => "BUY",
            };
            let words = [Some(item.name), item.quantity, Some(state.to_owned())];
            words.into_iter().flatten().collect::<Vec<_>>().join(" ")
        };
        self.items(week).into_iter().map(line).collect()
    }

    /// What a phone sends when somebody ticks the line, all of it or the part for
    /// tonight.
    fn ticked(&self, week: i32, item: &Item, only_tonight: bool) -> Value {
        let mut change = json!(item);
        change["kind"] = "tick".into();
        change["week"] = json!(Self::day(7 * week));
        change["since"] = json!(Self::day(self.today));
        change["stamp"] = self.store.last_change().expect("a number").into();
        change["had"] = false.into();
        if only_tonight {
            change["need"] = change["tonight"]["need"].take();
            change["days"] = change["tonight"]["days"].take();
        }
        change
    }

    fn send(&mut self, change: Value) -> String {
        let (id, refused) = self.try_to_send(change);
        assert_eq!(refused, None);
        id
    }

    /// Also tells why the change was refused.
    fn try_to_send(&mut self, mut change: Value) -> (String, Option<String>) {
        self.sent += 1;
        let id = format!("change {}", self.sent);
        change["id"] = id.as_str().into();
        let refused =
            changes::make(&self.store, vec![change], Self::day(self.today)).expect("made");
        (
            id,
            refused.into_iter().next().map(|refused| refused.message),
        )
    }

    fn to_buy(&self, week: i32, name: &str) -> Item {
        let mut items = self.items(week).into_iter();
        let item = items.find(|item| item.name == name && !item.at_home && !item.bought);
        item.expect("to buy")
    }

    fn buy(&mut self, week: i32, name: &str) -> String {
        self.send(self.ticked(week, &self.to_buy(week, name), false))
    }

    fn have(&mut self, week: i32, name: &str) -> String {
        let mut change = self.ticked(week, &self.to_buy(week, name), false);
        change["had"] = true.into();
        self.send(change)
    }

    fn untick(&mut self, week: i32, name: &str, marks: &[&str]) {
        let key = crate::food::key_of(name);
        let week = Self::day(7 * week);
        self.send(json!({ "kind": "untick", "week": week, "key": key, "marks": marks }));
    }

    fn put_away(&self, week: i32) {
        let ticked = self.items(week).into_iter();
        let ticked = ticked.filter(|item| item.bought && !item.had);
        let keys: HashSet<String> = ticked.map(|item| item.key).collect();
        let (monday, today) = (Self::day(7 * week), Self::day(self.today));
        stock_bought(&self.store, monday, today, &keys).expect("moved");
    }

    /// The lines of the recipe of a day that it says are at home.
    fn at_home(&self, offset: i32) -> Vec<String> {
        let day = self.planned(offset).expect("a day");
        let meal = self
            .store
            .meal(day.meal_id.expect("a dinner"))
            .expect("a meal");
        let portions = self.store.settings().expect("settings").portions_on(&day);
        let kitchen = Kitchen {
            stock: &Stock::of(&self.store).expect("a stock"),
            date: day.date,
            needs: &needs_of(&self.store, [&day].into_iter()).expect("needs"),
            is_as_planned: true,
        };
        let lines = recipe(meal, Some(portions), Vec::new(), &kitchen).scaled;
        let lines = lines.into_iter().filter(|line| line.at_home);
        lines.map(|line| line.name).collect()
    }
}

/// What the first screen says is missing is what the list has for tonight, and
/// nothing of it is at home by the recipe.
fn assert_agrees(home: &Home, missing: &[&str], case: &str) {
    let day = Home::day(home.today);
    let said = today::missing(&home.store, day).expect("names");
    assert_eq!(said, missing, "{case}");
    let items = home.items(home.today / 7).into_iter();
    let to_buy = items.filter(|item| !item.at_home && !item.bought && item.days.contains(&day));
    let to_buy: Vec<String> = to_buy.map(|item| item.name).collect();
    assert_eq!(to_buy, missing, "{case}");
    let there = home.at_home(home.today);
    let is_there = |name: &&str| there.iter().any(|other| other == name);
    assert!(!missing.iter().any(is_there), "{case}: {there:?}");
}

#[test]
fn what_is_missing_tonight_is_what_the_list_and_the_recipe_say() {
    for is_put_away in [false, true] {
        let case = if is_put_away {
            "at home"
        } else {
            "in the basket"
        };
        let mut home = Home::new();
        home.plan(0, Who::Two, "400 g rýže\n200 g máslo");
        assert_agrees(&home, &["máslo", "rýže"], case);
        home.buy(0, "rýže");
        assert_agrees(&home, &["máslo"], case);
        home.have(0, "máslo");
        assert_agrees(&home, &[], case);
        if is_put_away {
            home.put_away(0);
            assert_eq!(home.at_home(0), ["rýže", "máslo"]);
        }
        // Guests come: the butter they have does for them, the rice does not.
        home.cook_for(0, 6);
        assert_agrees(&home, &["rýže"], case);
        assert_eq!(home.to_buy(0, "rýže").quantity.as_deref(), Some("400 g"));
        home.buy(0, "rýže");
        assert_agrees(&home, &[], case);
        home.cook_for(0, 2);
        assert_agrees(&home, &[], case);
    }
}

#[test]
fn what_is_missing_tonight_follows_every_unit_of_a_recipe() {
    // What was bought, what tonight needs then, and is anything of it missing?
    for (bought, needed, is_missing) in [
        ("100 g máslo", "250 g máslo\n1 lžíce máslo", true),
        ("250 g máslo", "250 g máslo\n1 lžíce máslo", false),
        ("250 g máslo", "1 lžíce máslo", false),
        ("100 g cibule", "100 g cibule\n1 cibule", true),
        ("100 g cibule\n1 cibule", "1 cibule\n100 g cibule", false),
    ] {
        for is_put_away in [false, true] {
            let case = format!("{bought}, then {needed}, {is_put_away}");
            let mut home = Home::new();
            home.plan(0, Who::Family, bought);
            let name = home.items(0)[0].name.clone();
            home.buy(0, &name);
            if is_put_away {
                home.put_away(0);
            }
            home.plan(0, Who::Family, needed);
            let missing = [name.as_str()];
            assert_agrees(&home, &missing[..is_missing.into()], &case);
            if is_missing {
                home.buy(0, &name);
                assert_agrees(&home, &[], &case);
            }
            // Guests come.
            home.cook_for(0, 16);
            let is_enough = needed.starts_with("1 lžíce");
            assert_agrees(&home, &missing[usize::from(is_enough)..], &case);
        }
    }
}

#[test]
fn a_meal_from_the_recipes_takes_a_day_that_was_shopped_for() {
    const CURRY: &str = "400 g rýže";
    const STEW: &str = "600 g rýže";
    for is_put_away in [false, true] {
        let state = if is_put_away { "HOME" } else { "BASKET" };
        let shopped = || {
            let mut home = Home::new();
            home.plan(2, Who::Family, CURRY);
            home.buy(0, "rýže");
            if is_put_away {
                home.put_away(0);
            }
            home
        };
        // The dinner that was there is dropped: its rice does for the new one.
        let home = shopped();
        home.place(2, STEW, None);
        let lines = ["rýže 200 g BUY".to_owned(), format!("rýže 400 g {state}")];
        assert_eq!(home.lines(0), lines);
        // It goes to another day of the week: the first one takes the rice.
        let home = shopped();
        home.place(2, STEW, Some(4));
        let lines = ["rýže 600 g BUY".to_owned(), format!("rýže 400 g {state}")];
        assert_eq!(home.lines(0), lines);
        // To the next week the rice goes along, and is at home now.
        let home = shopped();
        home.place(2, STEW, Some(9));
        assert_eq!(home.lines(0), ["rýže 200 g BUY", "rýže 400 g HOME"]);
        assert_eq!(home.lines(1), ["rýže 400 g BUY"]);
    }
    // What they have this time belongs to the dinner, wherever that goes.
    let mut home = Home::new();
    home.plan(2, Who::Family, CURRY);
    home.have(0, "rýže");
    home.place(2, STEW, Some(9));
    assert_eq!(home.lines(0), ["rýže 600 g BUY"]);
    assert_eq!(home.lines(1), ["rýže 400 g HAD"]);
    home.place(9, STEW, None);
    assert_eq!(home.lines(1), ["rýže 600 g BUY"]);
}

#[test]
fn guests_belong_to_the_evening_whatever_is_planned_from_a_recipe() {
    for other_to in [None, Some(4), Some(9)] {
        let home = Home::new();
        home.plan(2, Who::Family, "400 g rýže");
        home.cook_for(2, 8);
        home.place(2, "200 g máslo", other_to);
        let day = home.planned(2).expect("a day");
        assert_eq!((day.who, day.portions), (Who::Family, Some(8)));
        assert!(home.lines(0).contains(&"máslo 400 g BUY".to_owned()));
    }
}

#[test]
fn meat_that_is_eaten_makes_none_fresher() {
    let mut home = Home::new();
    // Bought for Sunday and eaten on Tuesday.
    home.plan(6, Who::Family, "400 g kuřecí prsa");
    home.buy(0, "kuřecí prsa");
    home.swap(6, 1);
    // Another piece for Wednesday, but that dinner is moved again and again.
    home.today = 2;
    home.plan(2, Who::Family, "200 g kuřecí prsa");
    home.buy(0, "kuřecí prsa");
    home.swap(2, 5);
    assert_eq!(home.lines(0), ["kuřecí prsa 200 g BASKET"]);
    home.swap(5, 6);
    assert_eq!(home.to_buy(0, "kuřecí prsa").need["g"], 200.0);
    // As long as a part of the first one is there, both are for Sunday.
    let mut home = Home::new();
    home.plan(1, Who::Family, "400 g kuřecí prsa");
    home.plan(6, Who::Family, "400 g kuřecí prsa");
    home.buy(0, "kuřecí prsa");
    home.today = 2;
    home.plan(3, Who::Family, "200 g kuřecí prsa");
    home.buy(0, "kuřecí prsa");
    assert_eq!(home.lines(0), ["kuřecí prsa 600 g BASKET"]);
}

/// What makes a dinner need more.
type Change = fn(&Home);

#[test]
fn more_portions_ask_for_the_difference_in_every_order() {
    // More portions, other eaters, a changed household and an edited recipe.
    let ways: [(&str, Change); 4] = [
        ("portions", |home| home.cook_for(0, 6)),
        ("eaters", |home| {
            home.settle(3, 3);
            home.plan(0, Who::Family, "320 g rýže");
        }),
        ("household", |home| home.settle(6, 0)),
        ("recipe", |home| {
            home.edit(0, "640 g rýže");
        }),
    ];
    for (way, change) in ways {
        for is_away_first in [true, false] {
            let mut home = Home::new();
            home.settle(3, 0);
            home.plan(0, Who::Two, "320 g rýže");
            assert_eq!(home.lines(0), ["rýže 240 g BUY"], "{way}");
            home.buy(0, "rýže");
            if is_away_first {
                home.put_away(0);
                assert_eq!(home.lines(0), ["rýže 240 g HOME"], "{way}");
                assert_eq!(home.at_home(0), ["rýže"]);
                change(&home);
            } else {
                change(&home);
                let lines = ["rýže 240 g BUY", "rýže 240 g BASKET"];
                assert_eq!(home.lines(0), lines, "{way}");
                home.put_away(0);
            }
            let lines = ["rýže 240 g BUY", "rýže 240 g HOME"];
            assert_eq!(home.lines(0), lines, "{way}");
            assert!(home.at_home(0).is_empty(), "{way}");
            // The rest is bought and put away too.
            home.buy(0, "rýže");
            let lines = ["rýže 240 g BASKET", "rýže 240 g HOME"];
            assert_eq!(home.lines(0), lines, "{way}");
            home.put_away(0);
            assert_eq!(home.lines(0), ["rýže 480 g HOME"], "{way}");
            assert_eq!(home.at_home(0), ["rýže"], "{way}");
        }
    }
}

#[test]
fn fewer_portions_ask_for_nothing() {
    for is_away_first in [true, false] {
        let mut home = Home::new();
        home.plan(0, Who::Family, "400 g rýže");
        home.plan(2, Who::Family, "200 g rýže");
        home.buy(0, "rýže");
        if is_away_first {
            home.put_away(0);
        }
        home.cook_for(0, 2);
        let state = if is_away_first { "HOME" } else { "BASKET" };
        assert_eq!(home.lines(0), [format!("rýže 400 g {state}")]);
        // What is left does for others.
        home.plan(3, Who::Family, "200 g rýže");
        assert_eq!(home.lines(0), [format!("rýže 600 g {state}")]);
        home.cook_for(0, 4);
        let lines = ["rýže 200 g BUY".to_owned(), format!("rýže 600 g {state}")];
        assert_eq!(home.lines(0), lines);
    }
}

#[test]
fn food_that_somebody_says_is_there_does_for_any_amount() {
    let mut home = Home::new();
    home.plan(
        0,
        Who::Family,
        "200 g rýže\n100 g máslo\n300 g mouka\n50 g cukr",
    );
    stock::say(&home.store, ["rýže"].into_iter(), Home::day(0)).expect("added");
    let always = home.to_buy(0, "máslo");
    home.send(json!({ "kind": "always", "key": always.key, "name": always.name }));
    home.have(0, "mouka");
    // Bought and gone, but "Ještě je".
    home.buy(0, "cukr");
    home.put_away(0);
    home.plan(0, Who::Nobody, "");
    let mut sugar = home.store.pantry().expect("a pantry").into_iter();
    let sugar = sugar.rfind(|food| food.name == "cukr").expect("sugar");
    stock::change(
        &home.store,
        sugar.id,
        sugar.revision,
        None,
        true,
        Home::day(0),
    )
    .expect("still there");
    home.plan(
        0,
        Who::Family,
        "200 g rýže\n100 g máslo\n300 g mouka\n50 g cukr",
    );
    home.cook_for(0, 20);
    assert_eq!(
        home.lines(0),
        [
            "cukr 250 g HOME",
            "máslo 500 g HOME",
            "mouka 1,5 kg HAD",
            "rýže 1 kg HOME"
        ]
    );
    assert_eq!(home.at_home(0), ["rýže", "máslo", "mouka", "cukr"]);
}

#[test]
fn what_has_no_amount_is_counted_by_dinners() {
    for needed in ["sůl", "1 lžíce olej"] {
        let mut home = Home::new();
        home.plan(0, Who::Two, needed);
        let name = home.items(0)[0].name.clone();
        home.buy(0, &name);
        home.cook_for(0, 9);
        home.put_away(0);
        assert_eq!(asked(&home), [] as [&str; 0], "{needed}");
        assert_eq!(home.at_home(0), [name.as_str()], "{needed}");
        // It was for one dinner.
        home.plan(1, Who::Two, needed);
        assert_eq!(asked(&home), [format!("{name} BUY")]);
    }
}

#[test]
fn units_that_cannot_be_compared_do_not_stand_for_each_other() {
    for (bought, needed, asked_for) in [
        ("1 hrnek mrkev", "200 g mrkev", "mrkev 200 g BUY"),
        ("500 g mrkev", "3 mrkev", "mrkev 3× BUY"),
        ("3 mrkev", "2 hrnky mrkev", "mrkev 2 hrnky BUY"),
        ("1 lžíce mrkev", "650 g mrkev", "mrkev 650 g BUY"),
    ] {
        let mut home = Home::new();
        home.plan(1, Who::Family, bought);
        home.buy(0, "mrkev");
        home.plan(1, Who::Family, needed);
        for place in ["basket", "kitchen"] {
            assert_eq!(asked(&home), [asked_for], "{bought} in the {place}");
            assert!(home.at_home(1).is_empty(), "{bought} in the {place}");
            home.put_away(0);
        }
    }
}

#[test]
fn another_unit_of_the_same_food_hides_nothing_that_is_missing() {
    // What was bought, what is needed then, and what of that is still to be bought.
    for (bought, needed, lacks) in [
        ("100 g máslo", "250 g máslo\n1 lžíce máslo", "150 g"),
        ("100 g máslo", "1 lžíce máslo\n100 g máslo", ""),
        ("100 g cibule", "600 g cibule\n1 cibule", "1× + 500 g"),
        ("100 g cibule", "100 g cibule\n1 cibule", "1×"),
        (
            "2 cibule",
            "100 g cibule\n3 cibule\n1 lžíce cibule",
            "1× + 100 g",
        ),
    ] {
        for order in 0..4 {
            let mut home = Home::new();
            home.plan(1, Who::Family, bought);
            let name = home.items(0)[0].name.clone();
            home.buy(0, &name);
            if order == 0 {
                home.put_away(0);
            }
            if order == 1 {
                // Called off, and later there is another dinner for it.
                home.put_away(0);
                home.plan(1, Who::Family, "");
                home.plan(3, Who::Family, needed);
            } else {
                home.plan(1, Who::Family, needed);
            }
            let to_buy = |home: &Home| -> Vec<String> {
                let lines = home.lines(0).into_iter();
                lines.filter(|line| line.ends_with("BUY")).collect()
            };
            let expected = match lacks {
                "" => Vec::new(),
                lacks => vec![format!("{name} {lacks} BUY")],
            };
            assert_eq!(to_buy(&home), expected, "{needed}, order {order}");
            if order == 2 {
                home.put_away(0);
            }
            let mut week = 0;
            if order == 3 {
                home.swap(1, 8);
                week = 1;
            }
            let lines: Vec<String> = home.lines(week);
            let still = lines.iter().filter(|line| line.ends_with("BUY"));
            assert_eq!(still.count(), expected.len(), "{needed}: {lines:?}");
            if !expected.is_empty() {
                assert!(lines.contains(&expected[0]), "{needed}: {lines:?}");
                home.buy(week, &name);
                home.put_away(week);
            }
            let is_home = |line: &String| line.ends_with("HOME") || line.ends_with("BASKET");
            assert!(home.lines(week).iter().all(is_home), "{needed}");
        }
    }
}

#[test]
fn a_spoon_for_one_dinner_leaves_the_other_one_its_amount() {
    for first in ["200 g rýže\n1 lžíce rýže", "1 lžíce rýže"] {
        let mut home = Home::new();
        home.plan(0, Who::Family, "200 g rýže");
        home.plan(2, Who::Family, "300 g rýže");
        home.buy(0, "rýže");
        home.put_away(0);
        home.plan(0, Who::Family, first);
        assert_eq!(home.items(0).len(), 1);
        home.cook_for(2, 12);
        let missing = if first.starts_with('2') { 600 } else { 400 };
        let lines = home.lines(0);
        assert!(
            lines.contains(&format!("rýže {missing} g BUY")),
            "{lines:?}"
        );
        assert_eq!(home.at_home(0).len(), first.lines().count());
        assert!(home.at_home(2).is_empty());
    }
}

#[test]
fn a_spoon_that_is_left_of_a_late_tick_is_no_dinner() {
    let mut home = Home::new();
    home.plan(0, Who::Family, "200 g rýže");
    home.plan(3, Who::Family, "1 lžíce rýže");
    let untold = home.ticked(0, &home.to_buy(0, "rýže"), false);
    // It is told after the first dinner took all the grams.
    home.today = 1;
    home.send(untold);
    assert_eq!(home.lines(0), ["rýže BASKET"]);
    home.put_away(0);
    home.plan(2, Who::Family, "300 g rýže");
    let lines = home.lines(0);
    assert!(lines.contains(&"rýže 300 g BUY".to_owned()), "{lines:?}");
}

#[test]
fn a_dinner_with_a_part_in_the_basket_and_a_part_at_home_is_no_different() {
    // What is in the basket, what is at home, what the dinner before it takes of
    // that, what is needed then, and what is lacking.
    for (basket, at_home, before, needed, lacks) in [
        ("2 cibule", "100 g cibule", "", "3 cibule", "cibule 1× BUY"),
        (
            "1 lžíce máslo",
            "150 g máslo",
            "50 g máslo",
            "100 g máslo\n2 lžíce máslo",
            "",
        ),
        (
            "1 lžíce máslo",
            "150 g máslo",
            "50 g máslo",
            "2 lžíce máslo",
            "",
        ),
    ] {
        let mut home = Home::new();
        home.plan(1, Who::Family, basket);
        let name = home.items(0)[0].name.clone();
        home.buy(0, &name);
        home.plan(8, Who::Family, at_home);
        home.buy(1, &name);
        home.put_away(1);
        home.plan(8, Who::Family, "");
        home.plan(0, Who::Family, before);
        home.plan(1, Who::Family, needed);
        for step in ["before", "after"] {
            let lines = home.lines(0).into_iter();
            let to_buy: Vec<String> = lines.filter(|line| line.ends_with("BUY")).collect();
            assert_eq!(to_buy.concat(), lacks, "{needed}, {step} putting away");
            home.put_away(0);
        }
    }
}

#[test]
fn half_an_onion_is_not_made_up_by_rounding() {
    let mut home = Home::new();
    home.plan(0, Who::Family, "1/2 cibule");
    assert_eq!(home.lines(0), ["cibule 1× BUY"]);
    home.buy(0, "cibule");
    home.today = 1;
    home.plan(1, Who::Family, "2 1/2 cibule");
    let lines = home.lines(0);
    assert!(lines.contains(&"cibule 2× BUY".to_owned()), "{lines:?}");
    home.buy(0, "cibule");
    home.plan(4, Who::Family, "1/2 cibule");
    let lines = home.lines(0);
    assert!(lines.contains(&"cibule 1× BUY".to_owned()), "{lines:?}");
}

#[test]
fn what_they_have_this_time_is_not_for_a_meal_that_came_to_the_day_since() {
    for is_old_page in [false, true] {
        let mut home = Home::new();
        home.plan(1, Who::Family, "200 g rýže");
        home.plan(3, Who::Family, "100 g rýže");
        let mut change = home.ticked(0, &home.to_buy(0, "rýže"), false);
        change["had"] = true.into();
        if is_old_page {
            change["meals"].take();
        }
        // The other phone plans something else meanwhile.
        home.plan(1, Who::Family, "500 g rýže\n1 kg dýně");
        home.send(change);
        let lines: Vec<String> = home.lines(0);
        let is_asked = lines.contains(&"rýže 500 g BUY".to_owned());
        assert_eq!(is_asked, !is_old_page, "{lines:?}");
        assert!(lines.iter().any(|line| line.ends_with("HAD")), "{lines:?}");
    }
}

#[test]
fn spoons_take_nothing_from_what_is_there_for_another_dinner() {
    for is_put_away in [true, false] {
        let mut home = Home::new();
        home.plan(4, Who::Family, "250 g máslo");
        home.buy(0, "máslo");
        if is_put_away {
            home.put_away(0);
        }
        for day in 1..4 {
            home.plan(day, Who::Family, "1 lžíce máslo");
        }
        for today in 0..5 {
            home.today = today;
            let lines = home.lines(0);
            let is_asked = lines.iter().any(|line| line.ends_with("BUY"));
            assert!(!is_asked, "day {today}: {lines:?}");
        }
    }
}

#[test]
fn a_spoon_is_asked_for_once_all_of_it_is_eaten() {
    for is_put_away in [true, false] {
        let mut home = Home::new();
        home.plan(0, Who::Family, "253 g máslo");
        home.buy(0, "máslo");
        if is_put_away {
            home.put_away(0);
        }
        for (today, spoon) in [(0, 1), (1, 2)] {
            home.today = today;
            home.plan(spoon, Who::Family, "1 lžíce máslo");
            let lines = home.lines(0);
            let is_asked = |line: &String| line == "máslo BUY";
            assert!(lines.iter().any(is_asked), "day {today}: {lines:?}");
        }
    }
}

#[test]
fn no_spoon_is_asked_for_next_to_the_grams_that_are_bought_anyway() {
    let mut home = Home::new();
    home.plan(0, Who::Family, "253 g máslo");
    home.buy(0, "máslo");
    home.plan(1, Who::Family, "250 g máslo\n1 lžíce máslo");
    let lines = home.lines(0);
    assert!(lines.contains(&"máslo 250 g BUY".to_owned()), "{lines:?}");
}

#[test]
fn a_recipe_that_is_not_planned_needs_all_its_lines_of_a_food_together() {
    let mut home = Home::new();
    home.plan(1, Who::Family, "200 g máslo");
    home.buy(0, "máslo");
    home.put_away(0);
    home.plan(1, Who::Family, "");
    let at_home = |ingredients: &str| {
        let id = home.meal(ingredients);
        let kitchen = Kitchen {
            stock: &Stock::of(&home.store).expect("a stock"),
            date: Home::day(1),
            needs: &[],
            is_as_planned: false,
        };
        let meal = home.store.meal(id).expect("a meal");
        let lines = recipe(meal, Some(4.0), Vec::new(), &kitchen).scaled;
        lines.iter().filter(|line| line.at_home).count()
    };
    assert_eq!(at_home("150 g máslo\n150 g máslo"), 0);
    assert_eq!(at_home("150 g máslo\n50 g máslo"), 2);
    assert_eq!(at_home("200 g máslo\n1 lžíce máslo"), 2);
}

#[test]
fn a_dinner_that_has_a_part_at_home_is_one_dinner_when_the_rest_comes_there() {
    let mut home = Home::new();
    home.plan(1, Who::Family, "300 g cibule");
    home.buy(0, "cibule");
    home.put_away(0);
    home.edit(1, "453 g cibule");
    home.buy(0, "cibule");
    home.put_away(0);
    // The 7 g that rounding leaves are nobody's dinner.
    home.plan(3, Who::Family, "5 cibule");
    for today in [0, 2] {
        home.today = today;
        let lines = home.lines(0);
        assert!(lines.contains(&"cibule 5× BUY".to_owned()), "{lines:?}");
    }
}

#[test]
fn who_has_the_grams_this_time_takes_no_grams_for_the_pieces() {
    let mut home = Home::new();
    home.plan(1, Who::Family, "2 cibule");
    let mark = home.buy(0, "cibule");
    home.edit(1, "300 g cibule\n2 cibule");
    home.have(0, "cibule");
    // The pieces were not bought after all.
    home.untick(0, "cibule", &[&mark]);
    home.plan(8, Who::Family, "200 g cibule");
    home.buy(1, "cibule");
    for state in ["BASKET", "HOME"] {
        let lines = home.lines(0);
        assert!(lines.contains(&"cibule 2× BUY".to_owned()), "{lines:?}");
        assert_eq!(home.lines(1), [format!("cibule 200 g {state}")]);
        home.put_away(1);
    }
}

#[test]
fn a_unit_that_ran_out_does_not_come_back_with_another_tick() {
    let mut home = Home::new();
    home.plan(0, Who::Family, "100 g cibule\n2 cibule");
    home.plan(2, Who::Family, "100 g cibule");
    home.buy(0, "cibule");
    home.today = 1;
    home.cook_for(2, 8);
    home.buy(0, "cibule");
    assert_eq!(home.lines(0), ["cibule 200 g BASKET"]);
    home.put_away(0);
    home.plan(3, Who::Family, "1 cibule\n100 g cibule");
    let lines = home.lines(0);
    assert_eq!(lines, ["cibule 1× + 100 g BUY", "cibule 200 g HOME"]);
}

#[test]
fn a_dinner_takes_its_own_amount_to_another_week() {
    let mut home = Home::new();
    home.today = 1;
    home.plan(1, Who::Family, "200 g rýže");
    home.plan(3, Who::Family, "500 g rýže");
    home.send(home.ticked(0, &home.to_buy(0, "rýže"), true));
    let lines = ["rýže 500 g BUY", "rýže 200 g BASKET"];
    assert_eq!(home.lines(0), lines);
    home.swap(1, 8);
    // 200 g do for Thursday, whose dinner comes first: 300 g and 200 g are missing.
    assert_eq!(home.lines(0), ["rýže 300 g BUY", "rýže 200 g HOME"]);
    assert_eq!(home.lines(1), ["rýže 200 g BUY"]);
    home.swap(8, 1);
    assert_eq!(home.lines(0), ["rýže 500 g BUY", "rýže 200 g HOME"]);
    assert_eq!(home.lines(1), [] as [&str; 0]);
}

#[test]
fn a_dinner_for_more_people_in_another_week_lacks_the_rest() {
    let mut home = Home::new();
    home.plan(3, Who::Two, "600 g mrkev");
    home.plan(12, Who::Family, "1 brokolice");
    home.buy(0, "mrkev");
    home.swap(3, 12);
    let lines = ["mrkev 300 g BUY", "mrkev 300 g HOME"];
    assert_eq!(home.lines(1), lines);
}

#[test]
fn what_was_still_to_be_bought_goes_along() {
    let mut home = Home::new();
    home.plan(2, Who::Family, "300 g rýže");
    home.buy(0, "rýže");
    home.plan(2, Who::Family, "500 g rýže");
    assert_eq!(home.lines(0), ["rýže 200 g BUY", "rýže 300 g BASKET"]);
    home.swap(2, 9);
    assert_eq!(home.lines(1), ["rýže 200 g BUY", "rýže 300 g HOME"]);
    // More people come there.
    home.cook_for(9, 8);
    assert_eq!(home.lines(1), ["rýže 700 g BUY", "rýže 300 g HOME"]);
}

#[test]
fn what_both_bought_is_there_once_though_the_dinner_moved_away() {
    let mut home = Home::new();
    home.plan(2, Who::Family, "200 g rýže");
    // The other phone has no signal in the shop.
    let other = home.ticked(0, &home.to_buy(0, "rýže"), false);
    home.buy(0, "rýže");
    home.swap(2, 9);
    home.send(other.clone());
    assert_eq!(home.lines(0), [] as [&str; 0]);
    home.plan(10, Who::Family, "200 g rýže");
    assert_eq!(home.lines(1), ["rýže 200 g BUY", "rýže 200 g HOME"]);

    // The same when it is only put away.
    let mut home = Home::new();
    home.plan(2, Who::Family, "200 g rýže");
    home.buy(0, "rýže");
    home.put_away(0);
    home.send(other);
    home.plan(3, Who::Family, "200 g rýže");
    assert_eq!(home.lines(0), ["rýže 200 g BUY", "rýže 200 g HOME"]);
}

#[test]
fn who_ticks_again_what_somebody_put_away_has_it_once() {
    let mut home = Home::new();
    home.plan(3, Who::Two, "400 g rýže");
    let mut again = home.ticked(0, &home.to_buy(0, "rýže"), false);
    home.buy(0, "rýže");
    // One phone takes its tick back and ticks once more, without a signal. The other
    // one has put the rice away meanwhile.
    again["stamp"] = home.store.last_change().expect("a number").into();
    home.put_away(0);
    home.send(again);
    assert_eq!(home.lines(0), ["rýže 200 g HOME"]);
    home.plan(5, Who::Two, "400 g rýže");
    assert_eq!(home.lines(0), ["rýže 200 g BUY", "rýže 200 g HOME"]);
    // Who sees what is at home buys more of it.
    home.buy(0, "rýže");
    let lines = ["rýže 200 g BASKET", "rýže 200 g HOME"];
    assert_eq!(home.lines(0), lines);
}

#[test]
fn tonight_and_the_rest_ticked_without_a_signal_are_both_there_the_next_day() {
    for told in [1, 2] {
        let mut home = Home::new();
        home.today = 1;
        home.plan(1, Who::Family, "200 g rýže\n1 cibule\n100 g máslo");
        home.plan(3, Who::Family, "300 g rýže\n2 cibule\n100 g máslo");
        let names = ["cibule", "máslo", "rýže"];
        let shown = names.map(|name| home.to_buy(0, name));
        let mut untold = shown
            .iter()
            .map(|item| home.ticked(0, item, true))
            .collect::<Vec<_>>();
        for (item, part) in shown.iter().zip(untold.clone()) {
            let mut rest = home.ticked(0, item, false);
            // As lines.js puts it: all of it, a part of which was ticked before.
            let sent = home.sent + 1 + u32::try_from(untold.len()).expect("few");
            let first = sent - 3;
            let part = json!({
                "marks": [format!("change {}", first)],
                "amounts": part["need"],
                "dinners": 1,
            });
            rest["already"] = part;
            untold.push(rest);
        }
        home.today = told;
        for change in untold {
            home.send(change);
        }
        let mut lines = [
            "cibule 3× BASKET",
            "máslo 200 g BASKET",
            "rýže 500 g BASKET",
        ];
        if told == 2 {
            // Of what is left after yesterday.
            lines = [
                "cibule 2× BASKET",
                "máslo 100 g BASKET",
                "rýže 300 g BASKET",
            ];
        }
        assert_eq!(home.lines(0), lines, "told on {told}");
    }
}

#[test]
fn what_they_have_this_time_belongs_to_its_dinners() {
    let mut home = Home::new();
    home.plan(2, Who::Two, "400 g rýže");
    home.plan(4, Who::Two, "200 g rýže");
    let mark = home.have(0, "rýže");
    home.cook_for(2, 8);
    assert_eq!(home.lines(0), ["rýže 900 g HAD"]);
    assert_eq!(home.at_home(2), ["rýže"]);
    // A dinner planned later was not meant.
    home.plan(5, Who::Family, "100 g rýže");
    assert_eq!(home.lines(0), ["rýže 100 g BUY", "rýže 900 g HAD"]);
    // It goes along to another week and nothing is written to Doma.
    home.swap(2, 9);
    assert_eq!(home.lines(0), ["rýže 100 g BUY", "rýže 100 g HAD"]);
    let there = home.lines(1);
    assert_eq!(there.len(), 1);
    assert!(there[0].ends_with("HAD"), "{there:?}");
    assert_eq!(home.at_home(9), ["rýže"]);
    assert!(home.store.pantry().expect("a pantry").is_empty());
    // "Přece koupit" works there too, and leaves the other week alone.
    home.untick(1, "rýže", &[&mark]);
    assert!(home.lines(1)[0].ends_with("BUY"));
    assert_eq!(home.lines(0), ["rýže 100 g BUY", "rýže 100 g HAD"]);
    // And so does taking it back back home.
    home.swap(9, 2);
    home.untick(0, "rýže", &[&mark]);
    assert_eq!(home.lines(0).len(), 1);
    // Another meal on that day has to be bought for.
    let mut home = Home::new();
    home.plan(2, Who::Family, "400 g rýže");
    home.have(0, "rýže");
    home.plan(2, Who::Family, "100 g rýže");
    assert_eq!(home.lines(0), ["rýže 100 g BUY"]);
}

#[test]
fn they_have_the_rest_of_what_is_there() {
    let mut home = Home::new();
    home.plan(2, Who::Family, "200 g rýže");
    home.buy(0, "rýže");
    home.put_away(0);
    home.cook_for(2, 8);
    home.have(0, "rýže");
    assert_eq!(home.lines(0), ["rýže 200 g HAD", "rýže 200 g HOME"]);
    // The part that was there is not for another dinner.
    home.plan(4, Who::Family, "200 g rýže");
    let lines = ["rýže 200 g BUY", "rýže 200 g HAD", "rýže 200 g HOME"];
    assert_eq!(home.lines(0), lines);
}

/// The lines of this week that are to be bought.
fn asked(home: &Home) -> Vec<String> {
    let lines = home.lines(0).into_iter();
    lines.filter(|line| line.ends_with("BUY")).collect()
}

#[test]
fn what_is_bought_is_not_asked_for_again_in_any_unit() {
    let mut home = Home::new();
    home.plan(3, Who::Family, "100 g rýže");
    home.plan(4, Who::Family, "500 g rýže");
    home.buy(0, "rýže");
    home.put_away(0);
    home.plan(2, Who::Family, "2 hrnky rýže");
    assert_eq!(asked(&home), ["rýže 2 hrnky BUY"]);
    home.buy(0, "rýže");
    assert_eq!(asked(&home), [] as [&str; 0]);
    home.put_away(0);
    assert_eq!(asked(&home), [] as [&str; 0]);
}

#[test]
fn what_rounding_left_is_no_dinner_in_another_unit() {
    for spoon in ["", "\n1 lžíce rýže"] {
        let mut home = Home::new();
        home.plan(0, Who::Family, "333 g rýže");
        home.buy(0, "rýže");
        home.today = 1;
        home.plan(3, Who::Family, "1 rýže");
        home.plan(4, Who::Family, &format!("333 g rýže{spoon}"));
        assert_eq!(asked(&home), ["rýže 1× + 330 g BUY"]);
        home.put_away(0);
        assert_eq!(asked(&home), ["rýže 1× + 330 g BUY"]);
    }
}

#[test]
fn half_an_onion_that_is_left_is_still_there_after_another_purchase() {
    let mut home = Home::new();
    home.plan(0, Who::Family, "1/2 cibule\n333 g cibule");
    home.buy(0, "cibule");
    home.today = 1;
    home.put_away(0);
    home.plan(3, Who::Family, "1/2 cibule\n333 g cibule");
    home.buy(0, "cibule");
    assert_eq!(asked(&home), [] as [&str; 0]);
    home.put_away(0);
    assert_eq!(asked(&home), [] as [&str; 0]);
}

#[test]
fn some_of_it_that_is_bought_on_top_is_not_asked_for_again() {
    for some in ["máslo", "1 lžíce máslo"] {
        let mut home = Home::new();
        home.plan(1, Who::Family, "253 g máslo\n1 lžíce máslo");
        home.buy(0, "máslo");
        home.plan(2, Who::Family, some);
        assert_eq!(asked(&home), ["máslo BUY"], "{some}");
        home.buy(0, "máslo");
        assert_eq!(asked(&home), [] as [&str; 0], "{some}");
        home.put_away(0);
        assert_eq!(asked(&home), [] as [&str; 0], "{some}");
    }
}

#[test]
fn a_dinner_that_has_all_at_home_takes_no_spoon_of_the_basket() {
    let mut home = Home::new();
    home.plan(1, Who::Family, "480 g máslo");
    home.buy(0, "máslo");
    home.put_away(0);
    home.plan(2, Who::Family, "80 g máslo");
    home.plan(3, Who::Family, "máslo");
    assert_eq!(asked(&home), ["máslo 80 g BUY"]);
    home.buy(0, "máslo");
    assert_eq!(asked(&home), [] as [&str; 0]);
}

#[test]
fn foods_written_together_are_bought_once() {
    for line in [
        "cibule a česnek",
        "300 g cibule a česnek",
        "2 cibule a česnek",
        "sůl a pepř",
    ] {
        // One dinner, two of them, and one that needs only the first of the foods.
        let first = line.replace(" a česnek", "").replace(" a pepř", "");
        for others in [vec![], vec![line], vec![first.as_str()], vec![&first, line]] {
            for is_first in [true, false] {
                let mut home = Home::new();
                let mut dinners = others.clone();
                dinners.insert(if is_first { 0 } else { others.len() }, line);
                for (offset, dinner) in (0..).zip(&dinners) {
                    home.plan(offset, Who::Family, dinner);
                }
                for item in home.items(0) {
                    home.buy(0, &item.name);
                }
                assert_eq!(asked(&home), [] as [&str; 0], "{dinners:?}");
                home.put_away(0);
                assert_eq!(asked(&home), [] as [&str; 0], "{dinners:?} at home");
                // One dinner more is one more to buy.
                home.plan(5, Who::Family, line);
                assert_eq!(asked(&home).len(), 1, "{dinners:?}, one more");
            }
        }
    }
}

#[test]
fn foods_written_together_are_there_when_each_of_them_is() {
    let mut home = Home::new();
    home.plan(1, Who::Family, "300 g cibule");
    home.buy(0, "cibule");
    home.plan(0, Who::Family, "200 g cibule a česnek");
    for _ in ["basket", "kitchen"] {
        // The onions alone are no reason to take them from the other dinner.
        assert_eq!(asked(&home), ["cibule a česnek 200 g BUY"]);
        home.put_away(0);
    }
    home.plan(1, Who::Family, "300 g cibule\n200 g česnek");
    home.buy(0, "česnek");
    home.put_away(0);
    home.plan(1, Who::Family, "");
    assert_eq!(asked(&home), [] as [&str; 0], "{:?}", home.lines(0));
}

#[test]
fn some_of_it_that_both_phones_bought_on_top_is_one_purchase() {
    let mut home = Home::new();
    home.plan(1, Who::Family, "253 g máslo\n1 lžíce máslo");
    home.buy(0, "máslo");
    home.plan(2, Who::Family, "máslo");
    let late = home.ticked(0, &home.to_buy(0, "máslo"), false);
    home.buy(0, "máslo");
    home.put_away(0);
    home.send(late);
    assert!(home.store.ticks().expect("ticks").is_empty());
}

#[test]
fn a_scrap_that_a_planned_dinner_takes_is_at_home() {
    let mut home = Home::new();
    home.plan(0, Who::Family, "295 g rýže");
    home.buy(0, "rýže");
    home.put_away(0);
    home.plan(4, Who::Family, "200 g rýže");
    home.today = 2;
    assert_eq!(home.lines(0), ["rýže 200 g BUY", "rýže 5 g HOME"]);
    let gone = |home: &Home| {
        let foods = stock::foods(&home.store, Home::day(home.today)).expect("foods");
        let foods = foods.into_iter();
        foods.map(|food| food.likely_gone).collect::<Vec<_>>()
    };
    assert_eq!(gone(&home), [false]);
    // Nobody counts on a scrap that no dinner takes.
    home.plan(4, Who::Family, "");
    assert_eq!(gone(&home), [true]);
}

#[test]
fn the_older_meat_was_eaten_first_whatever_is_planned_later() {
    let mut home = Home::new();
    home.plan(0, Who::Family, "240 g kuřecí prsa");
    home.buy(0, "kuřecí prsa");
    home.put_away(0);
    home.plan(0, Who::Family, "");
    home.plan(1, Who::Family, "240 g kuřecí prsa");
    home.plan(4, Who::Family, "600 g kuřecí prsa");
    assert_eq!(asked(&home), ["kuřecí prsa 600 g BUY"]);
    home.buy(0, "kuřecí prsa");
    // They ate on Tuesday and call Friday off, and the household changes.
    home.today = 2;
    home.plan(4, Who::Family, "");
    home.settle(2, 2);
    home.plan(5, Who::Family, "600 g kuřecí prsa");
    assert_eq!(asked(&home), [] as [&str; 0], "{:?}", home.lines(0));
}

/// What is said to be bought later, and for when.
fn too_early(home: &Home) -> Vec<(String, Vec<i32>)> {
    let items = home.items(0).into_iter();
    let far = items.filter(|item| !item.too_early_for.is_empty());
    let offset = |day: &Date| crate::dates::days_between(Home::day(0), *day);
    far.map(|item| (item.name, item.too_early_for.iter().map(offset).collect()))
        .collect()
}

#[test]
fn fresh_fish_and_meat_for_a_later_dinner_say_so_and_stay_on_the_list() {
    let mut home = Home::new();
    home.plan(2, Who::Family, "600 g losos\n300 g mleté maso");
    home.plan(3, Who::Family, "600 g treska filé\n600 g kuřecí prsa");
    home.plan(
        4,
        Who::Family,
        "600 g vepřová plec\n300 g brambory\n200 g krevety",
    );
    home.plan(
        6,
        Who::Family,
        "2 plechovky tuňáka\n500 g mraženého filé\n250 g rybích prstů\n1 l kuřecího vývaru",
    );
    let far = |days: &[(&str, i32)]| -> Vec<(String, Vec<i32>)> {
        let days = days.iter();
        days.map(|(name, day)| ((*name).to_owned(), vec![*day]))
            .collect()
    };
    let all = far(&[("treska filé", 3), ("vepřová plec", 4)]);
    assert_eq!(too_early(&home), all, "{:?}", home.lines(0));
    // It is still to be bought, as much as ever.
    let pork = home.to_buy(0, "vepřová plec");
    assert_eq!(pork.quantity.as_deref(), Some("600 g"));

    // The next day it can be bought.
    home.today = 1;
    assert_eq!(too_early(&home), far(&[]));

    // Bought now all the same: that is theirs to know.
    home.today = 0;
    home.buy(0, "treska filé");
    assert_eq!(too_early(&home), all[1..]);
}

#[test]
fn meat_that_somebody_wants_soon_is_to_be_bought_now() {
    let home = Home::new();
    home.plan(0, Who::Family, "300 g kuřecí prsa");
    home.plan(6, Who::Family, "300 g kuřecí prsa");
    assert_eq!(too_early(&home), []);

    // Whatever is written by hand waits for the next shopping.
    let mut home = Home::new();
    home.plan(6, Who::Family, "300 g kuřecí prsa");
    assert_eq!(too_early(&home), [("kuřecí prsa".to_owned(), vec![6])]);
    home.send(json!({ "kind": "add", "text": "kuřecí prsa 200 g" }));
    assert_eq!(too_early(&home), [], "{:?}", home.lines(0));
}

#[test]
fn what_the_household_keeps_in_the_freezer_can_be_bought_any_time() {
    let mut home = Home::new();
    home.plan(5, Who::Family, "600 g losos");
    assert_eq!(too_early(&home).len(), 1);
    home.send(json!({
        "kind": "place", "key": home.to_buy(0, "losos").key, "name": "losos", "department": "frozen",
    }));
    assert_eq!(too_early(&home), []);
}
#[test]
fn smoked_fish_and_the_like_keep_long_enough() {
    let home = Home::new();
    home.plan(
        6,
        Who::Family,
        "200 g uzený losos\n200 g surimi\n300 g uzené maso\n4 zavináče\n300 g losos",
    );
    assert_eq!(too_early(&home), [("losos".to_owned(), vec![6])]);
}

#[test]
fn a_tin_of_fish_is_not_fresh() {
    let home = Home::new();
    home.plan(5, Who::Family, "2 plechovky tresky\n300 g losos");
    assert_eq!(
        home.to_buy(0, "treska").quantity.as_deref(),
        Some("2 plechovky")
    );
    assert_eq!(too_early(&home), [("losos".to_owned(), vec![5])]);
}
