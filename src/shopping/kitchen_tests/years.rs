//! Families that plan, change their minds, shop and cook rice for four weeks, next
//! to scales that know how much of it there really is. Whatever they do, no dinner
//! lacks rice that no list asks for, and no list asks for rice that is there.

use std::collections::{BTreeMap, HashMap};

use jiff::ToSpan;
use serde_json::Value;

use super::{Home, Item};
use crate::need::{Need, needs_of};
use crate::shopping::{Tonight, note_eaten};
use crate::stock::{Share, Stock};
use crate::store::{PlanDay, Who};

/// xorshift
struct Random(u64);

impl Random {
    fn below(&mut self, limit: i32) -> i32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        i32::try_from((self.0 >> 11) % u64::from(limit.unsigned_abs())).expect("small")
    }
}

/// What the other phone bought without a signal and could not tell yet.
struct Untold {
    week: i32,
    change: Value,
    /// Grams of it that nobody cooked from. None when both phones ticked the same
    /// purchase.
    left: i64,
}

struct Tick {
    week: i32,
    mark: String,
    grams: i64,
}

struct Family {
    home: Home,
    random: Random,
    /// Grams that were put away.
    kitchen: i64,
    /// Grams bought for a week and not put away.
    baskets: BTreeMap<i32, i64>,
    /// Ticks that can be taken back: nothing of that basket was cooked from.
    ticks: Vec<Tick>,
    /// "Tentokrát máme": by the mark, the meals by their days, with the grams that
    /// were there without it.
    had: HashMap<String, BTreeMap<i32, (i64, i64)>>,
    /// Does a phone sometimes lose its signal?
    has_dead_spots: bool,
    untold: Option<Untold>,
    /// Is everything weighed after each change? That writes down what is eaten, so the
    /// others live without it.
    is_weighing: bool,
    /// Did somebody take back one of more ticks of a basket? How much of the others
    /// was eaten nobody can tell exactly then, and it is rather asked for again.
    is_vague: bool,
}

/// Grams for four; different recipes need different amounts.
const RECIPES: [i64; 4] = [200, 480, 600, 80];
const DAYS: i32 = 28;

fn grams(amounts: &crate::amounts::Amounts) -> i64 {
    #[expect(clippy::cast_possible_truncation, reason = "small whole numbers")]
    amounts.values().map(|amount| amount.round() as i64).sum()
}

