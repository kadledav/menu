use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::*;
use crate::changes;
use crate::leftover;
use crate::offers::Offers;
use crate::shopping::{Item, list, stock_bought};
use crate::stock;
use crate::store::{MealData, Settings, Taste};
use crate::taste;

mod tonight;
mod two_evenings;

/// Two adults and two children who eat as much, and what their phones send. Days are
/// counted from Monday 21 December 2026; it is Monday unless said otherwise.
struct Home {
    store: Store,
    today: i32,
    sent: u32,
}

fn day(offset: i32) -> Date {
    let monday: Date = "2026-12-21".parse().expect("a date");
    monday + offset.days()
}

/// In tenths, to be compared.
type Amounts = Vec<(String, i64)>;

/// Of what is ticked: its week and key, how much, and for how many dinners.
type Basket = (Date, String, Amounts, Option<u32>);

fn tenths(amounts: BTreeMap<String, f64>) -> Amounts {
    #[expect(clippy::cast_possible_truncation, reason = "a small amount")]
    let tenth = |amount: f64| (amount * 10.0).round() as i64;
    let amounts = amounts.into_iter();
    amounts
        .map(|(unit, amount)| (unit, tenth(amount)))
        .collect()
}

/// Of a food at home: how much, when it was bought for, and is it in the freezer?
type AtHome = BTreeMap<String, (Amounts, u32, Option<Date>, bool)>;

impl Home {
    fn new() -> Self {
        let store = Store::in_memory().expect("in-memory database");
        let settings = Settings {
            adults: 2,
            children: 2,
            child_eats_whole: true,
        };
        store.set_settings(&settings).expect("set");
        Self {
            store,
            today: 0,
            sent: 0,
        }
    }

    /// Plans a dinner for the family, made of this. Returns its meal.
    fn plan(&self, offset: i32, ingredients: &str) -> i64 {
        self.plan_for(offset, Who::Family, ingredients, |_| ())
    }

    fn plan_for(
        &self,
        offset: i32,
        who: Who,
        ingredients: &str,
        change: impl Fn(&mut MealData),
    ) -> i64 {
        let mut meal = MealData {
            name: ingredients.replace('\n', ", "),
            servings: 4,
            minutes: Some(30),
            kids_eat: true,
            ingredients: ingredients.to_owned(),
            steps: String::new(),
        };
        change(&mut meal);
        let mut known = self.store.meals().expect("meals").into_iter();
        let known = known.find(|known| known.data.name == meal.name);
        let id = known.map(|known| known.id);
        let id = id.unwrap_or_else(|| self.store.add_meal(&meal).expect("added"));
        self.set(offset, who, Some(id));
        id
    }

    fn set(&self, offset: i32, who: Who, meal_id: Option<i64>) {
        let plan = self.store.plan().expect("a plan");
        let change = PlanDay {
            date: day(offset),
            who,
            meal_id,
            revision: revision(find(&plan, day(offset))),
            portions: None,
            twice: Twice::No,
        };
        self.store.set_day(&change).expect("planned");
        leftover::note(&self.store, day(self.today)).expect("noted");
    }

    /// Who is to eat what.
    fn at(&self, offset: i32) -> (Who, Option<i64>) {
        let plan = self.store.plan().expect("a plan");
        find(&plan, day(offset)).map_or((Who::Nobody, None), |day| (day.who, day.meal_id))
    }

    /// Sends a change; returns what the phone is told when it is refused.
    fn send(&mut self, mut change: Value) -> Option<String> {
        self.sent += 1;
        change["id"] = json!(format!("change {}", self.sent));
        let refused = changes::make(&self.store, vec![change], day(self.today)).expect("made");
        refused.into_iter().next().map(|refused| refused.message)
    }

    fn say(&mut self, offset: i32, meal: i64, to: Option<i32>) -> Option<String> {
        self.send(json!({
            "kind": "uncooked", "date": day(offset), "meal_id": meal, "to": to.map(day),
        }))
    }

    fn take_back(&mut self, offset: i32, meal: i64) {
        let change = json!({ "kind": "cooked", "date": day(offset), "meal_id": meal });
        assert_eq!(self.send(change), None);
    }

    fn items(&self, week: i32) -> Vec<Item> {
        let list = list(&self.store, day(7 * week), day(self.today));
        list.expect("a list").items
    }

