use jiff::ToSpan;

use super::*;
use crate::dates::monday_of;
use crate::offers::Taken;
use crate::planner::view;
use crate::store::{MealData, Taste};
use crate::{leftover, shopping, stock};

/// Wednesday.
const TODAY: Date = jiff::civil::date(2026, 12, 23);

struct Home(Store);

impl Home {
    /// A goulash is planned for the family today; the next days are as nobody touched them.
    fn new() -> (Self, i64) {
        let home = Self(Store::in_memory().expect("in-memory database"));
        let goulash = home.knows("Guláš", 150, "hovězí maso\ncibule");
        home.plan(0, Who::Family, Some(goulash), Some(5));
        (home, goulash)
    }

    fn knows(&self, name: &str, minutes: u32, ingredients: &str) -> i64 {
        self.knows_with(name, ingredients, |meal| meal.minutes = Some(minutes))
    }

    fn knows_with(&self, name: &str, ingredients: &str, change: impl Fn(&mut MealData)) -> i64 {
        let mut meal = MealData {
            name: name.to_owned(),
            servings: 2,
            minutes: None,
            kids_eat: true,
            ingredients: ingredients.to_owned(),
            steps: String::new(),
        };
        change(&mut meal);
        self.0.add_meal(&meal).expect("added")
    }

    fn plan(&self, offset: i32, who: Who, meal_id: Option<i64>, portions: Option<u32>) {
        let date = TODAY + offset.days();
        let day = PlanDay {
            date,
            who,
            meal_id,
            revision: self.day(offset).3,
            portions,
            twice: Twice::No,
        };
        self.0.set_day(&day).expect("planned");
    }

    fn day(&self, offset: i32) -> (Who, Option<i64>, Option<u32>, i64) {
        let plan = self.0.plan().expect("the plan");
        let day = view(&self.0, &plan, TODAY + offset.days()).expect("the day");
        (
            day.who,
            day.meal.map(|meal| meal.id),
            day.portions,
            day.revision,
        )
    }

    /// Everything about the days but their revisions.
    fn week(&self) -> Vec<(Who, Option<i64>, Option<u32>)> {
        let days = (0..5).map(|offset| self.day(offset));
        days.map(|(who, meal, portions, _)| (who, meal, portions))
            .collect()
    }

    fn has(&self, names: &[&str]) {
        stock::say(&self.0, names.iter().copied(), TODAY).expect("written down");
    }

    /// All on the list of this week is in the basket and at home.
    fn buys_everything(&self) {
        let monday = monday_of(TODAY);
        let items = shopping::list(&self.0, monday, TODAY)
            .expect("a list")
            .items;
        for (index, item) in items.iter().enumerate() {
            let seen = serde_json::from_value(serde_json::json!(item)).expect("a line");
            shopping::tick(&self.0, monday, TODAY, &seen, &format!("tick {index}"))
                .expect("ticked");
        }
        let keys = items.into_iter().map(|item| item.key).collect();
        shopping::bring_home(&self.0, &keys, TODAY).expect("put away");
    }

    fn shown(&self) -> Shown {
        Shown {
            date: TODAY,
            revision: self.day(0).3,
        }
    }

    fn hurry(&self) -> Hurry {
        Hurry {
            shown: self.shown(),
            instead: None,
        }
    }

    fn find_at(&self, random: f64) -> Found {
        let wish = self.hurry();
        let look = |store: &Store| find_quick(store, &wish, TODAY, || random);
        self.0.as_if(look).expect("an answer")
    }

    /// What may come, whatever chance brings.
    fn ready(&self) -> HashSet<i64> {
        let found = (0..20).map(|step| self.find_at(f64::from(step) / 20.0));
        found
            .filter_map(|found| match found {
                Found::Ready(Instead::Meal(id)) => Some(id),
                Found::Ready(other) => panic!("{other:?}"),
                Found::Nearest(_) => None,
            })
            .collect()
    }

    fn nearest(&self) -> Option<(String, Vec<String>)> {
        match self.find_at(0.5) {
            Found::Ready(ready) => panic!("{ready:?} is ready"),
            Found::Nearest(nearest) => nearest.map(|near| (near.meal.name, near.missing)),
        }
    }

    /// How many days ahead the dinner is that changes places with the one of today.
    fn swap(&self) -> Option<i32> {
        match self.find_at(0.5) {
            Found::Ready(Instead::Dinner(day)) => Some((day.date - TODAY).get_days()),
            _ => None,
        }
    }

    fn have(&self, instead: Instead) -> Done {
        have_instead(&self.0, &self.hurry(), instead, TODAY).expect("changed")
    }

    fn take_back(&self) -> Result<(), AppError> {
        take_back(&self.0, self.shown(), TODAY)
    }

    /// The dinner that the one of today stands in for, and where it waits.
    fn waiting(&self) -> Option<(String, Option<i32>)> {
        let waiting = waiting(&self.0, TODAY).expect("an answer")?;
        let days = waiting
            .put_off
            .moved_to
            .map(|date| (date - TODAY).get_days());
        Some((waiting.meal.name, days))
    }

