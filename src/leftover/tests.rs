use jiff::civil::Date;

use super::*;
use crate::dates::monday_of;
use crate::moving::{Move, Shown, move_dinner};
use crate::planner::{find, revision};
use crate::shopping::{Seen, list, stock_bought, tick, untick};
use crate::store::{MealData, PlanDay, Twice, Who};

/// Wednesday; the dinners are planned from it on.
const TODAY: Date = jiff::civil::date(2026, 12, 23);
const MONDAY: Date = jiff::civil::date(2026, 12, 21);

struct Home(Store);

impl Home {
    fn new() -> Self {
        Self(Store::in_memory().expect("in-memory database"))
    }

    fn meal(&self, name: &str, ingredients: &str) -> i64 {
        let meal = MealData {
            name: name.to_owned(),
            servings: 2,
            minutes: None,
            kids_eat: true,
            ingredients: ingredients.to_owned(),
            steps: String::new(),
        };
        self.0.add_meal(&meal).expect("added")
    }

    fn shown(&self, offset: i32) -> Shown {
        let date = TODAY + offset.days();
        let plan = self.0.plan().expect("a plan");
        Shown {
            date,
            revision: revision(find(&plan, date)),
        }
    }

    fn plan(&self, offset: i32, meal_id: Option<i64>) {
        self.cook(offset, meal_id, None);
    }

    fn cook(&self, offset: i32, meal_id: Option<i64>, portions: Option<u32>) {
        let Shown { date, revision } = self.shown(offset);
        let day = PlanDay {
            date,
            who: Who::Two,
            meal_id,
            revision,
            portions,
            twice: Twice::No,
        };
        self.0.set_day(&day).expect("planned");
    }

    fn move_dinner(&self, from: i32, to: i32) {
        let wish = Move {
            from: self.shown(from),
            to: self.shown(to),
            nobody_cooks: false,
        };
        move_dinner(&self.0, &wish, TODAY).expect("moved");
    }

    /// Buys everything on the list of this week and may put it away.
    fn shop(&self, is_put_away: bool) {
        self.shop_on(0, is_put_away);
    }

    fn shop_on(&self, offset: i32, is_put_away: bool) {
        let today = TODAY + offset.days();
        let items = list(&self.0, MONDAY, today).expect("a list").items;
        let mut keys = HashSet::new();
        for item in items.iter().filter(|item| !item.at_home && !item.bought) {
            let seen = serde_json::from_value(serde_json::json!(item)).expect("a line");
            let mark = format!("tick {}", self.0.last_change().expect("a number"));
            assert!(self.0.note_change(&mark, today).expect("noted"));
            tick(&self.0, MONDAY, today, &seen, &mark).expect("ticked");
            keys.insert(item.key.clone());
        }
        if is_put_away {
            stock_bought(&self.0, MONDAY, today, &keys).expect("put away");
        }
    }

    /// What is asked about on the day, foods of one question as "a, b".
    fn asked(&self, offset: i32) -> Vec<String> {
        let questions = to_ask(&self.0, TODAY + offset.days()).expect("questions");
        let names = |foods: Vec<LeftFood>| -> Vec<String> {
            foods.into_iter().map(|food| food.name).collect()
        };
        let questions = questions.into_iter();
        questions.map(|foods| names(foods).join(", ")).collect()
    }

    fn note(&self) -> Vec<String> {
        note(&self.0, TODAY).expect("noted");
        self.asked(0)
    }

    fn answer(&self, key: &str, what: Answer) {
        let stamp = self.0.last_change().expect("a number");
        answer(&self.0, key, what, stamp, TODAY).expect("answered");
    }

    /// The lines for a food in the list of the week with that day, seen on `today`:
    /// how much of it and whether it is at home. What is still to be bought tells it all.
    fn listed(&self, name: &str, offset: i32, today: i32) -> Vec<(Option<String>, bool)> {
        let monday = monday_of(TODAY + offset.days());
        let list = list(&self.0, monday, TODAY + today.days()).expect("a list");
        let mut items = list.items;
        items.retain(|item| item.name == name);
        if items.iter().any(|item| !item.bought) {
            items.retain(|item| !item.bought);
        }
        let shown = items.into_iter();
        shown.map(|item| (item.quantity, item.at_home)).collect()
    }