    /// Names of what is to be bought for the dinners of a week.
    fn to_buy(&self, week: i32) -> Vec<String> {
        let items = self.items(week).into_iter();
        let to_buy = items.filter(|item| !item.bought && !item.at_home && !item.had);
        to_buy.map(|item| item.name).collect()
    }

    /// Ticks all that the list of a week asks for.
    fn shop(&mut self, week: i32) {
        let stamp = self.store.last_change().expect("a number");
        for item in self.items(week) {
            if !item.bought && !item.at_home && !item.had {
                self.send(json!({
                    "kind": "tick", "week": day(7 * week), "key": item.key, "name": item.name,
                    "need": item.need, "days": item.days, "already": item.already,
                    "since": day(self.today), "stamp": stamp,
                }));
            }
        }
    }

    fn put_away(&self, week: i32) {
        let bought = self.items(week).into_iter();
        let keys = bought
            .filter(|item| item.bought && !item.had)
            .map(|item| item.key);
        stock_bought(&self.store, day(7 * week), day(self.today), &keys.collect()).expect("moved");
    }

    /// Something that writes down what is left, as any other change of the food does.
    fn settle(&self) {
        note_eaten(&self.store, day(self.today)).expect("noted");
    }

    fn pantry(&self) -> AtHome {
        self.settle();
        let foods = self.store.pantry().expect("a pantry").into_iter();
        foods
            .map(|food| {
                let mut amounts: BTreeMap<String, f64> = BTreeMap::new();
                for kept in &food.kept {
                    crate::amounts::add(&mut amounts, &kept.amounts);
                }
                // What ran out is the same as what was never there.
                let left = food.bought_for;
                if let Some(left) = &left {
                    crate::amounts::add(&mut amounts, &left.supply.amounts);
                }
                amounts.retain(|_, amount| *amount > 0.0);
                let known = left.as_ref();
                (
                    food.name,
                    (
                        tenths(amounts),
                        known.map_or(0, |left| left.supply.dinners),
                        known.map(|left| left.until),
                        food.frozen,
                    ),
                )
            })
            .collect()
    }

    fn baskets(&self) -> Vec<Basket> {
        let ticks = self.store.ticks().expect("ticks").into_iter();
        ticks
            .map(|tick| {
                let amounts = tick.amounts.into_iter().collect();
                (tick.week, tick.key, tenths(amounts), tick.dinners)
            })
            .collect()
    }

    fn evening(&self, offset: i32) -> Option<Evening> {
        let plan = self.store.plan().expect("a plan");
        evening(&self.store, &plan, day(offset), day(self.today)).expect("an answer")
    }

    /// Names of the food that somebody is asked about.
    fn asked(&self) -> Vec<String> {
        let foods = leftover::to_ask(&self.store, day(self.today)).expect("foods");
        foods.into_iter().flatten().map(|food| food.name).collect()
    }
}

const CHICKEN: &str = "600 g kuřecí prsa\n400 g rýže";

#[test]
fn a_dinner_that_was_not_cooked_goes_to_another_evening_with_its_food() {
    // The food was put away, or is in the basket yet; and something wrote down in the
    // morning what was left, or nothing did.
    for (is_put_away, is_settled) in [(true, true), (true, false), (false, true), (false, false)] {
        let mut home = Home::new();
        let meal = home.plan(1, CHICKEN);
        home.shop(0);
        if is_put_away {
            home.put_away(0);
        }
        home.today = 2;
        if is_settled {
            home.settle();
        }
        assert!(home.evening(1).is_some());
        // A dinner of today or tomorrow is no such one.
        assert!(home.evening(2).is_none());

        assert_eq!(home.say(1, meal, None), None);
        let evening = home.evening(1).expect("still told of");
        assert_eq!((evening.is_uncooked, evening.later), (true, None));
        assert_eq!(evening.free, Some(day(2)));
        assert_eq!(home.at(1), (Who::Nobody, None));
        assert_eq!(home.asked(), ["kuřecí prsa"]);

        assert_eq!(home.say(1, meal, Some(3)), None);
        assert_eq!(home.at(3), (Who::Family, Some(meal)));
        assert!(home.to_buy(0).is_empty(), "{:?}", home.to_buy(0));
        assert!(home.asked().is_empty());
        let evening = home.evening(1).expect("still told of");
        assert_eq!((evening.free, evening.later), (None, Some(day(3))));

        let week = crate::planner::week(&home.store, day(0)).expect("a week");
        let told: Vec<bool> = week.iter().map(|day| day.is_uncooked).collect();
        assert_eq!(told, [false, true, false, false, false, false, false]);
        let name = home.store.meal(meal).expect("the meal").data.name;
        assert_eq!(week[1].uncooked_name, Some(name));
        assert_eq!(week[2].uncooked_name, None);

        // Taken back, it was eaten: another such dinner has to be bought for.
        home.take_back(1, meal);
        assert_eq!(home.at(1), (Who::Family, Some(meal)));
        assert_eq!(home.at(3).1, None);
        assert!(home.evening(1).is_some());
        home.plan(3, CHICKEN);
        assert_eq!(home.to_buy(0), ["kuřecí prsa", "rýže"]);
    }
}

