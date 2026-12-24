//! How much of one food there is, and what a dinner takes of it.
//!
//! What was bought is known by its amounts, so a dinner that needs more than was
//! bought for it lacks the difference. Of food that somebody only says is there
//! nobody knows how much it is: that does for a number of dinners, whatever they
//! need.
//!
//! Units that cannot be compared: a dinner that needs a food by nothing it was bought
//! by gets the share of one dinner, and that is what is gone then. When a part of the
//! need can be compared, the rest is lacking like any other: "1 cibule" on top of the
//! "100 g" that are there. Only a spoon comes along with any amount.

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

    pub fn add(&mut self, more: &Self) {
        self.dinners = self.dinners.saturating_add(more.dinners);
        self.measured = self.measured.saturating_add(more.measured);
        add(&mut self.amounts, &more.amounts);
    }

    /// Gives a dinner what it asks for, or as much of it as there is. That is a part
    /// of its `whole` need when it has the rest from elsewhere. `is_first` is false
    /// when the same dinner has taken some already.
    pub fn take(&mut self, asked: &Amounts, whole: &Amounts, is_first: bool) -> Taken {
        if self.dinners > 0 {
            self.dinners -= 1;
            return Taken::Whatever;
        }
        if asked == whole && !self.has_unit_of(whole) {
            return Taken::Amounts(self.take_one_share(asked, is_first));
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
        if let Some(some) = asked.get(SOME)
            && (!taken.is_empty() || !self.is_used_up())
        {
            // Who has some of it by an amount has a spoon of it, too, and as much of it
            // as before.
            taken.insert(SOME.to_owned(), *some);
        }
        Taken::Amounts(taken)
    }

    /// Can any of that be compared with what was bought? A spoon needs no comparing.
    fn has_unit_of(&self, asked: &Amounts) -> bool {
        let mut sold = asked.keys().filter(|unit| *unit != SOME).peekable();
        sold.peek().is_none() || sold.any(|unit| self.amounts.contains_key(unit))
    }

    /// Gives a dinner all it asks for by units that cannot be compared with any of the
    /// amounts. Nobody knows how much of them that is, only that it is one dinner.
    fn take_one_share(&mut self, asked: &Amounts, is_first: bool) -> Amounts {
        if self.is_used_up() || (is_first && self.measured == 0) {
            return Amounts::new();
        }
        if is_first {
            let left = f64::from(self.measured - 1) / f64::from(self.measured);
            self.amounts.values_mut().for_each(|amount| *amount *= left);
            self.measured -= 1;
        }
        asked.clone()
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
    fn what_rounding_left_over_is_no_dinner() {
        let mut flour = bought(&[("g", 190.0), ("ks", 2.0)], 1);
        flour.take(
            &amounts(&[("g", 187.5), ("ks", 1.5)]),
            &amounts(&[("g", 187.5), ("ks", 1.5)]),
            true,
        );
        assert!(flour.is_used_up());
        let asked = amounts(&[("g", 200.0)]);
        assert_eq!(take(&mut flour, &asked), Taken::Amounts(amounts(&[])));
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
        let mut rice = Supply::for_dinners(1);
        rice.add(&bought(&[("g", 300.0)], 1));
        let much = amounts(&[("g", 900.0)]);
        assert_eq!(take(&mut rice, &much), Taken::Whatever);
        let left = amounts(&[("g", 300.0)]);
        assert_eq!(take(&mut rice, &much), Taken::Amounts(left));
    }

    #[test]
    fn what_cannot_be_compared_is_the_share_of_one_dinner() {
        let mut rice = bought(&[("g", 500.0)], 2);
        let cups = amounts(&[("hrnek", 2.0), (SOME, 1.0)]);
        assert_eq!(take(&mut rice, &cups), Taken::Amounts(cups));
        // The other one still has only its own, however much more it needs now.
        let asked = amounts(&[("g", 600.0)]);
        let half = amounts(&[("g", 250.0)]);
        assert_eq!(take(&mut rice, &asked), Taken::Amounts(half));
        let nothing = Taken::Amounts(amounts(&[]));
        assert_eq!(
            rice.take(
                &amounts(&[("hrnek", 1.0)]),
                &amounts(&[("hrnek", 1.0)]),
                true
            ),
            nothing
        );
        assert!(rice.is_used_up());
    }

    #[test]
    fn a_unit_next_to_one_that_is_known_is_lacking() {
        let onions = |there: f64| bought(&[("g", there)], 1);
        let asked = amounts(&[("g", 600.0), ("ks", 1.0), (SOME, 1.0)]);
        let there = Taken::Amounts(amounts(&[("g", 100.0), (SOME, 1.0)]));
        assert_eq!(take(&mut onions(100.0), &asked), there);
        let there = Taken::Amounts(amounts(&[("g", 600.0), (SOME, 1.0)]));
        assert_eq!(take(&mut onions(900.0), &asked), there);
        // Also when the grams are in the basket.
        let nothing = Taken::Amounts(amounts(&[]));
        let piece = amounts(&[("ks", 1.0)]);
        assert_eq!(onions(100.0).take(&piece, &asked, true), nothing);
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