    fn marked(&self) -> Vec<String> {
        let foods = self.0.pantry().expect("a pantry").into_iter();
        let marked = foods.filter(|food| food.use_up);
        marked.map(|food| food.name).collect()
    }
}

const CHICKEN: &str = "300 g kuřecí prsa\n200 g rýže\n1 cibule";

#[test]
fn meat_of_a_dinner_that_was_called_off_is_asked_about_once() {
    for is_put_away in [false, true] {
        let home = Home::new();
        let chicken = home.meal("Kuře na kari", CHICKEN);
        home.plan(0, Some(chicken));
        assert!(home.note().is_empty(), "nothing is bought");
        home.shop(is_put_away);
        assert!(home.note().is_empty(), "it has a dinner");

        // Rice and onions can wait.
        home.plan(0, None);
        assert_eq!(home.note(), ["kuřecí prsa"], "{is_put_away}");
        assert_eq!(home.asked(1), ["kuřecí prsa"]);
        assert!(home.asked(2).is_empty(), "nobody is asked for ever");

        home.answer("kurec prs", Answer::Soon);
        assert!(home.note().is_empty());
        assert_eq!(home.marked(), ["kuřecí prsa"]);
        // Whoever takes the mark off knows of it.
        let food = home.0.pantry().expect("a pantry").into_iter();
        for item in food.filter(|item| item.use_up) {
            let change = home
                .0
                .change_pantry(item.id, item.revision, Some(false), None);
            change.expect("changed");
        }
        assert!(home.note().is_empty());
    }
}

/// What a dinner needs of it, to be bought or at home.
fn chicken(is_at_home: bool) -> Vec<(Option<String>, bool)> {
    vec![(Some("300 g".to_owned()), is_at_home)]
}

const BREASTS: &str = "kuřecí prsa";

#[test]
fn what_is_gone_is_asked_for_and_what_is_frozen_is_not() {
    for is_put_away in [false, true] {
        for (said, is_there, is_marked) in [
            (Some(Answer::Soon), true, true),
            (Some(Answer::Frozen), true, false),
            (Some(Answer::Gone), false, false),
            // Nobody answered: a line too many is better than no dinner.
            (None, false, false),
        ] {
            let case = format!("{said:?}, {is_put_away}");
            let home = Home::new();
            let curry = home.meal("Kuře na kari", CHICKEN);
            home.plan(0, Some(curry));
            home.shop(is_put_away);
            home.plan(0, None);
            assert_eq!(home.note(), [BREASTS], "{case}");
            if let Some(said) = said {
                home.answer("kurec prs", said);
                assert!(home.note().is_empty(), "{case}");
            }
            assert_eq!(home.marked().len(), usize::from(is_marked), "{case}");
            home.plan(7, Some(curry));
            home.note();
            assert_eq!(home.listed(BREASTS, 7, 0), chicken(is_there), "{case}");
            assert_eq!(home.listed(BREASTS, 7, 5), chicken(is_there), "{case}");
            // It is asked about once, and what is frozen not even later.
            home.plan(7, None);
            assert!(home.note().is_empty() || said.is_none(), "{case}");
        }
    }
}

#[test]
fn frozen_meat_waits_for_a_dinner_of_the_next_month() {
    let home = Home::new();
    let curry = home.meal("Kuře na kari", CHICKEN);
    home.plan(0, Some(curry));
    home.shop(true);
    home.plan(0, None);
    home.note();
    home.answer("kurec prs", Answer::Frozen);
    home.plan(40, Some(curry));
    assert_eq!(home.listed(BREASTS, 40, 35), chicken(true));
    // Rice waits for two weeks only.
    assert_eq!(
        home.listed("rýže", 40, 35),
        [(Some("200 g".to_owned()), false)]
    );
}

#[test]
fn the_last_answer_holds_and_a_late_one_does_no_harm() {
    let home = Home::new();
    let curry = home.meal("Kuře na kari", CHICKEN);
    home.plan(0, Some(curry));
    home.shop(false);
    home.plan(0, None);
    assert_eq!(home.note(), [BREASTS]);
    home.answer("kurec prs", Answer::Soon);
    home.answer("kurec prs", Answer::Frozen);
    assert!(home.marked().is_empty());
    home.answer("kurec prs", Answer::Gone);
    home.answer("kurec prs", Answer::Soon);
    assert!(home.marked().is_empty());
    home.plan(1, Some(curry));
    assert!(home.note().is_empty());
    assert_eq!(home.listed(BREASTS, 1, 0), chicken(false));
    assert_eq!(home.listed("rýže", 1, 0).len(), 1);
    // Bought again and called off again, it is asked about again.
    home.shop(false);
    home.plan(1, None);
    assert_eq!(home.note(), [BREASTS]);
}