#[test]
fn it_does_not_count_as_eaten() {
    let mut home = Home::new();
    let meal = home.plan(1, CHICKEN);
    let is_recent = |home: &Home| {
        let plan = home.store.plan().expect("a plan");
        let today = day(home.today);
        let offers = Offers::new(&home.store, plan, today, false).expect("offers");
        let offer = offers.suggestion(meal, today, Who::Family).expect("one");
        offer.days_since.is_some()
    };
    let is_asked = |home: &Home| {
        let plan = home.store.plan().expect("a plan");
        let asked = taste::to_ask(&home.store, &plan, day(home.today));
        asked.expect("an answer").is_some()
    };
    home.today = 2;
    assert!(is_recent(&home) && is_asked(&home));
    home.say(1, meal, None);
    assert!(!is_recent(&home) && !is_asked(&home));
    home.take_back(1, meal);
    assert!(is_recent(&home) && is_asked(&home));

    // What the other phone said of the dish itself stays.
    taste::say(&home.store, meal, Some(Taste::Often)).expect("said");
    home.say(1, meal, None);
    let known = home.store.meal(meal).expect("a meal");
    assert_eq!(known.taste, Some(Taste::Often));
}

#[test]
fn fresh_meat_waits_only_its_few_days() {
    // The phone was without a connection and tells four days later.
    let mut home = Home::new();
    let meal = home.plan(1, CHICKEN);
    home.shop(0);
    home.put_away(0);
    home.today = 5;
    home.settle();
    assert_eq!(home.say(1, meal, Some(6)), None);
    assert_eq!(home.to_buy(0), ["kuřecí prsa"]);

    // What was in the freezer is there still.
    let mut home = Home::new();
    let meal = home.plan(1, CHICKEN);
    home.shop(0);
    home.put_away(0);
    for food in home.store.pantry().expect("a pantry") {
        home.store
            .mark_in_pantry(food.id, false, true)
            .expect("frozen");
    }
    home.today = 5;
    home.settle();
    assert_eq!(home.say(1, meal, Some(6)), None);
    assert!(home.to_buy(0).is_empty());
    // On two days between, it is in time.
    let mut home = Home::new();
    let meal = home.plan(1, CHICKEN);
    home.shop(0);
    home.today = 3;
    home.settle();
    assert_eq!(home.say(1, meal, Some(4)), None);
    assert!(home.to_buy(0).is_empty());
}

#[test]
fn two_phones_say_it_once() {
    let mut home = Home::new();
    let meal = home.plan(1, CHICKEN);
    home.shop(0);
    home.put_away(0);
    home.today = 2;
    let before = home.pantry();
    home.say(1, meal, None);
    let after = home.pantry();
    assert_ne!(before, after);
    home.say(1, meal, None);
    assert_eq!(home.pantry(), after);

    // One puts it to Thursday, the other one to Friday a bit later: it is there once.
    home.say(1, meal, Some(3));
    assert_eq!(home.say(1, meal, Some(4)), None);
    assert_eq!((home.at(3).1, home.at(4).1), (Some(meal), None));
    // Whoever takes it back does so for both, and that again changes nothing.
    for _ in 0..2 {
        home.take_back(1, meal);
        assert_eq!((home.at(1).1, home.at(3).1), (Some(meal), None));
        assert_eq!(home.pantry(), before);
    }
    // The last word holds.
    home.say(1, meal, None);
    assert_eq!(home.pantry(), after);
}

