//! Walks as a couple would take them, on invented meals.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};

use super::*;
use crate::dates::days_between;
use crate::planner::{FillDay, FillRequest, fill};
use crate::refusal::{self, During};
use crate::store::{Editor, MealData, Taste, Traits};
use crate::taste;

const MONDAY: Date = jiff::civil::date(2026, 12, 28);

/// A small generator, so that a failure can be repeated.
struct Dice(Cell<u64>);

impl Dice {
    fn new(seed: u64) -> Self {
        Self(Cell::new(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1))
    }

    fn roll(&self) -> f64 {
        let mut state = self.0.get();
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        self.0.set(state);
        (state >> 11) as f64 / (1_u64 << 53) as f64
    }
}

fn meal(number: usize) -> MealData {
    MealData {
        name: format!("Jídlo {number}"),
        servings: 4,
        minutes: Some(30),
        kids_eat: true,
        ingredients: String::new(),
        steps: String::new(),
    }
}

/// A store with some meals, changed by `adjust` before they are added.
fn store_with(meals: usize, adjust: impl Fn(usize, &mut MealData)) -> (Store, Vec<i64>) {
    let store = Store::in_memory().expect("in-memory database");
    let add = |number| {
        let mut data = meal(number);
        adjust(number, &mut data);
        store.add_meal(&data).expect("added")
    };
    let ids = (0..meals).map(add).collect();
    (store, ids)
}

/// Walks through Monday to Friday; `feels_like` answers the offers.
struct Walk<'a> {
    store: &'a Store,
    today: Date,
    question: Question,
}

impl<'a> Walk<'a> {
    fn new(store: &'a Store, monday: Date, family: &[usize]) -> Self {
        Self::through(5, store, monday, family)
    }

    fn through(days: usize, store: &'a Store, monday: Date, family: &[usize]) -> Self {
        let day = |offset: usize| WalkDay {
            date: monday + (offset as i64).days(),
            who: if family.contains(&offset) {
                Who::Family
            } else {
                Who::Two
            },
            meal_id: None,
        };
        Self {
            store,
            today: monday,
            question: Question {
                date: monday,
                days: (0..days).map(day).collect(),
                refused: HashSet::new(),
                workday_minutes: Some(60),
                prefer_at_home: false,
                new_dishes: false,
            },
        }
    }

    fn ask(&mut self, day: usize, dice: &Dice) -> Answer {
        self.question.date = self.question.days[day].date;
        offer(self.store, &self.question, self.today, || dice.roll()).expect("an answer")
    }

    fn offered(&mut self, day: usize, dice: &Dice) -> Option<i64> {
        self.ask(day, dice).suggestion.map(|offer| offer.meal.id)
    }

    fn refuse(&mut self, meal: i64) {
        self.question.refused.insert(meal);
        refusal::refuse(self.store, meal, During::Planning, false, self.today).expect("refused");
    }

    fn save(self) {
        let plan = self.store.plan().expect("a plan");
        let days = self.question.days.iter().map(|day| AgreedDay {
            date: day.date,
            who: day.who,
            meal_id: day.meal_id,
            revision: revision(find(&plan, day.date)),
        });
        let agreed = Agreed {
            days: days.collect(),
        };
        save(self.store, &agreed, self.today).expect("saved");
    }
}

#[test]
fn no_meal_is_offered_twice_and_the_refused_ones_come_only_when_asked() {
    let (store, ids) = store_with(3, |_, _| ());
    let dice = Dice::new(1);
    let mut walk = Walk::new(&store, MONDAY, &[]);
    let first = walk.offered(0, &dice).expect("an offer");
    walk.question.days[0].meal_id = Some(first);
    let mut seen = HashSet::from([first]);
    for _ in 0..2 {
        let next = walk.offered(1, &dice).expect("an offer");
        assert!(seen.insert(next));
        walk.refuse(next);
    }
    assert_eq!(seen.len(), ids.len());
    let nothing = walk.ask(1, &dice);
    assert!(nothing.suggestion.is_none());
    assert_eq!(nothing.refused_fit, 2);
    // "Go through them again."
    walk.question.refused.clear();
    assert_ne!(walk.offered(1, &dice).expect("an offer"), first);

    // Refused last week, all of them: there is still something to eat.
    let (store, _) = store_with(3, |_, _| ());
    for id in store.meals().expect("meals").iter().map(|meal| meal.id) {
        for back in 0..3 {
            let day = MONDAY - i64::from(back).days();
            refusal::refuse(&store, id, During::Planning, false, day).expect("refused");
        }
    }
    assert!(Walk::new(&store, MONDAY, &[]).offered(0, &dice).is_some());

    let (empty, _) = store_with(0, |_, _| ());
    let nothing = Walk::new(&empty, MONDAY, &[]).ask(0, &dice);
    assert!(nothing.suggestion.is_none());
    assert_eq!(nothing.refused_fit, 0);
}

