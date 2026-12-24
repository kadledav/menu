//! Food that somebody only says is at home, and "Koupit" and "Ještě je" on the list.

use serde_json::json;

use super::{Home, assert_agrees};
use crate::shopping::{list, note_eaten};
use crate::stock::{self, StockedFood};
use crate::store::Who;

impl Home {
    pub(super) fn say(&self, name: &str) {
        let today = Self::day(self.today);
        note_eaten(&self.store, today).expect("noted");
        stock::say(&self.store, [name].into_iter(), today).expect("said");
    }

    /// Plans the same dinner for some days.
    fn plan_all(&self, days: impl IntoIterator<Item = i32>, ingredients: &str) {
        for day in days {
            self.plan(day, Who::Family, ingredients);
        }
    }

    pub(super) fn stamp(&self) -> i64 {
        self.store.last_change().expect("a number")
    }

    /// "Koupit" on a line of what is at home, on a phone that saw the list at `stamp`.
    pub(super) fn run_out(&mut self, key: &str, stamp: i64) -> String {
        let (mark, refused) = self.try_to_run_out(key, stamp);
        assert_eq!(refused, None);
        mark
    }

    /// The same when it may be too late; also tells why.
    pub(super) fn try_to_run_out(&mut self, key: &str, stamp: i64) -> (String, Option<String>) {
        self.try_to_send(json!({ "kind": "buy", "key": key, "stamp": stamp }))
    }

    /// "Ještě je" on the line of what is to be bought.
    pub(super) fn still(&mut self, week: i32, name: &str) -> String {
        let line = self.to_buy(week, name);
        self.send(json!({ "kind": "still", "key": line.key, "name": name, "days": line.days }))
    }

    /// The food as the page of what is at home shows it.
    fn food(&self, name: &str) -> Option<StockedFood> {
        let foods = stock::foods(&self.store, Self::day(self.today)).expect("foods");
        foods.into_iter().find(|food| food.name == name)
    }
}

const EGGS: &str = "4 vejce";

#[test]
fn typed_food_does_for_four_dinners() {
    let mut home = Home::new();
    home.say("vejce");
    home.plan_all(0..5, EGGS);
    assert_eq!(home.lines(0), ["vejce 4× BUY", "vejce 16× HOME"]);
    assert!(home.to_buy(0, "vejce").maybe_home);
    let food = home.food("vejce").expect("eggs");
    assert_eq!(
        (food.said_for, food.always, food.waits),
        (Some(4), false, false)
    );
    home.today = 3;
    assert_eq!(home.food("vejce").expect("eggs").said_for, Some(1));
    assert_agrees(&home, &[], "the fourth dinner");
    home.today = 4;
    assert_agrees(&home, &["vejce"], "the fifth dinner");
    let food = home.food("vejce").expect("eggs");
    assert!(food.likely_gone);
}

#[test]
fn a_spoon_takes_nothing_of_typed_food() {
    let home = Home::new();
    home.say("med");
    home.plan_all(0..6, "1 lžíce med");
    assert_eq!(home.lines(0), ["med HOME"]);
}

#[test]
fn typed_food_is_doubted_after_a_time_that_fits_it() {
    for (name, days) in [
        ("vejce", 14),
        ("mléko", 14),
        ("neznámá věc", 14),
        ("rýže", 60),
        ("mražený hrášek", 60),
        ("kuřecí prsa", 3),
    ] {
        let mut home = Home::new();
        home.say(name);
        let ingredients = format!("200 g {name}");
        for (day, is_there) in [(days, true), (days + 1, false)] {
            home.today = day;
            home.plan_all([day], &ingredients);
            let missing = [name];
            assert_agrees(&home, &missing[usize::from(is_there)..], name);
            home.plan(day, Who::Nobody, "");
            let food = home.food(name).expect(name);
            assert_eq!(food.likely_gone, !is_there, "{name} on day {day}");
        }
        // It is not shown for ever.
        home.today = days + 14;
        assert!(home.food(name).is_some(), "{name}");
        home.today = days + 15;
        assert!(home.food(name).is_none(), "{name}");
    }
}