    /// Plans nothing for the days from this one on.
    fn is_away_from(&self, offset: i32) {
        for offset in offset..5 {
            self.plan(offset, Who::Nobody, None, None);
        }
    }
}

#[test]
fn half_an_hour_goes_first_and_then_the_shortest() {
    let (home, _) = Home::new();
    let hour = home.knows("Pizza", 60, "mouka\nšunka");
    home.has(&["šunka", "vejce", "sýr"]);
    // Flour is a basic, so it does not count.
    assert_eq!(home.ready(), HashSet::from([hour]));
    let shorter = home.knows("Zapečený sýr", 45, "sýr");
    assert_eq!(home.ready(), HashSet::from([shorter]));
    // Of the quick ones not always the quickest.
    let quick = [
        home.knows("Omeleta", 15, "3 vejce\nsůl"),
        home.knows("Sýr s vejcem", 30, "sýr\nvejce"),
    ];
    assert_eq!(home.ready(), HashSet::from(quick));
}

#[test]
fn it_fits_the_evening_and_the_week() {
    let (home, _) = Home::new();
    home.has(&["vejce", "šunka"]);
    home.knows_with("Pálivé", "vejce", |meal| {
        meal.minutes = Some(10);
        meal.kids_eat = false;
    });
    home.knows("Přes hodinu", 75, "vejce");
    home.knows_with("Bez času", "vejce", |_| ());
    home.knows("Bez surovin", 10, "");
    let friday = home.knows("Losos", 20, "losos");
    home.plan(2, Who::Family, Some(friday), None);
    let never = home.knows("Šunka", 10, "šunka");
    home.0.set_taste(never, Some(Taste::Never)).expect("said");
    let tip = home.knows("Nové", 10, "šunka");
    home.0.make_tip(tip).expect("a tip");
    assert!(home.ready().is_empty());
    assert_eq!(home.nearest(), None);
}

#[test]
fn it_is_always_quicker_than_the_planned_dinner() {
    let (home, _) = Home::new();
    home.has(&["vejce", "sýr"]);
    let short = home.knows("Rybí prsty", 25, "rybí prsty");
    home.plan(0, Who::Family, Some(short), None);
    home.knows("Sýr", 25, "sýr");
    assert!(home.ready().is_empty());
    let omelette = home.knows("Omeleta", 20, "vejce");
    assert_eq!(home.ready(), HashSet::from([omelette]));
}

#[test]
fn food_for_a_dinner_that_is_put_off_is_not_free() {
    let (home, _) = Home::new();
    let steak = home.knows("Steak", 20, "300 g hovězí maso");
    let goulash = home.knows("Velký guláš", 150, "300 g hovězí maso");
    home.plan(0, Who::Two, Some(goulash), None);
    home.buys_everything();
    assert!(home.ready().is_empty());
    // Nor is it offered with a word that everything is at home.
    assert_eq!(home.nearest(), None);

    // Without a free day the goulash is called off, and its meat may be eaten.
    home.is_away_from(1);
    assert_eq!(home.ready(), HashSet::from([steak]));
    // Or it is asked about, when something else is cooked.
    home.have(Instead::Nobody);
    let asked = |home: &Home| {
        leftover::note(&home.0, TODAY).expect("noted");
        let asked = leftover::to_ask(&home.0, TODAY).expect("questions");
        asked.into_iter().flatten().map(|food| food.name).collect()
    };
    let meat: Vec<String> = asked(&home);
    assert_eq!(meat, ["hovězí maso"]);
    home.take_back().expect("taken back");
    let nothing: Vec<String> = asked(&home);
    assert!(nothing.is_empty(), "{nothing:?}");
}

#[test]
fn basics_are_not_kept_for_later_dinners() {
    let (home, _) = Home::new();
    let pancakes = home.knows("Lívance", 20, "300 g mouka");
    let bread = home.knows("Chléb", 150, "300 g mouka");
    home.plan(0, Who::Two, Some(bread), None);
    home.buys_everything();
    assert_eq!(home.ready(), HashSet::from([pancakes]));
}

#[test]
fn guests_need_more_than_there_is() {
    let (home, _) = Home::new();
    let rice = home.knows("Rýže se sýrem", 20, "200 g sýr");
    let cheese = home.knows("Sýr", 150, "200 g sýr");
    home.plan(0, Who::Two, Some(cheese), None);
    home.buys_everything();
    home.is_away_from(1);
    assert_eq!(home.ready(), HashSet::from([rice]));
    home.plan(0, Who::Two, Some(cheese), Some(6));
    assert!(home.ready().is_empty());
}

#[test]
fn what_lacks_the_least_comes_nearest() {
    let (home, _) = Home::new();
    home.has(&["vejce"]);
    home.knows("Rychlé, ale z ničeho", 10, "losos\ncitron");
    home.knows("Tortilly", 40, "vejce\ntortilly");
    home.knows("Toasty", 20, "vejce\nšunka");
    let toasts = ("Toasty".to_owned(), vec!["šunka".to_owned()]);
    assert_eq!(home.nearest(), Some(toasts));
    // Looking changes nothing.
    assert_eq!(home.day(1).3, 0);
}

