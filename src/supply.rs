//! How much of one food there is, and what a dinner takes of it.
//!
//! What was bought is known by its amounts, so a dinner that needs more than was
//! bought for it lacks the difference. Of food that somebody only says is there
//! nobody knows how much it is: that does for a number of dinners, whatever they
//! need.
//!
//! Units that cannot be compared do not stand for each other: nobody knows how many
//! grams "3 mrkve" are, so next to "500 g" they are lacking, in the basket and at home
//! alike.
//!
//! A spoon, or a food without an amount, takes nothing that is worth counting. It is
//! there as long as more is there than rounding leaves, whoever that is for.

use serde::{Deserialize, Serialize};

use crate::amounts::{Amounts, add, less};
use crate::ingredient::{Quantity, Unit};
use crate::need::is_sold;

/// In place of a unit: dinners that need just some of a food, "sůl" or a spoon of
/// oil. One packet does for each of them, however much they take.
pub const SOME: &str = "";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Supply {
    /// For how many dinners it does, whatever they need.
    pub dinners: u32,
    /// What else there is of it. A unit that ran out stays here with a zero, so
    /// that a dinner which needs more of it lacks it.
    pub amounts: Amounts,
    /// For how many dinners those amounts were bought.
    pub measured: u32,
}

/// What a dinner got.
#[derive(Debug, PartialEq)]
pub enum Taken {
    /// All it needs of the food, however much that is.
    Whatever,
    /// This part of what it asked for, nothing when there is nothing for it.
    Amounts(Amounts),
}

impl Supply {
    /// For so many dinners, whatever they need.
    pub fn for_dinners(dinners: u32) -> Self {
        Self {
            dinners,
            ..Self::default()
        }
    }

    /// Is there nothing left that would do for a dinner? When all it was bought for
    /// have eaten, a bit that is left over because half an onion cannot be bought
    /// does not count.
    pub fn is_used_up(&self) -> bool {
        let is_gone = |(unit, left): (&String, &f64)| {
            *left <= 0.0 || (self.measured == 0 && is_scrap(unit, *left))
        };
        self.dinners == 0 && self.amounts.iter().all(is_gone)
    }

    /// Is there nothing left that is worth asking anybody about? When all it was
    /// bought for have eaten, that is less than a portion. A spoon that was to come
    /// along with an amount is nothing without it.
    pub fn is_little(&self) -> bool {
        let is_by_amount = self.amounts.keys().any(|unit| unit != SOME);
        let is_little = |(unit, left): (&String, &f64)| {
            *left <= 0.0
                || (unit == SOME && is_by_amount)
                || (self.measured == 0 && is_less_than_a_portion(unit, *left))
        };
        self.dinners == 0 && self.amounts.iter().all(is_little)
    }

    /// Is there anything of it, at least half an onion?
    pub fn is_any(&self) -> bool {
        self.dinners > 0 || self.amounts.values().any(|left| *left > 0.0)
    }

    /// Did nobody ever buy it by an amount? Somebody only said that it is there.
    pub fn is_said(&self) -> bool {
        self.amounts.is_empty()
    }

    pub fn add(&mut self, more: &Self) {
        self.dinners = self.dinners.saturating_add(more.dinners);
        self.measured = self.measured.saturating_add(more.measured);
        add(&mut self.amounts, &more.amounts);
    }

    /// What is left without `part`.
    pub fn without(&self, part: &Self) -> Self {
        let mut left = Self {
            dinners: self.dinners.saturating_sub(part.dinners),
            amounts: less(&self.amounts, &part.amounts),
            measured: self.measured.saturating_sub(part.measured),
        };
        // By what amounts it was bought is not forgotten.
        add(&mut left.amounts, &self.all_gone().amounts);
        left
    }

    /// The rest of it, which somebody still found: it does for one dinner, whatever that
    /// needs.
    pub fn for_one_more(&self) -> Self {
        Self {
            dinners: 1,
            ..self.all_gone()
        }
    }

    /// Nothing is left. By what amounts it was bought is not forgotten.
    pub fn all_gone(&self) -> Self {
        let units = self.amounts.keys();
        Self {
            amounts: units.map(|unit| (unit.clone(), 0.0)).collect(),
            ..Self::default()
        }
    }

