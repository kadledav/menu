//! Who lives here and how they plan their weeks.

use std::collections::HashSet;

use rusqlite::params;
use serde::{Deserialize, Serialize};

use super::{Amount, PlanDay, Store, Twice, Who};
use crate::error::AppError;

const MOST_PEOPLE: u32 = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    pub adults: u32,
    pub children: u32,
    /// Does a child eat as much as an adult? Otherwise half of it.
    pub child_eats_whole: bool,
}

/// A day of the week, Monday is 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HabitDay {
    pub weekday: i8,
    /// Is it among the days the household plans?
    pub chosen: bool,
    pub who: Who,
}

impl Settings {
    pub fn portions(&self, who: Who) -> f64 {
        let child = if self.child_eats_whole { 1.0 } else { 0.5 };
        match who {
            Who::Two => f64::from(self.adults),
            Who::Family => f64::from(self.adults) + child * f64::from(self.children),
            Who::Nobody => 0.0,
        }
    }

    /// What the dinner of a day is cooked for, together with the other evening that eats
    /// of it. Of one cooked before it is as much as is eaten that evening.
    pub fn portions_on(&self, day: &PlanDay) -> f64 {
        let evening = self.portions_that_evening(day);
        match day.twice {
            Twice::Cooked { amount, .. } => match amount {
                Amount::With(who, portions) => evening + self.portions_of(who, portions),
                Amount::Portions(all) => all,
            },
            Twice::No | Twice::Again(_) => evening,
        }
    }

    /// The part of `portions_on` for those who eat on that very day.
    pub fn portions_that_evening(&self, day: &PlanDay) -> f64 {
        self.portions_of(day.who, day.portions)
    }

    fn portions_of(&self, who: Who, portions: Option<u32>) -> f64 {
        portions.map_or_else(|| self.portions(who), f64::from)
    }

    /// Portions a new recipe is most likely written for.
    pub fn usual_servings(&self) -> u32 {
        let children = if self.child_eats_whole {
            self.children
        } else {
            self.children.div_ceil(2)
        };
        self.adults + children
    }
}

impl Store {
    pub fn settings(&self) -> Result<Settings, AppError> {
        let sql = "SELECT adults, children, child_halves FROM settings";
        Ok(self.db.query_row(sql, [], |row| {
            Ok(Settings {
                adults: row.get(0)?,
                children: row.get(1)?,
                child_eats_whole: row.get::<_, u32>(2)? == 2,
            })
        })?)
    }

    /// Keys of the staples that somebody was asked about, or said to have always.
    pub fn asked_staples(&self) -> Result<HashSet<String>, AppError> {
        Ok(self
            .db
            .prepare_cached("SELECT item_key FROM asked_staple")?
            .query_map([], |row| row.get(0))?
            .collect::<Result<_, _>>()?)
    }

    pub fn note_staple_asked(&self, key: &str) -> Result<(), AppError> {
        self.db.execute(
            "INSERT INTO asked_staple (item_key) VALUES (?1) ON CONFLICT DO NOTHING",
            [key],
        )?;
        Ok(())
    }

    pub fn set_settings(&self, settings: &Settings) -> Result<(), AppError> {
        if !(1..=MOST_PEOPLE).contains(&settings.adults) {
            return Err(AppError::invalid(format!(
                "Dospělých musí být 1 až {MOST_PEOPLE}."
            )));
        }
        if settings.children > MOST_PEOPLE {
            return Err(AppError::invalid(format!(
                "Dětí může být nejvýš {MOST_PEOPLE}."
            )));
        }
        self.db.execute(
            "UPDATE settings SET adults = ?1, children = ?2, child_halves = ?3",
            params![
                settings.adults,
                settings.children,
                if settings.child_eats_whole { 2 } else { 1 }
            ],
        )?;
        Ok(())
    }

    /// The time for cooking on working days, as said when a week was planned the last
    /// time; none when it does not matter.
    pub fn workday_minutes(&self) -> Result<Option<u32>, AppError> {
        let sql = "SELECT workday_minutes FROM settings";
        Ok(self.db.query_row(sql, [], |row| row.get(0))?)
    }

    pub fn set_workday_minutes(&self, minutes: Option<u32>) -> Result<(), AppError> {
        self.db
            .execute("UPDATE settings SET workday_minutes = ?1", [minutes])?;
        Ok(())
    }

    /// The days of the week the household decided about so far.
    pub fn habits(&self) -> Result<Vec<HabitDay>, AppError> {
        Ok(self
            .db
            .prepare_cached("SELECT weekday, chosen, who FROM habit")?
            .query_map([], |row| {
                let who: String = row.get(2)?;
                Ok(HabitDay {
                    weekday: row.get(0)?,
                    chosen: row.get(1)?,
                    who: Who::from_column(&who),
                })
            })?
            .collect::<Result<_, _>>()?)
    }

    pub fn set_habit(&self, day: &HabitDay) -> Result<(), AppError> {
        self.db.execute(
            "INSERT OR REPLACE INTO habit (weekday, chosen, who) VALUES (?1, ?2, ?3)",
            params![day.weekday, day.chosen, day.who.as_str()],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_child_counts_as_half_a_portion_or_a_whole_one() {
        let mut home = Settings {
            adults: 2,
            children: 3,
            child_eats_whole: false,
        };
        assert_eq!(home.portions(Who::Two), 2.0);
        assert_eq!(home.portions(Who::Family), 3.5);
        assert_eq!(home.usual_servings(), 4);
        home.child_eats_whole = true;
        assert_eq!(home.portions(Who::Family), 5.0);
        assert_eq!(home.usual_servings(), 5);
    }
}