#[test]
fn the_only_meal_for_the_children_waits_for_them() {
    let (store, ids) = store_with(6, |number, meal| meal.kids_eat = number == 0);
    for seed in 0..200 {
        let dice = Dice::new(seed);
        let mut walk = Walk::new(&store, MONDAY, &[4]);
        for day in 0..5 {
            let meal = walk.offered(day, &dice);
            assert_eq!(meal == Some(ids[0]), day == 4, "seed {seed}, day {day}");
            walk.question.days[day].meal_id = meal;
        }
    }
}

#[test]
fn a_longer_meal_is_better_than_none() {
    let (store, ids) = store_with(2, |number, meal| {
        meal.minutes = Some(if number == 0 { 20 } else { 120 });
    });
    let dice = Dice::new(1);
    let mut walk = Walk::new(&store, MONDAY, &[]);
    assert_eq!(walk.offered(0, &dice), Some(ids[0]));
    walk.refuse(ids[0]);
    assert_eq!(walk.offered(0, &dice), Some(ids[1]));
}

#[test]
fn a_day_planned_anew_gets_another_meal() {
    let (store, ids) = store_with(2, |_, _| ());
    let mut walk = Walk::new(&store, MONDAY, &[]);
    walk.question.days.truncate(1);
    walk.question.days[0].meal_id = Some(ids[0]);
    walk.save();
    for seed in 0..50 {
        let mut again = Walk::new(&store, MONDAY, &[]);
        again.question.days.truncate(1);
        assert_eq!(again.offered(0, &Dice::new(seed)), Some(ids[1]));
    }
}

#[test]
fn new_dishes_come_when_wanted_and_two_at_most() {
    let (store, _) = store_with(20, |_, _| ());
    let tips: HashSet<i64> = (100..110)
        .map(|number| {
            let id = store.add_meal(&meal(number)).expect("added");
            store.make_tip(id).expect("a tip");
            id
        })
        .collect();
    let mut twice = 0;
    for seed in 0..300 {
        let dice = Dice::new(seed);
        for wanted in [false, true] {
            let mut walk = Walk::new(&store, MONDAY, &[]);
            walk.question.new_dishes = wanted;
            let mut new = 0;
            for day in 0..5 {
                let meal = walk.offered(day, &dice).expect("an offer");
                new += usize::from(tips.contains(&meal));
                walk.question.days[day].meal_id = Some(meal);
            }
            match wanted {
                true => assert!((1..=2).contains(&new), "seed {seed}: {new}"),
                false => assert_eq!(new, 0, "seed {seed}"),
            }
            twice += usize::from(new == 2);
        }
    }
    assert!((30..200).contains(&twice), "{twice}");

    // Without own meals the new ones do.
    let (store, ids) = store_with(1, |_, _| ());
    store.make_tip(ids[0]).expect("a tip");
    let mut walk = Walk::new(&store, MONDAY, &[]);
    assert_eq!(walk.offered(0, &Dice::new(1)), None);
    walk.question.new_dishes = true;
    assert_eq!(walk.offered(0, &Dice::new(1)), Some(ids[0]));
}

/// The meals of the simulated household: 130, a quarter not for children, some
/// slow ones, twelve groups of three to six, seven bases and six proteins.
fn household(dice: &Dice) -> (Store, HashMap<i64, Traits>) {
    household_with(130, dice)
}

