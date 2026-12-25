//! What can be offered for a day, and why: brings together the meals, the plan
//! around the day, the food at home and what was refused.

use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};

use jiff::ToSpan;
use jiff::civil::Date;
use serde::Serialize;

use crate::dates::{days_between, is_workday};
use crate::dish::Dish;
use crate::error::AppError;
use crate::food::shown_name;
use crate::meatless::{HasMeat, Meat};
use crate::need::{Need, needs_of};
use crate::picker::{self, Alike, Candidate, FromHome, Turn, Wish};
use crate::planner::is_free;
use crate::refusal::Refusals;
use crate::stock::Stock;
use crate::store::{Meal, PlanDay, Settings, Store, Taste, Traits, Twice, Who};
use crate::text::fold;
use crate::weather;

/// Dinners further away make no difference to a pick.
const NEARBY_DAYS: i32 = picker::LONGEST_REST_DAYS;
/// One protein comes at most twice in so many days in a row.
const BALANCED_DAYS: i32 = 5;
const MOST_OF_PROTEIN: usize = 2;
/// Since the first dinner in the plan, before "never" says anything of a meal.
const HISTORY_DAYS: i32 = 28;
/// Whatever takes longer is rather for a weekend.
pub const WORKDAY_MINUTES: u32 = 60;
/// Meals to choose from at once: as many photos as fit on the screen of a phone.
pub const AT_ONCE: usize = 3;
/// A dinner is put off by no more, as on the sheet that asks where to.
const PUT_OFF_DAYS: i32 = 7;
/// The most new dishes in one planning.
const MOST_NEW: usize = 2;
/// The chance of a new dish on each day after one was turned down.
const NEW_AFTER_REFUSAL: f64 = 1.0 / 3.0;
/// The chance of a second new dish in one planning, on each day.
const SECOND_NEW: f64 = 0.15;

#[derive(Debug, Serialize)]
pub struct MealBrief {
    pub id: i64,
    pub name: String,
    pub minutes: Option<u32>,
    /// Version of its photo, when it has one.
    pub photo: Option<String>,
    /// A dish the family did not have yet.
    pub tip: bool,
    /// To be sent back with a change of the meal.
    pub revision: i64,
}

#[derive(Debug, Serialize)]
pub struct Suggestion {
    pub meal: MealBrief,
    /// Days since it was last eaten before the asked date.
    pub days_since: Option<i32>,
    /// It was never eaten, and the plan goes back far enough to say so.
    pub never_eaten: bool,
    /// How many of its `ingredients` are at home on that date, both without salt, oil
    /// and other basics.
    pub at_home: usize,
    pub ingredients: usize,
    /// Names of what is not at home. Basics are among them only once the household said
    /// which ones it always has.
    pub missing: Vec<String>,
    /// Names of the food to be used up that it needs.
    pub uses_up: Vec<String>,
    /// It is offered for a working day, though it takes long.
    pub for_weekend: bool,
    /// What the dinners of the days after would lack because of it.
    pub takes: Vec<Taken>,
}

/// Food for a later dinner that another one would eat before.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Taken {
    pub name: String,
    /// The day of the later dinner; none for the one that is planned for this evening and
    /// would go to another day.
    pub date: Option<Date>,
}

/// What it takes to cook a meal.
#[derive(Debug, Clone, Copy)]
pub struct Effort {
    pub meal_id: i64,
    pub minutes: u32,
    /// How many of its foods are not at home, without the basics.
    pub lacks: usize,
    pub out_of_season: bool,
    pub turn: Turn,
}

/// The new dishes of a week that is being planned.
#[derive(Debug, Clone, Copy)]
pub struct NewDishes {
    /// Already in the week.
    pub taken: usize,
    pub refused: usize,
    /// Days still without a meal, the one being picked included.
    pub open_days: usize,
}