#[test]
fn whoever_has_to_shop_cooks_for_half_an_hour_and_no_longer_than_planned() {
    let (home, _) = Home::new();
    home.has(&["vejce"]);
    let nearest = |home: &Home| home.nearest().map(|(name, _)| name);
    home.knows("Tortilly", 40, "vejce\ntortilly");
    assert_eq!(nearest(&home), None);
    home.knows("Losos", 30, "losos\ncitron");
    assert_eq!(nearest(&home).as_deref(), Some("Losos"));
    // The one of the first hurry is there now, and it is quicker.
    let pasta = home.knows("Těstoviny", 20, "těstoviny\nsýr\nšunka");
    home.have(Instead::Meal(pasta));
    assert_eq!(nearest(&home), None);
    home.knows("Toasty", 20, "šunka\nchléb\nsýr");
    assert_eq!(nearest(&home).as_deref(), Some("Toasty"));
}

#[test]
fn the_dinner_waits_for_the_next_free_day_and_comes_back() {
    let (home, goulash) = Home::new();
    let omelette = home.knows("Omeleta", 15, "vejce");
    let salmon = home.knows("Losos", 30, "losos");
    home.plan(1, Who::Family, Some(salmon), None);
    home.plan(2, Who::Nobody, None, None);
    home.plan(3, Who::Two, None, Some(3));
    let before = home.week();

    let done = home.have(Instead::Meal(omelette));
    assert_eq!(done.moved_to, Some(TODAY + 3.days()));
    let mut after = before.clone();
    after[0] = (Who::Family, Some(omelette), Some(5));
    after[3] = (Who::Two, Some(goulash), Some(3));
    assert_eq!(home.week(), after);

    home.take_back().expect("taken back");
    assert_eq!(home.week(), before);
    // Only once.
    assert!(home.take_back().is_err());
}

#[test]
fn a_day_nobody_said_anything_about_is_free_and_gets_its_people_back() {
    let (home, goulash) = Home::new();
    let settled = home.week();
    home.have(Instead::Nobody);
    assert_eq!(home.day(0).0, Who::Nobody);
    assert_eq!(home.day(0).1, None);
    // Its people and portions come along to an empty evening.
    let (who, meal, portions, _) = home.day(1);
    assert_eq!((who, meal, portions), (Who::Family, Some(goulash), Some(5)));
    home.take_back().expect("taken back");
    assert_eq!(home.week(), settled);
}

#[test]
fn without_a_free_day_the_dinner_is_called_off_and_comes_back() {
    let (home, _) = Home::new();
    let omelette = home.knows("Omeleta", 15, "vejce");
    home.is_away_from(1);
    let before = home.week();
    let done = home.have(Instead::Meal(omelette));
    // Not to the next week.
    assert_eq!(done.moved_to, None);
    assert_eq!(home.day(5).1, None);
    home.take_back().expect("taken back");
    assert_eq!(home.week(), before);
}

#[test]
fn nothing_changes_over_the_other_phone() {
    let (home, _) = Home::new();
    let omelette = home.knows("Omeleta", 15, "vejce");
    let old = home.hurry();
    home.have(Instead::Meal(omelette));
    let again = have_instead(&home.0, &old, Instead::Nobody, TODAY);
    assert!(again.is_err(), "both phones hurried");
    let mut tomorrow = home.hurry();
    tomorrow.shown = Shown {
        date: TODAY + 1.day(),
        revision: home.day(1).3,
    };
    assert!(have_instead(&home.0, &tomorrow, Instead::Nobody, TODAY).is_err());

    // The other phone plans something else for the day the goulash went to.
    home.plan(1, Who::Two, Some(omelette), None);
    let before = home.week();
    assert!(home.take_back().is_err());
    assert_eq!(home.waiting(), None);
    assert_eq!(home.week(), before);
}

#[test]
fn food_bought_for_the_days_after_is_left_there() {
    let (home, _) = Home::new();
    let risotto = home.knows("Rizoto", 50, "400 g rýže\n100 g parmazán");
    let tuna = home.knows("Rýže s tuňákem", 15, "300 g rýže\n1 konzerva tuňáka");
    home.plan(0, Who::Nobody, None, None);
    home.plan(1, Who::Two, Some(risotto), None);
    home.buys_everything();
    let stew = home.knows("Dušené maso", 150, "300 g vepřové maso");
    home.plan(0, Who::Two, Some(stew), Some(2));
    // The risotto would do, but not when it is hardly any quicker.
    assert_eq!(home.swap(), Some(1));
    home.is_away_from(2);
    let slow = home.knows("Pečená ryba", 60, "losos\ncitron");
    home.plan(0, Who::Two, Some(slow), Some(2));
    // Tuna alone is missing, but there would be no rice tomorrow.
    assert_eq!(home.nearest(), None);
    home.knows("Vejce", 10, "vejce\nslanina\nhrášek");
    assert_eq!(home.nearest().expect("an offer").0, "Vejce");
    let offers = |home: &Home| {
        let plan = home.0.plan().expect("the plan");
        let offers = Offers::new(&home.0, plan, TODAY, false).expect("offers");
        offers.suggestion(tuna, TODAY, Who::Two).expect("an offer")
    };
    let rice = Taken {
        name: "rýže".to_owned(),
        date: Some(TODAY + 1.day()),
    };
    assert_eq!(offers(&home).takes, [rice]);
    home.plan(1, Who::Nobody, None, None);
    assert_eq!(offers(&home).takes, []);
    // Now it is free, and the risotto itself is the best there is.
    assert_eq!(home.ready(), HashSet::from([risotto]));
}