#[test]
fn staples_that_somebody_types_are_there_for_good() {
    let mut home = Home::new();
    home.say("sladká paprika");
    home.today = 300;
    home.plan(300, Who::Family, "2 lžíce paprika sladká");
    assert_agrees(&home, &[], "paprika");
    assert!(home.food("sladká paprika").expect("paprika").always);
}

#[test]
fn confirmed_food_starts_again() {
    let mut home = Home::new();
    home.say("vejce");
    home.plan_all(0..8, EGGS);
    home.today = 5;
    let eggs = home.food("vejce").expect("eggs");
    assert!(eggs.likely_gone);
    let today = Home::day(5);
    note_eaten(&home.store, today).expect("noted");
    stock::change(&home.store, eggs.id, eggs.revision, None, true, today).expect("confirmed");
    assert_eq!(home.lines(0), ["vejce 8× HOME"]);
    assert_eq!(home.food("vejce").expect("eggs").said_for, Some(4));
    // Typed once more it is no less than it was.
    home.today = 6;
    home.say("vejce");
    assert_eq!(home.food("vejce").expect("eggs").said_for, Some(4));
}

#[test]
fn what_is_typed_next_to_a_purchase_takes_nothing_from_it() {
    let mut home = Home::new();
    home.plan_all(0..6, EGGS);
    home.buy(0, "vejce");
    home.put_away(0);
    home.say("vejce");
    assert_eq!(home.lines(0), ["vejce 24× HOME"]);
    // And the other way round: it does for the dinners of both.
    let mut home = Home::new();
    home.say("vejce");
    home.plan_all(0..6, EGGS);
    home.buy(0, "vejce");
    home.put_away(0);
    assert_eq!(home.lines(0), ["vejce 24× HOME"]);
    home.plan_all([6], EGGS);
    assert_eq!(home.lines(0), ["vejce 4× BUY", "vejce 24× HOME"]);
    // Two of the six dinners have what was bought.
    assert_eq!(home.food("vejce").expect("eggs").said_for, Some(4));
}

#[test]
fn food_that_ran_out_is_to_be_bought_and_back() {
    for name in ["vejce", "hladká mouka"] {
        let mut home = Home::new();
        home.say(name);
        home.plan_all([1, 2], &format!("200 g {name}"));
        let lines = home.lines(0);
        let key = home.items(0)[0].key.clone();
        let stamp = home.stamp();
        let mark = home.run_out(&key, stamp);
        assert_eq!(home.lines(0), [format!("{name} 400 g BUY")]);
        assert!(!home.to_buy(0, name).maybe_home, "{name}");
        assert!(home.food(name).is_none());
        // The other phone says so, too: it is so until both take it back.
        let other = home.run_out(&key, stamp);
        home.untick(0, name, &[&mark]);
        assert_eq!(home.lines(0), [format!("{name} 400 g BUY")]);
        home.untick(0, name, &[&other]);
        assert_eq!(home.lines(0), lines, "{name}");
    }
}

#[test]
fn what_was_bought_meanwhile_did_not_run_out() {
    for is_put_away in [false, true] {
        let mut home = Home::new();
        home.say("vejce");
        home.plan_all(0..6, EGGS);
        let stamp = home.stamp();
        home.buy(0, "vejce");
        if is_put_away {
            home.put_away(0);
        }
        let (mark, refused) = home.try_to_run_out("vejce", stamp);
        // Whoever was without a signal hears that it came too late.
        assert_eq!(refused.is_some(), is_put_away);
        let lines = match is_put_away {
            true => vec!["vejce 24× HOME"],
            // Only what they thought to have at home has to be bought.
            false => vec!["vejce 16× BUY", "vejce 8× BASKET"],
        };
        assert_eq!(home.lines(0), lines);
        home.untick(0, "vejce", &[&mark]);
        let lines = match is_put_away {
            true => vec!["vejce 24× HOME"],
            false => vec!["vejce 8× BASKET", "vejce 16× HOME"],
        };
        assert_eq!(home.lines(0), lines);
    }
}

