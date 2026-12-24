//! Counting with amounts in several units, which cannot be compared with each
//! other: "500 g" and "2 pieces" of one food.

use std::collections::BTreeMap;

/// Amount by the short name of its unit.
pub type Amounts = BTreeMap<String, f64>;

/// Sums made in a different order may differ in the last digits.
const ROUNDING: f64 = 1e-6;

/// Is there enough of everything?
pub fn covers(have: &Amounts, need: &Amounts) -> bool {
    need.iter().all(|(unit, amount)| {
        have.get(unit)
            .is_some_and(|have| *amount <= have * (1.0 + ROUNDING))
    })
}

/// What is missing when there is `part` of it already. Units it has all of are
/// left out.
pub fn less(whole: &Amounts, part: &Amounts) -> Amounts {
    whole
        .iter()
        .map(|(unit, amount)| (unit, amount - part.get(unit).copied().unwrap_or_default()))
        .filter(|(unit, left)| *left > whole[*unit] * ROUNDING)
        .map(|(unit, left)| (unit.clone(), left))
        .collect()
}

/// The part of one that the other has, too.
pub fn common(one: &Amounts, other: &Amounts) -> Amounts {
    less(one, &less(one, other))
}

pub fn add(sum: &mut Amounts, more: &Amounts) {
    for (unit, amount) in more {
        *sum.entry(unit.clone()).or_default() += amount;
    }
}

/// Makes `have` as much as `other` where that is more: the same thing counted
/// twice.
pub fn at_least(have: &mut Amounts, other: &Amounts) {
    for (unit, amount) in other {
        let known = have.entry(unit.clone()).or_default();
        *known = known.max(*amount);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn amounts(parts: &[(&str, f64)]) -> Amounts {
        parts.iter().map(|(u, a)| ((*u).to_owned(), *a)).collect()
    }

    #[test]
    fn enough_means_every_unit_and_forgives_rounding() {
        let bought = amounts(&[("g", 0.1 + 0.2), ("ks", 2.0)]);
        assert!(covers(&bought, &amounts(&[("g", 0.3)])));
        assert!(covers(&bought, &amounts(&[])));
        assert!(covers(
            &amounts(&[("g", 0.3)]),
            &amounts(&[("g", 0.1 + 0.2)])
        ));
        assert!(!covers(&bought, &amounts(&[("g", 0.3), ("ks", 3.0)])));
        assert!(!covers(&bought, &amounts(&[("ml", 1.0)])));
        assert!(!covers(&amounts(&[]), &amounts(&[("g", 1.0)])));
    }

    #[test]
    fn the_rest_has_only_what_is_missing() {
        let whole = amounts(&[("g", 0.3), ("ks", 3.0), ("ml", 5.0)]);
        let part = amounts(&[("g", 0.1 + 0.2), ("ks", 2.0), ("hrnek", 1.0)]);
        assert_eq!(less(&whole, &part), amounts(&[("ks", 1.0), ("ml", 5.0)]));
        let mut sum = less(&whole, &part);
        add(&mut sum, &part);
        assert!(covers(&sum, &whole));
    }
}