    /// Gives a dinner what it asks for, or as much of it as there is. Asking for more than
    /// one `evening` needs it is cooked for two, which count as two dinners. `is_first` is
    /// false when the same dinner has taken some already.
    pub fn take(&mut self, asked: &Amounts, evening: &Amounts, is_first: bool) -> Taken {
        if self.dinners > 0 {
            let is_any = |amounts: &Amounts| amounts.keys().any(|unit| is_sold(unit));
            // A spoon of butter uses no butter up.
            if !is_any(asked) {
                return Taken::Whatever;
            }
            self.dinners -= 1;
            let mut again = less(asked, evening);
            again.remove(SOME);
            if !is_any(&again) {
                return Taken::Whatever;
            }
            if self.dinners > 0 {
                self.dinners -= 1;
                return Taken::Whatever;
            }
            // It does for one of the evenings only.
            let mut taken = less(asked, &again);
            if let Taken::Amounts(more) = self.take(&again, &again, is_first) {
                add(&mut taken, &more);
            }
            return Taken::Amounts(taken);
        }
        let missing = less(asked, &self.amounts);
        let mut taken = less(asked, &missing);
        let has_a_spoon = has_a_spoon(&self.amounts);
        for (unit, amount) in &taken {
            if let Some(left) = self.amounts.get_mut(unit) {
                *left = (*left - amount).max(0.0);
            }
        }
        if is_first && !taken.is_empty() {
            self.measured = self.measured.saturating_sub(1);
        }
        if let Some(some) = asked.get(SOME)
            && (!taken.is_empty() || has_a_spoon)
        {
            // Who has some of it by an amount has a spoon of it, too, and as much of it
            // as before.
            taken.insert(SOME.to_owned(), *some);
        }
        Taken::Amounts(taken)
    }
}

/// Is there more of it than rounding leaves?
pub fn has_a_spoon(amounts: &Amounts) -> bool {
    let mut sold = amounts.iter().filter(|(unit, _)| is_sold(unit));
    sold.any(|(unit, amount)| !is_scrap(unit, *amount))
}

/// Is it so little that nobody would cook another dinner from it?
fn is_scrap(unit: &str, amount: f64) -> bool {
    match Unit::from_code(unit) {
        Some(unit) => Quantity { amount, unit }.is_scrap(),
        None => amount < 1.0,
    }
}

/// Less than anybody eats of the meat of one dinner, or not even a piece.
fn is_less_than_a_portion(unit: &str, amount: f64) -> bool {
    let portion = match Unit::from_code(unit) {
        Some(Unit::Gram | Unit::Millilitre) => 100.0,
        _ => 1.0,
    };
    amount < portion
}

#[cfg(test)]
mod tests {
    use super::*;

    fn amounts(parts: &[(&str, f64)]) -> Amounts {
        parts.iter().map(|(u, a)| ((*u).to_owned(), *a)).collect()
    }

    fn bought(parts: &[(&str, f64)], measured: u32) -> Supply {
        Supply {
            amounts: amounts(parts),
            measured,
            ..Supply::default()
        }
    }

    /// What a dinner gets that has nothing of the food from elsewhere.
    fn take(supply: &mut Supply, need: &Amounts) -> Taken {
        supply.take(need, need, true)
    }

    #[test]
    fn a_dinner_gets_no_more_than_was_bought() {
        let mut rice = bought(&[("g", 300.0)], 1);
        let mut take = |asked: f64| take(&mut rice, &amounts(&[("g", asked)]));
        assert_eq!(take(200.0), Taken::Amounts(amounts(&[("g", 200.0)])));
        assert_eq!(take(200.0), Taken::Amounts(amounts(&[("g", 100.0)])));
        assert_eq!(take(200.0), Taken::Amounts(amounts(&[])));
        assert!(rice.is_used_up());
    }

    #[test]
    fn less_than_a_portion_is_little_once_all_have_eaten() {
        for (unit, amount, is_little) in [
            ("g", 99.0, true),
            ("g", 100.0, false),
            ("ml", 50.0, true),
            ("ks", 0.5, true),
            ("ks", 1.0, false),
        ] {
            let left = bought(&[(unit, amount)], 0);
            assert_eq!(left.is_little(), is_little, "{amount} {unit}");
        }
        // It was bought for a dinner that is not to come.
        assert!(!bought(&[("g", 50.0)], 1).is_little());
        assert!(!Supply::for_dinners(1).is_little());
        assert!(bought(&[("g", 0.0)], 1).is_little());
        // The spoon of a dinner that is not to come, once the grams are eaten.
        assert!(bought(&[("g", 0.0), (SOME, 1.0)], 1).is_little());
        assert!(!bought(&[("g", 0.0), ("ks", 1.0)], 0).is_little());
        // All of it was bought by no amount: a whole pack is left.
        assert!(!bought(&[(SOME, 1.0)], 1).is_little());
    }

    #[test]
    fn what_rounding_left_over_is_no_dinner() {
        let mut flour = bought(&[("g", 190.0), ("ks", 2.0)], 1);
        take(&mut flour, &amounts(&[("g", 187.5), ("ks", 1.5)]));
        assert!(flour.is_used_up());
        // It is only less to buy.
        let there = Taken::Amounts(amounts(&[("g", 2.5)]));
        assert_eq!(take(&mut flour, &amounts(&[("g", 200.0)])), there);
        // But half an onion does where half of one is needed.
        let half = amounts(&[("ks", 0.5)]);
        assert_eq!(take(&mut flour, &half), Taken::Amounts(half.clone()));
    }