#[test]
fn a_dinner_that_was_moved_or_replaced_before_is_left_alone() {
    let mut home = Home::new();
    let meal = home.plan(1, CHICKEN);
    home.shop(0);
    // The other phone put it off in the evening.
    home.set(1, Who::Nobody, None);
    home.set(3, Who::Family, Some(meal));
    home.today = 2;
    assert_eq!(home.say(1, meal, Some(4)), None);
    assert_eq!((home.at(1).1, home.at(3).1), (None, Some(meal)));
    assert_eq!(home.at(4).1, None);
    home.take_back(1, meal);
    assert_eq!((home.at(1).1, home.at(3).1), (None, Some(meal)));

    // They cooked something else.
    let mut home = Home::new();
    let meal = home.plan(1, CHICKEN);
    let other = home.plan(1, "300 g čočka");
    home.today = 2;
    assert_eq!(home.say(1, meal, None), None);
    assert_eq!(home.at(1).1, Some(other));
    // And what is still ahead cannot be over.
    assert!(home.say(2, meal, None).is_some());
}

#[test]
fn an_evening_that_is_taken_meanwhile_keeps_its_dinner() {
    let mut home = Home::new();
    let meal = home.plan(1, CHICKEN);
    home.today = 2;
    home.say(1, meal, None);
    let other = home.plan(3, "300 g čočka");
    assert!(home.say(1, meal, Some(3)).is_some());
    assert_eq!(home.at(3).1, Some(other));
    // The first word holds, only the other evening was refused.
    assert_eq!(home.at(1).1, None);

    // Somebody changed the evening that got the dinner: taking it back leaves that.
    home.say(1, meal, Some(4));
    home.set(4, Who::Family, Some(other));
    home.take_back(1, meal);
    assert_eq!((home.at(1).1, home.at(4).1), (Some(meal), Some(other)));
}

#[test]
fn the_next_free_evening_suits_the_dinner() {
    let mut home = Home::new();
    home.plan(1, CHICKEN);
    let free = |home: &Home| home.evening(1).and_then(|evening| evening.free);
    home.today = 2;
    assert_eq!(free(&home), Some(day(2)));
    home.plan(2, "300 g čočka");
    home.set(3, Who::Nobody, None);
    assert_eq!(free(&home), Some(day(4)));
    // The dinner is planned again already.
    home.plan(5, CHICKEN);
    assert_eq!(free(&home), None);
    // Nothing is left of the week.
    home.set(5, Who::Nobody, None);
    home.today = 6;
    home.plan(6, "300 g čočka");
    assert_eq!(free(&home), None);

    // A goulash waits for the weekend, unless that is taken.
    let mut home = Home::new();
    let long = |meal: &mut MealData| meal.minutes = Some(180);
    home.plan_for(1, Who::Family, "600 g hovězí kližka", long);
    home.today = 2;
    assert_eq!(free(&home), Some(day(5)));
    home.plan(5, "300 g čočka");
    home.plan(6, "300 g rýže");
    assert_eq!(free(&home), Some(day(2)));

    // The children do not get what they do not eat.
    let mut home = Home::new();
    home.plan_for(1, Who::Two, "300 g tofu", |meal| meal.kids_eat = false);
    home.today = 2;
    home.set(2, Who::Family, None);
    home.set(3, Who::Two, None);
    assert_eq!(free(&home), Some(day(3)));
}

#[test]
fn on_monday_the_basket_of_the_last_week_is_at_home() {
    let mut home = Home::new();
    let meal = home.plan(6, CHICKEN);
    home.shop(0);
    home.today = 7;
    assert_eq!(home.say(6, meal, Some(8)), None);
    assert!(home.to_buy(1).is_empty(), "{:?}", home.to_buy(1));
    home.take_back(6, meal);
    home.plan(8, CHICKEN);
    assert_eq!(home.to_buy(1), ["kuřecí prsa", "rýže"]);
}

