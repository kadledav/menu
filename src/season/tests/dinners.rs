//! Whatever offers a dinner looks at the season of the day that it is for.

use std::collections::HashSet;

use jiff::ToSpan;
use jiff::civil::date;

use super::*;
use crate::food::Food;
use crate::hurry::{Found, Hurry, find_quick};
use crate::moving::Shown;
use crate::planner::{
    DayChange, FillDay, FillRequest, SuggestRequest, change_day, fill, find, suggest,
};
use crate::store::{BoughtFor, MealData, Store, Taste, Who};
use crate::supply::Supply;
use crate::walk::{Question, WalkDay, offer};
use crate::{stock, three};

const JANUARY: Date = date(2027, 1, 13);
const MAY: Date = date(2027, 5, 12);
/// Monday of the week in which asparagus ends on Wednesday.
const LAST_WEEK: Date = date(2027, 6, 28);
const STEPS: u32 = 500;

struct Home {
    store: Store,
    asparagus: i64,
}

impl Home {
    /// Nine dinners for any month and one of asparagus.
    fn new() -> Self {
        let store = Store::in_memory().expect("in-memory database");
        for number in 1..10 {
            add(&store, &format!("Jídlo {number}"), "rýže");
        }
        let asparagus = add(&store, "Chřest s bramborem", "500 g chřest\nbrambory");
        Self { store, asparagus }
    }

    /// How many of 500 suggestions made on `today` are the asparagus.
    fn suggested(&self, today: Date, day: Date, change: impl Fn(&mut SuggestRequest)) -> usize {
        let mut request = request(day);
        change(&mut request);
        self.times(|random| {
            let offer = suggest(&self.store, &request, today, || random).expect("an answer");
            offer.map(|offer| offer.meal.id)
        })
    }

    fn times(&self, pick: impl Fn(f64) -> Option<i64>) -> usize {
        (0..STEPS)
            .filter(|step| pick(f64::from(*step) / f64::from(STEPS)) == Some(self.asparagus))
            .count()
    }
}

fn add(store: &Store, name: &str, ingredients: &str) -> i64 {
    let meal = MealData {
        name: name.to_owned(),
        servings: 2,
        // Anything is quicker than a goulash.
        minutes: Some(if name == "Guláš" { 120 } else { 30 }),
        kids_eat: true,
        ingredients: ingredients.to_owned(),
        steps: String::new(),
    };
    store.add_meal(&meal).expect("added")
}

fn request(date: Date) -> SuggestRequest {
    SuggestRequest {
        date,
        who: Who::Two,
        max_minutes: None,
        prefer_at_home: false,
        use_up: false,
        new_dishes: false,
        exclude: HashSet::new(),
        is_meatless: None,
    }
}

fn dice(mut state: u64) -> impl FnMut() -> f64 {
    move || {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        (state >> 11) as f64 / (1_u64 << 53) as f64
    }
}

#[test]
fn out_of_season_a_dinner_comes_seldom_but_it_comes() {
    let home = Home::new();
    let seldom = home.suggested(JANUARY, JANUARY, |_| ());
    assert!((1..=2).contains(&seldom), "{seldom}");
    assert_eq!(home.suggested(MAY, MAY, |_| ()), 50);
    // When it is all that is left, it is offered.
    let nothing_else = |request: &mut SuggestRequest| {
        let meals = home.store.meals().expect("meals").into_iter();
        let others = meals.map(|meal| meal.id).filter(|id| *id != home.asparagus);
        request.exclude = others.collect();
    };
    assert_eq!(home.suggested(JANUARY, JANUARY, nothing_else), 500);
}

#[test]
fn the_day_of_the_dinner_decides_and_not_today() {
    let home = Home::new();
    let in_june = LAST_WEEK + 2.days();
    let in_july = LAST_WEEK + 3.days();
    assert_eq!(home.suggested(LAST_WEEK, in_june, |_| ()), 50);
    assert!(home.suggested(LAST_WEEK, in_july, |_| ()) <= 2);
    // The same when the season is to begin.
    let march = date(2027, 3, 31);
    assert!(home.suggested(march, march, |_| ()) <= 2);
    assert_eq!(home.suggested(march, date(2027, 4, 1), |_| ()), 50);
}

#[test]
fn what_is_at_home_already_knows_no_season() {
    let home = Home::new();
    stock::say(&home.store, ["chřest"].into_iter(), JANUARY).expect("written down");
    assert_eq!(home.suggested(JANUARY, JANUARY, |_| ()), 50);
}

