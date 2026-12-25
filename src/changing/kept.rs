//! A change of the plan that can be taken back later, by whoever opens the app then. The
//! people of an evening may change meanwhile, its dinner may not.

use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use super::{DayBefore, Done, cooked_on};
use crate::error::AppError;
use crate::planner::find;
use crate::store::{PlanDay, Store, Who};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Kept(Vec<KeptDay>);

#[derive(Debug, Clone, Serialize, Deserialize)]
struct KeptDay {
    before: DayBefore,
    left: Evening,
}

/// How the change left a day.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Evening {
    who: Who,
    meal_id: Option<i64>,
    portions: Option<u32>,
    cooked_on: Option<Date>,
}

impl Evening {
    fn of(day: &PlanDay) -> Self {
        Self {
            who: day.who,
            meal_id: day.meal_id,
            portions: day.portions,
            cooked_on: cooked_on(day),
        }
    }
}

impl Kept {
    /// To be asked for right after that change.
    pub fn of(store: &Store, done: &Done) -> Result<Self, AppError> {
        let plan = store.plan()?;
        let days = done.undo.iter().filter_map(|before| {
            let left = Evening::of(find(&plan, before.date)?);
            Some(KeptDay {
                before: *before,
                left,
            })
        });
        Ok(Self(days.collect()))
    }

    /// What to send to `put_back` now. None when another dinner is on any of the days, or
    /// something was planned and called off again where nobody cooks. Whoever was invited
    /// since then comes, whatever is cooked.
    pub fn undo(&self, store: &Store) -> Result<Option<Vec<DayBefore>>, AppError> {
        let plan = store.plan()?;
        let undo = self.0.iter().map(|KeptDay { before, left }| {
            let day = find(&plan, before.date)?;
            if day.revision == before.revision {
                return Some(*before);
            }
            let now = Evening::of(day);
            let is_same = (now.meal_id, now.cooked_on) == (left.meal_id, left.cooked_on);
            if !is_same || now.meal_id.is_none() {
                return None;
            }
            let is_as_left = (now.who, now.portions) == (left.who, left.portions);
            let (who, portions) = match is_as_left {
                true => (before.who, before.portions),
                false => (now.who, now.portions),
            };
            Some(DayBefore {
                who,
                portions,
                revision: day.revision,
                ..*before
            })
        });
        Ok(undo.collect())
    }
}
