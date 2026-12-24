//! Ticks that are taken back after a dinner was cooked from them: nobody bought that, so
//! the dinner had what else was there.

use super::*;

const PASTA: &str = "400 g těstoviny";

/// Pasta for Thursday and for the next Monday, both ticked.
fn two_weeks() -> (Home, String) {
    let mut home = Home::new();
    home.plan(3, Who::Family, PASTA);
    home.plan(7, Who::Family, PASTA);
    home.buy(1, "těstoviny");
    let mark = home.buy(0, "těstoviny");
    (home, mark)
}

#[test]
fn a_dinner_had_what_was_ticked_for_the_next_week() {
    let (mut home, mark) = two_weeks();
    home.today = 4;
    home.untick(0, "těstoviny", &[&mark]);
    assert_eq!(home.lines(0), [] as [&str; 0]);
    assert_eq!(home.lines(1), ["těstoviny 400 g BUY"]);
}

#[test]
fn a_dinner_had_a_part_of_what_is_at_home() {
    // Rice came home when its dinner moved to the next week, and more of it was ticked.
    let mut home = Home::new();
    home.plan(5, Who::Family, "400 g rýže");
    home.buy(0, "rýže");
    home.swap(5, 8);
    home.plan(7, Who::Family, "480 g rýže");
    let mark = home.buy(1, "rýže");
    home.plan(7, Who::Nobody, "");
    home.today = 9;
    home.untick(1, "rýže", &[&mark]);
    home.plan(9, Who::Family, "600 g rýže");
    assert_eq!(home.lines(1), ["rýže 600 g BUY"]);
}

#[test]
fn a_wrong_line_that_is_unticked_at_once_changes_nothing_else() {
    let (mut home, mark) = two_weeks();
    // Also on the day of the dinner.
    home.today = 3;
    home.untick(0, "těstoviny", &[&mark]);
    assert_eq!(home.lines(0), ["těstoviny 400 g BUY"]);
    assert_eq!(home.lines(1), ["těstoviny 400 g BASKET"]);
    // After a dinner that had another part of the same basket.
    home.buy(0, "těstoviny");
    home.today = 4;
    home.plan(5, Who::Family, PASTA);
    let mark = home.buy(0, "těstoviny");
    home.untick(0, "těstoviny", &[&mark]);
    assert_eq!(home.lines(0), ["těstoviny 400 g BUY"]);
    assert_eq!(home.lines(1), ["těstoviny 400 g BASKET"]);
}

#[test]
fn what_nobody_bought_does_not_come_back_from_a_dinner_that_was_not_cooked() {
    let (mut home, mark) = two_weeks();
    home.today = 4;
    let meal = home.planned(3).and_then(|day| day.meal_id);
    home.untick(0, "těstoviny", &[&mark]);
    home.send(json!({
        "kind": "uncooked", "date": Home::day(3), "meal_id": meal, "to": null
    }));
    let lines = home.lines(1);
    let is_there_twice = lines.iter().any(|line| line.contains("800 g"));
    assert!(!is_there_twice, "{lines:?}");
    home.plan(5, Who::Family, PASTA);
    let asked = [home.lines(0), home.lines(1)].concat();
    assert!(asked.iter().any(|line| line.ends_with("BUY")), "{asked:?}");
}

#[test]
fn what_a_dinner_ate_is_known_also_when_the_rest_is_gone() {
    let (mut home, mark) = two_weeks();
    home.plan(14, Who::Family, PASTA);
    home.buy(2, "těstoviny");
    home.put_away(1);
    home.today = 4;
    // Somebody removes in the kitchen what was for Monday.
    let food = home.store.pantry().expect("a pantry").remove(0);
    let removed = home.store.remove_from_pantry(food.id, food.revision);
    removed.expect("removed");
    home.untick(0, "těstoviny", &[&mark]);
    assert_eq!(home.lines(1), ["těstoviny 400 g BUY"]);
    assert_eq!(home.lines(2), ["těstoviny 400 g BUY"]);
}

#[test]
fn a_dinner_goes_on_to_the_next_basket_when_that_one_is_taken_back_too() {
    let mut home = Home::new();
    for day in [3, 7, 8, 14] {
        home.plan(day, Who::Family, PASTA);
    }
    let marks = [0, 1, 2].map(|week| home.buy(week, "těstoviny"));
    home.today = 4;
    home.untick(0, "těstoviny", &[&marks[0]]);
    let lines = ["těstoviny 400 g BUY", "těstoviny 400 g BASKET"];
    assert_eq!(home.lines(1), lines);
    // Only what was ticked for the last week was bought.
    home.untick(1, "těstoviny", &[&marks[1]]);
    assert_eq!(home.lines(1), ["těstoviny 800 g BUY"]);
    assert_eq!(home.lines(2), ["těstoviny 400 g BUY"]);
}
