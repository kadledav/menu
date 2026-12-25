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

#[test]
fn a_dinner_that_went_without_had_what_another_one_did_not_need() {
    const CREAM: &str = "200 ml smetana";
    let mut home = Home::new();
    home.plan(0, Who::Family, CREAM);
    home.buy(0, "smetana");
    home.plan(1, Who::Family, CREAM);
    let mark = home.buy(0, "smetana");
    home.today = 2;
    home.plan(3, Who::Family, CREAM);
    // Nobody bought any for Tuesday, and then nobody cooked on Monday.
    home.untick(0, "smetana", &[&mark]);
    assert_eq!(home.lines(0), ["smetana 200 ml BUY"]);
    let meal = home.planned(0).and_then(|day| day.meal_id);
    let uncooked =
        |kind: &str, day| json!({ "kind": kind, "date": Home::day(day), "meal_id": meal });
    home.send(uncooked("uncooked", 0));
    assert_eq!(home.lines(0), ["smetana 200 ml BUY"]);
    // When nobody cooked on Tuesday either, the one that was bought is there.
    home.send(uncooked("uncooked", 1));
    assert_eq!(home.lines(0), ["smetana 200 ml BASKET"]);
}

#[test]
fn a_dinner_may_have_what_is_left_of_the_basket_it_was_charged_to() {
    let mut home = Home::new();
    home.plan(7, Who::Family, "1 brokolice");
    let first = home.buy(1, "brokolice");
    home.plan(8, Who::Family, "1 brokolice");
    home.buy(1, "brokolice");
    home.plan(1, Who::Family, "1 brokolice");
    let mark = home.buy(0, "brokolice");
    home.today = 2;
    // Tuesday had one of those for the next week instead.
    home.untick(0, "brokolice", &[&mark]);
    assert_eq!(home.lines(1), ["brokolice 1× BUY", "brokolice 1× BASKET"]);
    // One of them was not bought either, so it had the other one.
    home.untick(1, "brokolice", &[&first]);
    assert_eq!(home.lines(1), ["brokolice 2× BUY"]);
}

#[test]
fn a_dinner_had_what_was_there_before_what_was_bought_later() {
    let mut home = Home::new();
    home.plan(1, Who::Family, "1 brokolice");
    let mark = home.buy(0, "brokolice");
    home.plan(14, Who::Family, "1 brokolice");
    home.buy(2, "brokolice");
    home.today = 3;
    home.plan(7, Who::Family, "1 brokolice");
    home.buy(1, "brokolice");
    home.untick(0, "brokolice", &[&mark]);
    assert_eq!(home.lines(1), ["brokolice 1× BASKET"]);
    assert_eq!(home.lines(2), ["brokolice 1× BUY"]);
}

#[test]
fn a_dinner_that_went_without_long_ago_still_had_what_comes_back() {
    let mut home = Home::new();
    home.plan(1, Who::Family, "1 brokolice");
    let mark = home.buy(0, "brokolice");
    home.plan(13, Who::Family, "1 brokolice");
    home.buy(1, "brokolice");
    home.today = 14;
    home.untick(0, "brokolice", &[&mark]);
    // Only one was bought, and then nobody cooked it on the second Sunday.
    home.today = 16;
    let meal = home.planned(13).and_then(|day| day.meal_id);
    home.send(json!({ "kind": "uncooked", "date": Home::day(13), "meal_id": meal }));
    home.plan(17, Who::Family, "1 brokolice");
    assert_eq!(home.lines(2), ["brokolice 1× BUY"]);
}

#[test]
fn a_later_plan_does_not_change_where_a_dinner_had_its_food_from() {
    let mut home = Home::new();
    home.plan(1, Who::Family, "1 brokolice");
    home.buy(0, "brokolice");
    home.put_away(0);
    home.plan(1, Who::Nobody, "");
    home.today = 13;
    // One waits in the kitchen until the third Tuesday, the other one is bought for Saturday.
    home.plan(14, Who::Family, "1 brokolice");
    home.plan(19, Who::Family, "1 brokolice");
    home.buy(2, "brokolice");
    home.plan(19, Who::Nobody, "");
    assert_eq!(home.lines(2), ["brokolice 1× BASKET"]);
    // So on Monday they cook from the basket.
    home.today = 15;
    home.plan(18, Who::Family, "1 brokolice");
    assert_eq!(home.lines(2), ["brokolice 1× BUY"]);
}