/// The same with so many meals.
fn household_with(meals: usize, dice: &Dice) -> (Store, HashMap<i64, Traits>) {
    let (store, ids) = store_with(meals, |number, meal| {
        meal.kids_eat = number % 4 != 0;
        meal.minutes = (number % 13 != 0).then_some(15 + 5 * (number as u32 % 12));
    });
    let some = |kind: &str, of: f64| Some(format!("{kind} {}", (dice.roll() * of) as u32));
    let traits: HashMap<i64, Traits> = ids
        .into_iter()
        .enumerate()
        .map(|(number, id)| {
            let traits = Traits {
                group: (number < 54).then(|| format!("skupina {}", number % 12)),
                base: some("příloha", 7.0),
                protein: some("maso", 6.0),
            };
            store.set_traits(id, &traits, Editor::Person).expect("set");
            (id, traits)
        })
        .collect();
    (store, traits)
}

const WEEKS: i64 = 26;

/// What happened in half a year of planning; adds up over more households.
#[derive(Default)]
struct Tally {
    dinners: usize,
    meals: usize,
    most_frequent: usize,
    shortest_repeat: i32,
    /// Dinners of a meal that was eaten less than five weeks ago.
    early_repeats: usize,
    /// Pairs of dinners of one group within two weeks.
    close_groups: usize,
    neighbours: usize,
    same_base: usize,
    same_protein: usize,
    /// Weeks with one protein three times or more.
    monotonous_weeks: usize,
    offers: usize,
    refusals: usize,
    refused_meals: usize,
    returned_meals: usize,
    /// Refused meals offered again, of all that could be: one or two weeks
    /// after the refusal, and seven to twelve.
    soon: (usize, usize),
    later: (usize, usize),
}

/// Every fourth offer is refused.
fn half_a_year(seed: u64, tally: &mut Tally) {
    let dice = Dice::new(seed);
    let (store, traits) = household(&dice);
    let mut eaten: Vec<(Date, i64)> = Vec::new();
    let mut refused: Vec<(Date, i64)> = Vec::new();
    let mut offered: Vec<(Date, i64)> = Vec::new();
    for week in 0..WEEKS {
        let monday = MONDAY + (7 * week).days();
        let mut walk = Walk::new(&store, monday, &[0, 2]);
        for day in 0..5 {
            loop {
                let meal = walk.offered(day, &dice).expect("an offer");
                assert!(!walk.question.refused.contains(&meal));
                offered.push((monday, meal));
                if dice.roll() < 0.25 {
                    walk.refuse(meal);
                    refused.push((monday, meal));
                    continue;
                }
                walk.question.days[day].meal_id = Some(meal);
                eaten.push((monday + (day as i64).days(), meal));
                break;
            }
        }
        walk.save();
    }

    let mut times: HashMap<i64, usize> = HashMap::new();
    for (_, meal) in &eaten {
        *times.entry(*meal).or_default() += 1;
    }
    tally.dinners += eaten.len();
    tally.meals += times.len();
    tally.most_frequent = tally
        .most_frequent
        .max(times.values().max().copied().unwrap_or_default());
    for (index, (date, meal)) in eaten.iter().enumerate() {
        for (other_date, other) in &eaten[..index] {
            let days = days_between(*other_date, *date);
            if meal == other {
                tally.shortest_repeat = tally.shortest_repeat.min(days);
                tally.early_repeats += usize::from(days < 35);
            }
            let (one, two) = (&traits[meal], &traits[other]);
            let is_alike = one.group.is_some() && one.group == two.group;
            tally.close_groups += usize::from(is_alike && days < 14);
            if days == 1 {
                tally.neighbours += 1;
                tally.same_base += usize::from(one.base == two.base);
                tally.same_protein += usize::from(one.protein == two.protein);
            }
        }
    }

    for week in eaten.chunks(5) {
        let mut proteins: HashMap<&str, usize> = HashMap::new();
        for (_, meal) in week {
            if let Some(protein) = &traits[meal].protein {
                *proteins.entry(protein).or_default() += 1;
            }
        }
        tally.monotonous_weeks += usize::from(proteins.values().any(|times| *times > 2));
    }

    tally.offers += offered.len();
    tally.refusals += refused.len();
    let end = MONDAY + (7 * WEEKS).days();
    let again = |(hits, chances): &mut (usize, usize), weeks: std::ops::RangeInclusive<i64>| {
        for (date, meal) in &refused {
            for monday in weeks.clone().map(|week| *date + (7 * week).days()) {
                *chances += usize::from(monday < end);
                *hits += usize::from(offered.contains(&(monday, *meal)));
            }
        }
    };
    again(&mut tally.soon, 1..=2);
    again(&mut tally.later, 7..=12);
    let refused_meals: HashSet<i64> = refused.iter().map(|(_, meal)| *meal).collect();
    tally.refused_meals += refused_meals.len();
    tally.returned_meals += refused_meals
        .iter()
        .filter(|meal| offered.iter().filter(|(_, other)| other == *meal).count() > 1)
        .count();
}