#[test]
fn what_is_gone_is_gone_though_a_dinner_was_planned_from_it() {
    for is_put_away in [false, true] {
        let home = Home::new();
        let curry = home.meal("Kuře na kari", CHICKEN);
        home.plan(0, Some(curry));
        home.shop(is_put_away);
        home.plan(0, None);
        assert_eq!(home.note(), [BREASTS]);
        // One phone answers and plans, the other one still shows the question.
        home.answer("kurec prs", Answer::Soon);
        home.plan(1, Some(curry));
        assert!(home.note().is_empty());
        assert_eq!(home.listed(BREASTS, 1, 0), chicken(true));
        home.answer("kurec prs", Answer::Gone);
        assert_eq!(home.listed(BREASTS, 1, 0), chicken(false), "{is_put_away}");
    }
}

#[test]
fn a_late_answer_throws_away_nothing_that_was_bought_since() {
    for is_put_away in [false, true] {
        let home = Home::new();
        let curry = home.meal("Kuře na kari", CHICKEN);
        home.plan(0, Some(curry));
        home.shop(false);
        home.plan(0, None);
        assert_eq!(home.note(), [BREASTS]);
        let asked = home.0.last_change().expect("a number");
        home.answer("kurec prs", Answer::Gone);
        home.plan(1, Some(curry));
        let late = |what| answer(&home.0, "kurec prs", what, asked, TODAY);
        // The same from the other phone.
        late(Answer::Gone).expect("nothing is left of it");
        home.shop(is_put_away);
        for what in [Answer::Gone, Answer::Soon, Answer::Frozen] {
            let refused = home.0.atomically(|_| late(what)).expect_err("told so");
            assert!(refused.to_string().contains(BREASTS), "{refused}");
        }
        let left = home.listed(BREASTS, 1, 0);
        assert_eq!(left, chicken(is_put_away), "{is_put_away}");
        assert!(home.marked().is_empty());
    }
}

#[test]
fn meat_that_is_only_ticked_does_for_no_dinner_many_days_later() {
    // From Wednesday to Saturday, and to Sunday.
    for (to, is_enough) in [(3, true), (4, false)] {
        let home = Home::new();
        let curry = home.meal("Kuře na kari", CHICKEN);
        home.plan(0, Some(curry));
        home.shop(false);
        home.plan(0, None);
        home.plan(to, Some(curry));
        assert_eq!(home.note().is_empty(), is_enough, "{to}");
        assert_eq!(home.listed(BREASTS, to, 0), chicken(false), "{to}");
        let items = list(&home.0, MONDAY, TODAY).expect("a list").items;
        let mut to_buy = items.iter().filter(|item| !item.bought && !item.at_home);
        let is_asked = to_buy.next().is_some_and(|item| item.name == BREASTS);
        assert_eq!(is_asked, !is_enough, "{to}");
        assert!(to_buy.next().is_none(), "{to}");
        if !is_enough {
            // The other piece is bought like anything else.
            home.shop(false);
            let items = list(&home.0, MONDAY, TODAY).expect("a list").items;
            let to_buy = items.iter().filter(|item| !item.bought && !item.at_home);
            assert_eq!(to_buy.count(), 0, "{to}");
        }
    }
}

#[test]
fn old_meat_in_the_basket_makes_no_dinner_cheaper() {
    let home = Home::new();
    home.plan(0, Some(home.meal("Kuře na kari", "300 g kuřecí prsa")));
    home.shop(false);
    // The first of them takes a part of it, for the other one it is too old.
    home.plan(0, Some(home.meal("Salát", "100 g kuřecí prsa")));
    home.plan(4, Some(home.meal("Řízky", "400 g kuřecí prsa")));
    let asked = [(Some("400 g".to_owned()), false)];
    assert_eq!(home.listed(BREASTS, 0, 0), asked);
    home.shop(false);
    let items = list(&home.0, MONDAY, TODAY).expect("a list").items;
    assert!(items.iter().all(|item| item.bought), "{items:?}");
}

