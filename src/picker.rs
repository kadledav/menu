//! Which meal to suggest. Pure: no database, no clock, randomness passed in.

use std::collections::HashSet;

/// A meal does not come back within this many days when there is a choice.
const REPEAT_GAP_DAYS: i32 = 7;
/// How long an eaten meal rests, in days for each meal that suits the evening.
/// A household that cooks five times a week would go through all of them in
/// 1.4 days for each. Half of that leaves half of them to choose from. See
/// `rest_days`.
const REST_PER_MEAL: f64 = 0.7;
/// The longest rest; with 60 meals or more there is no need to shorten it.
pub const LONGEST_REST_DAYS: i32 = 42;
/// What is left of the chance of a meal eaten a moment ago.
const EATEN_JUST_NOW: f64 = 0.001;
/// Meals of one group keep this many days between them. Not a must: with
/// nothing else on the list one of them is still offered.
const SIMILAR_GAP_DAYS: i32 = 14;
const TOO_SIMILAR: f64 = 0.001;
/// For the same base as the day before or after: bread after bread.
const SAME_BASE: f64 = 0.05;
const SAME_PROTEIN: f64 = 0.2;
/// For a protein that would come for the third time in five days.
const PROTEIN_TOO_OFTEN: f64 = 0.02;
/// How much of its chance a meal loses that was refused just now. The rest
/// stays, so that no meal ever disappears.
const REFUSED: f64 = 0.95;
/// With a large choice a refusal counts so many times over, which keeps the
/// meal away for about three weeks; less with a smaller choice.
const REFUSED_POWER: f64 = 5.0;
/// Chance alone would leave some meals out for years. So one that is long rested
/// gets one more share after so many days, and so on up to the most.
const MISSED_DAYS: f64 = 90.0;
const MOST_MISSED: f64 = 5.0;
/// What the household wants often. It rests after a dinner as any other meal, and
/// only then it comes sooner than the others.
const LIKED: f64 = 5.0;
/// For a meal that waits for its season, such as asparagus. It does not matter then how long
/// it was missed: that is what the season is for.
const OUT_OF_SEASON: f64 = 0.02;
/// For one that the household wants often, or that needs what is to be used up. What they
/// said goes before the season.
const OUT_OF_SEASON_BUT_WANTED: f64 = 0.5;
/// On a working day. Now and then somebody has the time.
const TOO_LONG: f64 = 0.1;
/// For a meal that needs what is to be used up, when nobody asked for one.
const USES_UP: f64 = 8.0;
/// A meal with less of its foods at home than this is not one from what is at home.
const LEAST_AT_HOME: f64 = 1.0 / 3.0;
/// With less than this left of its chance a meal waits for its turn, however much of
/// it is at home: it was eaten or refused lately, or it is like the dinner of yesterday.
const WAITS_BELOW: f64 = 0.4;
/// Next to others the best one from what is at home gives way to one that is unlike them
/// and has only so much less of its foods at home.
const FOR_A_CHANGE: f64 = 0.25;

#[derive(Debug, Clone)]
pub struct Candidate {
    pub meal_id: i64,
    pub minutes: Option<u32>,
    pub kids_eat: bool,
    /// Days between the dinner being picked and the nearest day this meal is
    /// planned for, before or after it.
    pub nearest_days: Option<i32>,
    /// The same for the meals of its group, itself included; `None` without a
    /// group, too.
    pub similar_days: Option<i32>,
    /// Has a dinner the day before or after the same base?
    pub same_base: bool,
    pub same_protein: bool,
    /// Would it be the third dinner with this protein in five days?
    pub protein_too_often: bool,
    /// Days since it was last eaten, or since the household has a plan when it
    /// never was.
    pub missed_days: i32,
    /// How much it was refused lately, from 0 to 1.
    pub refused: f64,
    /// Somebody said that they want it more often.
    pub liked: bool,
    /// It takes too long for the evening.
    pub too_long: bool,
    /// What it is made of is not in the shops that month, and not at home either.
    pub out_of_season: bool,
    /// How many times more likely it is because of the time of the year: see `weather`.
    pub lean: f64,
    /// Of its foods how many are at home, from 0 to 1, without the basics. `None` when
    /// nobody knows what it needs, or when nobody asked.
    pub at_home: Option<f64>,
    /// How many foods that are to be used up it needs.
    pub uses_up: usize,
}

