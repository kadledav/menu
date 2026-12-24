//! How much of one food there is, and what a dinner takes of it.
//!
//! What was bought is known by its amounts, so a dinner that needs more than was
//! bought for it lacks the difference. Of food that somebody only says is there
//! nobody knows how much it is: that does for a number of dinners, whatever they
//! need. So does the rest of a food once somebody cooked from it by a unit that
//! cannot be compared with what was bought.

use crate::amounts::{Amounts, add, less};
use crate::ingredient::{Quantity, Unit};

/// In place of a unit: dinners that need just some of a food, "sůl" or a spoon of
/// oil. One packet does for each of them, however much they take.
pub const SOME: &str = "";

#[derive(Debug, Clone, Default, PartialEq)]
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
    /// These amounts, none when there is nothing for it.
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

    pub fn add(&mut self, more: &Self) {
        self.dinners = self.dinners.saturating_add(more.dinners);
        self.measured = self.measured.saturating_add(more.measured);
        add(&mut self.amounts, &more.amounts);
    }

    /// Gives a dinner what it asks for, or as much of it as there is. `is_first`
    /// is false when the same dinner has taken some already.
    pub fn take(&mut self, asked: &Amounts, is_first: bool) -> Taken {
        if self.dinners > 0 {
            self.dinners -= 1;
            return Taken::Whatever;
        }
        if !asked.keys().all(|unit| self.amounts.contains_key(unit)) {
            if self.measured == 0 || self.is_used_up() {
                return Taken::Amounts(Amounts::new());
            }
            // Nobody knows how much of it that was, only that it was a dinner.
            *self = Self::for_dinners(self.measured - 1);
            return Taken::Whatever;
        }
        let missing = less(asked, &self.amounts);
        let mut taken = less(asked, &missing);
        // Nobody has to hear of what rounding left over, when it is not enough.
        let is_left_over = self.measured == 0;
        taken.retain(|unit, amount| {
            !(is_left_over && missing.contains_key(unit) && is_scrap(unit, *amount))
        });
        for (unit, amount) in &taken {
            if let Some(left) = self.amounts.get_mut(unit) {
                *left = (*left - amount).max(0.0);
            }
        }
        if is_first && !taken.is_empty() {
            self.measured = self.measured.saturating_sub(1);
        }
        Taken::Amounts(taken)
    }
}

/// Is it so little that nobody would cook another dinner from it?
fn is_scrap(unit: &str, amount: f64) -> bool {
    match Unit::from_code(unit) {
        Some(unit) => Quantity { amount, unit }.is_scrap(),
        None => amount < 1.0,
    }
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

    #[test]
    fn a_dinner_gets_no_more_than_was_bought() {
        let mut rice = bought(&[("g", 300.0)], 1);
        let mut take = |asked: f64| rice.take(&amounts(&[("g", asked)]), true);
        assert_eq!(take(200.0), Taken::Amounts(amounts(&[("g", 200.0)])));
        assert_eq!(take(200.0), Taken::Amounts(amounts(&[("g", 100.0)])));
        assert_eq!(take(200.0), Taken::Amounts(amounts(&[])));
        assert!(rice.is_used_up());
    }

    #[test]
    fn what_rounding_left_over_is_no_dinner() {
        let mut flour = bought(&[("g", 190.0), ("ks", 2.0)], 1);
        flour.take(&amounts(&[("g", 187.5), ("ks", 1.5)]), true);
        assert!(flour.is_used_up());
        let asked = amounts(&[("g", 200.0)]);
        assert_eq!(flour.take(&asked, true), Taken::Amounts(amounts(&[])));
        // But half an onion does where half of one is needed.
        let half = amounts(&[("ks", 0.5)]);
        assert_eq!(flour.take(&half, true), Taken::Amounts(half.clone()));
    }

    #[test]
    fn a_little_that_was_bought_is_not_a_scrap() {
        let mut yeast = bought(&[("g", 4.0)], 1);
        assert!(!yeast.is_used_up());
        let there = amounts(&[("g", 4.0)]);
        let asked = amounts(&[("g", 8.0)]);
        assert_eq!(yeast.take(&asked, true), Taken::Amounts(there));
    }

    #[test]
    fn food_nobody_measured_does_for_a_dinner_of_any_size() {
        let mut rice = Supply::for_dinners(1);
        rice.add(&bought(&[("g", 300.0)], 1));
        let much = amounts(&[("g", 900.0)]);
        assert_eq!(rice.take(&much, true), Taken::Whatever);
        let left = amounts(&[("g", 300.0)]);
        assert_eq!(rice.take(&much, true), Taken::Amounts(left));
    }

    #[test]
    fn what_cannot_be_compared_is_counted_by_dinners() {
        for other in [&[("hrnek", 2.0)][..], &[(SOME, 1.0)]] {
            let mut rice = bought(&[("g", 500.0)], 2);
            assert_eq!(rice.take(&amounts(other), true), Taken::Whatever);
            let asked = amounts(&[("g", 300.0)]);
            assert_eq!(rice.take(&asked, true), Taken::Whatever, "{other:?}");
            let nothing = Taken::Amounts(amounts(&[]));
            assert_eq!(rice.take(&asked, true), nothing, "{other:?}");
        }
        // The cake and the spoon for the pan were bought for together.
        let mut butter = bought(&[("g", 200.0), (SOME, 1.0)], 2);
        let spoon = amounts(&[(SOME, 1.0)]);
        assert_eq!(butter.take(&spoon, true), Taken::Amounts(spoon));
        let cake = amounts(&[("g", 300.0)]);
        let there = Taken::Amounts(amounts(&[("g", 200.0)]));
        assert_eq!(butter.take(&cake, true), there);
    }
}