impl NewDishes {
    /// The chance of a new dish. Whoever asks for one gets it for sure, on any
    /// of the days alike; when it is refused, another one comes now and then.
    fn chance(self) -> f64 {
        match self.taken {
            0 if self.refused == 0 => 1.0 / self.open_days.max(1) as f64,
            0 => NEW_AFTER_REFUSAL,
            taken if taken < MOST_NEW => SECOND_NEW,
            _ => 0.0,
        }
    }
}

pub struct Offers<'a> {
    store: &'a Store,
    /// Tips among them only when they were asked for.
    dishes: Vec<Dish>,
    alike: HashMap<i64, Traits>,
    refused: Refusals,
    plan: Vec<PlanDay>,
    stock: Stock,
    settings: Settings,
    /// Only dinners without meat are offered for these.
    meatless_evenings: HashSet<Date>,
    /// The dishes for them, once somebody asks.
    meatless: OnceCell<HashSet<i64>>,
    placements: HashMap<String, String>,
}

impl<'a> Offers<'a> {
    /// With this plan, its days in any order.
    pub fn new(
        store: &'a Store,
        plan: Vec<PlanDay>,
        today: Date,
        with_tips: bool,
    ) -> Result<Self, AppError> {
        let mut meals = store.meals()?;
        if with_tips {
            meals.extend(store.tips()?);
        }
        Ok(Self {
            store,
            dishes: meals.into_iter().map(Dish::new).collect(),
            alike: comparable(store.traits()?),
            refused: Refusals::in_force(store, today)?,
            stock: Stock::planned(store, &plan)?,
            settings: store.settings()?,
            meatless_evenings: store.meatless_evenings(today)?,
            meatless: OnceCell::new(),
            placements: store.placements()?,
            plan,
        })
    }

    /// Adds a dinner: it takes what is at home and keeps its distance.
    pub fn plan(&mut self, day: PlanDay) -> Result<(), AppError> {
        self.plan.push(day);
        self.stock = Stock::planned(self.store, &self.plan)?;
        Ok(())
    }

    /// Whether that evening is to be without meat, instead of what is written down.
    pub fn set_meatless(&mut self, date: Date, is_meatless: bool) {
        match is_meatless {
            true => self.meatless_evenings.insert(date),
            false => self.meatless_evenings.remove(&date),
        };
    }

    pub fn is_tip(&self, id: i64) -> bool {
        self.find(id).is_some_and(|dish| dish.meal.tip)
    }

    /// Picks from the family's own meals, or from all when given `new` ones.
    pub fn pick(
        &self,
        date: Date,
        wish: &Wish,
        new: Option<NewDishes>,
        mut random: impl FnMut() -> f64,
    ) -> Option<i64> {
        let chance = new.map_or(0.0, NewDishes::chance);
        if chance > 0.0 && random() < chance {
            let tip = picker::pick(&self.candidates(date, wish, true), wish, &mut random);
            if tip.is_some() {
                return tip;
            }
        }
        let own = picker::pick(&self.candidates(date, wish, false), wish, &mut random);
        // Better a new dish than none, when they are welcome.
        own.or_else(|| match chance > 0.0 {
            true => picker::pick(&self.candidates(date, wish, true), wish, random),
            false => None,
        })
    }

    /// Picks meals to choose from at once, up to `AT_ONCE`, as unlike one another as the
    /// wish allows. With `new_dishes` the last one of them is a new dish, if any fits.
    pub fn pick_several(
        &self,
        date: Date,
        wish: &Wish,
        new_dishes: bool,
        mut random: impl FnMut() -> f64,
    ) -> Vec<i64> {
        let new = match new_dishes {
            true => picker::pick(&self.candidates(date, wish, true), wish, &mut random),
            false => None,
        };
        let mut wish = wish.clone();
        let own = self.candidates(date, &wish, false);
        let mut picked: Vec<i64> = Vec::new();
        while picked.len() + usize::from(new.is_some()) < AT_ONCE {
            let others = || picked.iter().chain(&new);
            let alike = |id| {
                let likeness = others().map(|other| self.likeness(id, *other));
                likeness.max().unwrap_or(Alike::Nothing)
            };
            let next = match others().next() {
                Some(_) => picker::pick_apart(&own, &wish, alike, &mut random),
                None => picker::pick(&own, &wish, &mut random),
            };
            let Some(id) = next else { break };
            wish.exclude.insert(id);
            picked.push(id);
        }
        picked.extend(new);
        picked
    }