#[test]
fn what_was_eaten_before_it_was_put_away_still_ran_out() {
    let mut home = Home::new();
    home.plan_all([0], "300 g rýže");
    home.buy(0, "rýže");
    home.today = 1;
    home.say("rýže");
    home.plan_all([4], "300 g rýže");
    let stamp = home.stamp();
    home.put_away(0);
    assert_eq!(home.lines(0), ["rýže 300 g HOME"]);
    home.run_out("ryz", stamp);
    assert_eq!(home.lines(0), ["rýže 300 g BUY"]);
}

/// They have `typed` for four dinners by what somebody typed. A part of what the fifth
/// one needs is in the basket.
fn guests_come(typed: &str, needed: &str) -> Home {
    let mut home = Home::new();
    home.say(typed);
    home.plan_all(0..5, &format!("200 g {needed}"));
    home.buy(0, needed);
    home.plan(4, Who::Family, &format!("1000 g {needed}"));
    home
}

#[test]
fn putting_away_a_part_leaves_the_rest_to_buy() {
    let mut home = guests_come("mrkev", "mrkev");
    assert_eq!(
        home.lines(0),
        ["mrkev 800 g BUY", "mrkev 200 g BASKET", "mrkev 800 g HOME"]
    );
    home.put_away(0);
    assert_eq!(home.lines(0), ["mrkev 800 g BUY", "mrkev 1 kg HOME"]);
    // Nor does it change when days pass.
    home.today = 2;
    note_eaten(&home.store, Home::day(2)).expect("noted");
    assert_eq!(home.lines(0), ["mrkev 800 g BUY", "mrkev 600 g HOME"]);
    // Bought on top and put away, it is all there.
    home.buy(0, "mrkev");
    home.put_away(0);
    assert_eq!(home.lines(0), ["mrkev 1,4 kg HOME"]);
}

#[test]
fn a_purchase_under_a_plainer_name_is_kept_apart_too() {
    let home = guests_come("červená cibule", "cibule");
    assert_eq!(home.lines(0)[0], "cibule 800 g BUY");
    home.put_away(0);
    assert_eq!(home.lines(0)[0], "cibule 800 g BUY");
}

#[test]
fn meat_put_away_next_to_typed_meat_is_kept_apart_too() {
    let mut home = Home::new();
    home.say("kuřecí prsa");
    home.plan_all([0, 1], "200 g kuřecí prsa");
    home.buy(0, "kuřecí prsa");
    home.plan(1, Who::Family, "1000 g kuřecí prsa");
    assert_eq!(home.lines(0)[0], "kuřecí prsa 800 g BUY");
    home.put_away(0);
    assert_eq!(home.lines(0)[0], "kuřecí prsa 800 g BUY");
}

/// One piece of typed chicken is for one dinner of the next three days, and what is
/// bought for a later one is not more than what it says.
#[test]
fn typed_and_bought_meat_do_for_no_bigger_dinner_later() {
    for is_typed_first in [true, false] {
        let mut home = Home::new();
        let say = |home: &Home| home.say("kuřecí prsa");
        if is_typed_first {
            say(&home);
        }
        home.plan_all([6], "150 g kuřecí prsa");
        home.buy(0, "kuřecí prsa");
        home.put_away(0);
        if !is_typed_first {
            say(&home);
        }
        home.plan(7, Who::Family, "300 g kuřecí prsa");
        assert_eq!(home.lines(1), ["kuřecí prsa 300 g BUY"]);
        assert_eq!(home.lines(0), ["kuřecí prsa 150 g HOME"]);
        // What Sunday leaves is still a part of it.
        home.plan(6, Who::Nobody, "");
        assert_eq!(home.lines(1)[0], "kuřecí prsa 150 g BUY");
        home.today = 7;
        assert_agrees(&home, &["kuřecí prsa"], "Monday");
    }
}

