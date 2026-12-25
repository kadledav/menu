//! What really happened in a kitchen, for simulations to compare the app with: who bought
//! what on which day, when the server heard of it and what was cooked. It follows from
//! these facts alone, whatever the app says:
//! - Nobody eats what was bought after the dinner.
//! - What was never bought was not eaten either: whoever had it from there had it from what
//!   else was there that day, or went without.
//! - Of what one phone bought and did not tell yet the server knows nothing. When somebody
//!   takes a purchase back meanwhile, the dinners that had it went without as far as anybody
//!   can say then, and what is told later was not theirs.

use std::collections::BTreeMap;
use std::iter::Sum;
use std::ops::{Add, AddAssign, Sub, SubAssign};

use crate::amounts::Amounts;

/// xorshift
pub struct Random(pub u64);

impl Random {
    pub fn below(&mut self, limit: i32) -> i32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        i32::try_from((self.0 >> 11) % u64::from(limit.unsigned_abs())).expect("small")
    }
}

/// So much rice.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Rice {
    pub grams: i64,
    pub pieces: i64,
}

impl Rice {
    pub fn of(amounts: &Amounts) -> Self {
        let count = |unit: &str| {
            #[expect(clippy::cast_possible_truncation, reason = "small whole numbers")]
            amounts.get(unit).map_or(0, |amount| amount.round() as i64)
        };
        Self {
            grams: count("g"),
            pieces: count("ks"),
        }
    }

    pub fn is_any(self) -> bool {
        self != Self::default()
    }

    /// Is there more than that of anything?
    pub fn exceeds(self, other: Self) -> bool {
        self.grams > other.grams || self.pieces > other.pieces
    }

    /// The recipe of a large dinner is rounded a little.
    pub fn is_about(self, other: Self) -> bool {
        (self.grams - other.grams).abs() * 25 <= other.grams
            && (self.pieces - other.pieces).abs() * 25 <= other.pieces
    }

    /// The most that the app makes of it by rounding.
    pub fn and_rounding(self) -> Self {
        Self {
            grams: self.grams + self.grams / 25,
            pieces: self.pieces + self.pieces / 25,
        }
    }

    /// What is less than nothing of it.
    pub fn debt(self) -> Self {
        Self {
            grams: self.grams.min(0),
            pieces: self.pieces.min(0),
        }
    }

    /// The more of each unit.
    pub fn or_more(self, other: Self) -> Self {
        Self {
            grams: self.grams.max(other.grams),
            pieces: self.pieces.max(other.pieces),
        }
    }

    /// The less of each unit.
    pub fn or_less(self, other: Self) -> Self {
        Self {
            grams: self.grams.min(other.grams),
            pieces: self.pieces.min(other.pieces),
        }
    }

    /// Is it more than rounding leaves?
    pub fn has_a_spoon(self) -> bool {
        self.grams >= 10 || self.pieces >= 1
    }

    /// Is there any of the very thing the other one lacks?
    pub fn helps(self, lacks: Self) -> bool {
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

/// What came home from one shopping.
struct Lot {
    id: u32,
    day: i32,
    rice: Rice,
    /// A packet for dinners that need just some of it, and not known how much that is.
    has_some: bool,
    /// When the server heard of it, by `Facts::now`.
    told: u32,
    /// The week whose basket it lies in until somebody puts it away.
    week: i32,
    put_away: Option<i32>,
}

impl Lot {
    /// Whether somebody who cooks that day looks there first, second or last. They go where
    /// the page sends them, and to the baskets of other weeks only when nothing else is there.
    fn turn(&self, day: i32, first: Place) -> u8 {
        let place = match self.put_away {
            Some(put_away) if put_away <= day => Place::Kitchen,
            _ if self.week == day.div_euclid(7) => Place::Basket,
            _ => return 2,
        };
        u8::from(place != first)
    }
}

/// Where the food for a dinner is, by the page.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Place {
    Kitchen,
    Basket,
}

#[derive(Debug, Clone, Copy)]
struct Dinner {
    rice: Rice,
    /// The purchase it was cooked from, when the server did not know that one.
    from: Option<u32>,
    place: Place,
    /// It was short of something at this time, so what is told later was not its.
    settled: u32,
}

/// Somebody threw food away.
struct Thrown {
    morning: i32,
    what: Waste,
}

enum Waste {
    /// So much of these purchases was too old. What a dinner had that was not cooked, as it
    /// turns out later, lay elsewhere and stays.
    Old(Vec<(u32, Rice)>),
    /// Nothing is left in the kitchen, somebody says: also nothing of what turns out later not
    /// to have been cooked.
    All(Kept),
}

struct Kept {
    /// What the server knew by then: nobody means anything else.
    told: u32,
    /// How much of each purchase was in a basket.
    baskets: Vec<(u32, Rice)>,
}

#[derive(Default)]
pub struct Facts {
    lots: Vec<Lot>,
    dinners: BTreeMap<i32, Dinner>,
    /// Dinners that somebody says were not cooked, for when they take that back.
    called_off: BTreeMap<i32, Dinner>,
    thrown: Vec<Thrown>,
    /// Counts what the server hears.
    now: u32,
    /// How many lots there were.
    count: u32,
}

/// Nobody told the server.
const NEVER: u32 = u32::MAX;

/// How it went, day by day.
struct Course {
    left: BTreeMap<u32, Rice>,
    /// What each dinner lacked.
    short: BTreeMap<i32, Rice>,
}

impl Facts {
    /// Somebody brings it home. The server does not know yet.
    pub fn buy(&mut self, day: i32, week: i32, rice: Rice) -> u32 {
        self.count += 1;
        self.lots.push(Lot {
            id: self.count,
            day,
            rice,
            has_some: false,
            told: NEVER,
            week,
            put_away: None,
        });
        self.count
    }