#[test]
fn putting_meat_away_makes_it_no_fresher() {
    let home = Home::new();
    let curry = home.meal("Kuře na kari", "300 g kuřecí prsa");
    home.plan(-2, Some(curry));
    home.shop_on(-2, false);
    home.plan(-2, None);
    // Put away on Wednesday, bought for Monday: Friday is too late for it.
    home.plan(2, Some(curry));
    let old = home.0.ticks().expect("ticks").remove(0);
    let keys = HashSet::from([old.key]);
    stock_bought(&home.0, MONDAY, TODAY, &keys).expect("put away");
    assert_eq!(home.listed(BREASTS, 2, 0), chicken(false));
    // Nor does the fresh piece that is bought instead on Friday.
    home.shop_on(2, true);
    assert_eq!(home.listed(BREASTS, 2, 2), chicken(true));
    home.plan(2, Some(home.meal("Guláš", "600 g kuřecí prsa")));
    assert_eq!(
        home.listed(BREASTS, 2, 2),
        [chicken(false), chicken(true)].concat()
    );
}

#[test]
fn food_that_a_later_dinner_needs_is_not_asked_about() {
    const TURKEY: &str = "400 g krůtí prsa\n100 g čerstvý špenát\n200 g žampiony";
    for is_put_away in [false, true] {
        for (to, asked) in [
            (3, &[][..]),
            // Spinach waits for its dinner; for the meat it is too long, and the
            // list has it again.
            (4, &["krůtí prsa"][..]),
        ] {
            let home = Home::new();
            home.plan(0, Some(home.meal("Krůta", TURKEY)));
            home.shop(is_put_away);
            home.move_dinner(0, to);
            assert_eq!(home.note(), asked, "{is_put_away}, {to}");
            let turkey = home.listed("krůtí prsa", to, 0);
            assert_eq!(turkey.len(), 1);
            assert_eq!(turkey[0].1, is_put_away && to == 3);
        }
        // Without any other dinner all of it is left, the meat first.
        let home = Home::new();
        home.plan(0, Some(home.meal("Krůta", TURKEY)));
        home.shop(is_put_away);
        home.plan(0, None);
        assert_eq!(home.note(), ["krůtí prsa", "čerstvý špenát, žampiony"]);
    }
}

#[test]
fn meat_written_together_with_another_food_does_not_wait_longer() {
    // Also when the line is among the vegetables or in the cupboard for the shop.
    for line in ["rýže a losos", "smetana a losos", "300 g smetana a losos"] {
        for is_put_away in [false, true] {
            for (to, is_enough) in [(3, true), (4, false)] {
                let case = format!("{line}, {is_put_away}, {to}");
                let home = Home::new();
                let dinner = home.meal("Večeře", line);
                home.plan(0, Some(dinner));
                home.shop(is_put_away);
                home.plan(0, None);
                assert_eq!(home.note().len(), 1, "{case}");
                home.plan(to, Some(dinner));
                assert_eq!(home.note().is_empty(), is_enough, "{case}");
                let items = list(&home.0, MONDAY, TODAY).expect("a list").items;
                let is_asked = items.iter().any(|item| !item.bought && !item.at_home);
                assert_eq!(is_asked, !is_enough, "{case}");
            }
        }
    }
}

#[test]
fn a_dinner_may_wait_three_days_but_not_longer() {
    for is_put_away in [false, true] {
        // To Saturday, to Sunday and to the next week.
        for (to, is_asked) in [(3, false), (4, true), (6, true)] {
            let home = Home::new();
            home.plan(0, Some(home.meal("Kuře na kari", CHICKEN)));
            home.shop(is_put_away);
            home.move_dinner(0, to);
            assert_eq!(!home.note().is_empty(), is_asked, "{is_put_away}, {to}");
        }
    }
}

#[test]
fn only_what_no_other_dinner_takes_is_left() {
    let home = Home::new();
    let curry = home.meal("Kuře na kari", CHICKEN);
    home.plan(0, Some(curry));
    home.plan(2, Some(home.meal("Kuře s rýží", CHICKEN)));
    home.shop(false);
    assert!(home.note().is_empty());
    home.plan(0, None);
    // It was bought for two dinners, and one is still to come.
    assert_eq!(home.note(), ["kuřecí prsa"]);
    home.plan(1, Some(curry));
    assert!(home.note().is_empty());
}