    /// Picks one of these own meals.
    pub fn pick_among(
        &self,
        among: &HashSet<i64>,
        date: Date,
        wish: &Wish,
        random: impl FnMut() -> f64,
    ) -> Option<i64> {
        let mut candidates = self.candidates(date, wish, false);
        candidates.retain(|candidate| among.contains(&candidate.meal_id));
        picker::pick(&candidates, wish, random)
    }

    /// What it takes to cook each of the own meals that fit. Without those that do not say
    /// how long they take or what they need.
    pub fn efforts(&self, date: Date, wish: &Wish) -> Vec<Effort> {
        let portions = self.portions(date, eaters(wish));
        let effort = |(meal_id, turn)| {
            let dish = self.find(meal_id).filter(|dish| !dish.foods().is_empty())?;
            Some(Effort {
                meal_id,
                minutes: dish.meal.data.minutes?,
                lacks: dish.missing(&self.stock, date, portions).deciding.len(),
                out_of_season: dish.is_out_of_season(&self.stock, date, portions),
                turn,
            })
        };
        let turns = picker::turns(&self.candidates(date, wish, false), wish);
        turns.into_iter().filter_map(effort).collect()
    }

    /// What the dinners after that day would lack because of this meal, basics aside.
    pub fn takes(&self, id: i64, date: Date, who: Who) -> Result<Vec<Taken>, AppError> {
        if !self.stock.is_shared() {
            return Ok(Vec::new());
        }
        let (evenings, mut plan): (Vec<PlanDay>, Vec<PlanDay>) =
            self.plan.iter().cloned().partition(|day| day.date == date);
        let put_off = evenings.iter().find_map(|day| self.put_off(day, id));
        plan.extend(put_off);
        let needs = needs_of(self.store, plan.iter().filter(|day| day.date > date))?;
        let before = Stock::planned(self.store, &plan)?;
        let evening = evenings.iter().find(|day| day.who == who);
        plan.push(PlanDay {
            date,
            who,
            meal_id: Some(id),
            revision: 0,
            portions: evening.and_then(|day| day.portions),
            twice: Twice::No,
        });
        let stock = Stock::planned(self.store, &plan)?;
        let mut taken = taken(&before, &stock, &needs);
        if let Some(put_off) = put_off {
            let is_put_off = |taken: &&mut Taken| taken.date == Some(put_off.date);
            taken
                .iter_mut()
                .filter(is_put_off)
                .for_each(|taken| taken.date = None);
        }
        Ok(taken)
    }

    /// The dinner of an evening on the next free day, where it goes by default when `id`
    /// comes instead of it. None when there is no such day, or nothing to put off.
    fn put_off(&self, evening: &PlanDay, id: i64) -> Option<PlanDay> {
        evening.meal_id.filter(|planned| *planned != id)?;
        let mut days = (1..=PUT_OFF_DAYS).map(|days| evening.date.saturating_add(days.days()));
        Some(PlanDay {
            date: days.find(|date| is_free(&self.plan, *date))?,
            ..*evening
        })
    }

    /// Those of the meals, own or new, that are still on the list and fit the wish.
    pub fn still_fit(&self, meals: &[i64], date: Date, wish: &Wish) -> Vec<i64> {
        let mut candidates = self.candidates(date, wish, false);
        candidates.extend(self.candidates(date, wish, true));
        let fit: HashSet<i64> = picker::turns(&candidates, wish)
            .into_iter()
            .map(|(id, _)| id)
            .collect();
        let meals = meals.iter().copied();
        meals.filter(|id| fit.contains(id)).collect()
    }