#[test]
fn old_meat_next_to_fresh_one_stays_old() {
    let mut home = Home::new();
    home.say("kuřecí prsa");
    home.plan_all([7], "200 g kuřecí prsa");
    home.today = 4;
    home.buy(1, "kuřecí prsa");
    home.say("kuřecí prsa");
    home.put_away(1);
    // Monday is called off. What is ticked for Sunday makes that piece no fresher, nor
    // does putting it away.
    home.plan(7, Who::Nobody, "");
    home.plan(12, Who::Family, "200 g kuřecí prsa");
    home.buy(1, "kuřecí prsa");
    home.plan(13, Who::Family, "200 g kuřecí prsa");
    assert_eq!(home.lines(1)[0], "kuřecí prsa 200 g BUY");
    home.put_away(1);
    assert_eq!(home.lines(1)[0], "kuřecí prsa 200 g BUY");
}

#[test]
fn frozen_meat_is_not_forgotten_when_more_is_put_away() {
    let mut home = Home::new();
    home.plan_all([0], "200 g kuřecí prsa");
    home.buy(0, "kuřecí prsa");
    home.put_away(0);
    home.plan(0, Who::Nobody, "");
    home.say("kuřecí prsa");
    let chicken = home.food("kuřecí prsa").expect("chicken");
    let frozen = home.store.mark_in_pantry(chicken.id, false, true);
    frozen.expect("frozen");
    home.today = 14;
    home.plan_all([14, 15, 16], "200 g kuřecí prsa");
    assert_eq!(home.lines(2)[0], "kuřecí prsa 200 g BUY");
    home.buy(2, "kuřecí prsa");
    home.put_away(2);
    assert_eq!(home.lines(2), ["kuřecí prsa 600 g HOME"]);
}

#[test]
fn a_purchase_does_not_make_typed_food_last_longer() {
    let mut home = Home::new();
    home.say("mrkev");
    home.plan_all([0, 1, 2, 3, 13], "200 g mrkev");
    home.buy(1, "mrkev");
    for day in 0..4 {
        home.plan(day, Who::Nobody, "");
    }
    home.plan(20, Who::Family, "200 g mrkev");
    let lines = home.lines(2);
    assert_eq!(lines, ["mrkev 200 g BUY"]);
    home.put_away(1);
    // What nobody needs any more on the 13th does for one that comes later.
    assert_eq!(home.lines(1), ["mrkev 200 g HOME"]);
    assert_eq!(home.lines(2), lines);
}

#[test]
fn a_dinner_that_moves_takes_its_part_along() {
    let mut home = Home::new();
    home.say("mrkev");
    home.plan_all(0..5, "200 g mrkev");
    home.buy(0, "mrkev");
    home.put_away(0);
    // To the next week, where nothing is bought.
    home.swap(4, 9);
    assert_eq!(home.lines(1), ["mrkev 200 g HOME"]);
    home.plan(12, Who::Family, "200 g mrkev");
    assert_eq!(home.lines(1), ["mrkev 200 g BUY", "mrkev 200 g HOME"]);
}

#[test]
fn what_is_kept_apart_goes_with_the_food_and_comes_back() {
    let mut home = guests_come("mrkev", "mrkev");
    home.put_away(0);
    let lines = home.lines(0);
    let key = home.items(0)[0].key.clone();
    let mark = home.run_out(&key, home.stamp());
    assert_eq!(home.lines(0), ["mrkev 1,8 kg BUY"]);
    home.untick(0, "mrkev", &[&mark]);
    assert_eq!(home.lines(0), lines);
}

#[test]
fn a_spoon_bought_on_top_of_what_is_kept_is_not_asked_for_again() {
    let mut home = Home::new();
    home.say("vejce");
    home.plan_all([0, 1, 2, 3, 5], EGGS);
    home.buy(0, "vejce");
    home.put_away(0);
    // The one before takes some of those that are for the last dinner.
    home.plan(4, Who::Family, "vejce");
    home.plan(6, Who::Family, "vejce");
    assert_eq!(home.lines(0)[0], "vejce BUY");
    home.buy(0, "vejce");
    let lines = home.lines(0);
    assert!(lines.iter().all(|line| !line.ends_with("BUY")), "{lines:?}");
}