/// Run it with `--nocapture` to see the numbers. Refusals are few in one half a
/// year, so it takes more households to see what they do.
#[test]
fn half_a_year_of_dinners_is_varied() {
    const HOUSEHOLDS: usize = 8;
    let mut tally = Tally {
        shortest_repeat: i32::MAX,
        ..Tally::default()
    };
    for seed in 1..=HOUSEHOLDS as u64 {
        half_a_year(seed, &mut tally);
    }
    let percent = |(hits, chances): (usize, usize)| 100.0 * hits as f64 / chances as f64;
    let usual = percent((tally.offers, HOUSEHOLDS * WEEKS as usize * 130));
    let (soon, later) = (percent(tally.soon), percent(tally.later));
    let meals = tally.meals / HOUSEHOLDS;
    println!("{HOUSEHOLDS} households, {} dinners", tally.dinners);
    println!(
        "{meals} different meals each, the most frequent {}×, shortest repeat {} days",
        tally.most_frequent, tally.shortest_repeat
    );
    println!(
        "eaten again within five weeks: {}, weeks with one protein three times: {}",
        tally.early_repeats, tally.monotonous_weeks
    );
    println!("one group within 14 days: {}", tally.close_groups);
    println!(
        "of {} neighbouring days: same base {}, same protein {}",
        tally.neighbours, tally.same_base, tally.same_protein
    );
    println!(
        "offered in a week: any meal {usual:.1} %, refused {soon:.1} % in weeks 1-2, {later:.1} % in weeks 7-12"
    );
    println!(
        "{} refusals of {} meals, {} offered again",
        tally.refusals, tally.refused_meals, tally.returned_meals
    );

    assert_eq!(tally.dinners, HOUSEHOLDS * 130);
    // The aim is six weeks; it is not a sharp line.
    assert!(tally.shortest_repeat >= 14);
    assert!(tally.early_repeats * 50 <= tally.dinners);
    assert!(meals >= 70);
    assert!(tally.most_frequent <= 5);
    // A soft rule; one in a thousand may slip through.
    assert!(tally.close_groups <= 2);
    // By chance it would be a seventh and a sixth of them.
    assert!(tally.same_base * 25 <= tally.neighbours);
    assert!(tally.same_protein * 15 <= tally.neighbours);
    assert!(tally.monotonous_weeks * 20 <= HOUSEHOLDS * WEEKS as usize);
    assert!(soon < usual * 0.3);
    assert!(later > usual * 0.9);
    assert!(tally.returned_meals * 2 > tally.refused_meals);
}

/// What a couple thinks of a meal, by its number: every tenth they want more
/// often and one of thirteen never again.
fn opinion(number: usize) -> Taste {
    match number {
        number if number.is_multiple_of(10) => Taste::Often,
        number if number % 13 == 5 => Taste::Never,
        _ => Taste::Sometimes,
    }
}

/// What came of some years in which the couple says how the dinners were. They
/// plan so many days of each week, without a limit of time.
struct Years {
    /// By the number of the meal: weeks it was offered in and its dinners.
    offered: Vec<Vec<i64>>,
    dinners: Vec<Vec<Date>>,
    /// The week somebody said that they never want it.
    given_up: Vec<Option<i64>>,
}

const LONG: std::ops::RangeInclusive<usize> = 10..=11;