    /// How many own meals can be picked without a repeat.
    pub fn choice(&self, date: Date, wish: &Wish) -> usize {
        picker::choice(&self.candidates(date, wish, false), wish)
    }

    /// How many own meals fit at all.
    pub fn fitting(&self, date: Date, wish: &Wish) -> usize {
        picker::fitting(&self.candidates(date, wish, false), wish)
    }

    /// The own meal that fits when no other does.
    pub fn only_fitting(&self, date: Date, wish: &Wish) -> Option<i64> {
        picker::only_fitting(&self.candidates(date, wish, false), wish)
    }

    /// A meal with the reasons for it, for those who will eat it.
    pub fn suggestion(&self, id: i64, date: Date, who: Who) -> Result<Suggestion, AppError> {
        let dish = self.find(id).ok_or(AppError::NotFound)?;
        let missing = dish.missing(&self.stock, date, self.portions(date, who));
        let days_since = self
            .plan
            .iter()
            .filter(|day| day.meal_id == Some(id) && day.date < date)
            .map(|day| days_between(day.date, date))
            .min();
        Ok(Suggestion {
            meal: brief(&dish.meal),
            days_since,
            never_eaten: days_since.is_none() && self.has_history(date),
            at_home: dish.deciding() - missing.deciding.len(),
            ingredients: dish.deciding(),
            uses_up: self.stock.used_up_by(dish.foods(), date),
            for_weekend: is_too_long(&dish.meal, date),
            takes: self.takes(id, date, who)?,
            missing: missing.names(&self.store.asked_staples()?),
        })
    }

    /// For how many it is cooked: as somebody said about the evening, else as usual.
    fn portions(&self, date: Date, who: Who) -> f64 {
        let evening = |day: &&PlanDay| day.date == date && day.who == who;
        match self.plan.iter().find(evening) {
            Some(day) => self.settings.portions_on(day),
            None => self.settings.portions(who),
        }
    }

    fn likeness(&self, one: i64, other: i64) -> Alike {
        let (Some(one), Some(other)) = (self.alike.get(&one), self.alike.get(&other)) else {
            return Alike::Nothing;
        };
        let is_same = |one: &Option<String>, other: &Option<String>| one.is_some() && one == other;
        if is_same(&one.group, &other.group) {
            Alike::Group
        } else if is_same(&one.protein, &other.protein) {
            Alike::Protein
        } else if is_same(&one.base, &other.base) {
            Alike::Base
        } else {
            Alike::Nothing
        }
    }

    fn has_history(&self, date: Date) -> bool {
        let dinners = self.plan.iter().filter(|day| day.meal_id.is_some());
        let first = dinners.map(|day| day.date).min();
        first.is_some_and(|first| days_between(first, date) >= HISTORY_DAYS)
    }

    fn find(&self, id: i64) -> Option<&Dish> {
        self.dishes.iter().find(|dish| dish.meal.id == id)
    }

    /// See `Candidate::at_home`. Nobody has to buy anything for a dish of basics alone.
    fn share_at_home(&self, dish: &Dish, date: Date, who: Who) -> Option<f64> {
        if dish.foods().is_empty() {
            return None;
        }
        let missing = dish.missing(&self.stock, date, self.portions(date, who));
        let all = dish.deciding().max(1) as f64;
        Some(1.0 - missing.deciding.len() as f64 / all)
    }

    /// When each meal was eaten the last time before the date.
    fn last_eaten(&self, date: Date) -> HashMap<i64, Date> {
        let mut last: HashMap<i64, Date> = HashMap::new();
        for day in self.plan.iter().filter(|day| day.date < date) {
            if let Some(id) = day.meal_id {
                let known = last.entry(id).or_insert(day.date);
                *known = day.date.max(*known);
            }
        }
        last
    }