    /// They bought just some of it, too.
    pub fn with_some(&mut self, lot: u32) {
        let mut lots = self.lots.iter_mut();
        if let Some(lot) = lots.find(|it| it.id == lot) {
            lot.has_some = true;
        }
    }

    /// Is there a packet of which nobody knows how much it is? Who needs just some of the food
    /// uses none of it up.
    pub fn has_some(&self) -> bool {
        self.lots.iter().any(|lot| lot.has_some)
    }

    /// The packets in the kitchen are gone, as far as the server knows of them.
    fn throw_some_away(&mut self) {
        let lots = self.lots.iter_mut();
        for lot in lots.filter(|lot| lot.told != NEVER && lot.put_away.is_some()) {
            lot.has_some = false;
        }
    }

    /// The basket of a week goes to the kitchen, as far as the server knows of it.
    pub fn put_away(&mut self, day: i32, week: i32) {
        let lots = self.lots.iter_mut();
        for lot in lots.filter(|lot| lot.week == week && lot.told != NEVER) {
            lot.put_away.get_or_insert(day);
        }
    }

    pub fn tell(&mut self, lot: u32) {
        self.now += 1;
        let mut lots = self.lots.iter_mut();
        if let Some(lot) = lots.find(|it| it.id == lot) {
            lot.told = self.now;
        }
    }

    /// Nobody bought that after all. Returns what the dinners went without for that.
    pub fn never_bought(&mut self, lot: u32) -> Rice {
        self.now += 1;
        let before = self.course(|lot| lot.told != NEVER).short;
        self.lots.retain(|it| it.id != lot);
        let mut all = Rice::default();
        for (day, short) in self.course(|lot| lot.told != NEVER).short {
            let more = short - before.get(&day).copied().unwrap_or_default();
            if more.exceeds(Rice::default()) {
                all += more;
                let dinner = self.dinners.get_mut(&day).expect("cooked");
                dinner.settled = dinner.settled.min(self.now);
            }
        }
        all
    }

    pub fn cook(&mut self, day: i32, rice: Rice, place: Place, from: Option<u32>) {
        let dinner = Dinner {
            rice,
            from,
            place,
            settled: NEVER,
        };
        self.dinners.insert(day, dinner);
    }

    /// Whoever cooks this dinner knows that a later one needs just some of it, so they leave a
    /// bit of what they use.
    pub fn cook_and_leave_some(&mut self, day: i32, rice: Rice, place: Place, from: Option<u32>) {
        let before = self.course(|_| true).left;
        self.cook(day, rice, place, from);
        let after = self.course(|_| true).left;
        for lot in &mut self.lots {
            lot.has_some |= after[&lot.id] != before[&lot.id];
        }
    }

    /// How much was cooked from a purchase before the server heard of it.
    pub fn cooked_untold(&self, lot: u32) -> Rice {
        let dinners = self.dinners.values();
        let of_it = dinners.filter(|dinner| dinner.from == Some(lot));
        of_it.map(|dinner| dinner.rice).sum()
    }

