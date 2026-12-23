//! The shopping list of a week: ingredients of the planned meals, added up.

use std::collections::BTreeMap;

use jiff::ToSpan;
use jiff::civil::Date;
use serde::Serialize;

use crate::error::AppError;
use crate::ingredient::{Quantity, Unit, parse_lines};
use crate::planner::stocked;
use crate::store::Store;

#[derive(Debug, Serialize)]
pub struct Item {
    pub key: String,
    pub name: String,
    /// "1,5 kg", or "500 g + 2×" when the recipes use different units.
    pub quantity: Option<String>,
    pub meals: Vec<String>,
    pub at_home: bool,
    pub bought: bool,
}

#[derive(Default)]
struct Sum {
    name: String,
    amounts: BTreeMap<Unit, f64>,
    meals: Vec<String>,
    at_home: bool,
}

/// What the dinners of the week need, from `today` on.
pub fn list(store: &Store, monday: Date, today: Date) -> Result<Vec<Item>, AppError> {
    let settings = store.settings()?;
    let stocked = stocked(store)?;
    let end = monday.saturating_add(7.days());
    let mut sums: BTreeMap<String, Sum> = BTreeMap::new();

    for day in store.plan()? {
        let Some(id) = day
            .meal_id
            .filter(|_| day.date >= monday.max(today) && day.date < end)
        else {
            continue;
        };
        let meal = store.meal(id)?.data;
        let factor = f64::from(settings.portions(day.who)) / f64::from(meal.servings);
        for ingredient in parse_lines(&meal.ingredients) {
            let sum = sums.entry(ingredient.key()).or_default();
            sum.at_home |= ingredient.is_covered_by(&stocked);
            let ingredient = ingredient.scaled(factor);
            if let Some(Quantity { amount, unit }) = ingredient.quantity {
                *sum.amounts.entry(unit).or_default() += amount;
            }
            if sum.name.is_empty() {
                sum.name = ingredient.name;
            }
            if !sum.meals.contains(&meal.name) {
                sum.meals.push(meal.name.clone());
            }
        }
    }

    let bought = store.bought(monday)?;
    Ok(sums
        .into_iter()
        .map(|(key, sum)| Item {
            quantity: (!sum.amounts.is_empty()).then(|| {
                let parts = sum.amounts.iter();
                parts
                    .map(|(unit, amount)| {
                        Quantity {
                            amount: *amount,
                            unit: *unit,
                        }
                        .to_string()
                    })
                    .collect::<Vec<_>>()
                    .join(" + ")
            }),
            bought: bought.contains(&key),
            key,
            name: sum.name,
            meals: sum.meals,
            at_home: sum.at_home,
        })
        .collect())
}

/// Moves what was bought to the food at home.
pub fn stock_bought(store: &Store, monday: Date, today: Date) -> Result<(), AppError> {
    for item in list(store, monday, today)?
        .iter()
        .filter(|item| item.bought)
    {
        store.add_to_pantry(&item.name)?;
        store.set_bought(monday, &item.key, false)?;
    }
    Ok(())
}