#[test]
fn only_as_much_at_home_as_all_of_them_eat_knows_no_season() {
    let home = Home::new();
    // The recipe is for two, and so is the evening.
    let bought = |grams: f64| BoughtFor {
        since: JANUARY,
        until: JANUARY,
        supply: Supply {
            amounts: [("g".to_owned(), grams)].into(),
            measured: 1,
            ..Supply::default()
        },
    };
    let food = Food::named("chřest").expect("a food");
    for (grams, expected) in [(300.0, 0..=2), (500.0, 50..=50)] {
        let store = &home.store;
        store
            .stock("chřest", &food, &bought(grams), false)
            .expect("put away");
        let times = home.suggested(JANUARY, JANUARY, |_| ());
        assert!(expected.contains(&times), "{grams} g: {times}");
    }
}

#[test]
fn what_the_household_wants_goes_before_the_season() {
    let home = Home::new();
    let january = || home.suggested(JANUARY, JANUARY, |_| ());
    let neutral = 50;
    home.store
        .set_taste(home.asparagus, Some(Taste::Often))
        .expect("said");
    assert!(january() > neutral);
    // In its months it comes much more often still.
    assert!(home.suggested(MAY, MAY, |_| ()) > january());
    home.store.set_taste(home.asparagus, None).expect("said");
    assert!(january() < neutral);

    // Potatoes are to be used up, and only this dinner needs them.
    stock::say(&home.store, ["brambory"].into_iter(), JANUARY).expect("written down");
    let id = home.store.pantry().expect("foods")[0].id;
    home.store.mark_in_pantry(id, true, false).expect("marked");
    assert!(january() > neutral);
}

#[test]
fn a_goulash_is_for_winter_and_a_salad_for_summer() {
    let store = Store::in_memory().expect("in-memory database");
    for number in 1..9 {
        add(&store, &format!("Jídlo {number}"), "rýže");
    }
    let soup = add(&store, "Čočková polévka", "čočka");
    let salad = add(&store, "Řecký salát", "feta");
    let mut home = Home {
        store,
        asparagus: soup,
    };
    let times = |home: &Home, day| home.suggested(day, day, |_| ());
    let july = date(2027, 7, 14);
    let of_soup = [JANUARY, MAY, july].map(|day| times(&home, day));
    home.asparagus = salad;
    let of_salad = [JANUARY, MAY, july].map(|day| times(&home, day));
    assert!(of_soup.is_sorted_by(|one, next| one > next), "{of_soup:?}");
    assert!(of_salad.is_sorted(), "{of_salad:?}");
    assert_eq!([of_soup[1], of_salad[1]], [50, 50]);
    assert!(of_soup[2] > 20 && of_salad[0] > 20);
}

#[test]
fn most_at_home_does_not_beat_the_season() {
    let from_home = |today: Date| {
        let home = Home::new();
        add(&home.store, "Placky", "brambory\nmouka\nsmetana\nšunka");
        stock::say(&home.store, ["brambory"].into_iter(), today).expect("written down");
        home.suggested(today, today, |request| request.prefer_at_home = true)
    };
    // Half of the asparagus dinner is there, a third of the other one.
    assert_eq!(from_home(MAY), 500);
    assert_eq!(from_home(JANUARY), 0);
}

#[test]
fn among_three_dinners_it_is_as_seldom() {
    let home = Home::new();
    let times = |day| {
        let request = request(day);
        let mut random = dice(7);
        let mut has_it = || {
            let offers = three::offers(&home.store, &request, day, &mut random).expect("offers");
            assert_eq!(offers.len(), 3);
            offers.iter().any(|offer| offer.meal.id == home.asparagus)
        };
        (0..200).filter(|_| has_it()).count()
    };
    let (january, may) = (times(JANUARY), times(MAY));
    assert!(january <= 3, "{january}");
    assert!((40..80).contains(&may), "{may}");
}

#[test]
fn a_new_dish_waits_for_its_season_too() {
    let store = Store::in_memory().expect("in-memory database");
    let asparagus = add(&store, "Rizoto s chřestem", "300 g chřestu");
    let other = add(&store, "Paella", "rýže");
    for tip in [asparagus, other] {
        store.make_tip(tip).expect("a tip");
    }
    let home = Home { store, asparagus };
    let new = |request: &mut SuggestRequest| request.new_dishes = true;
    assert!(home.suggested(JANUARY, JANUARY, new) <= 12);
    assert_eq!(home.suggested(MAY, MAY, new), 250);
}