#[test]
fn a_basket_that_the_next_week_ate_from_has_no_more_than_was_bought() {
    const BROCCOLI: &str = "1 brokolice";
    let mut home = Home::new();
    home.plan(4, Who::Family, BROCCOLI);
    let first = home.buy(0, "brokolice");
    home.plan(5, Who::Family, BROCCOLI);
    home.buy(0, "brokolice");
    home.plan(7, Who::Family, BROCCOLI);
    home.plan(8, Who::Family, BROCCOLI);
    let mark = home.buy(1, "brokolice");
    home.plan(4, Who::Nobody, "");
    home.plan(5, Who::Nobody, "");
    home.today = 9;
    home.plan(10, Who::Family, BROCCOLI);
    // The dinners of Monday and Tuesday had those of the week before.
    home.untick(1, "brokolice", &[&mark]);
    assert_eq!(home.lines(1), ["brokolice 1× BUY"]);
    // One of them nobody bought, so one dinner went without.
    home.untick(0, "brokolice", &[&first]);
    assert_eq!(home.lines(1), ["brokolice 1× BUY"]);
    let meal = home.planned(7).and_then(|day| day.meal_id);
    home.send(json!({ "kind": "uncooked", "date": Home::day(7), "meal_id": meal }));
    assert_eq!(home.lines(1), ["brokolice 1× BUY"]);
}

/// Nobody bought what the dinner of a day was thought to be cooked from, and it was not cooked.
fn untick_and_call_off(home: &mut Home, offset: i32, key: &str, mark: &str) {
    home.untick(0, key, &[mark]);
    let meal = home.planned(offset).and_then(|day| day.meal_id);
    home.send(json!({ "kind": "uncooked", "date": Home::day(offset), "meal_id": meal }));
}

#[test]
fn what_a_dinner_went_without_does_not_come_back() {
    let mut home = Home::new();
    home.plan(1, Who::Family, "200 g sýr");
    let mark = home.buy(0, "sýr");
    home.today = 3;
    untick_and_call_off(&mut home, 1, "sýr", &mark);
    home.plan(4, Who::Family, "sýr");
    assert_eq!(home.lines(0), ["sýr BUY"]);
}

#[test]
fn a_spoon_is_not_there_after_a_dinner_that_went_without() {
    let mut home = Home::new();
    home.plan(1, Who::Family, "100 g máslo");
    let mark = home.buy(0, "máslo");
    home.today = 3;
    untick_and_call_off(&mut home, 1, "máslo", &mark);
    home.plan(8, Who::Family, "1 lžíce máslo");
    assert_eq!(home.lines(1), ["máslo BUY"]);
}

#[test]
fn a_dinner_that_went_without_had_what_lay_in_a_basket_that_was_filled_again() {
    const BROCCOLI: &str = "1 brokolice";
    let mut home = Home::new();
    home.plan(0, Who::Family, BROCCOLI);
    home.buy(0, "brokolice");
    home.today = 1;
    home.put_away(0);
    home.plan(1, Who::Family, BROCCOLI);
    let mark = home.buy(0, "brokolice");
    home.today = 2;
    home.untick(0, "brokolice", &[&mark]);
    home.plan(3, Who::Family, BROCCOLI);
    home.buy(0, "brokolice");
    // Nobody cooked on Monday, so Tuesday had that one. The basket has only what is new.
    let meal = home.planned(0).and_then(|day| day.meal_id);
    home.send(json!({ "kind": "uncooked", "date": Home::day(0), "meal_id": meal }));
    home.plan(4, Who::Family, BROCCOLI);
    assert_eq!(home.lines(0), ["brokolice 1× BUY", "brokolice 1× BASKET"]);
}
