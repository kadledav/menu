//! Families that plan, change their minds, shop and cook rice for some weeks, next
//! to scales that know how much of it there really is. Whatever they do, no dinner
//! lacks rice that no list asks for, and no list asks for rice that is there.
//!
//! Recipes name the rice by grams, by pieces, by a spoon or without an amount, and some
//! of them by more of these. What the app promises to those that do not name the unit
//! the rice was bought by:
//! - Pieces and grams never stand for each other. What is not there by the unit of
//!   the recipe, a list asks for.
//! - A spoon or no amount: nobody is sent for it while more than a scrap is there on
//!   that day, whoever it is for, and it takes nothing from them.
//! - Who buys all that the lists say finds nothing on them, and no amount after it is
//!   put away. Just a spoon may be asked for again then: a dinner that has it for
//!   nothing next to an amount takes the pack of a later one. That comes to an end.
//!
//! A line with a spoon alone is bought only for the last of these: nobody can tell how
//! many grams such a purchase is.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::iter::Sum;
use std::ops::{Add, AddAssign, Sub, SubAssign};

use jiff::ToSpan;
use serde_json::Value;

use super::{Home, Item};
use crate::amounts::Amounts;
use crate::food::key_of;
use crate::need::{Need, is_sold, needs_of};
use crate::shopping::{Tonight, note_eaten};
use crate::stock::{Share, Stock};
use crate::store::Who;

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

/// So much rice.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Rice {
    grams: i64,
    pieces: i64,
}

impl Rice {
    fn of(amounts: &Amounts) -> Self {
        let count = |unit: &str| {
            #[expect(clippy::cast_possible_truncation, reason = "small whole numbers")]
            amounts.get(unit).map_or(0, |amount| amount.round() as i64)
        };
        Self {
            grams: count("g"),
            pieces: count("ks"),
        }
    }

    fn is_any(self) -> bool {
        self != Self::default()
    }

    /// Is there more than that of anything?
    fn exceeds(self, other: Self) -> bool {
        self.grams > other.grams || self.pieces > other.pieces
    }

    /// The recipe of a large dinner is rounded a little.
    fn is_about(self, other: Self) -> bool {
        (self.grams - other.grams).abs() * 25 <= other.grams
            && (self.pieces - other.pieces).abs() * 25 <= other.pieces
    }

    /// Is it more than rounding leaves?
    fn has_a_spoon(self) -> bool {
        self.grams >= 10 || self.pieces >= 1
    }

    /// Is there any of the very thing the other one lacks?
    fn helps(self, lacks: Self) -> bool {
        (self.grams > 0 && lacks.grams > 0) || (self.pieces > 0 && lacks.pieces > 0)
    }
}

impl Add for Rice {
    type Output = Self;

    fn add(self, more: Self) -> Self {
        Self {
            grams: self.grams + more.grams,
            pieces: self.pieces + more.pieces,
        }
    }
}

impl Sub for Rice {
    type Output = Self;

    fn sub(self, less: Self) -> Self {
        Self {
            grams: self.grams - less.grams,
            pieces: self.pieces - less.pieces,
        }
    }
}

impl AddAssign for Rice {
    fn add_assign(&mut self, more: Self) {
        *self = *self + more;
    }
}

impl SubAssign for Rice {
    fn sub_assign(&mut self, less: Self) {
        *self = *self - less;
    }
}

impl Sum for Rice {
    fn sum<I: Iterator<Item = Self>>(parts: I) -> Self {
        parts.fold(Self::default(), Add::add)
    }
}

/// What the other phone bought without a signal and could not tell yet.
struct Untold {
    week: i32,
    change: Value,
    /// How much of it nobody cooked from. Nothing when both phones ticked the same
    /// purchase.
    left: Rice,
}

struct Tick {
    week: i32,
    mark: String,
    rice: Rice,
}