#[test]
fn what_was_always_there_is_so_again_also_when_it_is_put_away_late() {
    for (name, line) in [
        ("sůl", "sůl"),
        ("olej", "2 lžíce olej"),
        ("hladká mouka", "200 g hladká mouka"),
        ("mléko", "1 l mléko"),
    ] {
        let mut home = Home::new();
        stock::keep_always(&home.store, [name].into_iter(), Home::day(0)).expect("kept");
        home.plan_all([0], line);
        let key = home.items(0)[0].key.clone();
        home.run_out(&key, home.stamp());
        home.buy(0, name);
        home.today = 1;
        home.put_away(0);
        home.plan(2, Who::Family, line);
        assert!(home.food(name).expect(name).always, "{name}");
        assert!(home.lines(0).iter().all(|line| line.ends_with("HOME")));
    }
}

#[test]
fn a_pair_that_is_bought_brings_back_both() {
    let mut home = Home::new();
    home.say("sůl");
    home.say("pepř");
    home.plan_all([1], "sůl a pepř");
    let key = home.items(0)[0].key.clone();
    home.run_out(&key, home.stamp());
    assert_eq!(home.lines(0), ["sůl a pepř BUY"]);
    home.buy(0, "sůl a pepř");
    home.put_away(0);
    for name in ["sůl", "pepř"] {
        assert!(home.food(name).expect(name).always, "{name}");
    }
    assert!(home.food("sůl a pepř").is_none());
    // When only one of them was always there, the other is what was bought.
    let mut home = Home::new();
    home.say("sůl");
    home.plan_all([1], "sůl a pepř");
    home.run_out("sul", home.stamp());
    home.buy(0, "sůl a pepř");
    home.put_away(0);
    assert!(home.food("sůl").expect("salt").always);
    assert_eq!(home.lines(0), ["sůl a pepř HOME"]);
}

/// What the card over the list asks about.
fn asked_about(home: &Home) -> Vec<String> {
    let list = list(&home.store, Home::day(0), Home::day(home.today));
    list.expect("a list").staples
}

#[test]
fn a_line_that_is_always_at_home_is_an_answer_too() {
    let mut home = Home::new();
    home.plan_all([1], "sůl\nkmín");
    assert_eq!(asked_about(&home), ["kmín", "sůl"]);
    let salt = home.to_buy(0, "sůl");
    home.send(json!({ "kind": "always", "key": salt.key, "name": salt.name }));
    let salt = home.food("sůl").expect("salt");
    let removed = home.store.remove_from_pantry(salt.id, salt.revision);
    removed.expect("removed");
    assert_eq!(asked_about(&home), ["kmín"]);
}

#[test]
fn a_spice_with_a_long_name_does_not_spoil_the_answer() {
    let home = Home::new();
    let long = format!("koření na {}", "velmi ".repeat(15) + "dobré maso");
    home.plan_all([1], &format!("sůl\n{long}"));
    assert_eq!(asked_about(&home), ["sůl"]);
    assert!(home.lines(0).iter().any(|line| line.starts_with("koření")));
}

#[test]
fn undo_that_comes_late_brings_back_all_of_it() {
    let mut home = Home::new();
    home.plan_all([3], "300 g rýže");
    home.buy(0, "rýže");
    home.put_away(0);
    let mark = home.run_out("ryz", home.stamp());
    // Cooked from another one, which is still in the basket.
    home.plan_all([0], "300 g rýže");
    home.buy(0, "rýže");
    home.today = 1;
    home.untick(0, "rýže", &[&mark]);
    home.plan_all([4], "300 g rýže");
    assert_eq!(home.lines(0), ["rýže 300 g BASKET", "rýže 300 g HOME"]);
}

#[test]
fn what_was_bought_and_spoiled_was_not_typed() {
    let mut home = Home::new();
    home.plan_all([1, 20], "1 l mléko");
    home.buy(0, "mléko");
    home.put_away(0);
    home.plan(1, Who::Nobody, "");
    home.today = 19;
    note_eaten(&home.store, Home::day(19)).expect("noted");
    assert!(!home.to_buy(2, "mléko").maybe_home);
}

#[test]
fn undo_leaves_alone_what_came_home_since() {
    let mut home = Home::new();
    home.say("vejce");
    home.plan_all(0..2, EGGS);
    let mark = home.run_out("vejce", home.stamp());
    home.buy(0, "vejce");
    home.put_away(0);
    home.untick(0, "vejce", &[&mark]);
    assert_eq!(home.lines(0), ["vejce 8× HOME"]);
    // It is what was bought, not what was typed.
    assert_eq!(home.food("vejce").expect("eggs").said_for, None);
}

