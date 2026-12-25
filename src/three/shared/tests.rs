use std::collections::HashSet;

use jiff::ToSpan;

use super::*;
use crate::changing::{change, put_back};
use crate::planner::{DayChange, change_day};
use crate::store::MealData;

/// Thursday.
const TODAY: Date = jiff::civil::date(2026, 12, 24);

struct Home(Store);

impl Home {
    fn new(meals: usize) -> Self {
        let store = Store::in_memory().expect("in-memory database");
        for number in 1..=meals {
            let meal = MealData {
                name: format!("Jídlo {number}"),
                servings: 2,
                minutes: Some(30),
                kids_eat: true,
                ingredients: String::new(),
                steps: String::new(),
            };
            store.add_meal(&meal).expect("added");
        }
        Self(store)
    }

    fn ask(&self, instead_of: Option<i64>, change: impl Fn(&mut Open)) -> Opened {
        let mut ask = Open {
            wish: SuggestRequest {
                date: TODAY,
                who: Who::Family,
                max_minutes: None,
                prefer_at_home: false,
                use_up: false,
                new_dishes: false,
                exclude: HashSet::new(),
                is_meatless: None,
            },
            instead_of,
            meals: None,
            is_sent: false,
        };
        change(&mut ask);
        open(&self.0, &ask, TODAY, || 0.5).expect("an answer")
    }

    /// The number and the dishes that somebody else sees now.
    fn seen(&self) -> Option<(i64, Vec<i64>)> {
        let three = shared(&self.0, TODAY).expect("read")?;
        Some(seen(&three))
    }

    fn plan(&self, meal_id: Option<i64>, who: Who) -> crate::changing::Done {
        let revision = revision(find(&self.0.plan().expect("a plan"), TODAY));
        let wish = DayChange {
            who,
            meal_id,
            revision,
            portions: None,
        };
        let (_, done) = change(&self.0, TODAY, |store| {
            change_day(store, TODAY, &wish, TODAY)
        })
        .expect("planned");
        done
    }

    fn tap(&self, meal: i64) -> Result<(), AppError> {
        let day = revision(find(&self.0.plan().expect("a plan"), TODAY));
        refuse_gone(&self.0, meal, day, TODAY)
    }
}

fn seen(three: &SharedThree) -> (i64, Vec<i64>) {
    let meals = three.offers.iter().map(|offer| offer.meal.id);
    (three.mark.number, meals.collect())
}

fn three(opened: Opened) -> SharedThree {
    opened.three.expect("some dinners")
}

#[test]
fn whoever_opens_them_second_gets_the_same_ones() {
    let home = Home::new(9);
    assert_eq!(home.seen(), None);
    let first = home.ask(None, |ask| ask.wish.max_minutes = Some(60));
    assert!(!first.is_others);
    let first = seen(&three(first));
    assert_eq!((first.0, first.1.len()), (1, 3));

    let second = home.ask(None, |ask| ask.wish.who = Who::Two);
    assert!(second.is_others);
    let second = three(second);
    assert_eq!(seen(&second), first);
    // With what they went by.
    assert_eq!(
        (second.by.who, second.by.max_minutes),
        (Who::Family, Some(60))
    );
    assert_eq!(home.seen(), Some(first));
}

#[test]
fn those_of_another_evening_are_not_for_tonight() {
    let home = Home::new(9);
    let first = seen(&three(home.ask(None, |_| ())));
    for days in [-1, 1] {
        let ask = Open {
            wish: SuggestRequest {
                date: TODAY + days.days(),
                who: Who::Two,
                max_minutes: None,
                prefer_at_home: false,
                use_up: false,
                new_dishes: false,
                exclude: HashSet::new(),
                is_meatless: None,
            },
            instead_of: Some(first.0),
            meals: None,
            is_sent: false,
        };
        assert!(open(&home.0, &ask, TODAY, || 0.5).is_err(), "{days}");
        assert_eq!(home.seen().as_ref(), Some(&first));
    }
}