#[test]
fn it_counts_how_much_is_left_for_the_days_after() {
    let (home, _) = Home::new();
    let eggs = home.knows("Rýže s vejcem", 15, "300 g rýže\n2 vejce");
    let risotto = home.knows("Rizoto", 90, "400 g rýže");
    home.plan(1, Who::Two, Some(risotto), None);
    home.plan(0, Who::Two, Some(eggs), None);
    home.plan(0, Who::Nobody, None, None);
    home.buys_everything();
    home.has(&["vejce"]);
    let stew = home.knows("Dušené maso", 150, "vepřové maso");
    home.plan(0, Who::Two, Some(stew), None);
    // There are 400 g and tomorrow needs 600, so some of the rice lacks either way. With
    // the quick dish it would be more of it.
    home.plan(1, Who::Two, Some(risotto), Some(3));
    assert!(home.ready().is_empty());
    assert_eq!(home.nearest(), None);
}

#[test]
fn for_guests_it_says_what_they_lack() {
    let (home, _) = Home::new();
    let cheese = home.knows("Sýr", 150, "200 g sýr");
    home.plan(0, Who::Two, Some(cheese), None);
    home.buys_everything();
    home.is_away_from(1);
    home.knows("Rýže se sýrem", 20, "200 g sýr");
    home.plan(0, Who::Two, Some(cheese), Some(12));
    let lacks = ("Rýže se sýrem".to_owned(), vec!["sýr".to_owned()]);
    assert_eq!(home.nearest(), Some(lacks));
}

#[test]
fn what_was_eaten_yesterday_does_not_come_again() {
    let (home, _) = Home::new();
    let eaten = home.knows("Těstoviny", 35, "těstoviny");
    let rested = home.knows("Bramborák", 30, "brambory");
    home.plan(-1, Who::Two, Some(eaten), None);
    // Neither among those that lack something,
    assert_eq!(home.nearest().expect("an offer").0, "Bramborák");
    // nor among those that are ready.
    home.has(&["těstoviny", "brambory"]);
    assert_eq!(home.ready(), HashSet::from([rested]));
    let quick = home.knows("Chleba se sýrem", 10, "chléb\nsýr");
    home.plan(-2, Who::Two, Some(quick), None);
    home.has(&["chléb", "sýr"]);
    assert_eq!(home.ready(), HashSet::from([rested]));
    // Better the same again than none.
    home.0.set_taste(rested, Some(Taste::Never)).expect("said");
    assert_eq!(home.ready(), HashSet::from([quick]));
}

#[test]
fn the_next_hurry_replaces_what_came_of_the_first() {
    let (home, goulash) = Home::new();
    let toast = home.knows("Topinky", 10, "chléb");
    let omelette = home.knows("Omeleta", 15, "vejce");
    home.has(&["chléb", "vejce"]);
    let before = home.week();
    home.have(Instead::Meal(omelette));
    let shown_first = home.shown();
    let found = home.find_at(0.0);
    assert!(
        matches!(found, Found::Ready(Instead::Meal(id)) if id == toast),
        "{found:?}"
    );
    let second = home.have(Instead::Meal(toast));
    // Only the goulash was put off, to the same day.
    assert_eq!(second.moved_to, Some(TODAY + 1.day()));
    let dinners: Vec<_> = home.week().into_iter().map(|day| day.1).collect();
    assert_eq!(dinners, [Some(toast), Some(goulash), None, None, None]);
    // A page that still shows the first one takes nothing back.
    assert!(take_back(&home.0, shown_first, TODAY).is_err());
    // The first one was turned down, and so is this one now.
    let found = home.find_at(0.0);
    assert!(matches!(found, Found::Nearest(None)), "{found:?}");
    home.take_back().expect("taken back");
    assert_eq!(home.week(), before);
}