/// Does it matter what is at home?
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FromHome {
    #[default]
    Anything,
    /// A meal from what is at home, or another one when there is none.
    Rather,
    /// A meal from what is at home, or none.
    Only,
}

#[derive(Debug, Clone, Default)]
pub struct Wish {
    pub for_kids: bool,
    pub max_minutes: Option<u32>,
    pub from_home: FromHome,
    /// Nobody looks at the pick before it is planned, so none that takes too long, as
    /// long as there is another one.
    pub no_long: bool,
    /// Food at home that is to be used up decides before anything else.
    pub use_up: bool,
    /// Meals already turned down.
    pub exclude: HashSet<i64>,
}

/// What two meals have in common; the more, the less of a choice they are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Alike {
    /// As far as anybody knows.
    Nothing,
    Base,
    Protein,
    Group,
}

/// Picks a meal, or `None` when no meal fits. `random` returns 0.0..1.0.
pub fn pick(candidates: &[Candidate], wish: &Wish, random: impl FnMut() -> f64) -> Option<i64> {
    pick_of(candidates, wish, |_| true, random)
}

/// Picks a meal to be offered next to others: one as unlike them as possible. The wish goes
/// before that, and so does what was not eaten or refused lately. `alike` says how much a
/// meal is like the most similar of the others.
pub fn pick_apart(
    candidates: &[Candidate],
    wish: &Wish,
    alike: impl Fn(i64) -> Alike,
    random: impl FnMut() -> f64,
) -> Option<i64> {
    let rest_days = rest_days_of(candidates, wish);
    let in_turn: Vec<&Candidate> = candidates
        .iter()
        .filter(|c| fits(c, wish) && is_fresh(c) && turn(c, wish, rest_days) >= WAITS_BELOW)
        .collect();
    let uses_up = wish.use_up && in_turn.iter().any(|c| c.uses_up > 0);
    let most_at_home = in_turn.iter().filter_map(|c| c.at_home).fold(0.0, f64::max);
    let enough = (most_at_home - FOR_A_CHANGE).max(LEAST_AT_HOME);
    let is_wanted = |c: &Candidate| {
        (!uses_up || c.uses_up > 0)
            && (wish.from_home == FromHome::Anything || c.at_home.is_some_and(|at| at >= enough))
    };
    let good: HashSet<i64> = in_turn
        .into_iter()
        .filter(|c| is_wanted(c))
        .map(|c| c.meal_id)
        .collect();
    match good.iter().map(|id| alike(*id)).min() {
        Some(least) => pick_of(
            candidates,
            wish,
            |c| good.contains(&c.meal_id) && alike(c.meal_id) == least,
            random,
        ),
        None => pick(candidates, wish, random),
    }
}

/// How soon a meal may come again. What is first goes before the others.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Turn {
    Now,
    /// It was eaten or refused lately, or it is like the dinners around.
    Later,
    /// It is in the plan a few days before or after.
    Repeat,
}

/// Every meal that fits the wish.
pub fn turns(candidates: &[Candidate], wish: &Wish) -> Vec<(i64, Turn)> {
    let rest_days = rest_days_of(candidates, wish);
    let turn_of = |c: &Candidate| match is_fresh(c) {
        false => Turn::Repeat,
        true if turn(c, wish, rest_days) < WAITS_BELOW => Turn::Later,
        true => Turn::Now,
    };
    let fitting = candidates.iter().filter(|c| fits(c, wish));
    fitting.map(|c| (c.meal_id, turn_of(c))).collect()
}