#[test]
fn a_week_over_the_end_of_the_season() {
    let mut random = dice(3);
    let mut planned = [0; 7];
    for _ in 0..60 {
        let home = Home::new();
        let day = |offset: i32| FillDay {
            date: LAST_WEEK + offset.days(),
            who: Who::Two,
            revision: 0,
        };
        let request = FillRequest {
            days: (0..7).map(day).collect(),
            workday_minutes: None,
            prefer_at_home: false,
            replan: false,
            new_dishes: false,
        };
        fill(&home.store, LAST_WEEK, &request, LAST_WEEK, &mut random).expect("planned");
        for (offset, times) in (0..).zip(&mut planned) {
            let plan = home.store.plan().expect("the plan");
            let day = find(&plan, LAST_WEEK + i64::from(offset).days());
            *times += usize::from(day.and_then(|day| day.meal_id) == Some(home.asparagus));
        }
    }
    let (june, july) = planned.split_at(3);
    let (june, july) = (june.iter().sum::<usize>(), july.iter().sum::<usize>());
    assert!(june >= 15 && july <= 5, "{planned:?}");

    // The same when the week is talked over day by day.
    let home = Home::new();
    let walked = |offset: i32| {
        let day = |offset: i32| WalkDay {
            date: LAST_WEEK + offset.days(),
            who: Who::Two,
            meal_id: None,
        };
        let question = Question {
            date: LAST_WEEK + offset.days(),
            days: (0..7).map(day).collect(),
            refused: HashSet::new(),
            workday_minutes: None,
            prefer_at_home: false,
            new_dishes: false,
        };
        home.times(|random| {
            let answer = offer(&home.store, &question, LAST_WEEK, || random).expect("an answer");
            answer.suggestion.map(|offer| offer.meal.id)
        })
    };
    assert_eq!(walked(2), 50);
    assert!(walked(3) <= 2);
}

#[test]
fn in_a_hurry_nobody_is_sent_for_asparagus_in_january() {
    let nearest = |today: Date, at_home: Option<f64>| {
        let store = Store::in_memory().expect("in-memory database");
        let goulash = add(&store, "Guláš", "hovězí maso");
        add(&store, "Chřest s bramborem", "500 g chřest\nbrambory");
        // It lacks two foods and the asparagus dinner only one.
        add(&store, "Pizza", "šunka\nmozzarella");
        stock::say(&store, ["brambory"].into_iter(), today).expect("written down");
        if let Some(grams) = at_home {
            put_away_asparagus(&store, grams);
        }
        plan(&store, today, goulash);
        let wish = Hurry {
            shown: Shown {
                date: today,
                revision: 1,
            },
            instead: None,
        };
        match find_quick(&store, &wish, today, || 0.5).expect("an answer") {
            Found::Nearest(Some(near)) => near.meal.name,
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(nearest(MAY, None), "Chřest s bramborem");
    assert_eq!(nearest(JANUARY, None), "Pizza");
    // Enough for one of them only.
    assert_eq!(nearest(JANUARY, Some(300.0)), "Pizza");
}

#[test]
fn planned_by_hand_it_stays() {
    let home = Home::new();
    plan(&home.store, JANUARY, home.asparagus);
    let request = FillRequest {
        days: vec![FillDay {
            date: JANUARY,
            who: Who::Two,
            revision: 1,
        }],
        workday_minutes: None,
        prefer_at_home: false,
        replan: false,
        new_dishes: false,
    };
    let monday = date(2027, 1, 11);
    fill(&home.store, monday, &request, JANUARY, || 0.0).expect("planned");
    assert_eq!(plan_of(&home.store, JANUARY), home.asparagus);
}

/// Bought for a dinner on `JANUARY`.
fn put_away_asparagus(store: &Store, grams: f64) {
    let bought = BoughtFor {
        since: JANUARY,
        until: JANUARY,
        supply: Supply {
            amounts: [("g".to_owned(), grams)].into(),
            measured: 1,
            ..Supply::default()
        },
    };
    let food = Food::named("chřest").expect("a food");
    let stocked = store.stock("chřest", &food, &bought, false);
    stocked.expect("put away");
}

fn plan(store: &Store, date: Date, meal: i64) {
    let change = DayChange {
        who: Who::Two,
        meal_id: Some(meal),
        revision: 0,
        portions: None,
    };
    change_day(store, date, &change, date).expect("planned");
}

fn plan_of(store: &Store, date: Date) -> i64 {
    let plan = store.plan().expect("the plan");
    let day = find(&plan, date).expect("the day");
    day.meal_id.expect("a dinner")
}