impl Family {
    fn new(seed: u64, has_dead_spots: bool) -> Self {
        Self {
            home: Home::new(),
            random: Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1),
            kitchen: 0,
            baskets: BTreeMap::new(),
            ticks: Vec::new(),
            had: HashMap::new(),
            has_dead_spots,
            untold: None,
            is_weighing: seed.is_multiple_of(2),
            is_vague: false,
        }
    }

    fn this_week(&self) -> i32 {
        self.home.today / 7
    }

    fn some_week(&mut self) -> i32 {
        self.this_week() + self.random.below(3)
    }

    fn someone(&mut self) -> Who {
        match self.random.below(2) {
            0 => Who::Two,
            _ => Who::Family,
        }
    }

    /// What the plan needs, read by nobody else's code.
    fn needed(&self, offset: i32) -> i64 {
        let Some(day) = self.home.planned(offset) else {
            return 0;
        };
        let Some(meal) = day.meal_id else { return 0 };
        let meal = self.home.store.meal(meal).expect("a meal").data;
        let for_four: i64 = meal
            .ingredients
            .split(' ')
            .next()
            .and_then(|grams| grams.parse().ok())
            .expect("grams");
        let settings = self.home.store.settings().expect("settings");
        #[expect(clippy::cast_possible_truncation, reason = "whole portions")]
        let portions = settings.portions_on(&day) as i64;
        for_four / 4 * portions
    }

    fn shares(&self) -> BTreeMap<i32, Share> {
        let stock = Stock::of(&self.home.store).expect("a stock");
        let plan = self.home.store.plan().expect("a plan");
        let ahead = plan
            .iter()
            .filter(|day| day.date >= Home::day(self.home.today));
        let needs = needs_of(&self.home.store, ahead).expect("needs");
        let share = |need: &Need| {
            let offset = Home::day(0).until(need.date).expect("a span").get_days();
            (offset, stock.share(need))
        };
        needs.iter().map(share).collect()
    }

    fn line(&self, week: i32) -> Option<Item> {
        let mut items = self.home.items(week).into_iter();
        items.find(|item| !item.at_home && !item.bought)
    }

    /// Grams the list of a week says to buy.
    fn asked(&self, week: i32) -> i64 {
        self.line(week).map_or(0, |item| grams(&item.part))
    }

    /// Brings home what the line says, or its part for tonight: what the phone sends
    /// and how much it is.
    fn pay(&self, week: i32, only_tonight: bool) -> Option<(Value, i64)> {
        let item = self.line(week)?;
        let is_part = |tonight: &&Tonight| only_tonight && tonight.rest.is_some();
        let tonight = item.tonight.as_ref().filter(is_part);
        let paid = tonight.map_or_else(|| grams(&item.part), |tonight| grams(&tonight.need));
        Some((self.home.change(week, &item, tonight.is_some()), paid))
    }

    fn shop(&mut self, week: i32, only_tonight: bool) {
        if let Some((change, grams)) = self.pay(week, only_tonight) {
            if self.has_dead_spots && self.untold.is_none() && self.random.below(4) == 0 {
                // Both phones tick what is in the one trolley.
                self.untold = Some(Untold {
                    week,
                    change: change.clone(),
                    left: 0,
                });
            }
            let mark = self.home.send(change);
            *self.baskets.entry(week).or_default() += grams;
            if self.untold.is_none() {
                self.ticks.push(Tick { week, mark, grams });
            }
        }
    }

    fn shop_untold(&mut self, week: i32, only_tonight: bool) {
        if self.untold.is_none()
            && let Some((change, left)) = self.pay(week, only_tonight)
        {
            *self.baskets.entry(week).or_default() += left;
            self.untold = Some(Untold { week, change, left });
            self.ticks.clear();
        }
    }

    fn tell(&mut self) {
        if let Some(untold) = self.untold.take() {
            self.home.send(untold.change);
        }
    }

    fn have(&mut self, week: i32) {
        let Some(item) = self.line(week) else { return };
        let mut change = self.home.change(week, &item, false);
        change["had"] = true.into();
        let shares = self.shares();
        let mark = self.home.send(change);
        let dinners = item.days.iter().map(|day| {
            let offset = Home::day(0).until(*day).expect("a span").get_days();
            let meal = self.home.planned(offset).expect("a day").meal_id;
            let there = grams(&shares[&offset].here());
            (offset, (meal.expect("a dinner"), there))
        });
        self.had.insert(mark, dinners.collect());
    }

    fn take_back(&mut self) {
        if self.random.below(2) == 0 {
            let marks: Vec<String> = self.had.keys().cloned().collect();
            let Some(mark) = marks.into_iter().min() else {
                return;
            };
            let Some(week) = self.had[&mark].keys().next().map(|day| day / 7) else {
                return;
            };
            self.home.untick(week, "rýže", &[&mark]);
            let days = self.had.get_mut(&mark).expect("known");
            days.retain(|day, _| day / 7 != week);
        } else if !self.ticks.is_empty() {
            let count = i32::try_from(self.ticks.len()).expect("few");
            let index = usize::try_from(self.random.below(count)).expect("an index");
            let tick = self.ticks.remove(index);
            self.home.untick(tick.week, "rýže", &[&tick.mark]);
            *self.baskets.get_mut(&tick.week).expect("bought") -= tick.grams;
            let mut later = self.ticks[index..].iter();
            let is_last = later.all(|later| later.week != tick.week);
            self.is_vague |= !is_last && self.is_ticked(tick.week);
        }
    }

    fn is_ticked(&self, week: i32) -> bool {
        let ticks = self.home.store.ticks().expect("ticks");
        ticks
            .iter()
            .any(|tick| tick.week == Home::day(7 * week) && tick.key == "ryz")
    }

    fn put_away(&mut self, week: i32) -> Result<(), String> {
        if week < 0 || !self.home.items(week).iter().any(|i| i.bought && !i.had) {
            return Ok(());
        }
        // An earlier dinner may take it now, but that one was asked for before.
        let all = |family: &Self| (0..8).map(|week| family.asked(week)).sum::<i64>();
        let before = all(self);
        self.home.put_away(week);
        self.is_home(week);
        let after = all(self);
        match after > before {
            true => Err(format!("PUT AWAY: {before} g asked, then {after} g")),
            false => Ok(()),
        }
    }

    /// All that was bought for a week is in the kitchen now.
    fn is_home(&mut self, week: i32) {
        self.kitchen += self.baskets.remove(&week).unwrap_or_default();
        self.ticks.retain(|tick| tick.week != week);
    }

    fn swap(&mut self, one: i32, other: i32) {
        let is_dinner = |day: Option<PlanDay>| day.is_some_and(|day| day.meal_id.is_some());
        if one == other || !is_dinner(self.home.planned(one)) {
            return;
        }
        let ticked: Vec<i32> = (0..8).filter(|week| self.is_ticked(*week)).collect();
        self.home.swap(one, other);
        for week in ticked {
            if !self.is_ticked(week) {
                self.is_home(week);
            }
        }
        for days in self.had.values_mut() {
            let (first, second) = (days.remove(&one), days.remove(&other));
            days.extend(first.map(|meal| (other, meal)));
            days.extend(second.map(|meal| (one, meal)));
        }
    }

    /// Nobody eats what waited too long.
    fn throw_away(&mut self) {
        let pantry = self.home.store.pantry().expect("a pantry");
        let until = pantry.iter().find_map(|food| food.bought_for.as_ref());
        let today = Home::day(self.home.today);
        // With dead spots nobody knows which part of it that is.
        if !self.has_dead_spots && until.is_some_and(|left| left.until + 14.days() < today) {
            self.kitchen = 0;
        }
    }

    fn change_something(&mut self) -> Result<(), String> {
        let one = self.home.today + self.random.below(18);
        let other = self.home.today + self.random.below(18);
        let spots = if self.has_dead_spots { 6 } else { 0 };
        match self.random.below(30 + spots) {
            0..6 => {
                let recipe = RECIPES[usize::try_from(self.random.below(4)).expect("an index")];
                let who = self.someone();
                self.home.plan(one, who, &format!("{recipe} g rýže"));
            }
            6 | 7 => self.home.plan(one, Who::Two, ""),
            8..12 if self.needed(one) > 0 => {
                let portions = self.random.below(9) + 1;
                self.home.cook_for(one, portions.unsigned_abs());
            }
            // What was eaten before is known, but not to a phone that tells later.
            12 | 13 if self.untold.is_some() => {}
            12 => {
                let (adults, children) = (self.random.below(3) + 2, self.random.below(3));
                self.home
                    .settle(adults.unsigned_abs(), children.unsigned_abs());
            }
            13 if self.needed(one) > 0 => {
                let recipe = 40 * i64::from(self.random.below(15) + 1);
                self.home.edit(one, &format!("{recipe} g rýže"));
            }
            14..19 => self.swap(one, other),
            19..22 => {
                let week = self.some_week();
                self.shop(week, false);
            }
            22 => self.shop(self.this_week(), true),
            23 => {
                let week = self.some_week();
                self.have(week);
            }
            24 => self.take_back(),
            25..30 => {
                let week = self.some_week() - 1;
                self.put_away(week)?;
            }
            30..33 => {
                let week = self.some_week();
                let only_tonight = self.random.below(3) == 0;
                self.shop_untold(week, only_tonight);
            }
            33.. => self.tell(),
            _ => {}
        }
        Ok(())
    }

    /// Compares the plan, the lists and the kitchen.
    fn check(&self) -> Result<(), String> {
        let shares = self.shares();
        let mut from_kitchen = 0;
        let mut from_baskets: BTreeMap<i32, i64> = BTreeMap::new();
        let mut lacking: BTreeMap<i32, i64> = BTreeMap::new();
        for day in self.home.today..self.home.today + 28 {
            let needed = self.needed(day);
            let Some(share) = shares.get(&day) else {
                match needed {
                    0 => continue,
                    _ => return Err(format!("day {day} needs {needed} g, nobody knows")),
                }
            };
            let home = grams(&share.home);
            let basket = share.basket.as_ref().map_or(0, grams);
            let untold = share.lacks.as_ref().map_or(0, grams);
            let had = share.had.as_ref().map_or(0, grams);
            let id = self.home.planned(day).and_then(|day| day.meal_id);
            let said = self.had.values().filter_map(|days| days.get(&day));
            let said: Vec<i64> = said
                .filter(|(meal, _)| Some(*meal) == id)
                .map(|(_, there)| *there)
                .collect();
            let is_said = !said.is_empty();
            if said.iter().any(|there| untold > *there) {
                return Err(format!("day {day}: {untold} g asked of what they have"));
            }
            if !is_said && had > 0 {
                return Err(format!("day {day}: nobody said they have {had} g"));
            }
            // The recipe of a large dinner is rounded a little.
            if (home + basket + untold + had - needed).abs() * 25 > needed {
                return Err(format!("day {day}: {needed} g needed, {share:?}"));
            }
            from_kitchen += home;
            *from_baskets.entry(day / 7).or_default() += basket;
            *lacking.entry(day / 7).or_default() += untold;
        }
        for (week, lacks) in &lacking {
            let asked = self.asked(*week);
            if asked != *lacks {
                return Err(format!("week {week}: {asked} g asked, {lacks} g missing"));
            }
        }
        if self.has_dead_spots {
            // The phones do not know of everything, but claim nothing that is not.
            let there = self.kitchen + self.baskets.values().sum::<i64>();
            let claimed = from_kitchen + from_baskets.values().sum::<i64>();
            return match claimed > there {
                true => Err(format!("{claimed} g claimed, {there} g there")),
                false => Ok(()),
            };
        }
        // Whether a dinner of this week takes from the basket or from the kitchen may
        // still change when another one is planned.
        let week = self.this_week();
        let there = |week: i32| self.baskets.get(&week).copied().unwrap_or_default();
        let claims = |week: i32| from_baskets.get(&week).copied().unwrap_or_default();
        let gone = self.baskets.range(..week).map(|(_, grams)| grams);
        let kitchen = self.kitchen + there(week) - claims(week);
        if from_kitchen > kitchen + gone.sum::<i64>() {
            return Err(format!(
                "{from_kitchen} g claimed at home, {kitchen} g there"
            ));
        }
        for later in week + 1..week + 5 {
            let (there, claimed) = (there(later), claims(later));
            if claimed > there {
                return Err(format!(
                    "week {later}: {claimed} g claimed, {there} g there"
                ));
            }
            if !self.is_vague
                && there > claimed
                && lacking.get(&later).is_some_and(|lacks| *lacks > 0)
            {
                return Err(format!(
                    "week {later}: asked for {lacking:?}, {there} g there"
                ));
            }
        }
        if self.is_weighing && !self.is_vague {
            return self.weigh(&shares, from_kitchen);
        }
        Ok(())
    }

    /// Is all that was bought and not eaten written down? And is what is in the
    /// kitchen not asked for, as long as it keeps?
    fn weigh(&self, shares: &BTreeMap<i32, Share>, from_kitchen: i64) -> Result<(), String> {
        let store = &self.home.store;
        note_eaten(store, Home::day(self.home.today)).expect("noted");
        let pantry = store.pantry().expect("a pantry");
        let left = pantry.iter().find_map(|food| food.bought_for.as_ref());
        let kitchen = left.map_or(0, |left| grams(&left.supply.amounts));
        let ticks = store.ticks().expect("ticks").into_iter();
        let written = kitchen + ticks.map(|tick| grams(&tick.amounts)).sum::<i64>();
        let there = self.kitchen + self.baskets.values().sum::<i64>();
        if written != there {
            return Err(format!("{written} g written down, {there} g there"));
        }
        let idle = kitchen - from_kitchen;
        for (day, share) in shares {
            let lacks = share.lacks.as_ref().map_or(0, grams);
            let keeps = left.is_some_and(|left| Home::day(*day) <= left.until + 14.days());
            if lacks > 0 && idle > 0 && keeps {
                return Err(format!("day {day}: {lacks} g asked, {idle} g idle at home"));
            }
        }
        Ok(())
    }

    fn cook(&mut self) -> Result<(), String> {
        let today = self.home.today;
        let needed = self.needed(today);
        let lacks = |family: &Self| {
            let shares = family.shares();
            let share = shares.get(&today).and_then(|share| share.lacks.as_ref());
            share.map_or(0, grams)
        };
        if needed == 0 {
            return Ok(());
        }
        let missing = lacks(self);
        let week = self.this_week();
        let untold = self.untold.as_mut().filter(|untold| untold.week == week);
        if missing > 0
            && let Some(untold) = untold.filter(|untold| untold.left >= missing)
        {
            // Who has the food cooks from it, told or not.
            untold.left -= missing;
            *self.baskets.entry(week).or_default() -= missing;
        } else if missing > 0 {
            self.shop(week, true);
            if lacks(self) > 0 {
                return Err(format!("NOT ENOUGH TO EAT, {} g missing", lacks(self)));
            }
        }
        let share = self.shares().remove(&today).expect("a dinner");
        let basket = share.basket.as_ref().map_or(0, grams);
        self.kitchen -= grams(&share.home);
        *self.baskets.entry(week).or_default() -= basket;
        let there = self.kitchen + self.baskets.values().sum::<i64>();
        if there < 0 {
            return Err(format!("cooked from {} g that are not there", -there));
        }
        self.ticks.retain(|tick| tick.week != week);
        Ok(())
    }

    fn live(mut self) -> Result<(), String> {
        while self.home.today < DAYS {
            let day = self.home.today;
            self.throw_away();
            for _ in 0..self.random.below(6) {
                let done = self.change_something().and_then(|()| self.check());
                done.map_err(|error| format!("day {day}: {error}"))?;
            }
            self.cook()
                .map_err(|error| format!("day {day}, dinner: {error}"))?;
            self.home.today += 1;
        }
        Ok(())
    }
}

fn live(seeds: std::ops::RangeInclusive<u64>, has_dead_spots: bool) {
    let failed: Vec<String> = seeds
        .filter_map(|seed| {
            let lived = Family::new(seed, has_dead_spots).live();
            lived.err().map(|error| format!("seed {seed}, {error}"))
        })
        .collect();
    let first = &failed[..failed.len().min(10)];
    assert!(failed.is_empty(), "{} failed: {first:#?}", failed.len());
}

#[test]
fn no_dinner_lacks_rice_that_no_list_asks_for() {
    live(1..=60, false);
}

#[test]
fn nobody_counts_on_rice_that_only_one_phone_bought() {
    live(1..=60, true);
}

#[test]
#[ignore = "takes minutes; to be run with --release after a change of these rules"]
fn no_dinner_of_many_families_lacks_rice() {
    std::thread::scope(|scope| {
        for part in 0..6 {
            scope.spawn(move || live(part * 5000 + 1..=(part + 1) * 5000, part % 2 == 1));
        }
    });
}