/// Picks one of the meals that are `allowed`.
fn pick_of(
    candidates: &[Candidate],
    wish: &Wish,
    allowed: impl Fn(&Candidate) -> bool,
    mut random: impl FnMut() -> f64,
) -> Option<i64> {
    let rest_days = rest_days_of(candidates, wish);
    let fitting = || candidates.iter().filter(|c| fits(c, wish) && allowed(c));
    let mut pool: Vec<&Candidate> = fitting().filter(|c| is_fresh(c)).collect();
    if pool.is_empty() {
        pool = fitting().collect();
    }
    if wish.no_long && pool.iter().any(|c| !c.too_long) {
        pool.retain(|c| !c.too_long);
    }
    if wish.from_home != FromHome::Anything {
        let best = best_at_home(&pool, wish, rest_days);
        if !best.is_empty() || wish.from_home == FromHome::Only {
            pool = best;
        }
    }

    let weights: Vec<f64> = pool.iter().map(|c| weight(c, wish, rest_days)).collect();
    let mut left = random() * weights.iter().sum::<f64>();
    for (candidate, weight) in pool.iter().zip(&weights) {
        left -= weight;
        if left < 0.0 {
            return Some(candidate.meal_id);
        }
    }
    pool.last().map(|c| c.meal_id)
}

/// Those with most of their foods at home. Whatever has to wait comes only after all
/// the others.
fn best_at_home<'a>(pool: &[&'a Candidate], wish: &Wish, rest_days: f64) -> Vec<&'a Candidate> {
    let rank = |candidate: &Candidate| {
        let share = candidate.at_home.filter(|share| *share >= LEAST_AT_HOME)?;
        let long = if candidate.too_long { TOO_LONG } else { 1.0 };
        let chance = turn(candidate, wish, rest_days) * long;
        Some((chance >= WAITS_BELOW, share))
    };
    let ranked = pool.iter().filter_map(|c| Some((rank(c)?, *c)));
    let mut best: Vec<&Candidate> = Vec::new();
    let mut highest = (false, 0.0);
    for (rank, candidate) in ranked {
        if best.is_empty() || rank > highest {
            best.clear();
            highest = rank;
        }
        if rank == highest {
            best.push(candidate);
        }
    }
    best
}

/// How many meals can be picked without a repeat.
pub fn choice(candidates: &[Candidate], wish: &Wish) -> usize {
    candidates
        .iter()
        .filter(|c| fits(c, wish) && is_fresh(c))
        .count()
}

pub fn fitting(candidates: &[Candidate], wish: &Wish) -> usize {
    candidates.iter().filter(|c| fits(c, wish)).count()
}

/// The meal that fits when no other does.
pub fn only_fitting(candidates: &[Candidate], wish: &Wish) -> Option<i64> {
    let mut fitting = candidates.iter().filter(|c| fits(c, wish));
    let first = fitting.next()?;
    fitting.next().is_none().then_some(first.meal_id)
}

fn is_fresh(candidate: &Candidate) -> bool {
    candidate
        .nearest_days
        .is_none_or(|days| days >= REPEAT_GAP_DAYS)
}

fn fits(candidate: &Candidate, wish: &Wish) -> bool {
    !wish.exclude.contains(&candidate.meal_id) && suits(candidate, wish)
}

/// The same for a meal that may be turned down already.
fn suits(candidate: &Candidate, wish: &Wish) -> bool {
    (candidate.kids_eat || !wish.for_kids)
        // A meal without a time is allowed (and says so in the app), otherwise
        // a list of bare names would never offer anything.
        && match (candidate.minutes, wish.max_minutes) {
            (Some(minutes), Some(limit)) => minutes <= limit,
            _ => true,
        }
}

/// How many days an eaten meal rests when so many meals suit the evening: 0.7
/// for each, from one week to six. So it is 14 days with 20 meals, three weeks
/// with 30 and six with 60.
fn rest_days(suitable: usize) -> f64 {
    (REST_PER_MEAL * suitable as f64)
        .clamp(f64::from(REPEAT_GAP_DAYS), f64::from(LONGEST_REST_DAYS))
}

fn rest_days_of(candidates: &[Candidate], wish: &Wish) -> f64 {
    rest_days(candidates.iter().filter(|c| suits(c, wish)).count())
}

/// What is left of the chance of a meal because of the dinners around, of what was refused
/// and of the season.
fn turn(candidate: &Candidate, wish: &Wish, rest_days: f64) -> f64 {
    rest(candidate, wish, rest_days)
        * variety(candidate)
        * refusal(candidate, rest_days)
        * season(candidate)
}

fn season(candidate: &Candidate) -> f64 {
    match candidate.out_of_season {
        true if is_wanted(candidate) => OUT_OF_SEASON_BUT_WANTED,
        true => OUT_OF_SEASON,
        false => 1.0,
    }
}