    #[test]
    fn a_little_that_was_bought_is_not_a_scrap() {
        let mut yeast = bought(&[("g", 4.0)], 1);
        assert!(!yeast.is_used_up());
        let there = amounts(&[("g", 4.0)]);
        let asked = amounts(&[("g", 8.0)]);
        assert_eq!(take(&mut yeast, &asked), Taken::Amounts(there));
    }

    #[test]
    fn food_nobody_measured_does_for_a_dinner_of_any_size() {
        let mut rice = Supply {
            dinners: 1,
            ..bought(&[("g", 300.0)], 1)
        };
        let spoon = amounts(&[(SOME, 1.0)]);
        assert_eq!(take(&mut rice, &spoon), Taken::Whatever);
        let much = amounts(&[("g", 900.0)]);
        assert_eq!(take(&mut rice, &much), Taken::Whatever);
        let left = amounts(&[("g", 300.0)]);
        assert_eq!(take(&mut rice, &much), Taken::Amounts(left));
    }

    #[test]
    fn units_that_cannot_be_compared_do_not_stand_for_each_other() {
        let mut rice = bought(&[("g", 500.0)], 2);
        let cups = amounts(&[("hrnek", 2.0), (SOME, 1.0)]);
        // Only the spoon next to them is there.
        let spoon = Taken::Amounts(amounts(&[(SOME, 1.0)]));
        assert_eq!(take(&mut rice, &cups), spoon);
        // The others still have all of it.
        let all = amounts(&[("g", 500.0)]);
        assert_eq!(take(&mut rice, &all), Taken::Amounts(all.clone()));
    }

    #[test]
    fn a_scrap_is_no_spoon() {
        let spoon = amounts(&[(SOME, 1.0)]);
        for (left, is_there) in [(0.0, false), (7.0, false), (10.0, true), (250.0, true)] {
            for measured in [0, 1] {
                let given = take(&mut bought(&[("g", left)], measured), &spoon);
                let is_given = given != Taken::Amounts(Amounts::new());
                assert_eq!(is_given, is_there, "{left} g for {measured}");
            }
        }
    }

    #[test]
    fn a_unit_next_to_one_that_is_known_is_lacking() {
        let onions = |there: f64| bought(&[("g", there)], 1);
        let asked = amounts(&[("g", 600.0), ("ks", 1.0), (SOME, 1.0)]);
        let there = Taken::Amounts(amounts(&[("g", 100.0), (SOME, 1.0)]));
        assert_eq!(take(&mut onions(100.0), &asked), there);
        let there = Taken::Amounts(amounts(&[("g", 600.0), (SOME, 1.0)]));
        assert_eq!(take(&mut onions(900.0), &asked), there);
        let nothing = Taken::Amounts(amounts(&[]));
        // Of what ran out there is no spoon either.
        assert_eq!(take(&mut onions(0.0), &asked), nothing);
    }

    #[test]
    fn a_spoon_of_it_makes_nobody_forget_how_much_there_is() {
        let spoon = amounts(&[(SOME, 1.0)]);
        for first in [spoon.clone(), amounts(&[("g", 200.0), (SOME, 1.0)])] {
            let mut rice = bought(&[("g", 500.0)], 2);
            assert_eq!(take(&mut rice, &first), Taken::Amounts(first.clone()));
            let left = 500.0 - first.get("g").unwrap_or(&0.0);
            let asked = amounts(&[("g", 900.0)]);
            let left = Taken::Amounts(amounts(&[("g", left)]));
            assert_eq!(take(&mut rice, &asked), left, "{first:?}");
            // Of what ran out there is no spoon.
            let nothing = Taken::Amounts(amounts(&[]));
            assert_eq!(take(&mut rice, &spoon), nothing);
        }
        // However many spoons are taken of it.
        let mut butter = bought(&[("g", 250.0)], 1);
        for _ in 0..5 {
            assert_eq!(take(&mut butter, &spoon), Taken::Amounts(spoon.clone()));
        }
        let friday = amounts(&[("g", 250.0)]);
        assert_eq!(take(&mut butter, &friday), Taken::Amounts(friday));
        // The cake and the spoon for the pan were bought for together.
        let mut butter = bought(&[("g", 200.0), (SOME, 1.0)], 2);
        assert_eq!(take(&mut butter, &spoon), Taken::Amounts(spoon));
        let cake = amounts(&[("g", 300.0)]);
        let there = Taken::Amounts(amounts(&[("g", 200.0)]));
        assert_eq!(take(&mut butter, &cake), there);
    }
}