#[test]
fn a_dinner_of_this_week_that_is_bought_changes_places() {
    let (home, goulash) = Home::new();
    let pasta = home.knows("Těstoviny", 40, "400 g těstoviny");
    let salmon = home.knows("Losos", 30, "300 g losos");
    let toast = home.knows("Topinky", 15, "chléb");
    home.plan(1, Who::Family, Some(pasta), None);
    home.plan(2, Who::Two, Some(salmon), Some(6));
    home.plan(3, Who::Family, Some(toast), None);
    // Nothing of it is bought.
    assert_eq!(home.swap(), None);
    home.has(&["vejce"]);
    let omelette = home.knows("Omeleta", 20, "vejce");
    assert_eq!(home.ready(), HashSet::from([omelette]));

    home.buys_everything();
    // Half an hour is quick enough, so the nearest day decides.
    assert_eq!(home.swap(), Some(2));
    let before = home.week();
    let Found::Ready(swap) = home.find_at(0.5) else {
        panic!("nothing is ready")
    };
    let done = home.have(swap);
    assert_eq!(done.moved_to, Some(TODAY + 2.days()));
    let mut after = before.clone();
    // The people stay where they are.
    after[0].1 = Some(salmon);
    after[2].1 = Some(goulash);
    assert_eq!(home.week(), after);

    // The next one is another dinner, and the salmon is again where it was.
    let found = home.find_at(0.5);
    let Found::Ready(Instead::Dinner(day)) = found else {
        panic!("{found:?}")
    };
    assert_eq!(day.date, TODAY + 3.days());
    home.have(Instead::Dinner(day));
    after = before.clone();
    after[0].1 = Some(toast);
    after[3].1 = Some(goulash);
    assert_eq!(home.week(), after);
    home.take_back().expect("taken back");
    assert_eq!(home.week(), before);
    assert!(home.take_back().is_err());
}

#[test]
fn a_dish_that_is_clearly_quicker_goes_before_a_swap() {
    let (home, goulash) = Home::new();
    home.plan(0, Who::Family, Some(goulash), None);
    let risotto = home.knows("Rizoto", 60, "400 g rýže");
    let pasta = home.knows("Těstoviny", 25, "400 g těstoviny");
    home.plan(1, Who::Family, Some(risotto), None);
    home.plan(2, Who::Family, Some(pasta), None);
    home.buys_everything();
    home.has(&["vejce"]);
    assert_eq!(home.swap(), Some(2));
    // Ten minutes more are no reason to leave alone what is bought.
    let omelette = home.knows("Omeleta", 15, "vejce");
    assert_eq!(home.swap(), Some(2));
    home.plan(2, Who::Family, None, None);
    home.0.set_taste(pasta, Some(Taste::Never)).expect("said");
    assert_eq!(home.ready(), HashSet::from([omelette]));
    // Yesterday's omelette does not come again.
    home.plan(-1, Who::Family, Some(omelette), None);
    assert_eq!(home.swap(), Some(1));
}

#[test]
fn a_swap_has_enough_for_those_who_eat_tonight() {
    let (home, goulash) = Home::new();
    let pasta = home.knows("Těstoviny", 30, "400 g těstoviny");
    let salad = home.knows("Těstovinový salát", 90, "200 g těstoviny");
    home.plan(0, Who::Two, Some(goulash), None);
    home.plan(1, Who::Two, Some(pasta), None);
    home.buys_everything();
    assert_eq!(home.swap(), Some(1));
    home.plan(0, Who::Two, Some(goulash), Some(3));
    assert_eq!(home.swap(), None);
    // There is enough at home, but a part of it is for Friday.
    home.plan(2, Who::Two, Some(salad), None);
    home.buys_everything();
    assert_eq!(home.swap(), None);
    home.plan(0, Who::Two, Some(goulash), Some(1));
    assert_eq!(home.swap(), Some(1));
}

#[test]
fn a_swap_has_to_save_time() {
    let (home, goulash) = Home::new();
    home.plan(0, Who::Family, Some(goulash), None);
    let hour = home.knows("Rizoto", 60, "400 g rýže");
    home.plan(1, Who::Family, Some(hour), None);
    home.buys_everything();
    assert_eq!(home.swap(), Some(1));
    let little_more = home.knows("Zapečené brambory", 70, "brambory");
    home.plan(0, Who::Family, Some(little_more), None);
    assert_eq!(home.swap(), None);
    // Nobody knows how long this one takes, so only what is quick for sure.
    let unknown = home.knows_with("Něco", "tofu", |_| ());
    home.plan(0, Who::Family, Some(unknown), None);
    assert_eq!(home.swap(), None);
    let quick = home.knows("Losos", 30, "300 g losos");
    home.plan(2, Who::Family, Some(quick), None);
    home.buys_everything();
    assert_eq!(home.swap(), Some(2));
}