#[test]
fn what_was_said_of_the_food_since_holds() {
    let ready = || {
        let mut home = Home::new();
        let meal = home.plan(1, CHICKEN);
        home.plan(2, "200 g kuřecí prsa");
        home.shop(0);
        home.put_away(0);
        home.set(2, Who::Nobody, None);
        assert_eq!(home.asked(), ["kuřecí prsa"]);
        (home, meal)
    };
    let chicken = |home: &Home| home.pantry()["kuřecí prsa"].clone();
    let grams = |amount: i64| vec![("g".to_owned(), amount * 10)];

    // The rest went to the freezer. With all of it there it is asked about again.
    let (mut home, meal) = ready();
    home.today = 2;
    home.settle();
    let key = home.store.left_foods().expect("foods")[0].key.clone();
    let stamp = home.store.last_change().expect("a number");
    home.send(json!({ "kind": "left", "key": key, "answer": "frozen", "stamp": stamp }));
    let before = chicken(&home);
    assert_eq!((before.0.clone(), before.3), (grams(200), true));
    home.say(1, meal, None);
    assert_eq!((chicken(&home).0, chicken(&home).3), (grams(800), false));
    assert_eq!(home.asked(), ["kuřecí prsa"]);
    home.take_back(1, meal);
    assert_eq!((chicken(&home).0, chicken(&home).3), (grams(200), true));

    // Nothing of it is there: that is no different for a dinner that was not cooked.
    let (mut home, meal) = ready();
    home.today = 2;
    home.settle();
    let food = home.store.pantry().expect("a pantry");
    let food = food.iter().find(|food| food.name == "kuřecí prsa");
    let food = food.expect("chicken");
    home.store
        .remove_from_pantry(food.id, food.revision)
        .expect("removed");
    home.say(1, meal, Some(3));
    assert_eq!(home.to_buy(0), ["kuřecí prsa"]);
}

#[test]
fn what_is_bought_meanwhile_stays_when_it_is_taken_back() {
    let mut home = Home::new();
    let meal = home.plan(1, "400 g rýže");
    home.shop(0);
    home.put_away(0);
    home.today = 2;
    home.say(1, meal, None);
    // Some of what came back is used by another dinner, and more is bought for it.
    home.plan(3, "900 g rýže");
    assert_eq!(home.to_buy(0), ["rýže"]);
    home.shop(0);
    home.put_away(0);
    assert!(home.to_buy(0).is_empty());
    home.take_back(1, meal);
    let item = home.items(0).into_iter().find(|item| !item.at_home);
    let item = item.expect("rice to buy");
    assert_eq!(item.quantity.as_deref(), Some("400 g"));
}

/// The lines of a list as somebody sees them, without what the first screen asks.
fn seen(home: &Home) -> Vec<String> {
    let mut lines: Vec<String> = [0, 1]
        .into_iter()
        .flat_map(|week| home.items(week))
        .map(|item| {
            format!(
                "{} {:?} {} {} {}",
                item.name, item.quantity, item.bought, item.at_home, item.had
            )
        })
        .collect();
    lines.sort();
    lines
}

#[test]
fn taking_it_back_leaves_no_trace_whatever_happened_before() {
    const DINNERS: [&str; 5] = [
        CHICKEN,
        "300 g kuřecí prsa\n1 lžíce máslo",
        "250 g rýže\n2 ks mrkve",
        "500 g mleté maso\n1 cibule\nrýže",
        "200 g máslo\n3 ks vejce",
    ];
    // To a free evening, or tonight over whatever is planned.
    for (seed, is_tonight) in (0..60_u64).flat_map(|seed| [(seed, false), (seed, true)]) {
        let mut state = seed;
        let mut below = |limit: usize| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            usize::try_from(state >> 33).expect("small") % limit
        };
        let mut home = Home::new();
        for offset in 0..9 {
            if below(3) > 0 {
                home.plan(offset, DINNERS[below(5)]);
            }
        }
        for _ in 0..3 + below(6) {
            match below(7) {
                0 | 1 => home.shop(0),
                2 => home.put_away(0),
                3 => home.shop(1),
                4 => {
                    let names = ["rýže", "kuřecí prsa", "vejce"];
                    home.settle();
                    let name = names[below(3)];
                    stock::say(&home.store, [name].into_iter(), day(home.today)).expect("said");
                }
                5 => {
                    let foods = home.store.pantry().expect("a pantry");
                    if let Some(food) = foods.get(below(4)) {
                        let frozen = below(2) == 0;
                        home.store
                            .mark_in_pantry(food.id, false, frozen)
                            .expect("marked");
                    }
                }
                _ => home.today += 1,
            }
        }
        home.today = home.today.max(1);
        let past = home.today - 1 - i32::try_from(below(2)).expect("small");
        let Some(meal) = home.at(past.max(0)).1 else {
            continue;
        };
        let past = past.max(0);
        let before = (home.pantry(), home.baskets(), seen(&home));
        // Whom an evening without a dinner is for is not said by anybody.
        let week = |home: &Home| {
            let days = (0..14).map(|offset| home.at(offset));
            days.map(|(who, meal)| meal.map(|meal| (who, meal)))
                .collect::<Vec<_>>()
        };
        let planned = week(&home);
        let evening = home.evening(past).expect("a dinner");
        let tonight = evening.tonight.filter(|_| is_tonight);
        let to = match tonight {
            Some(_) => Some(day(home.today)),
            None => evening.free,
        };
        let refused = home.send(json!({
            "kind": "uncooked", "date": day(past), "meal_id": meal, "to": to,
            "over": tonight.map(|tonight| tonight.revision),
        }));
        assert_eq!(refused, None, "seed {seed}");
        home.take_back(past, meal);
        assert_eq!(week(&home), planned, "seed {seed}");
        let after = (home.pantry(), home.baskets(), seen(&home));
        assert_eq!(after.1, before.1, "seed {seed}");
        assert_eq!(after.0, before.0, "seed {seed}");
        assert_eq!(after.2, before.2, "seed {seed}");
    }
}

