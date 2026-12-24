//! Food that was put away next to food somebody only says is there.
//!
//! What was bought is known by its amounts, what they say does for so many dinners of any
//! size, so the two cannot be added up. Kept apart, the purchase goes on doing for the
//! dinners of its week as it did in the basket: putting it away changes nothing of what is
//! still to buy. What those dinners leave is there for any other one.

use jiff::civil::Date;

use crate::amounts::{Amounts, add as add_amounts, less};
use crate::dates::monday_of;
use crate::need::is_sold;
use crate::store::Kept;
use crate::supply::{SOME, Supply, has_a_spoon};

/// What is kept of one purchase while the planned dinners take from it.
#[derive(Debug, Clone)]
pub(super) struct Shelf {
    kept: Kept,
    pub(super) keeps_until: Date,
    /// In order of the dinners.
    uses: Vec<Use>,
}

#[derive(Debug, Clone)]
struct Use {
    date: Date,
    /// What is kept after that dinner.
    left: Kept,
}

impl Shelf {
    pub(super) fn new(kept: Kept, keeps_until: Date) -> Self {
        Self {
            kept,
            keeps_until,
            uses: Vec::new(),
        }
    }

    fn left(&self) -> &Kept {
        self.uses.last().map_or(&self.kept, |last| &last.left)
    }

    /// The same when the dinners from this day on did not take anything yet.
    fn left_on(&self, date: Date) -> &Kept {
        let last = self.uses.iter().rev().find(|used| used.date < date);
        last.map_or(&self.kept, |last| &last.left)
    }

    /// How much no planned dinner takes.
    pub(super) fn amounts_left(&self) -> &Amounts {
        &self.left().amounts
    }

    /// Is there enough for a dinner that needs just some of it?
    pub(super) fn has_some(&self) -> bool {
        let Kept {
            amounts, dinners, ..
        } = self.left();
        has_a_spoon(amounts) || (*dinners > 0 && !amounts.keys().any(|unit| is_sold(unit)))
    }

    pub(super) fn took(&self, date: Date) -> bool {
        self.uses.iter().any(|used| used.date == date)
    }

    /// Gives a dinner this much, all of which is there.
    pub(super) fn take(&mut self, date: Date, asked: &Amounts) {
        let mut left = self.left().clone();
        if !self.took(date) {
            left.dinners = left.dinners.saturating_sub(1);
        }
        for (unit, amount) in asked {
            if let Some(left) = left.amounts.get_mut(unit) {
                *left = (*left - amount).max(0.0);
            }
        }
        self.uses.retain(|used| used.date != date);
        self.uses.push(Use { date, left });
    }

    /// The week and the day it was bought for and what the dinner of this day takes.
    #[cfg(test)]
    pub(super) fn taken_by(&self, date: Date) -> ((Date, Date), Amounts) {
        let after = self.uses.iter().find(|used| used.date == date);
        let before = &self.left_on(date).amounts;
        let taken = after.map(|used| less(before, &used.left.amounts));
        let bought_for = (self.kept.week, self.kept.until);
        (bought_for, taken.unwrap_or_default())
    }

    /// What the dinner of this day takes, in place of all that is kept.
    pub(super) fn part_for(&self, date: Date) -> Option<Kept> {
        let after = &self.uses.iter().find(|used| used.date == date)?.left;
        let before = self.left_on(date);
        Some(Kept {
            amounts: less(&before.amounts, &after.amounts),
            dinners: before.dinners.saturating_sub(after.dinners),
            ..self.kept
        })
    }

    /// The day the last of it is eaten, when that is planned.
    pub(super) fn last_use(&self) -> Option<Date> {
        if supply_of(&self.kept).is_used_up() {
            return Some(self.kept.until);
        }
        let mut uses = self.uses.iter();
        uses.find(|used| supply_of(&used.left).is_used_up())
            .map(|used| used.date)
    }

    pub(super) fn last_day(&self) -> Date {
        self.last_use().unwrap_or(self.keeps_until)
    }

    /// The days of the dinners that take of it.
    pub(super) fn days(&self) -> impl Iterator<Item = Date> {
        self.uses.iter().map(|used| used.date)
    }

    /// Is more left than nobody has to be asked about?
    pub(super) fn is_left_over(&self, is_recent: impl Fn(Date) -> bool) -> bool {
        is_recent(self.kept.until) && !supply_of(self.left()).is_little()
    }

    /// What is still kept today, unless it is eaten or too old.
    pub(super) fn settled(&self, today: Date) -> Option<Kept> {
        let is_there = self.last_day() >= today;
        is_there.then(|| self.left_on(today).clone())
    }

    /// As any other purchase, once nobody can cook from it.
    pub(super) fn gone(&self, today: Date) -> (Supply, Date) {
        let left = supply_of(self.left_on(today));
        match left.is_used_up() {
            true => (left.all_gone(), self.last_day()),
            false => (left, self.kept.until),
        }
    }
}

fn supply_of(kept: &Kept) -> Supply {
    let mut amounts = kept.amounts.clone();
    amounts.retain(|unit, _| is_sold(unit));
    if amounts.is_empty() {
        amounts.insert(SOME.to_owned(), kept.dinners.into());
    }
    Supply {
        dinners: 0,
        amounts,
        measured: kept.dinners,
    }
}

/// Puts a purchase next to those that are kept already. Of meat that was bought for
/// different days the older one would pass for fresh, too, if they were added up.
pub(super) fn add(kept: &mut Vec<Kept>, mut new: Kept, is_meat: bool) {
    let is_same = |kept: &Kept| kept.week == new.week && (!is_meat || kept.until == new.until);
    if let Some(at) = kept.iter().position(is_same) {
        let before = kept.remove(at);
        add_amounts(&mut new.amounts, &before.amounts);
        new.dinners = new.dinners.saturating_add(before.dinners);
        new.until = new.until.max(before.until);
    }
    kept.push(new);
}

/// The same purchases next to fresh food, which is not in the freezer. They were there
/// until today and count as bought for it.
pub(super) fn thawed(kept: Vec<Kept>, today: Date, is_meat: bool) -> Vec<Kept> {
    let mut thawed = Vec::new();
    for mut kept in kept {
        kept.until = kept.until.max(today);
        add(&mut thawed, kept, is_meat);
    }
    thawed
}

/// What is there of a purchase that somebody now says more about, for the dinners of the
/// week it was for. `None` when it is only what somebody said before.
pub(super) fn of_bought(left: &Supply, until: Date) -> Option<Kept> {
    let mut amounts = left.amounts.clone();
    let some = amounts.remove(SOME).unwrap_or_default();
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a small number of dinners"
    )]
    let dinners = left.measured.max(some as u32);
    (!left.is_said() && !left.is_used_up()).then_some(Kept {
        week: monday_of(until),
        amounts,
        dinners,
        until,
    })
}