#[test]
fn what_it_stands_in_for_is_known_for_the_rest_of_the_evening() {
    let (home, goulash) = Home::new();
    let omelette = home.knows("Omeleta", 15, "vejce");
    let before = home.week();
    assert_eq!(home.waiting(), None);
    home.have(Instead::Meal(omelette));
    let goulash_on = |days| Some(("Guláš".to_owned(), Some(days)));
    assert_eq!(home.waiting(), goulash_on(1));
    // Fewer people come, and tomorrow there are guests.
    home.plan(0, Who::Two, Some(omelette), None);
    home.plan(1, Who::Family, Some(goulash), Some(8));
    assert_eq!(home.waiting(), goulash_on(1));
    // The next day nobody asks any more.
    let tomorrow = waiting(&home.0, TODAY + 1.day()).expect("an answer");
    assert!(tomorrow.is_none());
    // Something else tonight is no matter of the hurry, until that is taken back.
    let soup = home.knows("Polévka", 60, "mrkev");
    home.plan(0, Who::Two, Some(soup), None);
    assert_eq!(home.waiting(), None);
    assert!(home.take_back().is_err());
    home.plan(0, Who::Two, Some(omelette), None);
    home.take_back().expect("taken back");
    // The people are those who come now, and the guests still come tomorrow.
    let mut after = before;
    after[0] = (Who::Two, Some(goulash), None);
    after[1] = (Who::Family, None, Some(8));
    assert_eq!(home.week(), after);
    // It is over, also when somebody plans the same by hand.
    home.plan(0, Who::Two, Some(omelette), None);
    home.plan(1, Who::Family, Some(goulash), Some(8));
    assert_eq!(home.waiting(), None);
    home.plan(0, Who::Two, Some(goulash), None);

    // The planned one was called off, and then taken off the list.
    home.is_away_from(1);
    home.have(Instead::Meal(omelette));
    assert_eq!(home.waiting(), Some(("Guláš".to_owned(), None)));
    home.0.remove_meal(goulash, TODAY).expect("removed");
    assert_eq!(home.waiting(), None);
}

#[test]
fn hardly_longer_is_ten_minutes() {
    let (home, goulash) = Home::new();
    home.plan(0, Who::Family, Some(goulash), None);
    let pasta = home.knows("Těstoviny", 40, "těstoviny");
    home.plan(1, Who::Family, Some(pasta), None);
    home.buys_everything();
    home.has(&["vejce", "sýr"]);
    let cheese = home.knows("Sýr", 30, "sýr");
    assert_eq!(home.swap(), Some(1));
    home.0.set_taste(cheese, Some(Taste::Never)).expect("said");
    let eggs = home.knows("Vejce", 29, "vejce");
    assert_eq!(home.ready(), HashSet::from([eggs]));
}

#[test]
fn a_dish_slower_than_a_swap_does_not_come_along_with_a_quick_one() {
    let (home, goulash) = Home::new();
    home.plan(0, Who::Family, Some(goulash), None);
    let pasta = home.knows("Těstoviny", 20, "těstoviny");
    home.plan(1, Who::Family, Some(pasta), None);
    home.buys_everything();
    home.has(&["vejce", "sýr", "chléb"]);
    let toast = home.knows("Topinky", 5, "chléb");
    let eggs = home.knows("Vejce", 20, "vejce");
    home.knows("Zapečený sýr", 30, "sýr");
    assert_eq!(home.ready(), HashSet::from([toast, eggs]));
}

#[test]
fn a_dish_over_the_planned_one_says_what_that_will_lack() {
    let (home, _) = Home::new();
    let goulash = home.knows("Velký guláš", 150, "600 g hovězí maso");
    let steak = home.knows("Steak", 20, "500 g hovězí maso");
    let salad = home.knows("Salát", 10, "okurka");
    home.plan(0, Who::Two, Some(goulash), None);
    home.buys_everything();
    let takes = |home: &Home, id: i64| {
        let plan = home.0.plan().expect("the plan");
        let offers = Offers::new(&home.0, plan, TODAY, false).expect("offers");
        let offer = offers.suggestion(id, TODAY, Who::Two).expect("an offer");
        assert_eq!(offer.missing.is_empty(), id != salad);
        offer.takes
    };
    // Nobody knows yet which day it goes to.
    let beef = Taken {
        name: "hovězí maso".to_owned(),
        date: None,
    };
    assert_eq!(takes(&home, steak), std::slice::from_ref(&beef));
    assert_eq!(takes(&home, salad), []);
    assert_eq!(takes(&home, goulash), []);
    // The next free day is after another dinner that keeps its own meat.
    let burgers = home.knows("Hamburgery", 30, "300 g hovězí maso");
    home.plan(1, Who::Nobody, None, None);
    home.plan(2, Who::Two, Some(burgers), None);
    home.buys_everything();
    assert_eq!(takes(&home, steak), [beef]);
}

#[test]
fn a_dinner_that_was_called_off_and_planned_again_comes_back_from_there() {
    let (home, goulash) = Home::new();
    let omelette = home.knows("Omeleta", 15, "vejce");
    home.is_away_from(1);
    // It is on the plan once more, which is another matter.
    home.plan(2, Who::Family, Some(goulash), None);
    let before = home.week();
    home.have(Instead::Meal(omelette));
    assert_eq!(home.waiting(), Some(("Guláš".to_owned(), None)));
    home.plan(4, Who::Two, Some(goulash), Some(3));
    assert_eq!(home.waiting(), Some(("Guláš".to_owned(), Some(4))));
    home.take_back().expect("taken back");
    let mut after = before;
    after[4] = (Who::Two, None, Some(3));
    assert_eq!(home.week(), after);
}