/// What a page learns of the kitchen, without the numbers of the changes.
fn told(home: &Home) -> Vec<String> {
    let today = day(home.today);
    let foods = stock::foods(&home.store, today).expect("foods").into_iter();
    let mut told: Vec<String> = foods
        .map(|food| format!("{food:?}"))
        .map(|food| food.split(", name").skip(1).collect())
        .collect();
    told.extend(seen(home));
    told.extend(home.asked());
    let list = |week: i32| list(&home.store, day(week * 7), today).expect("a list");
    told.push(format!("{:?}", list(1).not_put_away));
    told
}

#[test]
fn an_evening_nobody_planned_is_again_like_that() {
    let mut home = Home::new();
    let meal = home.plan(1, CHICKEN);
    home.today = 2;
    home.say(1, meal, Some(3));
    let stale = home.store.plan().expect("a plan");
    let stale = *find(&stale, day(3)).expect("planned");
    home.take_back(1, meal);
    // So a dinner that comes there brings its people with it.
    assert!(find(&home.store.plan().expect("a plan"), day(3)).is_none());
    home.plan(3, "300 g čočka");
    // A page that shows the day as it was in between must not change it.
    assert!(home.store.set_day(&stale).is_err());

    // Where somebody said who eats, that holds.
    let mut home = Home::new();
    let meal = home.plan(1, CHICKEN);
    home.set(3, Who::Two, None);
    home.today = 2;
    home.say(1, meal, Some(3));
    home.take_back(1, meal);
    assert_eq!(home.at(3), (Who::Two, None));
}

#[test]
fn ticks_that_come_late_are_for_the_dinner_that_was_cooked() {
    let mut home = Home::new();
    let meal = home.plan(1, CHICKEN);
    // The other phone ticks without a connection.
    home.today = 2;
    home.say(1, meal, None);
    home.today = 1;
    home.set(1, Who::Family, Some(meal));
    let late = home.items(0);
    home.set(1, Who::Nobody, None);
    home.today = 2;
    for item in late {
        home.send(json!({
            "kind": "tick", "week": day(0), "key": item.key, "name": item.name,
            "need": item.need, "days": item.days, "meals": item.meals, "own": [],
            "since": day(0), "stamp": 0,
        }));
    }
    home.take_back(1, meal);
    home.plan(3, CHICKEN);
    assert_eq!(home.to_buy(0), ["kuřecí prsa", "rýže"]);
}

#[test]
fn a_dinner_that_was_had_later_stays_there() {
    let mut home = Home::new();
    let meal = home.plan(1, CHICKEN);
    home.shop(0);
    home.put_away(0);
    home.today = 2;
    home.say(1, meal, Some(2));
    home.today = 3;
    // The other phone was without a connection when somebody took it back there.
    let refused = home.send(json!({ "kind": "cooked", "date": day(1), "meal_id": meal }));
    assert!(refused.expect("refused").contains("už měli 23. 12."));
    assert_eq!((home.at(1).1, home.at(2).1), (None, Some(meal)));
    assert_eq!(home.say(1, meal, Some(4)), None);
    assert_eq!(home.to_buy(0), ["kuřecí prsa", "rýže"]);
}