#[test]
fn flour_that_ran_out_is_there_for_good_once_it_is_bought() {
    let mut home = Home::new();
    home.say("hladká mouka");
    home.plan_all([1], "200 g hladká mouka");
    home.run_out("hladk mouk", home.stamp());
    assert_eq!(home.lines(0), ["hladká mouka 200 g BUY"]);
    home.buy(0, "hladká mouka");
    home.put_away(0);
    assert!(home.food("hladká mouka").expect("flour").always);
    // Once only: whoever removes it has none.
    let flour = home.food("hladká mouka").expect("flour");
    home.store
        .remove_from_pantry(flour.id, flour.revision)
        .expect("removed");
    home.buy(0, "hladká mouka");
    home.put_away(0);
    assert!(!home.food("hladká mouka").expect("flour").always);
}

#[test]
fn food_that_is_still_there_does_for_the_whole_line() {
    let mut home = Home::new();
    home.say("vejce");
    home.today = 21;
    home.plan_all(21..27, EGGS);
    assert_eq!(home.lines(3), ["vejce 24× BUY"]);
    assert!(home.to_buy(3, "vejce").maybe_home);
    let mark = home.still(3, "vejce");
    // Not a line about the rest of it at once.
    assert_eq!(home.lines(3), ["vejce 24× HOME"]);
    assert_eq!(home.food("vejce").expect("eggs").said_for, Some(6));
    home.untick(3, "vejce", &[&mark]);
    assert_eq!(home.lines(3), ["vejce 24× BUY"]);
    assert!(home.to_buy(3, "vejce").maybe_home);
}

#[test]
fn a_dish_for_two_evenings_counts_twice_in_the_line() {
    let mut home = Home::new();
    home.say("vejce");
    home.today = 21;
    for cooked in [21, 23, 25] {
        home.plan_all([cooked], EGGS);
        home.twice(cooked, None);
    }
    assert_eq!(home.lines(3), ["vejce 24× BUY"]);
    home.still(3, "vejce");
    assert_eq!(home.lines(3), ["vejce 24× HOME"]);
    assert_eq!(home.food("vejce").expect("eggs").said_for, Some(6));
}

#[test]
fn a_spoon_for_the_last_dinner_of_the_line_is_left() {
    let mut home = Home::new();
    home.say("med");
    home.today = 21;
    home.plan_all(21..26, "100 g med");
    home.plan_all([27], "1 lžíce med");
    home.still(3, "med");
    assert_eq!(home.lines(3), ["med 500 g + trochu HOME"]);
}

#[test]
fn nobody_is_asked_whether_old_meat_is_still_there() {
    let mut home = Home::new();
    home.say("kuřecí prsa");
    home.today = 5;
    home.plan_all([5], "400 g kuřecí prsa");
    assert!(!home.to_buy(0, "kuřecí prsa").maybe_home);
    // Nor about what nobody ever had.
    home.plan_all([6], EGGS);
    assert!(!home.to_buy(0, "vejce").maybe_home);
}

#[test]
fn food_that_was_bought_meanwhile_is_not_only_said() {
    let mut home = Home::new();
    home.say("vejce");
    home.today = 21;
    home.plan_all([21], EGGS);
    let line = home.to_buy(3, "vejce");
    home.buy(3, "vejce");
    home.put_away(3);
    home.send(json!({ "kind": "still", "key": line.key, "name": "vejce", "days": line.days }));
    assert_eq!(home.food("vejce").expect("eggs").said_for, None);
}

#[test]
fn dinners_eaten_before_somebody_types_take_nothing_of_it() {
    let mut home = Home::new();
    home.plan_all(0..6, EGGS);
    home.today = 4;
    home.say("vejce");
    assert_eq!(home.food("vejce").expect("eggs").said_for, Some(4));
    assert_eq!(home.lines(0), ["vejce 8× HOME"]);
}