/// The goulash is for the next evening, too.
fn cooked_twice() -> (Home, i64) {
    let (home, goulash) = Home::new();
    home.again(1, 0, goulash);
    (home, goulash)
}

impl Home {
    /// Food that is cooked on one day is eaten on another one as well.
    fn again(&self, offset: i32, cooked: i32, meal_id: i64) {
        let day = PlanDay {
            date: TODAY + offset.days(),
            who: Who::Family,
            meal_id: Some(meal_id),
            revision: self.day(offset).3,
            portions: None,
            twice: Twice::Again(TODAY + cooked.days()),
        };
        self.0.set_day(&day).expect("planned");
    }

    /// The days that somebody eats what was cooked before, and when that was.
    fn seconds(&self) -> Vec<(i32, i32)> {
        let plan = self.0.plan().expect("the plan");
        let after = |date: Date| (date - TODAY).get_days();
        let second = |day: &PlanDay| match day.twice {
            Twice::Again(cooked) => Some((after(day.date), after(cooked))),
            Twice::No | Twice::Cooked { .. } => None,
        };
        plan.iter().filter_map(second).collect()
    }
}

#[test]
fn both_evenings_of_a_dish_are_put_off_by_a_day_and_come_back() {
    let (home, goulash) = cooked_twice();
    let omelette = home.knows("Omeleta", 15, "vejce");
    let salmon = home.knows("Losos", 30, "losos");
    home.plan(2, Who::Two, Some(salmon), None);
    let before = home.week();
    let done = home.have(Instead::Meal(omelette));
    assert_eq!(done.moved_to, Some(TODAY + 1.day()));
    let second = Moved {
        meal_id: goulash,
        name: "Guláš".to_owned(),
        again: true,
        to: Some(TODAY + 3.days()),
        // The guests come along, and nobody has touched that evening.
        people: Some(People {
            who: Who::Family,
            portions: Some(5),
        }),
    };
    assert_eq!(done.moved, [second]);
    let dinners: Vec<_> = home.week().into_iter().map(|day| day.1).collect();
    let expected = [omelette, goulash, salmon, goulash].map(Some);
    assert_eq!(dinners[..4], expected);
    assert_eq!(home.seconds(), [(3, 1)]);
    assert_eq!(home.waiting(), Some(("Guláš".to_owned(), Some(1))));

    // Another hurry of the same evening starts from the plan as it was.
    let toast = home.knows("Topinky", 10, "chléb");
    assert_eq!(
        home.have(Instead::Meal(toast)).moved_to,
        Some(TODAY + 1.day())
    );
    assert_eq!(home.seconds(), [(3, 1)]);
    home.take_back().expect("taken back");
    assert_eq!(home.week(), before);
    assert_eq!(home.seconds(), [(1, 0)]);
}

#[test]
fn a_second_evening_without_a_free_day_is_dropped_and_no_other_dinner_with_it() {
    let (home, goulash) = cooked_twice();
    let omelette = home.knows("Omeleta", 15, "vejce");
    let salmon = home.knows("Losos", 30, "losos");
    for offset in 2..5 {
        home.plan(offset, Who::Two, Some(salmon), None);
    }
    let before = home.week();
    let done = home.have(Instead::Meal(omelette));
    assert_eq!(done.moved_to, Some(TODAY + 1.day()));
    assert_eq!(done.moved.first().map(|second| second.to), Some(None));
    let dinners: Vec<_> = home.week().into_iter().map(|day| day.1).collect();
    let expected = [omelette, goulash, salmon, salmon, salmon].map(Some);
    assert_eq!(dinners, expected);
    assert_eq!(home.seconds(), []);
    home.take_back().expect("taken back");
    assert_eq!(home.week(), before);
    assert_eq!(home.seconds(), [(1, 0)]);
}

#[test]
fn a_dinner_that_is_only_warmed_up_needs_no_hurry() {
    let (home, _) = Home::new();
    let soup = home.knows("Polévka", 60, "mrkev");
    home.plan(-1, Who::Family, Some(soup), None);
    home.again(0, -1, soup);
    let refused = have_instead(&home.0, &home.hurry(), Instead::Nobody, TODAY);
    assert!(refused.is_err());
    assert_eq!(home.day(0).1, Some(soup));
}

#[test]
fn a_dish_for_two_evenings_does_not_change_places_by_itself() {
    let swap = |again: &dyn Fn(&Home, i64, i64)| {
        let (home, goulash) = Home::new();
        home.plan(0, Who::Family, Some(goulash), None);
        let salmon = home.knows("Losos", 30, "300 g losos");
        home.plan(1, Who::Family, Some(salmon), None);
        again(&home, goulash, salmon);
        home.buys_everything();
        home.swap()
    };
    assert_eq!(swap(&|_, _, _| ()), Some(1));
    assert_eq!(swap(&|home, _, salmon| home.again(2, 1, salmon)), None);
    assert_eq!(swap(&|home, goulash, _| home.again(2, 0, goulash)), None);
}