    /// Dishes without meat for sure.
    fn meatless(&self) -> &HashSet<i64> {
        self.meatless.get_or_init(|| {
            let meat = Meat::new(&self.placements);
            let meals = self.dishes.iter().map(|dish| &dish.meal);
            let meatless = meals.filter(|meal| meat.is_in(meal) == HasMeat::No);
            meatless.map(|meal| meal.id).collect()
        })
    }

    /// Without those that nobody wants any more, and without meat when the evening is to be.
    fn candidates(&self, date: Date, wish: &Wish, tips: bool) -> Vec<Candidate> {
        let who = eaters(wish);
        let portions = self.portions(date, who);
        let near = Nearby::of(date, &self.plan, &self.alike);
        let last = self.last_eaten(date);
        let dinners = self.plan.iter().filter(|day| day.meal_id.is_some());
        let first = dinners.map(|day| day.date).min().unwrap_or(date);
        let is_meatless = self.meatless_evenings.contains(&date);
        self.dishes
            .iter()
            .filter(|dish| dish.meal.tip == tips && dish.meal.taste != Some(Taste::Never))
            .filter(|dish| !is_meatless || self.meatless().contains(&dish.meal.id))
            .map(|dish| {
                let meal = &dish.meal;
                let alike = self.alike.get(&meal.id);
                let group = alike.and_then(|alike| alike.group.as_deref());
                let protein = alike.and_then(|alike| alike.protein.as_ref());
                let is_next = |words: &HashSet<&str>, word: Option<&String>| {
                    word.is_some_and(|word| words.contains(word.as_str()))
                };
                Candidate {
                    meal_id: meal.id,
                    minutes: meal.data.minutes,
                    kids_eat: meal.data.kids_eat,
                    nearest_days: near.meals.get(&meal.id).copied(),
                    similar_days: group.and_then(|group| near.groups.get(group).copied()),
                    same_base: is_next(&near.bases, alike.and_then(|a| a.base.as_ref())),
                    same_protein: is_next(&near.proteins, protein),
                    protein_too_often: protein.is_some_and(|protein| near.is_often(protein)),
                    missed_days: days_between(*last.get(&meal.id).unwrap_or(&first), date),
                    refused: self.refused.of(meal.id, date),
                    liked: meal.taste == Some(Taste::Often),
                    too_long: is_too_long(meal, date),
                    out_of_season: dish.is_out_of_season(&self.stock, date, portions),
                    lean: weather::lean(dish.weather(), date),
                    at_home: match wish.from_home {
                        FromHome::Anything => None,
                        FromHome::Rather | FromHome::Only => self.share_at_home(dish, date, who),
                    },
                    uses_up: self.stock.used_up_by(dish.foods(), date).len(),
                }
            })
            .collect()
    }
}

/// What these needs have in the one stock and would lack in the other, basics aside.
pub fn taken(before: &Stock, after: &Stock, needs: &[Need]) -> Vec<Taken> {
    let taken = before.robbed(after, needs).filter_map(|need| {
        Some(Taken {
            name: shown_name(need.names.iter().map(String::as_str))?,
            date: Some(need.date),
        })
    });
    taken.collect()
}

fn eaters(wish: &Wish) -> Who {
    match wish.for_kids {
        true => Who::Family,
        false => Who::Two,
    }
}

/// The dinners around a day.
#[derive(Default)]
struct Nearby<'a> {
    /// Days to the nearest dinner with a meal, and with one of a group.
    meals: HashMap<i64, i32>,
    groups: HashMap<&'a str, i32>,
    /// Of the day before and the day after.
    bases: HashSet<&'a str>,
    proteins: HashSet<&'a str>,
    /// Of the days around: how many days after this one, below zero before it.
    around: Vec<(i32, &'a str)>,
}