#[test]
fn new_ones_replace_the_old_for_both_and_only_once() {
    let home = Home::new(9);
    let (old, gone) = seen(&three(home.ask(None, |_| ())));
    let without = |ask: &mut Open| ask.wish.exclude = gone.iter().copied().collect();
    let new = home.ask(Some(old), without);
    assert!(!new.is_others);
    let new = seen(&three(new));
    assert_eq!(new.0, old + 1);
    assert!(new.1.iter().all(|id| !gone.contains(id)));
    // The other phone said the same of the old ones at the same moment.
    let late = home.ask(Some(old), without);
    assert!(late.is_others);
    assert_eq!(seen(&three(late)), new);

    assert!(home.tap(new.1[0]).is_ok());
    let error = home.tap(gone[0]).expect_err("not offered").to_string();
    assert!(
        error.contains("už se mezitím na dnešek nenabízí"),
        "{error}"
    );
    // The ones from before come back for both.
    let back = home.ask(Some(new.0), |ask| {
        ask.meals = Some(gone.clone());
        ask.is_sent = true;
    });
    assert_eq!(home.seen(), Some((new.0 + 1, gone.clone())));
    assert!(three(back).mark.is_sent);
    assert!(home.tap(gone[0]).is_ok());
}

#[test]
fn when_nothing_fits_the_other_phone_keeps_what_it_has() {
    let home = Home::new(3);
    let first = seen(&three(home.ask(None, |_| ())));
    let none = home.ask(Some(first.0), |ask| ask.wish.max_minutes = Some(5));
    assert!(none.three.is_none() && !none.is_others);
    assert_eq!(home.seen(), Some(first));
}

#[test]
fn they_end_with_the_choice_and_come_back_with_it_only_when_somebody_says_so() {
    let home = Home::new(9);
    let (number, meals) = seen(&three(home.ask(None, |_| ())));
    let done = home.plan(Some(meals[1]), Who::Family);
    assert_eq!(
        (home.seen(), mark(&home.0, TODAY).expect("read")),
        (None, None)
    );
    // A tap from before the choice is refused by the plan, with its own words.
    assert!(refuse_gone(&home.0, meals[0], 0, TODAY).is_ok());

    change(&home.0, TODAY, |store| put_back(store, &done.undo, TODAY)).expect("taken back");
    assert_eq!(home.seen(), None);
    let back = home.ask(Some(number), |ask| ask.meals = Some(meals.clone()));
    assert_eq!(seen(&three(back)), (number + 1, meals));

    home.plan(None, Who::Nobody);
    assert_eq!(home.seen(), None);
}

#[test]
fn they_end_with_the_day() {
    let home = Home::new(9);
    let (number, _) = seen(&three(home.ask(None, |_| ())));
    let tomorrow = TODAY + 1.day();
    assert!(shared(&home.0, tomorrow).expect("read").is_none());
    assert!(mark_sent(&home.0, number, tomorrow).is_err());
    // A page left open over midnight.
    let ask = Open {
        wish: SuggestRequest {
            date: TODAY,
            who: Who::Two,
            max_minutes: None,
            prefer_at_home: false,
            use_up: false,
            new_dishes: false,
            exclude: HashSet::new(),
            is_meatless: None,
        },
        instead_of: None,
        meals: None,
        is_sent: false,
    };
    assert!(open(&home.0, &ask, tomorrow, || 0.5).is_err());
}

#[test]
fn those_that_were_sent_are_marked_and_only_those() {
    let home = Home::new(9);
    let (old, _) = seen(&three(home.ask(None, |_| ())));
    let is_sent = || mark(&home.0, TODAY).expect("read").map(|mark| mark.is_sent);
    assert_eq!(is_sent(), Some(false));
    mark_sent(&home.0, old, TODAY).expect("marked");
    assert_eq!(is_sent(), Some(true));

    let (new, meals) = seen(&three(home.ask(Some(old), |_| ())));
    assert_eq!(is_sent(), Some(false));
    let error = mark_sent(&home.0, old, TODAY).expect_err("replaced");
    assert!(error.to_string().contains("Poslaná jídla"), "{error}");
    // The planned dinner stays, says somebody who saw the old ones.
    close(&home.0, old, TODAY).expect("nothing to close");
    assert_eq!(home.seen(), Some((new, meals.clone())));
    close(&home.0, new, TODAY).expect("closed");
    assert_eq!(home.seen(), None);
    assert!(home.tap(meals[0]).is_err());
    // A number never comes again.
    assert_eq!(seen(&three(home.ask(None, |_| ()))).0, new + 1);
}

#[test]
fn a_dish_that_is_not_theirs_any_more_leaves_the_three() {
    let home = Home::new(3);
    let (number, meals) = seen(&three(home.ask(None, |_| ())));
    home.0.remove_meal(meals[0], TODAY).expect("removed");
    assert_eq!(home.seen(), Some((number, meals[1..].to_vec())));
    for id in &meals[1..] {
        home.0.remove_meal(*id, TODAY).expect("removed");
    }
    assert_eq!(home.seen(), None);
}