#[test]
fn what_is_left_is_counted_by_amounts() {
    for is_put_away in [false, true] {
        let shopped = || {
            let home = Home::new();
            let curry = home.meal("Kuře na kari", CHICKEN);
            home.plan(0, Some(curry));
            home.plan(1, Some(home.meal("Kuře s rýží", CHICKEN)));
            home.shop(is_put_away);
            (home, curry)
        };
        // The other dinner is for twice as many now and takes it all.
        let (home, curry) = shopped();
        home.plan(1, None);
        home.cook(0, Some(curry), Some(4));
        assert!(home.note().is_empty(), "{is_put_away}");
        home.cook(0, Some(curry), Some(3));
        assert_eq!(home.note(), ["kuřecí prsa"], "{is_put_away}");

        // Another meal in its place needs less of it: how much is left matters, not
        // that there is a dinner with chicken.
        for (needed, is_asked) in [(100, true), (150, true), (250, false), (300, false)] {
            let (home, _) = shopped();
            let other = home.meal("Polévka", &format!("{needed} g kuřecí prsa"));
            home.plan(1, Some(other));
            let asked = !home.note().is_empty();
            assert_eq!(asked, is_asked, "{is_put_away}, {needed}");
        }

        // Nobody asks about a bit that is not worth a dinner, but a portion is.
        let (home, curry) = shopped();
        home.cook(0, Some(curry), Some(1));
        assert_eq!(home.note(), ["kuřecí prsa"], "{is_put_away}");
    }
}

#[test]
fn a_piece_that_is_left_is_asked_about_and_a_spoon_is_not() {
    // The dinner that is cooked, the one that is called off, and what is left of both.
    for (cooked, called_off, is_asked) in [
        ("1 kuřecí prsa", "300 g kuřecí prsa\n1 kuřecí prsa", true),
        ("300 g kuřecí prsa", "1 kuřecí prsa", true),
        ("300 g kuřecí prsa", "1 lžíce kuřecí prsa", false),
        (
            "300 g kuřecí prsa\n1 lžíce kuřecí prsa",
            "1 lžíce kuřecí prsa",
            false,
        ),
    ] {
        for is_put_away in [false, true] {
            let home = Home::new();
            home.plan(0, Some(home.meal("Večeře", cooked)));
            home.plan(1, Some(home.meal("Zrušená", called_off)));
            home.shop(is_put_away);
            assert!(home.note().is_empty());
            home.plan(1, None);
            let asked = !home.note().is_empty();
            assert_eq!(asked, is_asked, "{cooked}, {called_off}, {is_put_away}");
        }
    }
}

#[test]
fn what_is_left_to_be_used_up_is_as_much_as_was_bought() {
    let home = Home::new();
    let chicken = home.meal("Kuře na kari", CHICKEN);
    home.plan(0, Some(chicken));
    home.shop(false);
    home.plan(0, None);
    assert_eq!(home.note(), ["kuřecí prsa"]);
    home.answer("kurec prs", Answer::Soon);
    // It does for as much as it is, not for a dinner of any size.
    home.cook(1, Some(chicken), Some(4));
    let items = list(&home.0, MONDAY, TODAY).expect("a list").items;
    let chicken = items.iter().filter(|item| item.name == "kuřecí prsa");
    let chicken: Vec<_> = chicken
        .map(|item| (item.quantity.as_deref(), item.at_home))
        .collect();
    assert_eq!(chicken, [(Some("300 g"), false), (Some("300 g"), true)]);
}

#[test]
fn putting_a_dinner_off_makes_its_meat_no_fresher() {
    // From Wednesday to Saturday and then to Sunday, put away at any time or not at all.
    for put_away in 0..4 {
        let home = Home::new();
        home.plan(0, Some(home.meal("Kuře na kari", "300 g kuřecí prsa")));
        home.shop(put_away == 0);
        let bring_home = || {
            let keys = HashSet::from(["kurec prs".to_owned()]);
            stock_bought(&home.0, MONDAY, TODAY, &keys).expect("put away");
        };
        for (step, (from, to)) in [(1, (0, 2)), (2, (2, 3))] {
            home.move_dinner(from, to);
            if put_away == step {
                bring_home();
            }
            assert!(home.note().is_empty(), "{put_away}, {to}");
        }
        assert_eq!(home.listed(BREASTS, 3, 0).len(), 1, "{put_away}");
        home.move_dinner(3, 4);
        if put_away == 3 {
            bring_home();
        }
        assert_eq!(home.listed(BREASTS, 4, 0), chicken(false), "{put_away}");
        assert_eq!(home.note(), [BREASTS], "{put_away}");
    }
}