struct Family {
    home: Home,
    /// Rice, or two foods that all the recipes write together as one.
    food: &'static str,
    /// For how long they live here.
    days: i32,
    random: Random,
    /// What was put away.
    kitchen: Rice,
    /// What was bought for a week and not put away.
    baskets: BTreeMap<i32, Rice>,
    /// Ticks that can be taken back: nothing of that basket was cooked from.
    ticks: Vec<Tick>,
    /// "Tentokrát máme": by the mark, the meals by their days, with the rice that was
    /// there without it.
    had: HashMap<String, BTreeMap<i32, (i64, Rice)>>,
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

impl Family {
    fn new(seed: u64, has_dead_spots: bool) -> Self {
        Self {
            home: Home::new(),
            food: match seed.is_multiple_of(3) {
                true => "rýže a hrách",
                false => "rýže",
            },
            days: 14 + i32::try_from(seed % 15).expect("small"),
            random: Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1),
            kitchen: Rice::default(),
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

    /// A recipe for four with so many grams, and maybe with another line of rice in
    /// another unit, or only that one.
    fn recipe(&mut self, grams: i64) -> String {
        let recipe = match self.random.below(16) {
            0..3 => format!("{grams} g rýže\n1 lžíce rýže"),
            3 | 4 => format!("4 ks rýže\n{grams} g rýže"),
            5 => format!("{grams} g rýže\n8 ks rýže\n2 lžíce rýže"),
            6 => "2 lžíce rýže".to_owned(),
            7 => "rýže".to_owned(),
            8 | 9 => "4 ks rýže".to_owned(),
            10 => "8 ks rýže\n1 lžíce rýže".to_owned(),
            _ => format!("{grams} g rýže"),
        };
        recipe.replace("rýže", self.food)
    }

    fn is_dinner(&self, offset: i32) -> bool {
        let day = self.home.planned(offset);
        day.is_some_and(|day| day.meal_id.is_some())
    }

    /// What the plan needs, read by nobody else's code.
    fn needed(&self, offset: i32) -> Rice {
        let day = self.home.planned(offset).expect("a day");
        let meal = day.meal_id.expect("a dinner");
        let settings = self.home.store.settings().expect("settings");
        #[expect(clippy::cast_possible_truncation, reason = "whole portions")]
        let portions = settings.portions_on(&day) as i64;
        let meal = self.home.store.meal(meal).expect("a meal").data;
        let mut needed = Rice::default();
        for line in meal.ingredients.lines().filter(|line| *line != self.food) {
            let mut words = line.split(' ');
            let amount = words.next().and_then(|amount| amount.parse().ok());
            let for_four: i64 = amount.expect("an amount");
            let amount = for_four / 4 * portions;
            match words.next() {
                Some("g") => needed.grams += amount,
                Some("ks") => needed.pieces += amount,
                _ => {}
            }
        }
        needed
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

    /// What the list of a week says to buy.
    fn asked(&self, week: i32) -> Rice {
        of(self.line(week).as_ref().map(|item| &item.part))
    }

    fn is_spoon_asked(&self, week: i32) -> bool {
        self.line(week).is_some_and(|item| has_spoon(&item.part))
    }

    /// Brings home what the line says, or its part for tonight: what the phone sends
    /// and how much it is.
    fn pay(&self, week: i32, only_tonight: bool) -> Option<(Value, Rice)> {
        let item = self.line(week)?;
        let is_part = |tonight: &&Tonight| only_tonight && tonight.rest.is_some();
        let tonight = item.tonight.as_ref().filter(is_part);
        let paid = Rice::of(tonight.map_or(&item.part, |tonight| &tonight.need));
        paid.is_any()
            .then(|| (self.home.change(week, &item, tonight.is_some()), paid))
    }

    fn shop(&mut self, week: i32, only_tonight: bool) {
        if let Some((change, rice)) = self.pay(week, only_tonight) {
            if self.has_dead_spots && self.untold.is_none() && self.random.below(4) == 0 {
                // Both phones tick what is in the one trolley.
                self.untold = Some(Untold {
                    week,
                    change: change.clone(),
                    left: Rice::default(),
                });
            }
            let mark = self.home.send(change);
            *self.baskets.entry(week).or_default() += rice;
            if self.untold.is_none() {
                self.ticks.push(Tick { week, mark, rice });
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
            let there = Rice::of(&shares[&offset].here());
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
            self.home.untick(week, self.food, &[&mark]);
            let days = self.had.get_mut(&mark).expect("known");
            days.retain(|day, _| day / 7 != week);
        } else if !self.ticks.is_empty() {
            let count = i32::try_from(self.ticks.len()).expect("few");
            let index = usize::try_from(self.random.below(count)).expect("an index");
            let tick = self.ticks.remove(index);
            self.home.untick(tick.week, self.food, &[&tick.mark]);
            *self.baskets.get_mut(&tick.week).expect("bought") -= tick.rice;
            let mut later = self.ticks[index..].iter();
            let is_last = later.all(|later| later.week != tick.week);
            self.is_vague |= !is_last && self.is_ticked(tick.week);
        }
    }

    fn is_ticked(&self, week: i32) -> bool {
        let ticks = self.home.store.ticks().expect("ticks");
        let key = key_of(self.food);
        ticks
            .iter()
            .any(|tick| tick.week == Home::day(7 * week) && tick.key == key)
    }

    fn put_away(&mut self, week: i32) -> Result<(), String> {
        if week < 0 || !self.home.items(week).iter().any(|i| i.bought && !i.had) {
            return Ok(());
        }
        // An earlier dinner may take it now, but that one was asked for before.
        let all = |family: &Self| (0..8).map(|week| family.asked(week)).sum::<Rice>();
        let before = all(self);
        self.home.put_away(week);
        self.is_home(week);
        let after = all(self);
        match after.exceeds(before) {
            true => Err(format!("PUT AWAY: {before:?} asked, then {after:?}")),
            false => Ok(()),
        }
    }

    /// All that was bought for a week is in the kitchen now.
    fn is_home(&mut self, week: i32) {
        self.kitchen += self.baskets.remove(&week).unwrap_or_default();
        self.ticks.retain(|tick| tick.week != week);
    }

    fn swap(&mut self, one: i32, other: i32) {
        if one == other || !self.is_dinner(one) {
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
            self.kitchen = Rice::default();
        }
    }

    fn change_something(&mut self) -> Result<(), String> {
        let one = self.home.today + self.random.below(18);
        let other = self.home.today + self.random.below(18);
        let spots = if self.has_dead_spots { 6 } else { 0 };
        match self.random.below(30 + spots) {
            0..6 => {
                let recipe = RECIPES[usize::try_from(self.random.below(4)).expect("an index")];
                let recipe = self.recipe(recipe);
                let who = self.someone();
                self.home.plan(one, who, &recipe);
            }
            6 | 7 => self.home.plan(one, Who::Two, ""),
            8..12 if self.is_dinner(one) => {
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
            13 if self.is_dinner(one) => {
                let recipe = 40 * i64::from(self.random.below(15) + 1);
                let recipe = self.recipe(recipe);
                self.home.edit(one, &recipe);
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
        let mut from_kitchen = Rice::default();
        let mut from_baskets: BTreeMap<i32, Rice> = BTreeMap::new();
        let mut lacking: BTreeMap<i32, Rice> = BTreeMap::new();
        let mut spoons: BTreeSet<i32> = BTreeSet::new();
        for day in self.home.today..self.home.today + 28 {
            let Some(share) = shares.get(&day) else {
                match self.is_dinner(day) {
                    true => return Err(format!("day {day} needs rice, nobody knows")),
                    false => continue,
                }
            };
            self.check_dinner(day, share)
                .map_err(|error| format!("day {day}: {error}, {share:?}"))?;
            from_kitchen += Rice::of(&share.home);
            *from_baskets.entry(day / 7).or_default() += of(share.basket.as_ref());
            *lacking.entry(day / 7).or_default() += of(share.lacks.as_ref());
            if share.lacks.as_ref().is_some_and(has_spoon) {
                spoons.insert(day / 7);
            }
        }
        for (week, lacks) in &lacking {
            let asked = self.asked(*week);
            if self.is_spoon_asked(*week) != spoons.contains(week) {
                return Err(format!("week {week}: a spoon is asked by {spoons:?}"));
            }
            if asked != *lacks {
                return Err(format!("week {week}: {asked:?} asked, {lacks:?} missing"));
            }
        }
        if self.has_dead_spots {
            // The phones do not know of everything, but claim nothing that is not.
            let there = self.there();
            let claimed = from_kitchen + from_baskets.values().copied().sum();
            return match claimed.exceeds(there) {
                true => Err(format!("{claimed:?} claimed, {there:?} there")),
                false => Ok(()),
            };
        }
        // Whether a dinner of this week takes from the basket or from the kitchen may
        // still change when another one is planned.
        let week = self.this_week();
        let there = |week: i32| self.baskets.get(&week).copied().unwrap_or_default();
        let claims = |week: i32| from_baskets.get(&week).copied().unwrap_or_default();
        let gone: Rice = self.baskets.range(..week).map(|(_, rice)| *rice).sum();
        let kitchen = self.kitchen + there(week) - claims(week) + gone;
        if from_kitchen.exceeds(kitchen) {
            return Err(format!(
                "{from_kitchen:?} claimed at home, {kitchen:?} there"
            ));
        }
        for later in week + 1..week + 5 {
            let (there, claimed) = (there(later), claims(later));
            if claimed.exceeds(there) {
                return Err(format!(
                    "week {later}: {claimed:?} claimed, {there:?} there"
                ));
            }
            let lacks = lacking.get(&later).copied().unwrap_or_default();
            let is_spoon_there = (there - claimed).has_a_spoon() && spoons.contains(&later);
            if !self.is_vague && ((there - claimed).helps(lacks) || is_spoon_there) {
                return Err(format!("week {later}: {lacks:?} asked, {there:?} there"));
            }
        }
        if self.is_weighing && !self.is_vague {
            return self.weigh(&shares, from_kitchen);
        }
        Ok(())
    }

    /// All the rice there is.
    fn there(&self) -> Rice {
        self.kitchen + self.baskets.values().copied().sum()
    }

    /// Does a dinner have from somewhere just what it needs?
    fn check_dinner(&self, day: i32, share: &Share) -> Result<(), String> {
        let needed = self.needed(day);
        let here = Rice::of(&share.here());
        let (lacks, had) = (of(share.lacks.as_ref()), of(share.had.as_ref()));
        let id = self.home.planned(day).and_then(|day| day.meal_id);
        let said = self.had.values().filter_map(|days| days.get(&day));
        let mut said = said.filter(|(meal, _)| Some(*meal) == id).peekable();
        if said.peek().is_none() && had.is_any() {
            return Err("nobody said they have it".to_owned());
        }
        if said.any(|(_, there)| lacks.exceeds(*there)) {
            return Err("asked for what they have".to_owned());
        }
        if !(here + lacks + had).is_about(needed) {
            return Err(format!("{needed:?} needed"));
        }
        // Who has grams of it has a spoon of it.
        if here.is_any() && share.lacks.as_ref().is_some_and(has_spoon) {
            return Err("asked for a spoon".to_owned());
        }
        Ok(())
    }

    /// Is all that was bought and not eaten written down? And is what is in the
    /// kitchen not asked for, as long as it keeps?
    fn weigh(&self, shares: &BTreeMap<i32, Share>, from_kitchen: Rice) -> Result<(), String> {
        let store = &self.home.store;
        note_eaten(store, Home::day(self.home.today)).expect("noted");
        let pantry = store.pantry().expect("a pantry");
        let left = pantry.iter().find_map(|food| food.bought_for.as_ref());
        let kitchen = of(left.map(|left| &left.supply.amounts));
        let ticks = store.ticks().expect("ticks").into_iter();
        let written = kitchen + ticks.map(|tick| Rice::of(&tick.amounts)).sum();
        let there = self.there();
        if written != there {
            return Err(format!("{written:?} written down, {there:?} there"));
        }
        let idle = kitchen - from_kitchen;
        let mut there_that_day = kitchen;
        for (day, share) in shares {
            let lacks = of(share.lacks.as_ref());
            let keeps = left.is_some_and(|left| Home::day(*day) <= left.until + 14.days());
            let is_spoon_there =
                there_that_day.has_a_spoon() && share.lacks.as_ref().is_some_and(has_spoon);
            if keeps && (idle.helps(lacks) || is_spoon_there) {
                return Err(format!(
                    "day {day}: {share:?}, {idle:?} idle at home, {there_that_day:?} there"
                ));
            }
            there_that_day -= Rice::of(&share.home);
        }
        Ok(())
    }

    fn cook(&mut self) -> Result<(), String> {
        let today = self.home.today;
        let lacks = |family: &Self| {
            let shares = family.shares();
            of(shares.get(&today).and_then(|share| share.lacks.as_ref()))
        };
        if !self.is_dinner(today) {
            return Ok(());
        }
        let missing = lacks(self);
        let week = self.this_week();
        let untold = self.untold.as_mut().filter(|untold| untold.week == week);
        if missing.is_any()
            && let Some(untold) = untold.filter(|untold| !missing.exceeds(untold.left))
        {
            // Who has the food cooks from it, told or not.
            untold.left -= missing;
            *self.baskets.entry(week).or_default() -= missing;
        } else if missing.is_any() {
            self.shop(week, true);
            if lacks(self).is_any() {
                return Err(format!("NOT ENOUGH TO EAT, {:?} missing", lacks(self)));
            }
        }
        let share = self.shares().remove(&today).expect("a dinner");
        self.kitchen -= Rice::of(&share.home);
        *self.baskets.entry(week).or_default() -= of(share.basket.as_ref());
        let there = self.there();
        if Rice::default().exceeds(there) {
            return Err(format!("cooked from what is not there: {there:?}"));
        }
        self.ticks.retain(|tick| tick.week != week);
        Ok(())
    }

    fn live(mut self) -> Result<(), String> {
        while self.home.today < self.days {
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
        self.buy_everything()
    }

    /// After that no list asks for anything in the baskets, nor for an amount at home.
    fn buy_everything(&mut self) -> Result<(), String> {
        let weeks = self.this_week()..self.this_week() + 4;
        let asked = |family: &Self| -> Vec<Option<String>> {
            let lines = weeks.clone().filter_map(|week| family.line(week));
            lines.map(|line| line.quantity).collect()
        };
        for round in 0..6 {
            for week in weeks.clone() {
                if self.line(week).is_some() {
                    self.home.buy(week, self.food);
                }
            }
            let ticked = asked(self);
            for week in weeks.clone() {
                self.home.put_away(week);
            }
            let put_away = asked(self);
            if !ticked.is_empty() || put_away.iter().any(Option::is_some) {
                return Err(format!(
                    "ALL IS BOUGHT, round {round}: {ticked:?} asked, put away: {put_away:?}"
                ));
            }
            if put_away.is_empty() {
                return Ok(());
            }
        }
        Err("SPOONS WITHOUT END".to_owned())
    }
}

fn has_spoon(amounts: &Amounts) -> bool {
    amounts.keys().any(|unit| !is_sold(unit))
}

fn of(amounts: Option<&Amounts>) -> Rice {
    amounts.map_or(Rice::default(), Rice::of)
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