/// More than an hour, see `household`.
fn is_long(number: usize) -> bool {
    LONG.contains(&(number % 12)) && !number.is_multiple_of(13)
}

fn years_of_opinions(seed: u64, days: usize, weeks: i64) -> Years {
    let dice = Dice::new(seed);
    let (store, _) = household(&dice);
    let ids: Vec<i64> = (0..130)
        .map(|number| {
            let name = format!("Jídlo {number}");
            let meals = store.meals().expect("meals");
            let meal = meals.iter().find(|meal| meal.data.name == name);
            meal.expect("the meal").id
        })
        .collect();
    let number_of = |id: i64| ids.iter().position(|other| *other == id).expect("known");
    let mut years = Years {
        offered: vec![Vec::new(); 130],
        dinners: vec![Vec::new(); 130],
        given_up: vec![None; 130],
    };
    for week in 0..weeks {
        let monday = MONDAY + (7 * week).days();
        let mut walk = Walk::through(days, &store, monday, &[0, 2, 5]);
        walk.question.workday_minutes = None;
        for day in 0..days {
            loop {
                let meal = walk.offered(day, &dice).expect("an offer");
                years.offered[number_of(meal)].push(week);
                if dice.roll() < 0.2 {
                    walk.refuse(meal);
                    continue;
                }
                walk.question.days[day].meal_id = Some(meal);
                years.dinners[number_of(meal)].push(monday + (day as i64).days());
                break;
            }
        }
        walk.save();
        // Every other question is left without an answer.
        let plan = store.plan().expect("a plan");
        for day in 1..=days {
            let today = monday + (day as i64).days();
            let asked = taste::to_ask(&store, &plan, today).expect("a question");
            if let Some(evening) = asked.filter(|_| dice.roll() < 0.5) {
                let number = number_of(evening.meal_id);
                let opinion = opinion(number);
                taste::say(&store, evening.meal_id, Some(opinion)).expect("said");
                if opinion == Taste::Never {
                    years.given_up[number] = Some(week);
                }
            }
        }
    }
    years
}

/// Run it with `--nocapture` to see the numbers.
#[test]
fn opinions_and_long_meals_leave_the_dinners_varied() {
    const WEEKS: i64 = 104;
    for (seed, days) in [(1, 7), (2, 7), (3, 5), (4, 5)] {
        let years = years_of_opinions(seed, days, WEEKS);
        let average = |wanted: &dyn Fn(usize) -> bool| {
            let numbers: Vec<usize> = (0..130).filter(|number| wanted(*number)).collect();
            let dinners = numbers.iter().map(|number| years.dinners[*number].len());
            dinners.sum::<usize>() as f64 / numbers.len() as f64
        };
        let is = |number, taste| opinion(number) == taste;
        let often = average(&|number| is(number, Taste::Often) && !is_long(number));
        let usual = average(&|number| is(number, Taste::Sometimes) && !is_long(number));
        let long = average(&|number| is(number, Taste::Sometimes) && is_long(number));

        let dates = |wanted: &dyn Fn(usize) -> bool, workday: bool| {
            let wanted = (0..130).filter(|number| wanted(*number));
            let dates = wanted.flat_map(|number| &years.dinners[number]);
            dates.filter(|date| is_workday(**date) == workday).count()
        };
        let share = |workday| {
            100.0 * dates(&is_long, workday) as f64 / dates(&|_| true, workday).max(1) as f64
        };
        let gaps = years.dinners.iter().flat_map(|dates| {
            let pairs = dates.windows(2);
            pairs.map(|pair| days_between(pair[0], pair[1]))
        });
        let gaps: Vec<i32> = gaps.collect();
        let shortest = gaps.iter().min().copied().expect("repeats");
        let early = gaps.iter().filter(|days| **days < 35).count();
        // The longest time without an offer, for those that are still wanted.
        let mut longest_silence = 0;
        for number in 0..130 {
            let offered = &years.offered[number];
            if let Some(week) = years.given_up[number] {
                assert!(offered.iter().all(|other| *other <= week), "{number}");
                continue;
            }
            let ends = [0].into_iter().chain(offered.iter().copied());
            let next = offered.iter().copied().chain([WEEKS]);
            let silence = ends.zip(next).map(|(one, other)| other - one).max();
            longest_silence = longest_silence.max(silence.unwrap_or(WEEKS));
            assert!(
                !offered.is_empty(),
                "seed {seed}: {number} was never offered"
            );
        }
        let given_up = years.given_up.iter().flatten().count();
        println!(
            "{days} days a week, {WEEKS} weeks: dinners of a meal: wanted often {often:.1}, \
             others {usual:.1}, over an hour {long:.1}; {given_up} given up"
        );
        println!(
            "  over an hour: {:.1} % of working days, {:.1} % of weekends; shortest repeat \
             {shortest} days, {early} of {} within five weeks; longest without an offer \
             {longest_silence} weeks",
            share(true),
            share(false),
            gaps.len()
        );

        assert!(often > usual * 1.1, "seed {seed}");
        assert!(given_up >= 7, "seed {seed}");
        // They are a sixth of the meals.
        assert!((1.0..10.0).contains(&share(true)), "seed {seed}");
        assert!(days == 5 || share(false) > 15.0, "seed {seed}");
        assert!(shortest >= 14, "seed {seed}");
        assert!(early * 25 <= gaps.len(), "seed {seed}");
    }
}