#[test]
fn a_late_tick_makes_meat_no_fresher() {
    // Wednesday's chicken is bought where there is no signal. Then the plan changes: the
    // dinner is called off, or moved to Sunday or to Monday of the next week.
    for moved_to in [None, Some(4), Some(5)] {
        let home = Home::new();
        let curry = home.meal("Kuře na kari", "300 g kuřecí prsa");
        home.plan(0, Some(curry));
        let sunday = if moved_to == Some(4) { 3 } else { 4 };
        home.plan(sunday, Some(home.meal("Kuře s rýží", "300 g kuřecí prsa")));
        let items = list(&home.0, MONDAY, TODAY).expect("a list").items;
        let mut seen = serde_json::to_value(&items[0]).expect("a line");
        seen["need"] = serde_json::json!({ "g": 300.0 });
        seen["days"] = serde_json::json!([TODAY]);
        let seen = serde_json::from_value(seen).expect("a line");
        match moved_to {
            Some(to) => home.move_dinner(0, to),
            None => home.plan(0, None),
        }
        tick(&home.0, MONDAY, TODAY, &seen, "late").expect("ticked");
        let ticks = home.0.ticks().expect("ticks");
        assert_eq!(ticks[0].last_dinner, Some(TODAY), "{moved_to:?}");
        // It does until Saturday, in the basket and at home.
        let bought: HashSet<String> = ["kurec prs".to_owned()].into();
        for is_put_away in [false, true] {
            if is_put_away {
                stock_bought(&home.0, MONDAY, TODAY, &bought).expect("put away");
            }
            let last = moved_to.unwrap_or(sunday);
            let listed = home.listed(BREASTS, last, 0);
            assert!(
                listed.contains(&(Some("300 g".to_owned()), false)),
                "{listed:?}"
            );
            let stock = crate::stock::Stock::of(&home.0).expect("a stock");
            let food = crate::food::Food::from_key("kurec prs");
            if is_put_away {
                assert!(stock.covers(&food, TODAY + 3.days()));
                assert!(!stock.covers(&food, TODAY + 4.days()));
            }
        }
    }
}

/// Monday's chicken is still ticked on Friday, when nobody eats it any more, and Friday's
/// is bought. Returns the lines as the phone showed them when they were ticked.
fn buy_twice(home: &Home) -> [Seen; 2] {
    let line = |offset: i32| -> Seen {
        let items = list(&home.0, MONDAY, TODAY + offset.days()).expect("a list");
        let mut items = items.items.into_iter();
        let item = items.find(|item| !item.at_home && !item.bought);
        serde_json::from_value(serde_json::json!(item.expect("a line"))).expect("a line")
    };
    home.plan(-2, Some(home.meal("Kuře v pondělí", "300 g kuřecí prsa")));
    let old = line(-2);
    home.shop_on(-2, false);
    home.plan(-2, None);
    home.plan(2, Some(home.meal("Kuře v pátek", "150 g kuřecí prsa")));
    let fresh = line(2);
    home.shop_on(2, false);
    assert_eq!(
        home.listed(BREASTS, 2, 2),
        [(Some("150 g".to_owned()), false)]
    );
    [old, fresh]
}

fn basket(home: &Home) -> Vec<(Option<f64>, Option<Date>)> {
    let ticks = home.0.ticks().expect("ticks").into_iter();
    ticks
        .map(|tick| (tick.amounts.get("g").copied(), tick.last_dinner))
        .collect()
}

#[test]
fn old_meat_in_the_basket_is_no_part_of_what_is_bought_later() {
    let friday = TODAY + 2.days();
    for is_put_away in [false, true] {
        let home = Home::new();
        buy_twice(&home);
        assert_eq!(basket(&home), [(Some(150.0), Some(friday))]);
        // Friday's was eaten, and on Saturday there is nothing for Sunday.
        home.plan(4, Some(home.meal("Kuře v neděli", "200 g kuřecí prsa")));
        if is_put_away {
            let keys = HashSet::from(["kurec prs".to_owned()]);
            stock_bought(&home.0, MONDAY, friday, &keys).expect("put away");
        }
        let missing = [(Some("200 g".to_owned()), false)];
        assert_eq!(home.listed(BREASTS, 4, 3), missing, "{is_put_away}");
        // Friday's was not eaten after all: that one does for Sunday, the old one not.
        home.plan(2, None);
        let missing = (Some("50 g".to_owned()), false);
        assert_eq!(home.listed(BREASTS, 4, 2)[0], missing, "{is_put_away}");
    }
}