/// Did the household say something for it?
fn is_wanted(candidate: &Candidate) -> bool {
    candidate.liked || candidate.uses_up > 0
}

/// What is left of the chance of a meal that is near in the plan.
fn rest(candidate: &Candidate, wish: &Wish, rest_days: f64) -> f64 {
    // Whoever cooks from what is at home puts up with an earlier repeat.
    let from_home = wish.from_home != FromHome::Anything || wish.use_up;
    // The end of the rest is not sharp: a half at 92 % of it, 2 % at 60 %.
    let impatience = if from_home { 1 } else { 8 };
    candidate.nearest_days.map_or(1.0, |days| {
        (f64::from(days) / rest_days)
            .powi(impatience)
            .clamp(EATEN_JUST_NOW, 1.0)
    })
}

/// The same for one that is like the dinners around, more than it should ever be.
fn variety(candidate: &Candidate) -> f64 {
    let is_similar = candidate
        .similar_days
        .is_some_and(|days| days < SIMILAR_GAP_DAYS);
    [
        (is_similar, TOO_SIMILAR),
        (candidate.same_base, SAME_BASE),
        (candidate.protein_too_often, PROTEIN_TOO_OFTEN),
    ]
    .iter()
    .filter(|(is_alike, _)| *is_alike)
    .map(|(_, left)| left)
    .product()
}

/// The same for one that was refused.
fn refusal(candidate: &Candidate, rest_days: f64) -> f64 {
    let power = REFUSED_POWER * rest_days / f64::from(LONGEST_REST_DAYS);
    (1.0 - REFUSED * candidate.refused).powf(power)
}