/// Whatever the week is: a hurry leaves a plan where nobody eats what was not cooked, takes
/// no other dinner away, and can be taken back with all the food.
#[test]
fn after_any_week_a_hurry_can_be_taken_back() {
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
    let mut below = |end: u64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 11) % end
    };
    let mut put_off_twice = 0;
    for _ in 0..150 {
        let (home, goulash) = Home::new();
        let quick = home.knows("Omeleta", 15, "3 vejce");
        let others = [
            goulash,
            home.knows("Kari", 40, "600 g kuřecí prsa\n300 g rýže"),
            home.knows("Losos", 30, "300 g losos"),
        ];
        let mut any = |chance: u64| {
            (below(10) < chance).then(|| others[usize::try_from(below(3)).expect("small")])
        };
        let mut dinners = [Some(goulash); 7];
        for (offset, dinner) in (0..).zip(&mut dinners).skip(1) {
            *dinner = any(5);
            home.plan(offset, Who::Family, *dinner, None);
        }
        for cooked in 0..4 {
            let to = cooked + 1 + i32::try_from(below(3)).expect("small");
            let index = |offset: i32| usize::try_from(offset).expect("a day of the week");
            let is_free = dinners[index(to)].is_none();
            let is_cooked = home.seconds().iter().all(|(second, _)| *second != cooked);
            if let Some(meal) = dinners[index(cooked)].filter(|_| is_free && is_cooked)
                && home.seconds().iter().all(|(_, first)| *first != cooked)
                && below(2) == 0
            {
                home.again(to, cooked, meal);
                dinners[index(to)] = Some(meal);
            }
        }
        if below(2) == 0 {
            home.buys_everything();
        }
        let days = |home: &Home| -> Vec<_> {
            let days = (0..7).map(|offset| home.day(offset));
            days.map(|(who, meal, portions, _)| (who, meal, portions))
                .collect()
        };
        let list = |home: &Home| {
            let monday = monday_of(TODAY);
            let list = shopping::list(&home.0, monday, TODAY).expect("a list");
            let to_buy = list.items.into_iter().filter(|item| !item.at_home);
            to_buy
                .map(|item| (item.key, format!("{:?}", item.need)))
                .collect::<Vec<_>>()
        };
        let (before, twice, to_buy) = (days(&home), home.seconds(), list(&home));

        let instead = match below(4) {
            0 => Instead::Nobody,
            _ => Instead::Meal(quick),
        };
        let have = |store: &Store| have_instead(store, &home.hurry(), instead, TODAY);
        let (done, _) = changing::change(&home.0, TODAY, have).expect("changed");
        put_off_twice += usize::from(!done.moved.is_empty());
        let plan = home.0.plan().expect("the plan");
        for (second, cooked) in home.seconds() {
            let first = find(&plan, TODAY + cooked.days()).expect("the day it is cooked");
            assert_eq!(first.meal_id, home.day(second).1, "{before:?}");
            assert!((1..=3).contains(&(second - cooked)), "{before:?}");
        }
        for (offset, (_, meal, _)) in (0..).zip(&before).skip(1) {
            let is_its = twice.contains(&(offset, 0));
            let is_there = days(&home).iter().any(|(_, there, _)| there == meal);
            assert!(meal.is_none() || is_its || is_there, "{before:?}");
        }

        let back = |store: &Store| take_back(store, home.shown(), TODAY);
        changing::change(&home.0, TODAY, back).expect("taken back");
        assert_eq!(days(&home), before);
        assert_eq!(home.seconds(), twice, "{before:?}");
        assert_eq!(list(&home), to_buy, "{before:?}");
    }
    assert!(put_off_twice > 20, "{put_off_twice}");
}

#[test]
fn an_evening_for_others_keeps_them_and_that_is_said() {
    let (home, goulash) = Home::new();
    let omelette = home.knows("Omeleta", 15, "vejce");
    home.plan(1, Who::Two, None, None);
    let done = home.have(Instead::Meal(omelette));
    assert_eq!(done.moved_to, Some(TODAY + 1.day()));
    let (who, meal, portions, _) = home.day(1);
    assert_eq!((who, meal, portions), (Who::Two, Some(goulash), None));
    let two = People {
        who: Who::Two,
        portions: None,
    };
    assert_eq!(done.people, Some(two));
}

#[test]
fn an_evening_nobody_spoke_of_that_gets_others_says_so() {
    let two = People {
        who: Who::Two,
        portions: None,
    };
    let (home, goulash) = Home::new();
    let omelette = home.knows("Omeleta", 15, "vejce");
    home.plan(0, Who::Two, Some(goulash), None);
    let done = home.have(Instead::Meal(omelette));
    // The family eats then as a rule.
    assert_eq!(home.day(1).0, Who::Two);
    assert_eq!(done.people, Some(two));

    // Whoever eats there always is nothing to tell.
    let (home, goulash) = Home::new();
    home.plan(0, Who::Family, Some(goulash), None);
    let omelette = home.knows("Omeleta", 15, "vejce");
    assert_eq!(home.have(Instead::Meal(omelette)).people, None);
}
