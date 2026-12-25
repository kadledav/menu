//! Households that change their plan, shop for several weeks, put the food away when they
//! like and change their minds about yesterday, next to a record of what really happened.
//! Each dinner of theirs takes one broccoli or none, so what is there is easily counted. Some
//! need just some of it, without an amount or by the spoon: that takes nothing, but there has
//! to be any.
//!
//! Whatever they do, for no day ahead there is less than the lists count on. And without a
//! phone that tells late nobody is asked for what is there, but for a dinner of the past of
//! which nobody can tell any more what it was cooked from.
//!
//! Some evenings are to be without meat. The app offers none for them, and moves a dinner with
//! it there only when no other evening of the week is free.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use jiff::ToSpan;
use jiff::civil::Date;
use serde_json::{Value, json};

use super::facts::{Facts, Place, Random, Rice};
use super::{Home, Item};
use crate::meatless::{self, clash};
use crate::need::{is_sold, needs_of};
use crate::planner::SuggestRequest;
use crate::stock::{Share, Stock, foods};
use crate::store::{HabitDay, PlanDay, Twice, Who};
use crate::three;
use crate::twice::{Rest, eat_rest};
use crate::uncooked::evening;

const BROCCOLI: &str = "brokolice";
/// How long food waits for a dinner after the one it was bought for.
const WAITS_DAYS: i32 = 14;
/// How long somebody may say what a dinner of the past was.
const REMEMBERED_DAYS: i32 = 14;

/// What the other phone bought without a connection and could not tell yet.
struct Untold {
    week: i32,
    change: Value,
    lot: u32,
    /// How much of it nobody cooked from.
    left: i64,
}

struct Tick {
    week: i32,
    mark: String,
    lot: u32,
}

/// What some households do and others do not.
#[derive(Clone, Copy)]
struct Habits {
    /// Does a phone sometimes lose its connection?
    has_untold_shopping: bool,
    /// Do they take ticks back?
    takes_back: bool,
}

struct Household {
    home: Home,
    random: Random,
    facts: Facts,
    ticks: Vec<Tick>,
    habits: Habits,
    untold: Option<Untold>,
    /// How many may be asked for once too often. Nobody can tell from where a dinner had its
    /// food that was not bought, or that somebody says was cooked after all. The food of one
    /// that was called off may be too old by now. And who removes what is in the kitchen may
    /// have cooked from the basket meanwhile.
    doubt: i64,
    /// A known limit: when a purchase that was told late is taken back, the app does not know
    /// which dinners were cooked from it before it was told, and counts on so much that they
    /// had from elsewhere.
    late_and_unticked: i64,
}

fn count(pieces: i64) -> Rice {
    Rice { grams: 0, pieces }
}

fn pieces(amounts: Option<&crate::amounts::Amounts>) -> i64 {
    amounts.map_or(0, |amounts| Rice::of(amounts).pieces)
}

/// The app tells no amount of what is to be bought when any packet does.
fn is_just_some(amounts: &crate::amounts::Amounts) -> bool {
    !amounts.keys().any(|unit| is_sold(unit))
}

impl Household {
    const DAYS: i32 = 42;

