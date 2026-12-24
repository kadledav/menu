//! What was bought and what is still to be bought, by the amounts, whatever happens
//! to the dinners meanwhile. Everything goes the way the phones and the pages do it.

use std::collections::HashSet;

use jiff::ToSpan;
use jiff::civil::Date;
use serde_json::{Value, json};

use super::{Item, list, note_eaten, stock_bought};
use crate::changes;
use crate::moving::{Move, Shown, move_dinner};
use crate::need::needs_of;
use crate::planner::{find, portions_kept, revision};
use crate::recipe::{Kitchen, recipe};
use crate::stock::{self, Stock};
use crate::store::{Editor, MealData, PlanDay, Settings, Store, Who};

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
        };
        self.store.set_day(&day).expect("planned");
    }

    fn cook_for(&self, offset: i32, portions: u32) {
        let day = self.planned(offset).expect("a day");
        let portions = Some(portions);
        self.store
            .set_day(&PlanDay { portions, ..day })
            .expect("set");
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

    fn swap(&self, one: i32, other: i32) {
        let plan = self.store.plan().expect("a plan");
        let shown = |offset| Shown {
            date: Self::day(offset),
            revision: revision(find(&plan, Self::day(offset))),
        };
        let wish = Move {
            from: shown(one),
            to: shown(other),
            nobody_cooks: false,
        };
        self.store
            .atomically(|store| move_dinner(store, &wish, Self::day(self.today)))
            .expect("moved");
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
    fn change(&self, week: i32, item: &Item, only_tonight: bool) -> Value {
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

    fn send(&mut self, mut change: Value) -> String {
        self.sent += 1;
        let id = format!("change {}", self.sent);
        change["id"] = id.as_str().into();
        let refused =
            changes::make(&self.store, vec![change], Self::day(self.today)).expect("made");
        assert!(refused.is_empty(), "{refused:?}");
        id
    }

    fn to_buy(&self, week: i32, name: &str) -> Item {
        let mut items = self.items(week).into_iter();
        let item = items.find(|item| item.name == name && !item.at_home && !item.bought);
        item.expect("to buy")
    }

    fn buy(&mut self, week: i32, name: &str) -> String {
        self.send(self.change(week, &self.to_buy(week, name), false))
    }

    fn have(&mut self, week: i32, name: &str) -> String {
        let mut change = self.change(week, &self.to_buy(week, name), false);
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
    stock::add(&home.store, ["rýže"].into_iter(), Home::day(0)).expect("added");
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
fn what_cannot_be_compared_is_counted_by_dinners() {
    // Without an amount, by the spoon, and in units that differ.
    for (bought, needed) in [
        ("sůl", "sůl"),
        ("1 lžíce olej", "1 lžíce olej"),
        ("1 hrnek rýže", "200 g rýže"),
    ] {
        let mut home = Home::new();
        home.plan(0, Who::Two, bought);
        let name = home.items(0)[0].name.clone();
        home.buy(0, &name);
        home.cook_for(0, 9);
        home.plan(0, Who::Two, needed);
        home.put_away(0);
        assert!(
            !home.lines(0).iter().any(|line| line.ends_with("BUY")),
            "{needed}"
        );
        assert_eq!(home.at_home(0), [name.as_str()], "{needed}");
        // It was for one dinner.
        home.plan(1, Who::Two, needed);
        assert!(
            home.lines(0).iter().any(|line| line.ends_with("BUY")),
            "{needed}"
        );
    }
}

#[test]
fn a_dinner_takes_its_own_amount_to_another_week() {
    let mut home = Home::new();
    home.today = 1;
    home.plan(1, Who::Family, "200 g rýže");
    home.plan(3, Who::Family, "500 g rýže");
    home.send(home.change(0, &home.to_buy(0, "rýže"), true));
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
    home.plan(3, Who::Two, "600 g kuřecí prsa");
    home.plan(12, Who::Family, "1 brokolice");
    home.buy(0, "kuřecí prsa");
    home.swap(3, 12);
    let lines = ["kuřecí prsa 300 g BUY", "kuřecí prsa 300 g HOME"];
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
    let other = home.change(0, &home.to_buy(0, "rýže"), false);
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
    let mut again = home.change(0, &home.to_buy(0, "rýže"), false);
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
            .map(|item| home.change(0, item, true))
            .collect::<Vec<_>>();
        for (item, part) in shown.iter().zip(untold.clone()) {
            let mut rest = home.change(0, item, false);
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