/// Weeks planned at once, Monday to Friday and then all seven days, without a limit of
/// time. Run it with `--nocapture` to see the numbers.
#[test]
fn quick_plans_are_short_on_working_days_and_varied() {
    const WEEKS: i64 = 52;
    for (meals, days) in [(130, 5), (130, 7), (41, 5), (41, 7)] {
        let mut eaten: Vec<Vec<(Date, i64)>> = Vec::new();
        let mut long = 0;
        let mut same_base = 0;
        let mut different = 0;
        for seed in 1..=4 {
            let dice = Dice::new(seed);
            let (store, traits) = household_with(meals, &dice);
            let minutes: HashMap<i64, Option<u32>> = store
                .meals()
                .expect("meals")
                .into_iter()
                .map(|meal| (meal.id, meal.data.minutes))
                .collect();
            let mut dinners = Vec::new();
            for week in 0..WEEKS {
                let monday = MONDAY + (7 * week).days();
                let day = |offset: i64| FillDay {
                    date: monday + offset.days(),
                    who: Who::Family,
                    revision: 0,
                };
                let request = FillRequest {
                    days: (0..days).map(day).collect(),
                    workday_minutes: None,
                    prefer_at_home: false,
                    replan: true,
                    new_dishes: false,
                };
                fill(&store, monday, &request, monday, || dice.roll()).expect("planned");
            }
            for day in store.plan().expect("a plan") {
                let meal = day.meal_id.expect("a dinner");
                long += usize::from(
                    is_workday(day.date) && minutes[&meal].is_some_and(|minutes| minutes > 60),
                );
                dinners.push((day.date, meal));
            }
            dinners.sort_unstable();
            same_base += dinners
                .windows(2)
                .filter(|pair| days_between(pair[0].0, pair[1].0) == 1)
                .filter(|pair| traits[&pair[0].1].base == traits[&pair[1].1].base)
                .count();
            let all: HashSet<i64> = dinners.iter().map(|(_, meal)| *meal).collect();
            different += all.len();
            eaten.push(dinners);
        }
        let mut gaps = Vec::new();
        for dinners in &eaten {
            let mut last: HashMap<i64, Date> = HashMap::new();
            for (date, meal) in dinners {
                if let Some(before) = last.insert(*meal, *date) {
                    gaps.push(days_between(before, *date));
                }
            }
        }
        gaps.sort_unstable();
        let dinners: usize = eaten.iter().map(Vec::len).sum();
        let early = gaps.iter().filter(|days| **days < 14).count();
        println!(
            "{meals} meals, {days} days a week: {long} of {dinners} dinners long on a working day; \
             {} different meals each, same base next day {same_base}; repeats after {} days in \
             the middle, {early} within two weeks",
            different / eaten.len(),
            gaps[gaps.len() / 2],
        );
        assert_eq!(long, 0);
        assert!(gaps[0] >= 7);
        assert!(early * 100 <= dinners, "{early}");
    }
}