    fn new(seed: u64, habits: Habits) -> Self {
        let home = Home::new();
        for weekday in 0..7 {
            let habit = HabitDay {
                weekday,
                chosen: true,
                who: Who::Family,
            };
            home.store.set_habit(&habit).expect("set");
        }
        Self {
            home,
            random: Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1),
            facts: Facts::default(),
            ticks: Vec::new(),
            habits,
            untold: None,
            doubt: 0,
            late_and_unticked: 0,
        }
    }

    /// One of a dozen dishes with it, or without it.
    fn dish(&mut self, with_broccoli: bool) -> String {
        let carrots = 100 * (self.random.below(12) + 1);
        let meat = match self.random.below(4) {
            0 => "\n400 g kuřecí prsa",
            _ => "",
        };
        match with_broccoli {
            true => format!("1 {BROCCOLI}\n{carrots} g mrkev{meat}"),
            false => {
                let some = match self.random.below(8) {
                    0 => format!("{BROCCOLI}\n"),
                    1 => format!("1 lžíce {BROCCOLI}\n"),
                    _ => String::new(),
                };
                format!("{some}{carrots} g mrkev{meat}")
            }
        }
    }

    fn some_day(&mut self) -> i32 {
        self.home.today + self.random.below(18)
    }

    /// This week or one of the next two.
    fn some_week(&mut self) -> i32 {
        self.home.today / 7 + self.random.below(3)
    }

    /// Is it what was cooked on another day? That is good only for some days.
    fn is_rest(&self, day: i32) -> bool {
        let day = self.home.planned(day);
        day.is_some_and(|day| matches!(day.twice, Twice::Again(_)))
    }

    fn is_movable(&self, day: i32) -> bool {
        let meal = self.home.planned(day).and_then(|day| day.meal_id);
        meal.is_some() && !self.is_rest(day)
    }

    /// Is there broccoli in what is cooked that day?
    fn needs(&self, day: i32) -> bool {
        self.home.planned(day).is_some_and(|day| self.is_with(&day))
    }

    fn is_with(&self, day: &PlanDay) -> bool {
        self.has_line(day, |line| line == format!("1 {BROCCOLI}"))
    }

    /// Does what is cooked that day need just some of it?
    fn needs_some(&self, day: i32) -> bool {
        let is_some = |line: &str| line == BROCCOLI || line == format!("1 lžíce {BROCCOLI}");
        self.home
            .planned(day)
            .is_some_and(|day| self.has_line(&day, is_some))
    }

    fn has_line(&self, day: &PlanDay, is_it: impl Fn(&str) -> bool) -> bool {
        let is_cooked = !matches!(day.twice, Twice::Again(_));
        is_cooked
            && day.meal_id.is_some_and(|id| {
                let meal = self.home.store.meal(id).expect("a meal").data;
                meal.ingredients.lines().any(is_it)
            })
    }

    /// What each dinner ahead has and lacks.
    fn shares(&self, stock: &Stock, from: i32) -> BTreeMap<i32, Share> {
        let plan = self.home.store.plan().expect("a plan");
        let ahead = plan.iter().filter(|day| day.date >= Home::day(from));
        let needs = needs_of(&self.home.store, ahead).expect("needs");
        let needs = needs.iter().filter(|need| need.key == self.key());
        let offset = |date| crate::dates::days_between(Home::day(0), date);
        needs
            .map(|need| (offset(need.date), stock.share(need)))
            .collect()
    }

    fn key(&self) -> String {
        crate::food::key_of(BROCCOLI)
    }

    fn line(&self, week: i32) -> Option<Item> {
        let mut items = self.home.items(week).into_iter();
        items.find(|item| item.key == self.key() && !item.at_home && !item.bought)
    }

    /// Brings home what the list says, or its part for tonight.
    fn pay(&mut self, week: i32, only_tonight: bool) -> Option<(Value, u32)> {
        let item = self.line(week)?;
        let today = self.home.today;
        let tonight = item.tonight.as_ref();
        let tonight = tonight.filter(|tonight| only_tonight && tonight.rest.is_some());
        let paid = tonight.map_or(&item.part, |tonight| &tonight.need);
        let change = self.home.ticked(week, &item, tonight.is_some());
        let lot = self
            .facts
            .buy(self.home.today, week, count(pieces(Some(paid))));
        // One line for all: "2× + trochu".
        let days = match tonight {
            Some(_) => today..today + 1,
            None => today.max(7 * week)..7 * week + 7,
        };
        let stock = Stock::of(&self.home.store).expect("a stock");
        let shares = self.shares(&stock, today);
        let mut lacks = shares
            .range(days)
            .filter_map(|(_, share)| share.lacks.as_ref());
        if lacks.any(is_just_some) {
            self.facts.with_some(lot);
        }
        Some((change, lot))
    }

    fn shop(&mut self, week: i32, only_tonight: bool) {
        if let Some((change, lot)) = self.pay(week, only_tonight) {
            let mark = self.home.send(change);
            self.facts.tell(lot);
            self.ticks.push(Tick { week, mark, lot });
        }
    }

    fn shop_untold(&mut self, week: i32) {
        let before = self.facts.there().pieces;
        if self.untold.is_none()
            && let Some((change, lot)) = self.pay(week, false)
        {
            let left = self.facts.there().pieces - before;
            self.untold = Some(Untold {
                week,
                change,
                lot,
                left,
            });
        }
    }

    /// The connection is back.
    fn tell(&mut self) {
        if let Some(Untold {
            week, change, lot, ..
        }) = self.untold.take()
        {
            let mark = self.home.send(change);
            self.facts.tell(lot);
            self.ticks.push(Tick { week, mark, lot });
        }
    }

    /// Only what a list still shows as ticked can be taken back, and nobody remembers what
    /// was eaten long ago.
    fn take_back(&mut self, week: i32) {
        if 7 * week <= self.home.today - REMEMBERED_DAYS {
            return;
        }
        let shown = self.home.items(week).into_iter();
        let shown = shown.filter(|item| item.key == self.key());
        let shown: HashSet<String> = shown.flat_map(|item| item.marks).collect();
        let is_shown = |tick: &Tick| tick.week == week && shown.contains(&tick.mark);
        let mut marks: Vec<String> = self
            .ticks
            .iter()
            .filter(|tick| is_shown(tick))
            .map(|tick| tick.mark.clone())
            .collect();
        if marks.len() > 1 && self.random.below(2) == 0 {
            let one = self.random.below(i32::try_from(marks.len()).expect("few"));
            marks = vec![marks.swap_remove(usize::try_from(one).expect("an index"))];
        }
        self.untick(week, &marks);
    }

    /// They were not bought after all.
    fn untick(&mut self, week: i32, marks: &[String]) {
        if marks.is_empty() {
            return;
        }
        let names: Vec<&str> = marks.iter().map(String::as_str).collect();
        self.home.untick(week, BROCCOLI, &names);
        let (taken, left) = std::mem::take(&mut self.ticks)
            .into_iter()
            .partition(|tick| marks.contains(&tick.mark));
        self.ticks = left;
        let taken: Vec<Tick> = taken;
        for tick in taken {
            self.late_and_unticked += self.facts.cooked_untold(tick.lot).pieces;
            self.doubt += self.facts.never_bought(tick.lot).pieces;
        }
    }

    /// Somebody ticks a line that was not bought and takes it back. What the other phone
    /// bought, and may tell of meanwhile, must stay.
    fn tick_by_mistake(&mut self, week: i32) {
        let Some(item) = self.line(week) else { return };
        let change = self.home.ticked(week, &item, false);
        let told = self.random.below(3);
        if told == 0 {
            self.tell();
        }
        let mark = self.home.send(change);
        if told == 1 {
            self.tell();
        }
        self.home.untick(week, BROCCOLI, &[&mark]);
    }

    /// What waited for a dinner too long is thrown away.
    fn throw_old_away(&mut self) {
        let mut pantry = self.home.store.pantry().expect("a pantry").into_iter();
        let food = pantry.find(|item| item.food.key() == self.key());
        let left = food.and_then(|food| food.bought_for);
        let today = Home::day(self.home.today);
        if left
            .is_some_and(|left| !left.supply.is_used_up() && left.until + WAITS_DAYS.days() < today)
        {
            self.facts.throw_old_away(self.home.today);
        }
    }

    /// Somebody removes the food in the kitchen, when the page shows any.
    fn remove(&mut self) {
        let today = Home::day(self.home.today);
        let shown = foods(&self.home.store, today).expect("foods");
        let mut pantry = self.home.store.pantry().expect("a pantry").into_iter();
        if let Some(food) = pantry.find(|item| {
            item.food.key() == self.key() && shown.iter().any(|shown| shown.id == item.id)
        }) {
            self.facts.throw_all_away(self.home.today);
            self.doubt += 1;
            let store = &self.home.store;
            // As the request of the page does.
            super::note_eaten(store, Home::day(self.home.today)).expect("noted");
            let food = store
                .pantry()
                .expect("a pantry")
                .into_iter()
                .find(|it| it.id == food.id);
            let food = food.expect("there");
            store
                .remove_from_pantry(food.id, food.revision)
                .expect("removed");
        }
    }

    /// A day of the last two weeks.
    fn some_past_day(&mut self) -> Option<i32> {
        let day = self.home.today - 1 - self.random.below(REMEMBERED_DAYS.min(4 + self.home.today));
        (day >= 0).then_some(day)
    }

    /// Somebody who eats no meat comes to dinner, or does not come after all.
    fn say_meatless(&mut self, day: i32) {
        let is_on = self.random.below(3) > 0;
        let store = &self.home.store;
        meatless::say(store, Home::day(day), is_on, Home::day(self.home.today)).expect("said");
    }

    fn is_meat_on_meatless(&self, meal: i64, date: Date) -> bool {
        let meal = self.home.store.meal(meal).expect("a meal");
        let clash = clash(&self.home.store, &meal, date).expect("an answer");
        clash.is_some()
    }

    /// The app chose this evening for a dinner when the plan was like that. Was there a free one
    /// later in the week that may have meat?
    fn check_choice(&self, plan: &[PlanDay], meal: i64, date: Date) -> Result<(), String> {
        if !self.is_meat_on_meatless(meal, date) {
            return Ok(());
        }
        let week = self.home.today / 7;
        let mut later = (self.home.today + 1..7 * week + 7).map(Home::day);
        let better = later.find(|date| {
            let day = plan.iter().find(|day| day.date == *date);
            let is_free = day.is_none_or(|day| day.meal_id.is_none() && day.who != Who::Nobody);
            is_free && !self.is_meat_on_meatless(meal, *date)
        });
        better.map_or(Ok(()), |better| {
            Err(format!("MEAT on {date} without it, {better} was free"))
        })
    }

    /// "Nevařili jsme", and maybe "Dáme si to dnes" or on the next free evening.
    fn not_cooked(&mut self, day: i32) -> Result<(), String> {
        let (date, today) = (Home::day(day), Home::day(self.home.today));
        let plan = self.home.store.plan().expect("a plan");
        let asked = evening(&self.home.store, &plan, date, today).expect("an answer");
        let Some(asked) = asked else { return Ok(()) };
        if let Some(free) = asked.free {
            self.check_choice(&plan, asked.meal_id, free)?;
        }
        let (to, over) = match (self.random.below(4), asked.tonight, asked.free) {
            (0 | 1, Some(tonight), _) => (Some(today), Some(tonight.revision)),
            (2, _, Some(free)) => (Some(free), None),
            _ => (None, None),
        };
        let (_, refused) = self.home.try_to_send(json!({
            "kind": "uncooked", "date": date, "meal_id": asked.meal_id, "to": to, "over": over,
        }));
        if let Some(refused) = refused {
            return Err(format!("NOT COOKED {day}: {refused}"));
        }
        // What was planned for tonight may have made way.
        for now in self.home.store.plan().expect("a plan") {
            let before = plan.iter().find(|day| day.date == now.date);
            let is_moved = now.date > today && Some(now.date) != to;
            if let Some(meal) = now.meal_id
                && is_moved
                && before.and_then(|day| day.meal_id) != Some(meal)
                && !matches!(now.twice, Twice::Again(_))
            {
                self.check_choice(&plan, meal, now.date)?;
            }
        }
        Ok(())
    }

    /// It was cooked after all. That may be refused.
    fn cooked(&mut self, day: i32) {
        let date = Home::day(day);
        if let Some(uncooked) = self.home.store.uncooked::<Value>(date).expect("read") {
            self.home.try_to_send(json!({
                "kind": "cooked", "date": date, "meal_id": uncooked.meal_id,
            }));
        }
    }

    /// "Zbylo": tonight they eat what was left of a dinner.
    fn eat_rest(&mut self, day: i32) {
        let (date, today) = (Home::day(day), Home::day(self.home.today));
        let plan = self.home.store.plan().expect("a plan");
        let asked = evening(&self.home.store, &plan, date, today).expect("an answer");
        let Some(asked) =
            asked.filter(|asked| asked.tonight.as_ref().is_some_and(|it| it.has_rest))
        else {
            return;
        };
        let rest = Rest {
            cooked: date,
            meal_id: asked.meal_id,
            on: self.home.shown(self.home.today),
        };
        self.home.change(|store| eat_rest(store, &rest, today));
    }

    /// Both phones offer three dinners for tonight, and somebody may tap one of them.
    /// Offering them changes nothing about the food.
    fn choose_of_three(&mut self) -> Result<(), String> {
        let today = Home::day(self.home.today);
        let store = &self.home.store;
        let food = || {
            store
                .food_state()
                .and_then(|state| state.digest())
                .expect("a digest")
        };
        let before = food();
        let open = |random: &mut Random, instead_of| {
            let ask = three::Open {
                wish: SuggestRequest {
                    date: today,
                    who: Who::Family,
                    max_minutes: None,
                    prefer_at_home: random.below(4) == 0,
                    use_up: false,
                    new_dishes: false,
                    exclude: HashSet::new(),
                    is_meatless: None,
                },
                instead_of,
                meals: None,
                is_sent: random.below(2) == 0,
            };
            let number = || f64::from(random.below(1000)) / 1000.0;
            store
                .atomically(|store| three::open(store, &ask, today, number))
                .expect("opened")
        };
        let Some(mut offered) = open(&mut self.random, None).three else {
            return Ok(());
        };
        if self.random.below(2) == 0 {
            let others = open(&mut self.random, Some(offered.mark.number));
            offered = others.three.unwrap_or(offered);
        }
        for offer in &offered.offers {
            if self.is_meat_on_meatless(offer.meal.id, today) {
                return Err(format!("MEAT offered: {}", offer.meal.name));
            }
        }
        let what = self.random.below(3);
        if what == 0 {
            let number = offered.mark.number;
            store
                .atomically(|store| three::close(store, number, today))
                .expect("closed");
        }
        if food() != before {
            return Err("THREE: they changed the food".to_owned());
        }
        if what == 1 {
            let last = i32::try_from(offered.offers.len()).expect("few");
            let one = usize::try_from(self.random.below(last)).expect("an index");
            let meal = offered.offers[one].meal.id;
            let on = self.home.shown(self.home.today);
            let is_offered = three::refuse_gone(store, meal, on.revision, today);
            is_offered.map_err(|error| format!("THREE: {error:?}"))?;
            let day = PlanDay {
                date: today,
                who: Who::Family,
                meal_id: Some(meal),
                revision: on.revision,
                portions: None,
                twice: Twice::No,
            };
            self.home.change(|store| store.set_day(&day));
        }
        Ok(())
    }

    /// Whether the dinners of the past were cooked is what the plan says of them now.
    fn follow_the_past(&mut self) {
        for day in (self.home.today - REMEMBERED_DAYS).max(0)..self.home.today {
            match (self.facts.is_cooked(day), self.needs(day)) {
                (true, false) => {
                    self.facts.not_cooked(day);
                    self.doubt += 1;
                }
                (false, true) => {
                    self.facts.cooked_after_all(day);
                    self.doubt += 1;
                }
                _ => {}
            }
        }
    }

    /// Which baskets are in the kitchen now, as the pages say. Only where the food is comes
    /// from there: how much of it is left follows from the facts.
    fn follow_the_baskets(&mut self) {
        let ticks = self.home.store.ticks().expect("ticks").into_iter();
        let ticks = ticks.filter(|tick| tick.key == self.key());
        let baskets: HashSet<_> = ticks.map(|tick| tick.week).collect();
        let weeks: BTreeSet<i32> = self.ticks.iter().map(|tick| tick.week).collect();
        for week in weeks {
            if !baskets.contains(&Home::day(7 * week)) {
                self.facts.put_away(self.home.today, week);
            }
        }
    }

    fn change_something(&mut self) -> Result<(), String> {
        let (one, other) = (self.some_day(), self.some_day());
        let week = self.some_week();
        match self
            .random
            .below(40 + 7 * i32::from(self.habits.has_untold_shopping))
        {
            // Two dinners change places, one edit after the other.
            0..4 => {
                let (first, second) = (self.needs(one), self.needs(other));
                for (day, with_broccoli) in [(one, second), (other, first)] {
                    let dish = self.dish(with_broccoli);
                    self.home.plan(day, Who::Family, &dish);
                }
            }
            what @ 4..10 => {
                let dish = self.dish(what >= 6);
                self.home.plan(one, Who::Family, &dish);
            }
            10..14 => self.shop(week, false),
            14..16 if self.habits.takes_back => {
                let earlier = self.random.below(3);
                self.take_back(week - earlier);
            }
            16..20 => self.put_away(week - 2),
            20..24 if one != other && self.is_movable(one) && !self.is_rest(other) => {
                // The server refuses to move what was cooked too far.
                let _ = self.home.try_swap(one, other);
            }
            24 | 25 => self.shop(self.home.today / 7, true),
            26..29 => {
                let with_broccoli = self.random.below(3) > 0;
                let dish = self.dish(with_broccoli);
                let is_dinner = |day| {
                    self.home
                        .planned(day)
                        .is_some_and(|day| day.meal_id.is_some())
                };
                let other_to =
                    (one != other && is_dinner(one) && !is_dinner(other)).then_some(other);
                self.home.place(one, &dish, other_to);
            }
            29 | 30 => self.home.plan(one, Who::Nobody, ""),
            31 => self.remove(),
            what @ 32..36 => {
                let Some(day) = self.some_past_day() else {
                    return Ok(());
                };
                match what {
                    32 | 33 => self.not_cooked(day)?,
                    34 => self.cooked(day),
                    _ => self.eat_rest(day),
                }
            }
            36 | 37 => self.choose_of_three()?,
            38 | 39 => self.say_meatless(one),
            40..43 => self.tell(),
            43 | 44 => self.shop_untold(week),
            45.. if self.habits.takes_back => self.tick_by_mistake(week),
            _ => {}
        }
        self.follow_the_past();
        self.follow_the_baskets();
        Ok(())
    }

    fn put_away(&mut self, week: i32) {
        if week >= 0 {
            self.home.put_away(week);
        }
    }

    /// Compares the lists with what is there.
    fn check(&self) -> Result<(), String> {
        let stock = Stock::of(&self.home.store).expect("a stock");
        let today = self.home.today;
        let shares = self.shares(&stock, today);
        let end = 7 * (today / 7 + 4);
        let lacks = |day: &i32| {
            shares
                .get(day)
                .map_or(0, |share| pieces(share.lacks.as_ref()))
        };
        for week in today / 7..today / 7 + 4 {
            let asked = self.line(week).map_or(0, |item| pieces(Some(&item.part)));
            let missing: i64 = (7 * week..7 * week + 7).map(|day| lacks(&day)).sum();
            if asked != missing {
                return Err(format!("week {week}: {asked} asked, {missing} missing"));
            }
        }
        // For no day ahead there is less than the lists count on.
        let there = self.facts.there().pieces;
        let (mut needed, mut asked) = (0, 0);
        for day in today..end {
            needed += i64::from(self.needs(day));
            asked += lacks(&day);
            if asked + there + self.late_and_unticked < needed {
                return Err(format!("MISSING by day {day}: {asked} asked of {needed}"));
            }
        }
        self.check_some(&shares)?;
        // With a phone that tells late the same may be bought twice.
        if self.habits.has_untold_shopping {
            return Ok(());
        }
        // Nothing is asked for that is there, unless it is too old by then or ticked for a
        // dinner that was called off: that shows as bought.
        let pantry = self.home.store.pantry().expect("a pantry").into_iter();
        let mut left = pantry.filter(|item| item.food.key() == self.key());
        let left = left.next().and_then(|item| item.bought_for);
        let left = left.filter(|left| !left.supply.is_used_up());
        let in_time = |day: &i32| {
            left.as_ref()
                .is_none_or(|left| Home::day(*day) <= left.until + WAITS_DAYS.days())
        };
        let from_basket = |day: &i32| {
            shares
                .get(day)
                .map_or(0, |share| pieces(share.basket.as_ref()))
        };
        let idle = self.idle(&stock);
        // Nor does what is ticked for a dinner after that day help before.
        let later: i64 = (today..end)
            .filter(|day| !in_time(day))
            .map(|day| from_basket(&day))
            .sum();
        let days: BTreeSet<i32> = (today..end).filter(|day| in_time(day)).collect();
        let needed: i64 = days.iter().map(|day| i64::from(self.needs(*day))).sum();
        let asked: i64 = days.iter().map(lacks).sum();
        let useful = (there - idle - later).max(0);
        if asked > (needed - useful).max(0) + self.doubt {
            return Err(format!(
                "AGAIN {asked} asked of {needed}, {idle} idle, {} in doubt",
                self.doubt
            ));
        }
        Ok(())
    }

    /// Who needs just some of it finds any, or is asked to buy it.
    fn check_some(&self, shares: &BTreeMap<i32, Share>) -> Result<(), String> {
        if self.facts.has_some() {
            return Ok(());
        }
        // As long as any is there it does for them, whoever that is for: they leave a bit.
        if self.facts.there().pieces + self.late_and_unticked > 0 {
            return Ok(());
        }
        for (day, share) in shares {
            if share.lacks.as_ref().is_some_and(is_just_some) {
                return Ok(());
            }
            if pieces(share.lacks.as_ref()) > 0 {
                return Ok(());
            }
            if self.needs_some(*day) {
                return Err(format!("MISSING some on day {day}"));
            }
        }
        Ok(())
    }

    /// How much of what is ticked no dinner takes.
    fn idle(&self, stock: &Stock) -> i64 {
        let ticks = self.home.store.ticks().expect("ticks").into_iter();
        let ticks = ticks.filter(|tick| tick.key == self.key());
        let idle = ticks.map(|tick| {
            let from = crate::dates::days_between(Home::day(0), tick.since.max(tick.week));
            let shares = self.shares(stock, from);
            let week = crate::dates::days_between(Home::day(0), tick.week);
            let takers = shares.range(week..week + 7);
            let taken: i64 = takers.map(|(_, share)| pieces(share.basket.as_ref())).sum();
            pieces(Some(&tick.amounts)) - taken
        });
        idle.sum()
    }

    fn cook(&mut self) -> Result<(), String> {
        let today = self.home.today;
        if self.needs_some(today) {
            self.shop(today / 7, false);
            if !self.facts.has_some() && self.facts.there().pieces == 0 {
                return Err("NOTHING of what they need just some of".to_owned());
            }
        }
        if !self.needs(today) {
            return Ok(());
        }
        let week = today / 7;
        // Who comes home with the food cooks from it, told or not.
        let untold = self.untold.as_mut();
        let from = untold
            .filter(|untold| untold.week == week && untold.left > 0)
            .map(|untold| {
                untold.left -= 1;
                untold.lot
            });
        if from.is_none() {
            self.shop(week, false);
        }
        if self.facts.there().pieces == 0 {
            return Err("NOTHING TO EAT".to_owned());
        }
        let stock = Stock::of(&self.home.store).expect("a stock");
        let share = self.shares(&stock, today).remove(&today);
        let place = match share.is_some_and(|share| pieces(share.basket.as_ref()) > 0) {
            true => Place::Basket,
            false => Place::Kitchen,
        };
        match (today + 1..today + 21).any(|day| self.needs_some(day)) {
            true => self.facts.cook_and_leave_some(today, count(1), place, from),
            false => self.facts.cook(today, count(1), place, from),
        }
        Ok(())
    }

    fn live(mut self) -> Result<(), String> {
        while self.home.today < Self::DAYS {
            self.throw_old_away();
            let day = self.home.today;
            for _ in 0..self.random.below(5) {
                let done = self.change_something().and_then(|()| self.check());
                done.map_err(|error| {
                    format!("day {day}, {:?} there: {error}", self.facts.there())
                })?;
            }
            self.cook().map_err(|error| format!("day {day}: {error}"))?;
            self.home.today += 1;
        }
        Ok(())
    }
}

