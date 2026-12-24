//! Families that plan, change their minds, shop and cook rice for some weeks, next
//! to scales that know how much of it there really is. Whatever they do, no dinner
//! lacks rice that no list asks for, no list asks for rice that is there, and they
//! hear of rice that is left over.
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
//! Some of them cook chicken or salmon instead. That does for no dinner that is more than a few
//! days later than those it was bought for, unless it is frozen or to be used up soon,
//! and they are asked what became of it.
//!
//! They also type that they have some, say that it ran out or that rice is still
//! there after all, and take that back. While what they say is believed, a dinner has as
//! much of it as it needs, but for no more dinners and days than that is worth. It takes
//! nothing from what they bought.
//!
//! Some dishes they cook for two evenings. The food for both is asked for on the day it is
//! cooked, and nothing on the other one. It takes as much of what they say is there as two
//! dinners do.
//!
//! They take a tick back also after a dinner that was cooked from it. Then nobody bought
//! that, and the dinner had what else was there.
//!
//! A line with a spoon alone is bought only for the last of these: nobody can tell how
//! many grams such a purchase is.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::iter::Sum;
use std::ops::{Add, AddAssign, Sub, SubAssign};

use jiff::ToSpan;
use jiff::civil::Date;
use serde_json::{Value, json};

use super::{Home, Item};
use crate::amounts::Amounts;
use crate::changes;
use crate::changing::DayBefore;
use crate::food::key_of;
use crate::leftover;
use crate::need::{Need, is_sold, needs_of};
use crate::shopping::{Tonight, note_eaten};
use crate::stock::{Share, Stock};
use crate::store::{Kept, PantryItem, PlanDay, Twice, Who};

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

    /// The most that the app makes of it by rounding.
    fn and_rounding(self) -> Self {
        Self {
            grams: self.grams + self.grams / 25,
            pieces: self.pieces + self.pieces / 25,
        }
    }

    /// What is less than nothing of it.
    fn debt(self) -> Self {
        Self {
            grams: self.grams.min(0),
            pieces: self.pieces.min(0),
        }
    }

    /// The more of each unit.
    fn or_more(self, other: Self) -> Self {
        Self {
            grams: self.grams.max(other.grams),
            pieces: self.pieces.max(other.pieces),
        }
    }

    /// The less of each unit.
    fn or_less(self, other: Self) -> Self {
        Self {
            grams: self.grams.min(other.grams),
            pieces: self.pieces.min(other.pieces),
        }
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

/// What they cook, sometimes two foods that all the recipes write together as one.
struct Food {
    name: &'static str,
    is_meat: bool,
}

const ALL_WEEKS: [i32; 8] = [0, 1, 2, 3, 4, 5, 6, 7];

const RICE: [Food; 3] = [
    Food {
        name: "rýže",
        is_meat: false,
    },
    Food {
        name: "rýže",
        is_meat: false,
    },
    Food {
        name: "rýže a hrách",
        is_meat: false,
    },
];
const MEAT: [Food; 3] = [
    Food {
        name: "kuřecí prsa",
        is_meat: true,
    },
    Food {
        name: "losos a špenát",
        is_meat: true,
    },
    Food {
        name: "rýže a losos",
        is_meat: true,
    },
];

impl Food {
    /// For how many days after its dinner it waits for another one.
    const fn waits(&self) -> i64 {
        if self.is_meat { 3 } else { 14 }
    }
}

/// "Koupit" that can be taken back, with what was at home before.
struct RanOut {
    mark: String,
    kitchen: Rice,
    kept: Rice,
    said: u32,
    /// Did anything come home since?
    is_replaced: bool,
}

struct Family {
    home: Home,
    food: &'static Food,
    /// For how long they live here.
    days: i32,
    random: Random,
    /// What was put away.
    kitchen: Rice,
    /// What was bought for a week and not put away.
    baskets: BTreeMap<i32, Rice>,
    /// The last day that the food in these baskets and at home was bought for. No plan
    /// makes meat any fresher.
    baskets_for: BTreeMap<i32, Date>,
    kitchen_for: Option<Date>,
    /// The same for what was put away while they said they have it, and the day they did.
    kept_for: Option<Date>,
    said_on: Option<Date>,
    /// For so many dinners they say they have it. It goes before what is in the kitchen,
    /// and nothing is taken from that.
    said: u32,
    /// What was put away while they said so.
    kept: Rice,
    ran_out: Option<RanOut>,
    /// The number of the last change on a list that lies open for long, and whether
    /// anything was put away since.
    open_list: Option<(i64, bool)>,
    /// Ticks that can be taken back.
    ticks: Vec<Tick>,
    /// "Tentokrát máme": by the mark, the meals by their days.
    had: HashMap<String, BTreeMap<i32, Claim>>,
    /// Does a phone sometimes lose its signal?
    has_dead_spots: bool,
    untold: Option<Untold>,
    /// What one of them still wants to say about food that was left, and whether they
    /// bought more of it since they were asked.
    late: Option<(Value, bool)>,
    /// Do they eat at home only from Saturday to Tuesday, and leave what they bought in
    /// the basket? Then old food lies there next to what they buy later in the week.
    is_untidy: bool,
    /// Is everything weighed after each change? That writes down what is eaten, so the
    /// others live without it.
    is_weighing: bool,
    /// Did somebody take back one of more ticks of a basket? How much of the others
    /// was eaten nobody can tell exactly then, and it is rather asked for again.
    is_vague: bool,
}

/// A dinner that they said they have all for.
#[derive(Debug, Clone, Copy)]
struct Claim {
    meal: i64,
    /// The rice that was there without it.
    there: Rice,
    /// Was it cooked for two evenings then?
    is_for_both: bool,
}

/// What is written down outside of one basket.
struct Elsewhere {
    baskets: BTreeMap<i32, Rice>,
    kitchen: Rice,
    kept: Rice,
    /// For how many dinners they only say it is there.
    said: u32,
}

/// What the dinners ahead take of what is at home.
struct Taken {
    /// By day, from what was put away.
    kitchen: BTreeMap<i32, Rice>,
    /// For how many dinners it is taken from what they only say is there.
    said: BTreeMap<i32, u32>,
}

/// Grams for four; different recipes need different amounts.
const RECIPES: [i64; 4] = [200, 480, 600, 80];

impl Family {
    fn new(seed: u64, has_dead_spots: bool, food: &'static Food) -> Self {
        Self {
            food,
            home: Home::new(),
            days: 14 + i32::try_from(seed % 15).expect("small"),
            random: Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1),
            kitchen: Rice::default(),
            baskets: BTreeMap::new(),
            baskets_for: BTreeMap::new(),
            kitchen_for: None,
            kept_for: None,
            said_on: None,
            said: 0,
            kept: Rice::default(),
            ran_out: None,
            open_list: None,
            ticks: Vec::new(),
            had: HashMap::new(),
            has_dead_spots,
            untold: None,
            late: None,
            is_untidy: food.is_meat && is_untidy(seed),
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

    fn some_recipe(&mut self) -> String {
        let grams = RECIPES[usize::try_from(self.random.below(4)).expect("an index")];
        self.recipe(grams)
    }

    /// A recipe for four with so many grams, and maybe with another line of rice in
    /// another unit, or only that one.
    fn recipe(&mut self, grams: i64) -> String {
        let food = self.food.name;
        match self.random.below(16) {
            0..3 => format!("{grams} g {food}\n1 lžíce {food}"),
            3 | 4 => format!("4 ks {food}\n{grams} g {food}"),
            5 => format!("{grams} g {food}\n8 ks {food}\n2 lžíce {food}"),
            6 => format!("2 lžíce {food}"),
            7 => food.to_owned(),
            8 | 9 => format!("4 ks {food}"),
            10 => format!("8 ks {food}\n1 lžíce {food}"),
            _ => format!("{grams} g {food}"),
        }
    }

    /// The other evening that the dinner of a day is cooked for.
    fn again(&self, offset: i32) -> Option<i32> {
        match self.home.planned(offset)?.twice {
            Twice::Cooked { again, .. } => again.map(offset_of),
            Twice::No | Twice::Again(_) => None,
        }
    }

    /// Those who eat that evening.
    fn eaters(&self, offset: i32) -> i64 {
        let day = self.home.planned(offset).expect("a day");
        let settings = self.home.store.settings().expect("settings");
        #[expect(clippy::cast_possible_truncation, reason = "whole portions")]
        let usual = settings.portions(day.who) as i64;
        day.portions.map_or(usual, i64::from)
    }

    /// What the plan needs, read by nobody else's code.
    fn needed(&self, offset: i32) -> Rice {
        let again = self.again(offset).map_or(0, |again| self.eaters(again));
        self.needed_for(offset, self.eaters(offset) + again)
    }

    /// What those need who eat on the day it is cooked. The app rounds large amounts of a
    /// recipe, so it is asked how much that is to the gram.
    fn evening(&self, offset: i32) -> Result<Rice, String> {
        let day = self.home.planned(offset).expect("a day");
        let needs = needs_of(&self.home.store, [&day].into_iter()).expect("needs");
        let evening = needs
            .iter()
            .map(|need| Rice::of(&need.evening))
            .sum::<Rice>();
        let needed = self.needed_for(offset, self.eaters(offset));
        match evening.is_about(needed) {
            true => Ok(evening),
            false => Err(format!(
                "day {offset}: {evening:?} that evening, {needed:?} needed"
            )),
        }
    }

    fn needed_for(&self, offset: i32, portions: i64) -> Rice {
        let day = self.home.planned(offset).expect("a day");
        let meal = day.meal_id.expect("a dinner");
        let meal = self.home.store.meal(meal).expect("a meal").data;
        let mut needed = Rice::default();
        for line in meal
            .ingredients
            .lines()
            .filter(|line| *line != self.food.name)
        {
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
        let share = |need: &Need| (offset_of(need.date), stock.share(need));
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
            .then(|| (self.home.ticked(week, &item, tonight.is_some()), paid))
    }

    /// Remembers for what day they buy it.
    fn note_days(&mut self, week: i32, change: &Value) {
        let days: Vec<Date> = serde_json::from_value(change["days"].clone()).expect("days");
        let is_any_left = self.baskets.get(&week).is_some_and(|rice| rice.is_any());
        let last = self.baskets_for.entry(week).or_insert(Date::MIN);
        let keeps_until = last.saturating_add(self.food.waits().days());
        if !is_any_left || keeps_until < Home::day(self.home.today) {
            // What lay there is no part of this one.
            *last = Date::MIN;
        }
        *last = days.into_iter().fold(*last, Date::max);
    }

    /// The server heard that they bought some.
    fn note_bought(&mut self) {
        if let Some((_, is_bought_since)) = &mut self.late {
            *is_bought_since = true;
        }
    }

    /// Something came home since somebody read the list that lies there.
    fn note_put_away(&mut self) {
        if let Some((_, is_put_away)) = &mut self.open_list {
            *is_put_away = true;
        }
    }

    fn shop(&mut self, week: i32, only_tonight: bool) {
        if let Some((change, rice)) = self.pay(week, only_tonight) {
            if self.is_ticked(week) && self.is_old(week) {
                // They throw the old one away when they buy another.
                self.forget_plans_for_it();
                self.kitchen += self.baskets.remove(&week).unwrap_or_default().debt();
                self.ticks.retain(|tick| tick.week != week);
                // For that the app puts the old one away.
                self.note_put_away();
            }
            self.note_days(week, &change);
            if self.has_dead_spots && self.untold.is_none() && self.random.below(4) == 0 {
                // Both phones tick what is in the one trolley.
                self.untold = Some(Untold {
                    week,
                    change: change.clone(),
                    left: Rice::default(),
                });
            }
            let mark = self.home.send(change);
            self.note_bought();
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
            self.note_days(week, &change);
            *self.baskets.entry(week).or_default() += left;
            self.untold = Some(Untold { week, change, left });
            self.ticks.clear();
        }
    }

    fn tell(&mut self) {
        if let Some(untold) = self.untold.take() {
            self.home.send(untold.change);
            self.note_bought();
        }
    }

    fn have(&mut self, week: i32) {
        let Some(item) = self.line(week) else { return };
        let mut change = self.home.ticked(week, &item, false);
        change["had"] = true.into();
        let shares = self.shares();
        let mark = self.home.send(change);
        let dinners = item.days.iter().map(|day| {
            let offset = offset_of(*day);
            let meal = self.home.planned(offset).expect("a day").meal_id;
            let claim = Claim {
                meal: meal.expect("a dinner"),
                there: Rice::of(&shares[&offset].here()),
                is_for_both: self.again(offset).is_some(),
            };
            (offset, claim)
        });
        self.had.insert(mark, dinners.collect());
    }

    fn take_back(&mut self) -> Result<(), String> {
        if self.random.below(2) == 0 {
            let marks: Vec<String> = self.had.keys().cloned().collect();
            let Some(mark) = marks.into_iter().min() else {
                return Ok(());
            };
            let Some(week) = self.had[&mark].keys().next().map(|day| day / 7) else {
                return Ok(());
            };
            self.home.untick(week, self.food.name, &[&mark]);
            let days = self.had.get_mut(&mark).expect("known");
            days.retain(|day, _| day / 7 != week);
        } else if !self.ticks.is_empty() {
            self.forget_ticks();
            if self.ticks.is_empty() {
                return Ok(());
            }
            let count = i32::try_from(self.ticks.len()).expect("few");
            let index = usize::try_from(self.random.below(count)).expect("an index");
            let tick = &self.ticks[index];
            let is_eaten = (self.baskets[&tick.week] - tick.rice).debt().is_any();
            if is_eaten && self.untold.is_some() {
                // The app cannot take anything of a purchase that it did not hear of.
                return Ok(());
            }
            let tick = self.ticks.remove(index);
            self.late = None;
            let before = self.elsewhere(tick.week);
            self.home.untick(tick.week, self.food.name, &[&tick.mark]);
            let mut later = self.ticks[index..].iter();
            let is_last = later.all(|later| later.week != tick.week);
            self.is_vague |= !is_last;
            let basket = self.baskets.get_mut(&tick.week).expect("bought");
            *basket -= tick.rice;
            let owed = Rice::default() - basket.debt();
            if !self.has_dead_spots {
                *basket += owed;
                return self.pay_back(tick.week, before, owed);
            }
            let said = before.said - self.dinners_said();
            self.said -= said;
            if said > 0 {
                // Nobody knows how much that was.
                self.kitchen += owed;
            }
            // When there was nothing else, the dinner went without.
            let there = self.there();
            self.kitchen -= there.debt();
        }
        Ok(())
    }

    /// Only what a list still shows as ticked can be taken back, and nobody remembers what was
    /// eaten long ago.
    fn forget_ticks(&mut self) {
        let oldest = (self.home.today - 14).div_euclid(7);
        let mut shown: HashMap<i32, Vec<String>> = HashMap::new();
        for week in self.ticks.iter().map(|tick| tick.week) {
            let marks = || {
                self.home
                    .items(week)
                    .into_iter()
                    .flat_map(|item| item.marks)
            };
            shown.entry(week).or_insert_with(|| marks().collect());
        }
        self.ticks
            .retain(|tick| tick.week > oldest && shown[&tick.week].contains(&tick.mark));
    }

    /// What is written down but for the basket of this week.
    fn elsewhere(&self, week: i32) -> Elsewhere {
        let mut baskets = self.written();
        baskets.remove(&week);
        Elsewhere {
            baskets,
            kitchen: self.written_at_home(),
            kept: self.written_apart(),
            said: self.dinners_said(),
        }
    }

    fn dinners_said(&self) -> u32 {
        let bought_for = self.at_home().and_then(|food| food.bought_for);
        bought_for.map_or(0, |left| left.supply.dinners)
    }

    /// Dinners were cooked from so much that nobody bought: the app has to take it from
    /// what else there is, as long as there is any. From where is up to it.
    fn pay_back(&mut self, week: i32, before: Elsewhere, owed: Rice) -> Result<(), String> {
        let after = self.elsewhere(week);
        let is_said = after.said < before.said;
        self.said -= before.said - after.said;
        let kitchen = before.kitchen - after.kitchen;
        let kept = before.kept - after.kept;
        self.kitchen -= kitchen;
        self.kept -= kept;
        let mut paid = kitchen + kept;
        for (week, rice) in before.baskets {
            let taken = rice - after.baskets.get(&week).copied().unwrap_or_default();
            *self.baskets.entry(week).or_default() -= taken;
            paid += taken;
        }
        let left = after.kitchen + after.kept + after.baskets.values().copied().sum();
        let is_all = !left.helps(owed - paid) || is_said || self.is_vague;
        let is_too_much = paid.exceeds(owed) && !self.is_vague;
        match is_all && !is_too_much {
            true => Ok(()),
            false => Err(format!(
                "UNTICKED: {owed:?} eaten, {paid:?} taken, {left:?} left"
            )),
        }
    }

    /// Somebody removes the food in the kitchen.
    fn remove(&mut self) {
        let Some(food) = self.at_home() else { return };
        self.kitchen -= self.written_at_home();
        self.kept -= self.written_apart();
        self.said = 0;
        self.ran_out = None;
        let store = &self.home.store;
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

    fn is_ticked(&self, week: i32) -> bool {
        let ticks = self.home.store.ticks().expect("ticks");
        let key = key_of(self.food.name);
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
        let lacking = |family: &Self| -> BTreeMap<i32, Rice> {
            let shares = family.shares().into_iter();
            shares
                .map(|(day, share)| (day, of(share.lacks.as_ref())))
                .collect()
        };
        let (before, lacking_before) = (all(self), lacking(self));
        let is_spare = self.is_spare(week);
        // Another piece next to a frozen one makes that one count as fresh. What is next to
        // one to be used up lasts as long as that one.
        let is_frozen = self.at_home().is_some_and(|food| food.frozen);
        let is_marked = self.at_home().is_some_and(|food| food.use_up) || is_frozen;
        self.bring_home(&[week], |home| home.put_away(week));
        let after = all(self);
        if after.exceeds(before) && !is_frozen {
            return Err(format!("PUT AWAY: {before:?} asked, then {after:?}"));
        }
        if self.said > 0 && !is_marked {
            // Of what they only say is there nobody knows how much it is. So not one dinner
            // may lack more or less than before, but for what others leave.
            for (day, lacks) in lacking(self) {
                let before = lacking_before[&day];
                if lacks.exceeds(before) || (!is_spare && lacks != before) {
                    return Err(format!(
                        "PUT AWAY, day {day}: {before:?} lacking, {lacks:?}"
                    ));
                }
            }
        }
        Ok(())
    }

    /// Do the dinners of the week leave anything of what is ticked for them?
    fn is_spare(&self, week: i32) -> bool {
        let ticked = self.written().get(&week).copied().unwrap_or_default();
        let shares = self.shares();
        let taken = shares.range(7 * week..7 * week + 7);
        let taken = taken.map(|(_, share)| of(share.basket.as_ref())).sum();
        ticked.exceeds(taken)
    }

    /// What was bought for these weeks is in the kitchen after the change, if it does it.
    /// Meat that is too old by then is thrown away.
    fn bring_home(&mut self, weeks: &[i32], change: impl FnOnce(&mut Home)) {
        let ticked = weeks.iter().filter(|week| self.is_ticked(**week));
        let ticked: Vec<(i32, bool)> = ticked.map(|week| (*week, self.is_old(*week))).collect();
        let is_frozen = |family: &Self| family.at_home().is_some_and(|food| food.frozen);
        let was_frozen = is_frozen(self);
        change(&mut self.home);
        if was_frozen && !is_frozen(self) {
            // It was good until now.
            let today = Some(Home::day(self.home.today));
            self.kept_for = self.kept_for.max(today);
            self.said_on = self.said_on.max(today);
        }
        for (week, is_old) in ticked {
            if !self.is_ticked(week) {
                if is_old {
                    self.forget_plans_for_it();
                }
                let basket = self.baskets.remove(&week).unwrap_or_default();
                let basket = if is_old { basket.debt() } else { basket };
                let bought_for = self.baskets_for.get(&week).copied();
                if self.said > 0 {
                    // What they thought was from the kitchen was from this basket, and
                    // is not there.
                    let debt = self.kitchen.debt();
                    self.kitchen -= debt;
                    self.kept += basket + debt;
                    self.kept_for = self.kept_for.max(bought_for);
                } else {
                    self.kitchen += basket;
                    self.kitchen_for = self.kitchen_for.max(bought_for);
                }
                self.note_put_away();
                if let Some(ran_out) = &mut self.ran_out {
                    ran_out.is_replaced = true;
                }
                self.ticks.retain(|tick| tick.week != week);
            }
        }
    }

    /// How much there is in each basket by what is written down.
    fn written(&self) -> BTreeMap<i32, Rice> {
        let store = &self.home.store;
        note_eaten(store, Home::day(self.home.today)).expect("noted");
        let ticks = store.ticks().expect("ticks").into_iter();
        let week = |day: Date| Home::day(0).until(day).expect("a span").get_days() / 7;
        ticks
            .map(|tick| (week(tick.week), Rice::of(&tick.amounts)))
            .collect()
    }

    /// The same for what is at home. What was cooked from it is not always what they
    /// think, but together with the baskets it is right.
    fn written_at_home(&self) -> Rice {
        note_eaten(&self.home.store, Home::day(self.home.today)).expect("noted");
        let today = Home::day(self.home.today);
        let food = self.at_home();
        let bought_for = food.filter(|food| self.keeps_until(food) >= today);
        let bought_for = bought_for.and_then(|food| food.bought_for);
        bought_for.map_or(Rice::default(), |left| Rice::of(&left.supply.amounts))
    }

    fn written_apart(&self) -> Rice {
        let kept = self.kept_apart().into_iter();
        kept.map(|(kept, _)| Rice::of(&kept.amounts)).sum()
    }

    /// What no dinner takes of what is kept apart.
    fn left_apart(&self, days: impl Iterator<Item = i32>) -> Vec<(Rice, Kept, Date)> {
        let stock = Stock::of(&self.home.store).expect("a stock");
        let taken = days.flat_map(|day| stock.kept_for(Home::day(day)));
        let taken: Vec<((Date, Date), Amounts)> = taken.collect();
        let left = self.kept_apart().into_iter().map(|(kept, until)| {
            let is_of = |bought_for: (Date, Date)| bought_for == (kept.week, kept.until);
            let takers = taken.iter().filter(|(bought_for, _)| is_of(*bought_for));
            let eaten: Rice = takers.map(|(_, amounts)| Rice::of(amounts)).sum();
            (Rice::of(&kept.amounts) - eaten, kept, until)
        });
        left.collect()
    }

    /// What the dinner of the day takes of what is kept apart.
    fn taken_apart(&self, day: i32) -> Rice {
        let stock = Stock::of(&self.home.store).expect("a stock");
        let kept = stock.kept_for(Home::day(day));
        kept.iter().map(|(_, amounts)| Rice::of(amounts)).sum()
    }

    /// Writes down what is eaten; nobody eats what waited for too long.
    fn note_eaten(&mut self) {
        self.throw_away();
        let kept = self.at_home().map(|food| food.kept).unwrap_or_default();
        let is_any_old = kept.len() > self.kept_apart().len();
        note_eaten(&self.home.store, Home::day(self.home.today)).expect("noted");
        if is_any_old && !self.has_dead_spots {
            self.kept = self.written_apart();
        }
    }

    /// The last day that what is ticked for a week does for its dinners.
    fn basket_keeps_until(&self, week: i32) -> Date {
        let mut ticks = self.home.store.ticks().expect("ticks").into_iter();
        let tick = ticks.find(|tick| tick.week == Home::day(7 * week));
        let last_dinner = tick.and_then(|tick| tick.last_dinner);
        let last_dinner = last_dinner.filter(|_| self.food.is_meat);
        last_dinner.map_or(Date::MAX, |last| last + self.food.waits().days())
    }

    fn is_old(&self, week: i32) -> bool {
        !self.has_dead_spots && self.basket_keeps_until(week) < Home::day(self.home.today)
    }

    fn at_home(&self) -> Option<PantryItem> {
        let pantry = self.home.store.pantry().expect("a pantry");
        pantry.into_iter().find(|food| food.bought_for.is_some())
    }

    fn is_any_at_home(&self) -> bool {
        self.at_home().is_some_and(|food| {
            let is_good = self.keeps_until(&food) >= Home::day(self.home.today);
            let is_kept = !self.kept_apart().is_empty();
            is_kept || (is_good && food.bought_for.is_some_and(|left| left.supply.is_any()))
        })
    }

    fn keeps_until(&self, food: &PantryItem) -> Date {
        self.keeps_from(food, food.bought_for.as_ref().expect("bought").until)
    }

    /// The same for a part of it that was bought for this day.
    fn keeps_from(&self, food: &PantryItem, until: Date) -> Date {
        let waits = match (food.frozen, food.use_up) {
            (true, _) => 180,
            (_, true) => 14,
            _ => self.food.waits(),
        };
        until + waits.days()
    }

    /// What is kept apart, and until when it does for a dinner.
    fn kept_apart(&self) -> Vec<(Kept, Date)> {
        let food = self.at_home();
        let kept = food.iter().flat_map(|food| {
            let lasts = |kept: &Kept| self.keeps_from(food, kept.until);
            food.kept
                .iter()
                .map(move |kept| (kept.clone(), lasts(kept)))
        });
        let today = Home::day(self.home.today);
        kept.filter(|(_, until)| *until >= today).collect()
    }

    /// They hear of what is left and may say what became of it.
    fn tell_of_leftovers(&mut self) {
        if self.late.is_some() && self.random.below(2) == 0 {
            return self.answer_late();
        }
        let today = Home::day(self.home.today);
        leftover::note(&self.home.store, today).expect("noted");
        let questions = leftover::to_ask(&self.home.store, today).expect("questions");
        let Some(food) = questions.into_iter().flatten().next() else {
            return;
        };
        let answer =
            ["soon", "frozen", "gone"][usize::try_from(self.random.below(3)).expect("one")];
        let stamp = self.home.store.last_change().expect("a number");
        let change = json!({
            "kind": "left", "key": food.key, "answer": answer, "stamp": stamp,
        });
        if self.random.below(3) == 0 {
            self.late = Some((change, false));
            return;
        }
        self.say(change);
    }

    /// The one who was asked answers now. What was bought since is not meant by it.
    fn answer_late(&mut self) {
        let (mut change, is_bought_since) = self.late.take().expect("an answer");
        if !is_bought_since {
            return self.say(change);
        }
        change["id"] = format!("late {}", self.random.0).into();
        let today = Home::day(self.home.today);
        let pantry = |home: &Home| format!("{:?}", home.store.pantry().expect("a pantry"));
        let before = (self.shares(), pantry(&self.home));
        let refused = changes::make(&self.home.store, vec![change], today).expect("made");
        // When all of it is eaten there is nothing to tell.
        if !refused.is_empty() {
            assert_eq!(before.1, pantry(&self.home));
        }
        assert_eq!(format!("{:?}", before.0), format!("{:?}", self.shares()));
    }

    fn say(&mut self, change: Value) {
        let is_gone = change["answer"] == "gone";
        self.bring_home(&ALL_WEEKS, |home| {
            home.send(change);
        });
        if is_gone {
            self.kitchen = Rice::default();
            self.kept = Rice::default();
            self.said = 0;
            self.baskets.clear();
            if let Some(untold) = &self.untold {
                self.baskets.insert(untold.week, untold.left);
            }
        }
    }

    fn is_dinner(&self, offset: i32) -> bool {
        let day = self.home.planned(offset);
        day.is_some_and(|day| day.meal_id.is_some())
    }

    /// Is there something to be cooked that day?
    fn is_cooking(&self, offset: i32) -> bool {
        let is_again = |day: &PlanDay| matches!(day.twice, Twice::Again(_));
        self.is_dinner(offset) && !self.home.planned(offset).as_ref().is_some_and(is_again)
    }

    /// May the dinner of one day go to the other one? What was cooked before is good only
    /// for some days.
    fn is_movable(&self, one: i32, other: i32) -> bool {
        let is_good = |day: PlanDay| match day.twice {
            Twice::Again(cooked) => (1..=3).contains(&(other - offset_of(cooked))),
            Twice::No | Twice::Cooked { .. } => true,
        };
        one != other && self.is_dinner(one) && self.home.planned(one).is_some_and(is_good)
    }

    fn swap(&mut self, one: i32, other: i32) {
        if self.is_movable(one, other) {
            self.change_places(one, other, |home| home.swap(one, other));
        }
    }

    /// They cook the dinner for the next evening, too. The one that is there goes to the
    /// other day when that is free, or else it is dropped.
    fn cook_twice(&mut self, one: i32, other: i32) {
        let is_free = |day: i32| {
            let planned = self.home.planned(day);
            planned.is_none_or(|day| day.meal_id.is_none() && day.who != Who::Nobody)
        };
        let next = one + 1;
        if !self.is_cooking(one) || self.again(one).is_some() {
            return;
        }
        if other != one && self.is_cooking(next) && is_free(other) {
            self.change_places(next, other, |home| home.twice(one, Some(other)));
        } else {
            self.replan(|home| home.twice(one, None));
        }
    }

    /// A change of the plan that somebody may take back at once.
    fn replan(&mut self, change: impl FnOnce(&Home) -> Vec<DayBefore>) {
        let mut undo = Vec::new();
        self.bring_home(&ALL_WEEKS, |home| undo = change(home));
        if self.random.below(4) == 0 {
            self.bring_home(&ALL_WEEKS, |home| home.put_back(&undo));
        }
        self.follow_claims();
    }

    /// More dinners than two may have changed places, and what somebody said they have
    /// goes with each.
    fn follow_claims(&mut self) {
        let had = self.home.store.had().expect("known");
        for (mark, days) in &mut self.had {
            let mut claims: Vec<Claim> = days.values().copied().collect();
            days.clear();
            let of_mark = had.iter().filter(|had| had.mark == *mark);
            for dinner in of_mark.flat_map(|had| &had.dinners) {
                let is_it = |claim: &Claim| {
                    claim.meal == dinner.meal_id && claim.there == Rice::of(&dinner.on_top_of)
                };
                let index = claims.iter().position(is_it).expect("said");
                days.insert(offset_of(dinner.date), claims.swap_remove(index));
            }
        }
    }

    /// Somebody plans a meal from its recipe. The dinner of that day goes to the other
    /// one when that is free, or else it is dropped.
    fn place(&mut self, one: i32, other: i32, ingredients: &str) {
        if self.is_movable(one, other) && !self.is_dinner(other) {
            self.change_places(one, other, |home| home.place(one, ingredients, Some(other)));
        } else {
            self.replan(|home| home.place(one, ingredients, None));
        }
    }

    /// Does what moves the dinners of these two days and follows the food.
    fn change_places(
        &mut self,
        one: i32,
        other: i32,
        change: impl FnOnce(&Home) -> Vec<DayBefore>,
    ) {
        let plan = self.home.store.plan().expect("a plan");
        if plan.iter().any(|day| day.twice != Twice::No) || self.random.below(4) == 0 {
            return self.replan(change);
        }
        self.bring_home(&ALL_WEEKS, |home| {
            change(home);
        });
        if self.again(one).is_some() || self.again(one - 1).is_some() {
            return self.follow_claims();
        }
        for days in self.had.values_mut() {
            let (first, second) = (days.remove(&one), days.remove(&other));
            days.extend(first.map(|meal| (other, meal)));
            days.extend(second.map(|meal| (one, meal)));
        }
    }

    /// Who threw it away does not say any more that it is in the freezer.
    fn forget_plans_for_it(&mut self) {
        self.late.take_if(|(change, _)| change["answer"] != "gone");
    }

    /// Nobody eats what waited too long.
    fn throw_away(&mut self) {
        let today = Home::day(self.home.today);
        if (0..8).any(|week| self.is_ticked(week) && self.is_old(week)) {
            self.forget_plans_for_it();
        }
        let food = self.at_home();
        let is_old = food.is_some_and(|food| self.keeps_until(&food) < today);
        if is_old {
            self.said = 0;
        }
        // With dead spots nobody knows which part of it that is.
        if !self.has_dead_spots && is_old {
            // What was cooked from it while a basket was thought to be used is not there.
            for basket in self.baskets.values_mut() {
                self.kitchen += basket.debt();
                *basket -= basket.debt();
            }
            self.kitchen = self.kitchen.debt();
            self.forget_plans_for_it();
        }
    }

    /// They tell what they know of the rice at home, not of that in a basket.
    fn speak_of_home(&mut self) -> Result<(), String> {
        let shares = |family: &Self| format!("{:?}", family.shares());
        let before = shares(self);
        let today = Home::day(self.home.today);
        let (there, kept) = (self.written_at_home(), self.written_apart());
        match self.random.below(9) {
            8 => self.remove(),
            0..2 => {
                self.home.say(self.food.name);
                self.hear_that_it_is_there(there, kept);
                let until = self.at_home().map(|food| self.keeps_until(&food));
                let (dinners, days) = if self.food.is_meat { (1, 3) } else { (4, 60) };
                if self.said < dinners || until < Some(today + days.days()) {
                    return Err(format!("TYPED: for {} dinners, {until:?}", self.said));
                }
            }
            // "Koupit", and the bar with "Vrátit".
            2..4 => {
                self.run_out(self.home.stamp(), false)?;
                if self.random.below(2) == 0 {
                    self.take_back_ran_out();
                    if shares(self) != before {
                        return Err(format!("RAN OUT AND BACK: {before}, {}", shares(self)));
                    }
                }
            }
            // The list lies there for days and then somebody without a signal takes it.
            4 => match self.open_list.take() {
                None => self.open_list = Some((self.home.stamp(), false)),
                Some((stamp, is_put_away)) => self.run_out(stamp, is_put_away)?,
            },
            5 => self.take_back_ran_out(),
            _ => {
                let week = self.some_week();
                if !self.line(week).is_some_and(|item| item.maybe_home) {
                    return Ok(());
                }
                self.ran_out = None;
                let mark = self.home.still(week, self.food.name);
                if self.random.below(2) == 0 {
                    self.home.untick(week, self.food.name, &[&mark]);
                    if shares(self) != before {
                        return Err(format!("STILL THERE AND BACK: {before}, {}", shares(self)));
                    }
                    return Ok(());
                }
                self.hear_that_it_is_there(there, kept);
                if self.said < 4 || self.line(week).is_some() {
                    return Err(format!("STILL THERE: for {} dinners", self.said));
                }
            }
        }
        Ok(())
    }

    /// Nobody knows how much that is. What was bought before is kept apart now.
    fn hear_that_it_is_there(&mut self, there: Rice, kept: Rice) {
        self.ran_out = None;
        self.kitchen -= there;
        self.kept += self.written_apart() - kept;
        self.kept_for = self.kept_for.max(self.kitchen_for);
        self.said_on = Some(Home::day(self.home.today));
        let bought_for = self.at_home().and_then(|food| food.bought_for);
        self.said = bought_for.expect("at home").supply.dinners;
    }

    /// `is_put_away` tells whether something came home since that list was read.
    fn run_out(&mut self, stamp: i64, is_put_away: bool) -> Result<(), String> {
        let before = format!("{:?}", self.shares());
        let was_there = self.is_any_at_home();
        let there = self.written_at_home();
        let kept = self.written_apart();
        let (mark, refused) = self.home.try_to_run_out(&key_of(self.food.name), stamp);
        if refused.is_some() || self.is_any_at_home() {
            let is_same = format!("{:?}", self.shares()) == before;
            return match is_put_away && is_same {
                true => Ok(()),
                false => Err("RAN OUT: nobody bought any since".to_owned()),
            };
        }
        self.ran_out = was_there.then_some(RanOut {
            mark,
            kitchen: there,
            kept,
            said: self.said,
            is_replaced: false,
        });
        self.kitchen -= there;
        self.kept -= kept;
        self.said = 0;
        Ok(())
    }

    /// Whatever is at home since stays.
    fn take_back_ran_out(&mut self) {
        if let Some(ran_out) = self.ran_out.take() {
            self.home
                .untick(self.this_week(), self.food.name, &[&ran_out.mark]);
            if !ran_out.is_replaced {
                self.kitchen += ran_out.kitchen;
                self.kept += ran_out.kept;
                self.said = ran_out.said;
                let keeps_until = self.at_home().map(|food| self.keeps_until(&food));
                let is_old = keeps_until < Some(Home::day(self.home.today));
                self.throw_away();
                if is_old && !self.has_dead_spots {
                    // What was kept went bad while it counted as gone.
                    self.kept = self.written_apart();
                }
            }
        }
    }

    /// What each dinner takes of the rice in the kitchen, when it takes any. The first
    /// ones have it from what they only say is there.
    fn taken_at_home(&self, shares: &BTreeMap<i32, Share>) -> Result<Taken, String> {
        let mut said = self.said;
        let mut taken = Taken {
            kitchen: BTreeMap::new(),
            said: BTreeMap::new(),
        };
        for (day, share) in shares.iter().filter(|(_, share)| !share.home.is_empty()) {
            let taken_here = Rice::of(&share.home) - self.taken_apart(*day);
            if said == 0 || !taken_here.is_any() {
                taken.kitchen.insert(*day, taken_here);
                continue;
            }
            // Those who eat it on two evenings take as much as two dinners, unless something
            // else does for one of them.
            let asked = taken_here + of(share.lacks.as_ref());
            let evening = self.evening(*day)?.or_less(asked);
            let evenings = 1 + u32::from(asked.exceeds(evening));
            let dinners = said.min(evenings);
            said -= dinners;
            taken.said.insert(*day, dinners);
            if dinners < evenings {
                taken.kitchen.insert(*day, taken_here - evening);
            } else if share.lacks.is_some() {
                return Err(format!(
                    "day {day}: {share:?}, though they say they have it"
                ));
            }
        }
        Ok(taken)
    }

    fn change_something(&mut self) -> Result<(), String> {
        let is_midweek = (2..5).contains(&(self.home.today % 7));
        if self.is_untidy && is_midweek {
            return Ok(());
        }
        let ahead = if self.is_untidy { 2 } else { 18 };
        let one = self.home.today + self.random.below(ahead);
        let other = self.home.today + self.random.below(ahead);
        let spots = if self.has_dead_spots { 6 } else { 0 };
        if self.food.is_meat && self.random.below(8) == 0 {
            self.tell_of_leftovers();
            return Ok(());
        }
        if self.is_untidy {
            match self.random.below(4) {
                0 => self.shop(self.this_week(), false),
                // What they bought for is called off.
                1 => self.home.plan(one, Who::Two, ""),
                _ => {}
            }
        }
        if self.random.below(8) == 0 {
            return self.speak_of_home();
        }
        match self.random.below(37 + spots) {
            25..30 if self.is_untidy => {}
            0..6 => {
                let who = self.someone();
                let recipe = self.some_recipe();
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
            24 => self.take_back()?,
            25..30 => {
                let week = self.some_week() - 1;
                self.put_away(week)?;
            }
            30..33 => {
                let recipe = self.some_recipe();
                self.place(one, other, &recipe);
            }
            33..37 => self.cook_twice(one, other),
            37..40 => {
                let week = self.some_week();
                let only_tonight = self.random.below(3) == 0;
                self.shop_untold(week, only_tonight);
            }
            40.. => self.tell(),
            _ => {}
        }
        Ok(())
    }

    /// Compares the plan, the lists and the kitchen.
    fn check(&self) -> Result<(), String> {
        let shares = self.shares();
        let at_home = self.taken_at_home(&shares)?.kitchen;
        let from_kitchen: Rice = at_home.values().copied().sum();
        let from_kept: Rice = shares.keys().map(|day| self.taken_apart(*day)).sum();
        let mut from_baskets: BTreeMap<i32, Rice> = BTreeMap::new();
        let mut lacking: BTreeMap<i32, Rice> = BTreeMap::new();
        let mut spoons: BTreeSet<i32> = BTreeSet::new();
        // The same without those for which the basket of their week is too old.
        let mut waiting: BTreeMap<i32, (Rice, bool)> = BTreeMap::new();
        for day in self.home.today..self.home.today + 28 {
            let Some(share) = shares.get(&day) else {
                match self.is_cooking(day) {
                    true => return Err(format!("day {day} needs rice, nobody knows")),
                    false => continue,
                }
            };
            self.check_dinner(day, share)
                .map_err(|error| format!("day {day}: {error}, {share:?}"))?;
            *from_baskets.entry(day / 7).or_default() += of(share.basket.as_ref());
            let lacks = of(share.lacks.as_ref());
            *lacking.entry(day / 7).or_default() += lacks;
            let is_spoon = share.lacks.as_ref().is_some_and(has_spoon);
            if is_spoon {
                spoons.insert(day / 7);
            }
            self.check_age(day, share)
                .map_err(|error| format!("day {day}: {error}, {share:?}"))?;
            if Home::day(day) <= self.basket_keeps_until(day / 7) {
                let (all, any_spoon) = waiting.entry(day / 7).or_default();
                *all += lacks;
                *any_spoon |= is_spoon;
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
            let claimed = from_kitchen + from_kept + from_baskets.values().copied().sum();
            return match claimed.exceeds(there) {
                true => Err(format!("{claimed:?} claimed, {there:?} there")),
                false => Ok(()),
            };
        }
        if from_kept.exceeds(self.kept) {
            return Err(format!("{from_kept:?} kept apart, {:?} there", self.kept));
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
            let (lacks, is_spoon) = waiting.get(&later).copied().unwrap_or_default();
            let is_spoon_there = (there - claimed).has_a_spoon() && is_spoon;
            if !self.is_vague && ((there - claimed).helps(lacks) || is_spoon_there) {
                return Err(format!("week {later}: {lacks:?} asked, {there:?} there"));
            }
        }
        if self.is_weighing && !self.is_vague {
            return self.weigh(&shares, &at_home);
        }
        Ok(())
    }

    /// All the rice there is.
    fn there(&self) -> Rice {
        self.kitchen + self.kept + self.baskets.values().copied().sum()
    }

    /// Is nobody told to cook from what is too old?
    fn check_age(&self, day: i32, share: &Share) -> Result<(), String> {
        let is_old = |until: Date| until < Home::day(day);
        let is_any = |amounts: &Amounts| !amounts.is_empty();
        let at_home = self.at_home().map(|food| self.keeps_until(&food));
        let kept = self.kept_apart();
        let is_apart = kept.iter().any(|(_, until)| !is_old(*until));
        if is_any(&share.home) && !is_apart && at_home.is_none_or(is_old) {
            return Err("cooks from what is too old at home".to_owned());
        }
        let is_good = |bought_for: Option<Date>| {
            !self.food.is_meat
                || bought_for.is_some_and(|last| Home::day(day) <= last + self.food.waits().days())
        };
        let is_kept = self
            .at_home()
            .is_some_and(|food| food.frozen || food.use_up);
        let bought_for = self.kitchen_for.max(self.kept_for);
        let is_said = self.said > 0 && is_good(self.said_on);
        if is_any(&share.home) && !is_kept && !is_said && !is_good(bought_for) {
            return Err(format!("was bought for {bought_for:?}, at home"));
        }
        let basket_for = self.baskets_for.get(&(day / 7)).copied();
        if share.basket.as_ref().is_some_and(is_any) && !is_good(basket_for) {
            return Err(format!("was bought for {basket_for:?}, in the basket"));
        }
        if share.basket.as_ref().is_some_and(is_any) && is_old(self.basket_keeps_until(day / 7)) {
            return Err("cooks from what is too old in the basket".to_owned());
        }
        Ok(())
    }

    /// Does a dinner have from somewhere just what it needs?
    fn check_dinner(&self, day: i32, share: &Share) -> Result<(), String> {
        let needed = self.needed(day);
        let here = Rice::of(&share.here());
        let (lacks, had) = (of(share.lacks.as_ref()), of(share.had.as_ref()));
        let id = self.home.planned(day).and_then(|day| day.meal_id);
        let said = self.had.values().filter_map(|days| days.get(&day));
        let mut said = said.filter(|claim| Some(claim.meal) == id).peekable();
        if said.peek().is_none() && had.is_any() {
            return Err("nobody said they have it".to_owned());
        }
        let again = self.again(day).map_or(0, |again| self.eaters(again));
        let again = self.needed_for(day, again).and_rounding();
        // They said it of that evening only.
        let since = |claim: &Claim| {
            if claim.is_for_both {
                Rice::default()
            } else {
                again
            }
        };
        if said.any(|claim| lacks.exceeds(claim.there + since(claim))) {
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
    fn weigh(
        &self,
        shares: &BTreeMap<i32, Share>,
        from_kitchen: &BTreeMap<i32, Rice>,
    ) -> Result<(), String> {
        let store = &self.home.store;
        note_eaten(store, Home::day(self.home.today)).expect("noted");
        let today = Home::day(self.home.today);
        let food = self.at_home();
        let left = food.filter(|food| self.keeps_until(food) >= today);
        let keeps_until = left.as_ref().map(|food| self.keeps_until(food));
        let left = left.and_then(|food| food.bought_for);
        let kitchen = of(left.as_ref().map(|left| &left.supply.amounts));
        let ticks = store.ticks().expect("ticks").into_iter();
        let kept = self.written_apart();
        let written = kitchen + kept + ticks.map(|tick| Rice::of(&tick.amounts)).sum();
        let there = self.there();
        if written != there {
            return Err(format!("{written:?} written down, {there:?} there"));
        }
        let dinners = left.map_or(0, |left| left.supply.dinners);
        if dinners != self.said {
            return Err(format!("for {dinners} dinners, not {}", self.said));
        }
        for (idle, kept, keeps_until) in self.left_apart(shares.keys().copied()) {
            for (day, share) in shares {
                if Home::day(*day) <= keeps_until && idle.helps(of(share.lacks.as_ref())) {
                    return Err(format!(
                        "day {day}: {share:?}, {idle:?} of {kept:?} for nobody"
                    ));
                }
            }
        }
        let idle = kitchen - from_kitchen.values().copied().sum();
        let mut there_that_day = kitchen;
        for (day, share) in shares {
            let lacks = of(share.lacks.as_ref());
            let keeps = keeps_until.is_some_and(|until| Home::day(*day) <= until);
            let is_spoon_there =
                there_that_day.has_a_spoon() && share.lacks.as_ref().is_some_and(has_spoon);
            if keeps && (idle.helps(lacks) || is_spoon_there) {
                return Err(format!(
                    "day {day}: {share:?}, {idle:?} idle at home, {there_that_day:?} there"
                ));
            }
            there_that_day -= from_kitchen.get(day).copied().unwrap_or_default();
        }
        self.weigh_leftovers(shares)
    }

    /// Is somebody asked about what all the dinners leave, and about nothing else?
    fn weigh_leftovers(&self, shares: &BTreeMap<i32, Share>) -> Result<(), String> {
        let store = &self.home.store;
        let offset = |day: Date| Home::day(0).until(day).expect("a span").get_days();
        let mut most = Rice::default();
        let stock = Stock::of(store).expect("a stock");
        let is_frozen = self.at_home().is_some_and(|food| food.frozen);
        for (idle, kept, _) in self.left_apart(shares.keys().copied()) {
            if !is_frozen && offset(kept.until) >= self.home.today - 1 {
                most = most.or_more(idle);
            }
        }
        for food in self.at_home().into_iter().filter(|food| !food.frozen) {
            let Some(left) = food.bought_for else {
                continue;
            };
            let last = offset(left.until);
            if last >= self.home.today - 1 {
                let eaten = shares
                    .iter()
                    .map(|(day, share)| Rice::of(&share.home) - self.taken_apart(*day));
                most = most.or_more(Rice::of(&left.supply.amounts) - eaten.sum());
            }
        }
        for tick in store.ticks().expect("ticks") {
            let last = tick.last_dinner.map(offset).expect("known");
            if last >= self.home.today - 1 {
                let monday = offset(tick.week);
                let days = shares.range(monday..monday + 7);
                let baskets = days.map(|(_, share)| of(share.basket.as_ref()));
                most = most.or_more(Rice::of(&tick.amounts) - baskets.sum());
            }
        }
        let is_asked = !stock.left_over(Home::day(self.home.today)).is_empty();
        let is_worth_it = most.grams >= 100 || most.pieces >= 1;
        match (is_asked, is_worth_it) {
            (false, true) => Err(format!("{most:?} left and nobody is asked")),
            // Not even when a spoon of it is left.
            (true, false) if most.grams <= 0 && most.pieces <= 0 => {
                Err("asked about rice though none is left".to_owned())
            }
            _ => Ok(()),
        }
    }

    fn cook(&mut self) -> Result<(), String> {
        let today = self.home.today;
        let lacks = |family: &Self| {
            let shares = family.shares();
            of(shares.get(&today).and_then(|share| share.lacks.as_ref()))
        };
        if !self.is_cooking(today) {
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
        let shares = self.shares();
        let share = &shares[&today];
        let taken = self.taken_at_home(&shares)?;
        self.kitchen -= taken.kitchen.get(&today).copied().unwrap_or_default();
        self.said -= taken.said.get(&today).copied().unwrap_or_default();
        self.kept -= self.taken_apart(today);
        *self.baskets.entry(week).or_default() -= of(share.basket.as_ref());
        let there = self.there();
        if Rice::default().exceeds(there) {
            return Err(format!("cooked from what is not there: {there:?}"));
        }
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
            let is_said = self.said > 0 || self.kept.is_any();
            self.cook()
                .map_err(|error| format!("day {day}, dinner: {error}"))?;
            self.home.today += 1;
            if is_said {
                // Later it could as well be the other way round: what was from the basket
                // from what they only said is there.
                self.note_eaten();
            }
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
            // Another piece next to a frozen one makes that one count as fresh.
            let is_frozen = self.at_home().is_some_and(|food| food.frozen);
            for week in weeks.clone() {
                if self.line(week).is_some() {
                    self.home.buy(week, self.food.name);
                }
            }
            let ticked = asked(self);
            for week in weeks.clone() {
                self.home.put_away(week);
            }
            let put_away = asked(self);
            let is_amount_asked = |asked: &[Option<String>]| asked.iter().any(Option::is_some);
            // The meat that is bad first is eaten first, also by a dinner it was not
            // bought for. Then the one that needs just some of it may ask once more.
            let is_asked = match self.food.is_meat {
                true => is_amount_asked(&ticked),
                false => !ticked.is_empty(),
            };
            let is_wrong = is_asked || (is_amount_asked(&put_away) && !is_frozen);
            if is_wrong {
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

const fn is_untidy(seed: u64) -> bool {
    seed % 5 < 2
}

fn offset_of(date: Date) -> i32 {
    Home::day(0).until(date).expect("a span").get_days()
}

fn has_spoon(amounts: &Amounts) -> bool {
    amounts.keys().any(|unit| !is_sold(unit))
}

fn of(amounts: Option<&Amounts>) -> Rice {
    amounts.map_or(Rice::default(), Rice::of)
}

fn live(seeds: impl Iterator<Item = u64>, has_dead_spots: bool, foods: &'static [Food; 3]) {
    let failed: Vec<String> = seeds
        .filter_map(|seed| {
            let food = &foods[usize::try_from(seed % 3).expect("an index")];
            let lived = Family::new(seed, has_dead_spots, food).live();
            lived.err().map(|error| format!("seed {seed}, {error}"))
        })
        .collect();
    let first = &failed[..failed.len().min(10)];
    assert!(failed.is_empty(), "{} failed: {first:#?}", failed.len());
}

#[test]
fn no_dinner_lacks_rice_that_no_list_asks_for() {
    live(1..=60, false, &RICE);
}

#[test]
fn nobody_counts_on_meat_that_is_too_old() {
    live(1..=60, false, &MEAT);
    live(1..=60, true, &MEAT);
}

#[test]
fn meat_that_went_bad_while_it_counted_as_gone_does_not_come_back() {
    live([44638].into_iter(), false, &MEAT);
}

#[test]
fn old_meat_in_a_basket_is_no_part_of_what_is_bought_later() {
    live((61..=400).filter(|seed| is_untidy(*seed)), false, &MEAT);
}

#[test]
fn nobody_counts_on_rice_that_only_one_phone_bought() {
    live(1..=60, true, &RICE);
}

#[test]
#[ignore = "takes minutes; to be run with --release after a change of these rules"]
fn no_dinner_of_many_families_lacks_rice() {
    std::thread::scope(|scope| {
        for part in 0..10 {
            let food = if part < 6 { &RICE } else { &MEAT };
            let seeds = part * 5000 + 1..=(part + 1) * 5000;
            scope.spawn(move || live(seeds, part % 2 == 1, food));
        }
    });
}