#[test]
fn a_tick_for_the_next_week_taken_back_in_between_brings_nothing() {
    let mut home = Home::new();
    let meal = home.plan(1, CHICKEN);
    home.plan(8, CHICKEN);
    home.shop(0);
    home.shop(1);
    home.today = 2;
    home.say(1, meal, None);
    let items = list(&home.store, day(7), day(2)).expect("a list").items;
    let chicken = items.iter().find(|item| item.name == "kuřecí prsa");
    let chicken = chicken.expect("on the list");
    home.send(json!({
        "kind": "untick", "week": day(7), "key": chicken.key, "marks": chicken.marks,
    }));
    home.take_back(1, meal);
    home.plan(3, CHICKEN);
    assert!(home.to_buy(0).contains(&"kuřecí prsa".to_owned()));
}

#[test]
fn whatever_happens_in_between_the_dinner_eats_its_part_only() {
    // Milk for tonight does not matter to the chicken, nor does a dinner in between.
    let mut home = Home::new();
    let meal = home.plan(1, CHICKEN);
    home.plan(2, "400 g rýže");
    home.plan(5, "500 g rýže\n1 l mléko");
    home.shop(0);
    home.put_away(0);
    home.today = 3;
    home.say(1, meal, None);
    home.plan(3, "2 ks mrkve");
    home.shop(0);
    home.take_back(1, meal);
    assert!(home.to_buy(0).is_empty(), "{:?}", home.to_buy(0));
    // And that can be said again.
    home.say(1, meal, Some(4));
    assert!(home.to_buy(0).is_empty(), "{:?}", home.to_buy(0));
}

#[test]
fn on_monday_nothing_moves_when_it_is_taken_back() {
    let mut home = Home::new();
    let meal = home.plan(6, CHICKEN);
    home.plan(5, "2 ks mrkve\n200 ml smetana");
    home.shop(0);
    home.today = 7;
    let before = told(&home);
    home.say(6, meal, None);
    assert_ne!(told(&home), before);
    // Another evening for it is a part of the same answer.
    home.say(6, meal, Some(8));
    home.take_back(6, meal);
    assert_eq!(told(&home), before);
}

#[test]
fn what_an_old_page_shows_in_between_cannot_be_changed_later() {
    let mut home = Home::new();
    let meal = home.plan(1, CHICKEN);
    home.shop(0);
    home.put_away(0);
    home.today = 2;
    home.say(1, meal, None);
    let shown = home.store.pantry().expect("a pantry");
    home.take_back(1, meal);
    for food in shown {
        let removed = home.store.remove_from_pantry(food.id, food.revision);
        assert!(removed.is_err(), "{}", food.name);
    }
}

#[test]
fn what_nobody_has_any_more_does_not_come_back() {
    let chicken = "kuřecí prsa";
    // The rest was put away and somebody took it off the kitchen.
    let mut home = Home::new();
    let meal = home.plan(1, CHICKEN);
    home.plan(4, "300 g kuřecí prsa");
    home.shop(0);
    home.today = 2;
    home.settle();
    home.put_away(0);
    let food = home.store.pantry().expect("a pantry");
    let food = food.iter().find(|food| food.name == chicken);
    let food = food.expect("chicken");
    home.store
        .remove_from_pantry(food.id, food.revision)
        .expect("removed");
    home.say(1, meal, None);
    assert_eq!(home.to_buy(0), [chicken]);

    // Or the tick was a mistake.
    let mut home = Home::new();
    let meal = home.plan(1, CHICKEN);
    home.plan(4, "300 g kuřecí prsa");
    home.shop(0);
    home.today = 2;
    home.settle();
    let items = list(&home.store, day(0), day(2)).expect("a list").items;
    let ticked = items.iter().find(|item| item.name == chicken);
    let ticked = ticked.expect("on the list");
    home.send(json!({
        "kind": "untick", "week": day(0), "key": ticked.key, "marks": ticked.marks,
    }));
    home.say(1, meal, None);
    assert_eq!(home.to_buy(0), [chicken]);
}