impl<'a> Nearby<'a> {
    fn of(date: Date, plan: &[PlanDay], alike: &'a HashMap<i64, Traits>) -> Self {
        let mut near = Self::default();
        for day in plan.iter().filter(|day| day.date != date) {
            let after = days_between(date, day.date);
            let days = after.abs();
            let Some(id) = day.meal_id.filter(|_| days <= NEARBY_DAYS) else {
                continue;
            };
            let nearest = near.meals.entry(id).or_insert(days);
            *nearest = days.min(*nearest);
            let Some(alike) = alike.get(&id) else {
                continue;
            };
            if let Some(group) = &alike.group {
                let nearest = near.groups.entry(group).or_insert(days);
                *nearest = days.min(*nearest);
            }
            if days == 1 {
                near.bases.extend(alike.base.as_deref());
                near.proteins.extend(alike.protein.as_deref());
            }
            // The other evening of one cooking is no other dinner.
            if days < BALANCED_DAYS && !matches!(day.twice, Twice::Again(_)) {
                near.around
                    .extend(alike.protein.as_deref().map(|protein| (after, protein)));
            }
        }
        near
    }

    /// Would one more dinner with this protein be too many in any of the runs of
    /// days this one is in?
    fn is_often(&self, protein: &str) -> bool {
        (1 - BALANCED_DAYS..=0).any(|first| {
            let run = first..first + BALANCED_DAYS;
            let same = |(day, other): &&(i32, &str)| run.contains(day) && *other == protein;
            self.around.iter().filter(same).count() >= MOST_OF_PROTEIN
        })
    }
}

/// Words are compared as names are: without case and diacritics.
fn comparable(traits: HashMap<i64, Traits>) -> HashMap<i64, Traits> {
    // An empty word was taken away on purpose.
    let folded =
        |word: Option<String>| word.map(|word| fold(&word)).filter(|word| !word.is_empty());
    traits
        .into_iter()
        .map(|(id, traits)| {
            let traits = Traits {
                group: folded(traits.group),
                base: folded(traits.base),
                protein: folded(traits.protein),
            };
            (id, traits)
        })
        .collect()
}

/// Does it take longer than there is time for on a working day?
pub fn is_for_weekend(meal: &Meal) -> bool {
    meal.data
        .minutes
        .is_some_and(|minutes| minutes > WORKDAY_MINUTES)
}

/// Is there no time for it that evening?
pub fn is_too_long(meal: &Meal, date: Date) -> bool {
    is_for_weekend(meal) && is_workday(date)
}

pub fn brief(meal: &Meal) -> MealBrief {
    MealBrief {
        id: meal.id,
        name: meal.data.name.clone(),
        minutes: meal.data.minutes,
        photo: meal.photo.clone(),
        tip: meal.tip,
        revision: meal.revision,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_dish_comes_for_sure_and_never_three_times() {
        let new = |taken, refused, open_days| {
            NewDishes {
                taken,
                refused,
                open_days,
            }
            .chance()
        };
        assert_eq!(new(0, 0, 5), 0.2);
        assert_eq!(new(0, 0, 1), 1.0);
        assert_eq!(new(0, 0, 0), 1.0);
        assert_eq!(new(0, 4, 1), NEW_AFTER_REFUSAL);
        assert_eq!(new(1, 0, 1), SECOND_NEW);
        assert_eq!(new(2, 0, 1), 0.0);
        assert_eq!(new(7, 9, 3), 0.0);
    }

    #[test]
    fn a_dish_for_two_evenings_is_one_dinner_with_its_meat() {
        let day = |day: i8, twice| PlanDay {
            date: Date::constant(2026, 12, day),
            who: Who::Family,
            meal_id: Some(1),
            revision: 1,
            portions: None,
            twice,
        };
        let beef = Traits {
            protein: Some("hovezi".to_owned()),
            ..Traits::default()
        };
        let alike = HashMap::from([(1, beef)]);
        let is_often = |second| {
            let plan = [day(21, Twice::No), day(22, second)];
            Nearby::of(Date::constant(2026, 12, 24), &plan, &alike).is_often("hovezi")
        };
        assert!(is_often(Twice::No));
        assert!(!is_often(Twice::Again(Date::constant(2026, 12, 21))));
    }
}
