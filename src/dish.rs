//! A meal with the foods it needs, and which of them are not at home.

use std::collections::HashSet;

use jiff::civil::Date;

use crate::food::{Food, shown_name};
use crate::ingredient::{Ingredient, parse_lines};
use crate::need::{Need, asked_for};
use crate::season::{Season, Written};
use crate::stock::Stock;
use crate::store::Meal;
use crate::weather::Weather;

pub struct Dish {
    pub meal: Meal,
    needed: Vec<Needed>,
    /// Those of `needed`.
    foods: Vec<Food>,
    /// How many of them are no basics.
    deciding: usize,
    weather: Option<Weather>,
}

/// A food with all the lines of the recipe about it: for the meat and for the sauce.
struct Needed {
    food: Food,
    is_basic: bool,
    /// The dish waits for it.
    season: Option<Season>,
    lines: Vec<Ingredient>,
}

/// Names of foods that are not at home.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Missing {
    /// Those that say whether it is worth cooking.
    pub deciding: Vec<String>,
    /// Salt, oil and the like: most kitchens have them all the time.
    pub basics: Vec<Basic>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Basic {
    /// As in `Store::asked_staples`.
    key: String,
    name: String,
}

impl Missing {
    /// All to be told to a household. Basics that it was not `asked` about yet would only
    /// puzzle it: most likely they are there.
    pub fn names(self, asked: &HashSet<String>) -> Vec<String> {
        let known = self.basics.into_iter();
        let known = known.filter(|basic| asked.contains(&basic.key));
        let mut names = self.deciding;
        names.extend(known.map(|basic| basic.name));
        names
    }

    fn add<'a>(&mut self, food: &Food, is_basic: bool, names: impl Iterator<Item = &'a String>) {
        let Some(name) = shown_name(names.map(String::as_str)) else {
            return;
        };
        if is_basic {
            let key = food.plain().key();
            self.basics.push(Basic { key, name });
        } else {
            self.deciding.push(name);
        }
    }
}

impl Dish {
    pub fn new(meal: Meal) -> Self {
        let mut needed: Vec<Needed> = Vec::new();
        let lines = parse_lines(&meal.data.ingredients);
        let written = Written {
            name: &meal.data.name,
            servings: meal.data.servings,
            ingredients: &lines,
        };
        for line in &lines {
            let Some(food) = line.food().filter(|_| line.is_needed()) else {
                continue;
            };
            let season = Season::of(line, written);
            match needed.iter_mut().find(|needed| needed.food == food) {
                Some(same) => {
                    same.season = same.season.or(season);
                    same.lines.push(line.clone());
                }
                None => needed.push(Needed {
                    is_basic: food.is_staple(),
                    food,
                    season,
                    lines: vec![line.clone()],
                }),
            }
        }
        Self {
            deciding: needed.iter().filter(|needed| !needed.is_basic).count(),
            // What waits for its own months has nothing more to wait for.
            weather: match needed.iter().any(|needed| needed.season.is_some()) {
                true => None,
                false => Weather::of(&meal.data.name, meal.data.minutes),
            },
            foods: needed.iter().map(|needed| needed.food.clone()).collect(),
            meal,
            needed,
        }
    }

    pub fn foods(&self) -> &[Food] {
        &self.foods
    }

    /// How many foods it needs besides the basics.
    pub fn deciding(&self) -> usize {
        self.deciding
    }

    /// The weather it is rather for.
    pub fn weather(&self) -> Option<Weather> {
        self.weather
    }

    /// What there is not enough of when it is cooked that day for so many portions.
    pub fn missing(&self, stock: &Stock, date: Date, portions: f64) -> Missing {
        let mut missing = Missing::default();
        for needed in &self.needed {
            if !self.is_at_home(needed, stock, date, portions) {
                let names = needed.lines.iter().map(|line| &line.name);
                missing.add(&needed.food, needed.is_basic, names);
            }
        }
        missing
    }

    /// Would somebody have to buy a food for it that day that is not in season? One that is
    /// in the freezer can wait for any month.
    pub fn is_out_of_season(&self, stock: &Stock, date: Date, portions: f64) -> bool {
        let mut waited_for = self
            .needed
            .iter()
            .filter(|needed| needed.season.is_some_and(|season| !season.is_on(date)));
        waited_for.any(|needed| !self.is_at_home(needed, stock, date, portions))
    }

    fn is_at_home(&self, needed: &Needed, stock: &Stock, date: Date, portions: f64) -> bool {
        let for_all =
            |line: &Ingredient| line.clone().for_portions(portions, self.meal.data.servings);
        let counted: Vec<Ingredient> = needed.lines.iter().map(for_all).collect();
        stock.would_do(&needed.food, &asked_for(counted.iter()), date)
    }
}

/// What a planned dinner with these `needs` still lacks, also when a part of it is in the
/// basket.
pub fn missing_of(needs: &[Need], stock: &Stock) -> Missing {
    let mut missing = Missing::default();
    for need in needs {
        if stock.share(need).lacks.is_some() {
            let food = Food::from_key(&need.key);
            missing.add(&food, food.is_staple(), need.names.iter());
        }
    }
    missing
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::MealData;

    #[test]
    fn a_food_written_twice_has_the_season_of_either_line() {
        let store = crate::store::Store::in_memory().expect("in-memory database");
        let is_out = |name: &str, ingredients: &str| {
            let meal = MealData {
                name: name.to_owned(),
                servings: 2,
                minutes: None,
                kids_eat: true,
                ingredients: ingredients.to_owned(),
                steps: String::new(),
            };
            let id = store.add_meal(&meal).expect("added");
            let dish = Dish::new(store.meal(id).expect("the meal"));
            let january = jiff::civil::date(2027, 1, 13);
            let stock = Stock::of(&store).expect("a stock");
            dish.is_out_of_season(&stock, january, 2.0)
        };
        // Only one of the lines makes the dinner wait.
        assert!(is_out("Rizoto", "chřest na ozdobu\n500 g chřest"));
        assert!(is_out("Omeleta", "500 g chřest\nchřest na ozdobu"));
        assert!(!is_out("Salát", "chřest na ozdobu"));
    }
}