fn live(seeds: std::ops::RangeInclusive<u64>, habits: Habits) {
    let failed: Vec<String> = seeds
        .filter_map(|seed| {
            let lived = Household::new(seed, habits).live();
            lived.err().map(|error| format!("seed {seed}, {error}"))
        })
        .collect();
    assert!(failed.is_empty(), "{} failed: {failed:#?}", failed.len());
}

const USUAL: Habits = Habits {
    has_untold_shopping: false,
    takes_back: true,
};

const TOLD_LATE: Habits = Habits {
    has_untold_shopping: true,
    takes_back: true,
};

const NEVER_TAKES_BACK: Habits = Habits {
    has_untold_shopping: true,
    takes_back: false,
};

#[test]
fn the_list_knows_what_lies_in_the_kitchen() {
    live(1..=40, USUAL);
}

#[test]
fn a_tick_that_comes_late_claims_no_more_than_was_bought() {
    live(1..=40, TOLD_LATE);
}

#[test]
fn nothing_is_forgotten_where_nobody_takes_a_tick_back() {
    live(1..=20, NEVER_TAKES_BACK);
}

#[test]
#[ignore = "takes minutes; to be run with --release after a change of these rules"]
fn the_list_knows_what_lies_in_the_kitchen_of_many() {
    std::thread::scope(|scope| {
        for (part, habits) in (0..).zip([USUAL, TOLD_LATE, NEVER_TAKES_BACK].repeat(2)) {
            scope.spawn(move || live(part * 1000 + 1..=(part + 1) * 1000, habits));
        }
    });
}