fn weight(candidate: &Candidate, wish: &Wish, rest_days: f64) -> f64 {
    let rest = rest(candidate, wish, rest_days);
    let unknown_time = wish.max_minutes.is_some() && candidate.minutes.is_none();
    let time = if unknown_time { 0.5 } else { 1.0 };
    let use_up = match candidate.uses_up {
        0 if !wish.use_up => 1.0,
        // The food does not make the evening any longer.
        _ if !wish.use_up && candidate.too_long => 1.0,
        _ if !wish.use_up => USES_UP,
        // Still possible, once the others are turned down.
        0 => 1e-12,
        _ if candidate.too_long => 1.0,
        foods => (foods * foods) as f64,
    };
    let missed_days = (candidate.missed_days - LONGEST_REST_DAYS).max(0);
    let missed = match candidate.out_of_season && !is_wanted(candidate) {
        true => 1.0,
        false => (1.0 + f64::from(missed_days) / MISSED_DAYS).min(MOST_MISSED),
    };
    let liked = if candidate.liked && rest >= 1.0 {
        LIKED
    } else {
        1.0
    };
    // The longer it is missed the less that matters. Some households only plan
    // working days, and it would never come there.
    let long = if candidate.too_long {
        (TOO_LONG * missed).min(1.0)
    } else {
        1.0
    };
    let protein = if candidate.same_protein && !candidate.protein_too_often {
        SAME_PROTEIN
    } else {
        1.0
    };
    rest * variety(candidate)
        * protein
        * refusal(candidate, rest_days)
        * season(candidate)
        * candidate.lean
        * missed
        * liked
        * long
        * time
        * use_up
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meal(meal_id: i64) -> Candidate {
        Candidate {
            meal_id,
            minutes: Some(30),
            kids_eat: true,
            nearest_days: None,
            similar_days: None,
            same_base: false,
            same_protein: false,
            protein_too_often: false,
            missed_days: 0,
            refused: 0.0,
            liked: false,
            too_long: false,
            out_of_season: false,
            lean: 1.0,
            at_home: None,
            uses_up: 0,
        }
    }

    /// Everything `pick` can return for these inputs.
    fn reachable(candidates: &[Candidate], wish: &Wish) -> HashSet<i64> {
        (0..1000)
            .filter_map(|step| pick(candidates, wish, || f64::from(step) / 1000.0))
            .collect()
    }

    #[test]
    fn respects_kids_time_and_refusals() {
        let candidates = [
            Candidate {
                kids_eat: false,
                ..meal(1)
            },
            Candidate {
                minutes: Some(90),
                ..meal(2)
            },
            meal(3),
            meal(4),
        ];
        let wish = Wish {
            for_kids: true,
            max_minutes: Some(45),
            exclude: HashSet::from([4]),
            ..Wish::default()
        };
        assert_eq!(reachable(&candidates, &wish), HashSet::from([3]));
    }

    #[test]
    fn repeats_within_a_week_only_without_a_choice() {
        let recent = Candidate {
            nearest_days: Some(2),
            ..meal(1)
        };
        let wish = Wish::default();
        assert_eq!(
            reachable(&[recent.clone(), meal(2)], &wish),
            HashSet::from([2])
        );
        assert_eq!(reachable(&[recent], &wish), HashSet::from([1]));
    }

    /// The order the meals come in when each is refused.
    fn order(candidates: &[Candidate], wish: &Wish) -> Vec<i64> {
        let mut wish = wish.clone();
        let mut order = Vec::new();
        while let Some(meal) = pick(candidates, &wish, || 0.5) {
            order.push(meal);
            wish.exclude.insert(meal);
        }
        order
    }

    #[test]
    fn for_a_change_a_little_less_may_be_at_home() {
        let with = |meal_id, share| Candidate {
            at_home: Some(share),
            ..meal(meal_id)
        };
        let wish = Wish {
            from_home: FromHome::Only,
            ..Wish::default()
        };
        // The one with everything at home is like the dinner that is offered already.
        let alike = |id| match id {
            1 => Alike::Group,
            _ => Alike::Nothing,
        };
        let next = |other| pick_apart(&[with(1, 1.0), with(2, other)], &wish, alike, || 0.0);
        assert_eq!(next(0.76), Some(2));
        assert_eq!(next(0.74), Some(1));
    }

    #[test]
    fn from_what_is_at_home_the_best_comes_first() {
        let with = |meal_id, share| Candidate {
            at_home: Some(share),
            ..meal(meal_id)
        };
        let candidates = [
            with(1, 0.2),
            meal(2),
            with(3, 0.5),
            with(4, 6.0 / 9.0),
            with(5, 1.0),
            Candidate {
                kids_eat: false,
                ..with(6, 0.9)
            },
            Candidate {
                minutes: Some(90),
                ..with(7, 0.9)
            },
            // Refused lately, eaten lately, the same base again and a long one.
            Candidate {
                refused: 1.0,
                ..with(8, 0.95)
            },
            Candidate {
                nearest_days: Some(REPEAT_GAP_DAYS - 1),
                ..with(9, 0.8)
            },
            Candidate {
                same_base: true,
                ..with(10, 0.7)
            },
            Candidate {
                too_long: true,
                ..with(11, 0.6)
            },
        ];
        let only = Wish {
            for_kids: true,
            max_minutes: Some(45),
            from_home: FromHome::Only,
            ..Wish::default()
        };
        assert_eq!(order(&candidates, &only), [5, 4, 3, 8, 10, 11]);
        // Whatever the dice say.
        assert_eq!(reachable(&candidates, &only), HashSet::from([5]));
        // A week is planned to its end, also when nothing is at home any more.
        let rather = Wish {
            from_home: FromHome::Rather,
            ..only
        };
        let all = order(&candidates, &rather);
        assert_eq!(all[..6], [5, 4, 3, 8, 10, 11]);
        assert_eq!(all.len(), 9);
    }

    #[test]
    fn a_plan_nobody_looks_at_has_no_long_meal_when_there_is_another() {
        let long = Candidate {
            too_long: true,
            ..meal(1)
        };
        let recent = Candidate {
            nearest_days: Some(2),
            ..meal(3)
        };
        let wish = Wish {
            no_long: true,
            ..Wish::default()
        };
        let candidates = [long.clone(), meal(2), recent.clone()];
        assert_eq!(reachable(&candidates, &wish), HashSet::from([2]));
        // A meal of the day before yesterday is no other one.
        let candidates = [long.clone(), recent.clone()];
        assert_eq!(reachable(&candidates, &wish), HashSet::from([1]));
        // When all were eaten lately, it still is one that does not take long.
        let long_and_recent = Candidate {
            nearest_days: Some(2),
            ..long
        };
        let candidates = [long_and_recent, recent];
        assert_eq!(reachable(&candidates, &wish), HashSet::from([3]));
    }

    #[test]
    fn food_to_be_used_up_wins_over_many_other_meals() {
        let using = Candidate {
            uses_up: 1,
            minutes: None,
            nearest_days: Some(REPEAT_GAP_DAYS),
            ..meal(200)
        };
        let mut candidates: Vec<Candidate> = (1..200).map(meal).collect();
        candidates.push(using);
        let wish = Wish {
            use_up: true,
            max_minutes: Some(30),
            ..Wish::default()
        };
        let wins = (0..100)
            .filter(|step| pick(&candidates, &wish, || f64::from(*step) / 100.0) == Some(200))
            .count();
        assert!(wins >= 99, "{wins}");
        // Turned down, it leaves the others.
        let refused = Wish {
            exclude: HashSet::from([200]),
            ..wish
        };
        assert_eq!(reachable(&candidates, &refused).len(), 199);
    }

    /// How often of 1000 times the first of the meals is picked.
    fn wins(candidates: &[Candidate]) -> usize {
        (0..1000)
            .filter(|step| {
                pick(candidates, &Wish::default(), || f64::from(*step) / 1000.0)
                    == Some(candidates[0].meal_id)
            })
            .count()
    }

    #[test]
    fn a_similar_or_refused_meal_waits_but_does_not_disappear() {
        let similar = Candidate {
            similar_days: Some(SIMILAR_GAP_DAYS - 1),
            ..meal(1)
        };
        assert!(wins(&[similar.clone(), meal(2)]) <= 1);
        assert_eq!(wins(&[similar]), 1000);
        let later = Candidate {
            similar_days: Some(SIMILAR_GAP_DAYS),
            ..meal(1)
        };
        assert_eq!(wins(&[later, meal(2)]), 500);

        let refused = |refused| Candidate { refused, ..meal(1) };
        assert!((60..100).contains(&wins(&[refused(1.0), meal(2)])));
        assert!((330..400).contains(&wins(&[refused(0.5), meal(2)])));
        assert_eq!(wins(&[refused(1.0)]), 1000);

        let monotonous = Candidate {
            same_base: true,
            same_protein: true,
            ..meal(1)
        };
        assert!((5..15).contains(&wins(&[monotonous, meal(2)])));
        let too_often = Candidate {
            protein_too_often: true,
            ..meal(1)
        };
        assert!((15..25).contains(&wins(&[too_often.clone(), meal(2)])));
        assert_eq!(wins(&[too_often]), 1000);
    }

    #[test]
    fn liked_meals_come_more_often_and_long_ones_seldom() {
        let liked = Candidate {
            liked: true,
            ..meal(1)
        };
        assert_eq!(wins(&[liked.clone(), meal(2)]), 834);
        // Not again right after it was eaten.
        let eaten = Candidate {
            nearest_days: Some(8),
            ..liked
        };
        let mut many: Vec<Candidate> = (2..=60).map(meal).collect();
        many.insert(0, eaten);
        assert!(wins(&many) <= 1);

        let missed = |missed_days| Candidate {
            missed_days,
            ..meal(1)
        };
        assert_eq!(wins(&[missed(LONGEST_REST_DAYS), meal(2)]), 500);
        assert_eq!(wins(&[missed(LONGEST_REST_DAYS + 90), meal(2)]), 667);
        assert_eq!(wins(&[missed(5000), meal(2)]), 834);

        let long = Candidate {
            too_long: true,
            ..meal(1)
        };
        assert!((80..100).contains(&wins(&[long.clone(), meal(2)])));
        assert_eq!(wins(&[long]), 1000);
        let using = Candidate {
            uses_up: 1,
            ..meal(1)
        };
        assert!((880..900).contains(&wins(&[using.clone(), meal(2)])));
        // Food to be used up makes no time for a long meal.
        let long_using = Candidate {
            too_long: true,
            ..using
        };
        assert!((80..100).contains(&wins(&[long_using.clone(), meal(2)])));
        // Not even when it is what they ask for, as long as a shorter one does it.
        let wish = Wish {
            use_up: true,
            ..Wish::default()
        };
        let of_three = Candidate {
            uses_up: 3,
            ..long_using
        };
        let short = Candidate {
            uses_up: 1,
            ..meal(2)
        };
        let long_wins = |others: &[Candidate]| {
            let candidates = [std::slice::from_ref(&of_three), others].concat();
            let is_long =
                |step: &i32| pick(&candidates, &wish, || f64::from(*step) / 1000.0) == Some(1);
            (0..1000).filter(is_long).count()
        };
        assert!((80..100).contains(&long_wins(&[short])));
        assert_eq!(long_wins(&[meal(2)]), 1000);
    }

    #[test]
    fn out_of_season_only_what_the_household_said_helps() {
        let out = Candidate {
            out_of_season: true,
            ..meal(1)
        };
        assert_eq!(wins(&[out.clone(), meal(2)]), 20);
        let missed = Candidate {
            missed_days: 5000,
            ..out.clone()
        };
        assert_eq!(wins(&[missed, meal(2)]), 20);
        assert_eq!(wins(std::slice::from_ref(&out)), 1000);
        // It still comes more often than a meal nobody said anything about.
        let liked = Candidate {
            liked: true,
            ..out.clone()
        };
        assert_eq!(wins(&[liked.clone(), meal(2)]), 715);
        let using = Candidate { uses_up: 1, ..out };
        assert_eq!(wins(&[using, meal(2)]), 800);
        // And it is one to be offered among others.
        let turn = turns(&[liked, meal(2)], &Wish::default())[0].1;
        assert_eq!(turn, Turn::Now);
    }

    #[test]
    fn the_time_of_the_year_changes_the_chance_a_little() {
        let leaning = |lean| Candidate { lean, ..meal(1) };
        assert_eq!(wins(&[leaning(1.5), meal(2)]), 600);
        assert_eq!(wins(&[leaning(1.0 / 1.5), meal(2)]), 400);
        // Nobody waits for the summer when there is nothing else.
        assert_eq!(wins(&[leaning(0.1)]), 1000);
        let turn = turns(&[leaning(0.1)], &Wish::default())[0].1;
        assert_eq!(turn, Turn::Now);
    }

    #[test]
    fn the_larger_the_choice_the_longer_a_meal_rests() {
        assert_eq!(rest_days(0), 7.0);
        assert_eq!(rest_days(10), 7.0);
        assert!((rest_days(20) - 14.0).abs() < 1e-9);
        assert!((rest_days(30) - 21.0).abs() < 1e-9);
        assert_eq!(rest_days(60), 42.0);
        assert_eq!(rest_days(1000), 42.0);

        let eaten = |days| Candidate {
            nearest_days: Some(days),
            ..meal(1)
        };
        let refused_before = |days: i32| Candidate {
            refused: (1.0 - f64::from(days) / 48.0).powi(2),
            ..meal(1)
        };
        // Of its fair share, in percent.
        let share = |candidate: Candidate, others: i64| {
            let mut candidates = vec![candidate];
            candidates.extend((2..=others).map(meal));
            let wins = (0..20_000)
                .filter(|step| {
                    let random = || f64::from(*step) / 20_000.0;
                    pick(&candidates, &Wish::default(), random) == Some(1)
                })
                .count();
            wins as f64 * others as f64 / 200.0
        };
        assert!(share(eaten(15), 100) < 1.0);
        assert!(share(eaten(28), 100) < 10.0);
        assert!(share(eaten(42), 100) > 95.0);
        assert!(share(eaten(15), 20) > 95.0);
        assert!(share(refused_before(7), 100) < 2.0);
        assert!(share(refused_before(14), 100) < 10.0);
        assert!(share(refused_before(28), 100) > 30.0);
        assert!(share(refused_before(14), 10) > 40.0);
    }

    #[test]
    fn only_one_meal_fits() {
        let adults = Candidate {
            kids_eat: false,
            ..meal(1)
        };
        let family = Wish {
            for_kids: true,
            ..Wish::default()
        };
        let list = [adults, meal(2)];
        assert_eq!(only_fitting(&list, &family), Some(2));
        assert_eq!(only_fitting(&list, &Wish::default()), None);
        assert_eq!(only_fitting(&[], &family), None);
    }

    #[test]
    fn nothing_fits() {
        assert_eq!(pick(&[], &Wish::default(), || 0.5), None);
    }
}