#[test]
fn old_meat_does_not_pass_for_the_one_in_the_basket() {
    let mut home = Home::new();
    let meal = home.plan(1, "600 g kuřecí prsa");
    home.shop(0);
    home.today = 2;
    home.settle();
    home.plan(6, "300 g kuřecí prsa");
    home.shop(0);
    home.today = 5;
    home.say(1, meal, None);
    home.plan(6, "700 g kuřecí prsa");
    let item = home.items(0).into_iter().find(|item| !item.bought);
    assert_eq!(
        item.expect("chicken to buy").quantity.as_deref(),
        Some("400 g")
    );
}

#[test]
fn what_they_had_for_it_goes_back_with_it() {
    let mut home = Home::new();
    let meal = home.plan(1, CHICKEN);
    let items = list(&home.store, day(0), day(0)).expect("a list").items;
    for item in &items {
        home.send(json!({
            "kind": "tick", "had": true, "week": day(0), "key": item.key, "name": item.name,
            "need": item.need, "days": item.days, "meals": item.meals, "own": [],
            "since": day(0), "stamp": 0,
        }));
    }
    assert!(home.to_buy(0).is_empty(), "{:?}", home.to_buy(0));
    home.today = 2;
    home.say(1, meal, Some(3));
    assert!(home.to_buy(0).is_empty(), "{:?}", home.to_buy(0));
    // Something else is bought meanwhile.
    home.plan(4, "2 ks mrkve");
    home.shop(0);
    home.take_back(1, meal);
    home.set(3, Who::Family, Some(meal));
    assert_eq!(home.to_buy(0), ["kuřecí prsa", "rýže"]);
}

#[test]
fn it_eats_once_however_often_it_is_taken_back() {
    let mut home = Home::new();
    let meal = home.plan(1, "400 g rýže");
    home.plan(4, "500 g rýže");
    home.shop(0);
    home.put_away(0);
    home.today = 2;
    home.say(1, meal, None);
    home.plan(3, "2 ks mrkve");
    home.shop(0);
    for _ in 0..2 {
        home.take_back(1, meal);
        assert!(home.to_buy(0).is_empty(), "{:?}", home.to_buy(0));
    }
}

#[test]
fn what_another_dinner_had_of_it_is_missed_in_the_next_basket() {
    let mut home = Home::new();
    let meal = home.plan(1, "500 ml mléko");
    home.shop(0);
    home.put_away(0);
    home.today = 7;
    home.plan(8, "500 ml mléko\n2 ks mrkve");
    home.shop(1);
    home.say(1, meal, None);
    // Tuesday has one of the two.
    home.today = 9;
    home.plan(10, "500 ml mléko\n3 vejce");
    assert_eq!(home.to_buy(1), ["vejce"]);
    home.shop(1);
    home.take_back(1, meal);
    assert_eq!(home.to_buy(1), ["mléko"]);
}

#[test]
fn food_that_two_dinners_had_comes_back_from_neither() {
    let mut home = Home::new();
    let meal = home.plan(1, "300 g čočka");
    home.shop(0);
    home.put_away(0);
    home.today = 2;
    home.say(1, meal, None);
    // Thursday has it, and then Tuesday did after all.
    let other = home.plan_for(3, Who::Two, "300 g čočka\n2 ks mrkve", |_| ());
    home.shop(0);
    home.today = 4;
    home.take_back(1, meal);
    home.say(3, other, Some(5));
    assert!(home.to_buy(0).contains(&"čočka".to_owned()));
}

#[test]
fn what_is_long_over_stays_as_it_is() {
    let mut home = Home::new();
    let meal = home.plan(1, CHICKEN);
    let was = home.at(1);
    home.today = 16;
    let refused = home.say(1, meal, None).expect("refused");
    assert!(refused.contains("moc dávno"), "{refused}");
    assert!(home.say(1, meal, Some(16)).is_some());
    assert_eq!(home.at(1), was);
    assert!(home.evening(1).is_none());
    // To say that it was cooked changes nothing.
    home.take_back(1, meal);

    // On the last day that it can be said it can be taken back, too, and the day after not
    // any more: then somebody is told.
    home.today = 15;
    assert!(home.evening(1).is_some());
    assert_eq!(home.say(1, meal, None), None);
    home.take_back(1, meal);
    assert_eq!(home.at(1), was);
    assert_eq!(home.say(1, meal, None), None);
    home.today = 16;
    home.settle();
    let change = json!({ "kind": "cooked", "date": day(1), "meal_id": meal });
    let refused = home.send(change).expect("refused");
    assert!(refused.contains("moc dávno"), "{refused}");
}