#[test]
fn a_late_tick_of_old_meat_leaves_the_fresh_one_alone() {
    let friday = TODAY + 2.days();
    let home = Home::new();
    let [old, fresh] = buy_twice(&home);
    let only_fresh = [(Some(150.0), Some(friday))];
    // Both phones ticked Monday's and the other one tells now, or it was another one.
    let mut more = old.clone();
    more.need = [("g".to_owned(), 500.0)].into();
    for (mark, seen) in [("the same", &old), ("more", &more), ("fresh", &fresh)] {
        tick(&home.0, MONDAY, friday, seen, mark).expect("ticked");
        assert_eq!(basket(&home), only_fresh, "{mark}");
    }
    // Also when more is to be bought for another dinner.
    home.plan(4, Some(home.meal("Kuře v neděli", "400 g kuřecí prsa")));
    tick(&home.0, MONDAY, friday, &more, "for Sunday?").expect("ticked");
    assert_eq!(basket(&home), only_fresh);
    assert_eq!(
        home.listed(BREASTS, 4, 2),
        [(Some("400 g".to_owned()), false)]
    );
    // Nobody knew of the fresh one before: then the old one is told first.
    let other = Home::new();
    other.plan(2, Some(other.meal("Kuře v pátek", "150 g kuřecí prsa")));
    tick(&other.0, MONDAY, friday, &old, "late").expect("ticked");
    assert_eq!(
        other.listed(BREASTS, 2, 2),
        [(Some("150 g".to_owned()), false)]
    );
    other.shop_on(2, false);
    assert_eq!(basket(&other), only_fresh);
}

#[test]
fn old_meat_does_not_come_back_with_an_untick() {
    let friday = TODAY + 2.days();
    let home = Home::new();
    buy_twice(&home);
    let purchases = home.0.purchases().expect("purchases");
    let marks: HashSet<String> = purchases.into_iter().map(|one| one.mark).collect();
    assert!(untick(&home.0, MONDAY, friday, "kurec prs", &marks).expect("taken back"));
    assert!(basket(&home).is_empty());
    assert_eq!(
        home.listed(BREASTS, 2, 2),
        [(Some("150 g".to_owned()), false)]
    );
}

#[test]
fn old_meat_in_the_basket_changes_nothing_in_the_freezer() {
    let home = Home::new();
    let chicken =
        |grams: i32| home.meal(&format!("Kuře {grams}"), &format!("{grams} g kuřecí prsa"));
    home.plan(-2, Some(chicken(300)));
    home.shop_on(-2, true);
    home.plan(-2, None);
    home.answer("kurec prs", Answer::Frozen);
    home.plan(-2, Some(chicken(700)));
    home.shop_on(-2, false);
    home.plan(-2, None);
    home.plan(2, Some(chicken(900)));
    home.shop_on(2, false);
    assert_eq!(basket(&home), [(Some(600.0), Some(TODAY + 2.days()))]);
    let there = home.0.pantry().expect("a pantry").remove(0);
    assert!(there.frozen);
    assert_eq!(there.bought_for.expect("bought").supply.amounts["g"], 300.0);
}

#[test]
fn a_late_tick_for_a_dinner_that_was_called_off_is_asked_about_at_once() {
    let home = Home::new();
    home.plan(1, Some(home.meal("Kuře na kari", "300 g kuřecí prsa")));
    let line = list(&home.0, MONDAY, TODAY)
        .expect("a list")
        .items
        .remove(0);
    home.plan(1, None);
    assert!(home.note().is_empty());
    let mut change = serde_json::to_value(&line).expect("a line");
    change["id"] = "late".into();
    change["kind"] = "tick".into();
    change["week"] = MONDAY.to_string().into();
    let refused = crate::changes::make(&home.0, vec![change], TODAY).expect("made");
    assert!(refused.is_empty(), "{refused:?}");
    assert_eq!(home.asked(0), [BREASTS]);
}
