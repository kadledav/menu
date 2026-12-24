//! A dish cooked once for two evenings: food for both is asked for on the day it is cooked.

use super::*;

const GOULASH: &str = "400 g hovězí maso";

/// Goulash for four on Tuesday, and for the two adults on Wednesday.
fn goulash() -> Home {
    let home = Home::new();
    home.plan(1, Who::Family, GOULASH);
    home.plan(2, Who::Two, "");
    home
}

fn left_foods(home: &Home) -> Vec<String> {
    let today = Home::day(home.today);
    crate::leftover::note(&home.store, today).expect("noted");
    let left = home.store.left_foods().expect("foods").into_iter();
    left.map(|food| food.name).collect()
}

#[test]
fn both_evenings_are_shopped_for_once() {
    let home = goulash();
    assert_eq!(home.lines(0), ["hovězí maso 400 g BUY"]);
    let undo = home.twice(1, None);
    assert_eq!(home.lines(0), ["hovězí maso 600 g BUY"]);
    assert_eq!(home.items(0)[0].days, [Home::day(1)]);
    // Guests on either evening are counted.
    home.cook_for(2, 4);
    assert_eq!(home.lines(0), ["hovězí maso 800 g BUY"]);
    home.cook_for(1, 6);
    assert_eq!(home.lines(0), ["hovězí maso 1 kg BUY"]);
    home.cook_for(1, 4);
    home.plan(2, Who::Two, "");
    assert_eq!(home.lines(0), ["hovězí maso 400 g BUY"]);
    // Somebody else changed the days since.
    let today = Home::day(home.today);
    let late = home
        .store
        .atomically(|store| changing::change(store, today, |store| put_back(store, &undo, today)));
    assert!(matches!(late, Err(AppError::Conflict(_))));
}

#[test]
fn only_the_difference_is_asked_for_once_some_is_bought() {
    for (is_put_away, state) in [(false, "BASKET"), (true, "HOME")] {
        let mut home = goulash();
        home.buy(0, "hovězí maso");
        if is_put_away {
            home.put_away(0);
        }
        let there = |grams: i32| format!("hovězí maso {grams} g {state}");
        let undo = home.twice(1, None);
        assert_eq!(
            home.lines(0),
            ["hovězí maso 200 g BUY".to_owned(), there(400)]
        );
        home.put_back(&undo);
        assert_eq!(home.lines(0), [there(400)]);
        home.twice(1, None);
        home.buy(0, "hovězí maso");
        assert!(!home.lines(0).iter().any(|line| line.ends_with("BUY")));
        // Without the other evening some of it is left, and somebody asks about it.
        assert_eq!(left_foods(&home), [] as [&str; 0]);
        home.plan(2, Who::Two, "");
        assert!(!home.lines(0).iter().any(|line| line.ends_with("BUY")));
        assert_eq!(left_foods(&home), ["hovězí maso"]);
    }
}

#[test]
fn what_they_have_for_one_evening_is_not_there_for_the_other() {
    let mut home = goulash();
    home.have(0, "hovězí maso");
    assert_eq!(home.lines(0), ["hovězí maso 400 g HAD"]);
    home.twice(1, None);
    assert_eq!(
        home.lines(0),
        ["hovězí maso 200 g BUY", "hovězí maso 400 g HAD"]
    );
    // Said of both it holds for both, also when more come.
    home.have(0, "hovězí maso");
    assert_eq!(home.lines(0), ["hovězí maso 600 g HAD"]);
    home.cook_for(2, 6);
    assert_eq!(home.lines(0), ["hovězí maso 1 kg HAD"]);
}

#[test]
fn food_somebody_typed_does_for_two_dinners_when_it_is_eaten_twice() {
    // Meat is believed for one dinner.
    let home = goulash();
    home.say("hovězí maso");
    assert_eq!(home.lines(0), ["hovězí maso 400 g HOME"]);
    home.twice(1, None);
    assert_eq!(
        home.lines(0),
        ["hovězí maso 200 g BUY", "hovězí maso 400 g HOME"]
    );
}

#[test]
fn what_is_cooked_is_eaten_once_whatever_becomes_of_the_other_evening() {
    for is_changed in [false, true] {
        let mut home = goulash();
        home.twice(1, None);
        home.buy(0, "hovězí maso");
        home.put_away(0);
        // It is cooked on Tuesday. On Wednesday they go out instead, or guests come.
        home.today = 2;
        if is_changed {
            home.plan(2, Who::Nobody, "");
        } else {
            home.cook_for(2, 8);
        }
        assert_eq!(left_foods(&home), [] as [&str; 0], "{is_changed}");
        home.plan(3, Who::Two, GOULASH);
        assert_eq!(home.lines(0), ["hovězí maso 200 g BUY"], "{is_changed}");
    }
}

#[test]
fn the_food_for_both_goes_along_to_another_week() {
    let mut home = goulash();
    home.twice(1, None);
    home.buy(0, "hovězí maso");
    let undo = home.swap(1, 7);
    assert_eq!(home.lines(0), [] as [&str; 0]);
    let needed: Vec<Date> = home
        .items(1)
        .iter()
        .flat_map(|item| item.days.clone())
        .collect();
    assert_eq!(needed, [Home::day(7)]);
    let plan = home.planned(8).expect("a day");
    assert_eq!(plan.twice, Twice::Again(Home::day(7)));
    home.put_back(&undo);
    assert_eq!(home.planned(8).expect("a day").meal_id, None);
    assert_eq!(home.lines(0), ["hovězí maso 600 g HOME"]);
}

#[test]
fn the_dinner_in_the_way_takes_its_food_along() {
    let mut home = goulash();
    home.plan(2, Who::Two, "200 g losos");
    home.buy(0, "losos");
    home.put_away(0);
    let undo = home.twice(1, Some(4));
    assert_eq!(home.lines(0), ["hovězí maso 600 g BUY", "losos 100 g HOME"]);
    assert!(home.planned(4).is_some_and(|day| day.meal_id.is_some()));
    home.put_back(&undo);
    assert_eq!(home.lines(0), ["hovězí maso 400 g BUY", "losos 100 g HOME"]);
}

#[test]
fn the_recipe_is_for_both_evenings_on_the_day_it_is_cooked() {
    let home = goulash();
    home.twice(1, None);
    let settings = home.store.settings().expect("settings");
    let portions = |offset| settings.portions_on(&home.planned(offset).expect("a day"));
    assert_eq!((portions(1), portions(2)), (6.0, 2.0));
}

#[test]
fn what_they_have_goes_along_and_comes_back() {
    let mut home = goulash();
    home.twice(1, None);
    home.have(0, "hovězí maso");
    let undo = home.swap(1, 7);
    assert_eq!(home.lines(1), ["hovězí maso 600 g HAD"]);
    home.put_back(&undo);
    assert_eq!(home.lines(0), ["hovězí maso 600 g HAD"]);
}