    pub fn is_cooked(&self, day: i32) -> bool {
        self.dinners.contains_key(&day)
    }

    pub fn not_cooked(&mut self, day: i32) {
        self.called_off.extend(self.dinners.remove_entry(&day));
    }

    pub fn cooked_after_all(&mut self, day: i32) {
        self.dinners.extend(self.called_off.remove_entry(&day));
    }

    /// Somebody says that nothing is left in the kitchen. The baskets stay.
    pub fn throw_all_away(&mut self, morning: i32) {
        let what = Waste::All(Kept {
            told: self.now,
            baskets: self.left_of(|lot| lot.put_away.is_none()),
        });
        self.thrown.push(Thrown { morning, what });
        self.throw_some_away();
    }

    /// What lies in the kitchen is too old.
    pub fn throw_old_away(&mut self, morning: i32) {
        let what = Waste::Old(self.left_of(|lot| lot.put_away.is_some()));
        self.thrown.push(Thrown { morning, what });
        self.throw_some_away();
    }

    /// What is left now of the purchases that the server knows and that lie there.
    fn left_of(&self, is_there: impl Fn(&Lot) -> bool) -> Vec<(u32, Rice)> {
        let left = self.course(|_| true).left;
        let lots = self.lots.iter();
        let lots = lots.filter(|lot| lot.told != NEVER && is_there(lot));
        lots.map(|lot| (lot.id, left[&lot.id])).collect()
    }

    /// All that there is now.
    pub fn there(&self) -> Rice {
        self.course(|_| true).left.into_values().sum()
    }

    fn course(&self, is_counted: impl Fn(&Lot) -> bool) -> Course {
        let mut lots: Vec<(&Lot, Rice)> = self
            .lots
            .iter()
            .filter(|lot| is_counted(lot))
            .map(|lot| (lot, lot.rice))
            .collect();
        // They cook from what the lists know first.
        lots.sort_by_key(|(lot, _)| (lot.told, lot.day));
        let mut short = BTreeMap::new();
        let mut thrown = self.thrown.iter().peekable();
        for (day, dinner) in &self.dinners {
            while let Some(thrown) = thrown.next_if(|thrown| thrown.morning <= *day) {
                self.throw(&mut lots, thrown);
            }
            let is_there = |lot: &Lot| lot.day <= *day && lot.told <= dinner.settled;
            let is_from = |lot: &Lot| is_there(lot) && dinner.from == Some(lot.id);
            let rest = take(&mut lots, is_from, dinner.rice);
            let rest = (0..=2).fold(rest, |rest, turn| {
                take(
                    &mut lots,
                    |lot| is_there(lot) && lot.turn(*day, dinner.place) == turn,
                    rest,
                )
            });
            short.insert(*day, rest);
        }
        thrown.for_each(|thrown| self.throw(&mut lots, thrown));
        let left = lots.iter().map(|(lot, left)| (lot.id, *left)).collect();
        Course { left, short }
    }

    fn throw(&self, lots: &mut [(&Lot, Rice)], thrown: &Thrown) {
        let kept = match &thrown.what {
            Waste::All(kept) => kept,
            Waste::Old(old) => {
                for (id, rice) in old {
                    take(lots, |lot| lot.id == *id, *rice);
                }
                return;
            }
        };
        let is_bought = |id: u32| self.lots.iter().any(|lot| lot.id == id);
        let kept_there = kept.baskets.iter().filter(|(id, _)| is_bought(*id));
        let kept_there: Rice = kept_there.map(|(_, rice)| *rice).sum();
        let is_known = |lot: &Lot| lot.told <= kept.told;
        let known = lots.iter().filter(|(lot, _)| is_known(lot));
        let there: Rice = known.map(|(_, left)| *left).sum();
        let gone = (there - kept_there).or_more(Rice::default());
        // What is in the kitchen before what was in a basket then.
        let is_basket = |lot: &Lot| kept.baskets.iter().any(|(id, _)| *id == lot.id);
        let rest = take(lots, |lot| is_known(lot) && !is_basket(lot), gone);
        take(lots, is_known, rest);
    }
}

/// Takes so much of what is there and returns what is missing.
fn take(lots: &mut [(&Lot, Rice)], is_there: impl Fn(&Lot) -> bool, mut rice: Rice) -> Rice {
    for (_, left) in lots.iter_mut().filter(|(lot, _)| is_there(lot)) {
        let part = rice.or_less(*left);
        *left -= part;
        rice -= part;
    }
    rice
}
