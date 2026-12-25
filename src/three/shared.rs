//! The same dinners on both phones: they decide together, so once somebody opens or sends
//! some for tonight, the other phone shows those as well, until other ones come instead of
//! them for both.
//!
//! They belong to the evening as it was planned then. Whatever is chosen, called off or
//! changed about it ends them, and so does the next day.

use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use super::{checked, offers, shown};
use crate::error::AppError;
use crate::offers::Suggestion;
use crate::planner::{SuggestRequest, find, refuse_past, revision};
use crate::store::{Numbered, Store, Who};

/// What the offers went by, for whoever looks at them on the other phone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct GoneBy {
    who: Who,
    max_minutes: Option<u32>,
    prefer_at_home: bool,
    use_up: bool,
    new_dishes: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Offered {
    /// The revision of today that they are for.
    day: i64,
    /// None once nobody is asked any more.
    meals: Vec<i64>,
    by: GoneBy,
    is_sent: bool,
    /// The evening was to be without meat then.
    is_meatless: bool,
}

/// Which ones there are, for a phone that may show them already.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Mark {
    pub number: i64,
    /// Somebody else was asked about them.
    pub is_sent: bool,
}

#[derive(Debug, Serialize)]
pub struct SharedThree {
    #[serde(flatten)]
    pub mark: Mark,
    #[serde(flatten)]
    by: GoneBy,
    pub offers: Vec<Suggestion>,
}

/// Somebody wants other dinners to choose from.
#[derive(Debug, Deserialize)]
pub struct Open {
    #[serde(flatten)]
    pub wish: SuggestRequest,
    /// The number of those on the screen. When the other phone was faster, both have what
    /// that one brought.
    pub instead_of: Option<i64>,
    /// These ones, that were there before.
    #[serde(default)]
    pub meals: Option<Vec<i64>>,
    #[serde(default)]
    pub is_sent: bool,
}

#[derive(Debug, Serialize)]
pub struct Opened {
    /// None when nothing fits; the ones from before stay for the other phone.
    pub three: Option<SharedThree>,
    /// They are not those that were asked for: the other phone was faster.
    pub is_others: bool,
}

fn current(store: &Store, today: Date) -> Result<Option<Numbered<Offered>>, AppError> {
    let day = revision(find(&store.plan()?, today));
    let is_meatless = store.is_meatless_evening(today)?;
    let is_open = |three: &Numbered<Offered>| {
        three.date == today
            && three.offered.day == day
            && three.offered.is_meatless == is_meatless
            && !three.offered.meals.is_empty()
    };
    Ok(store.shared_three()?.filter(is_open))
}

fn mark_of(three: &Numbered<Offered>) -> Mark {
    Mark {
        number: three.number,
        is_sent: three.offered.is_sent,
    }
}

pub fn mark(store: &Store, today: Date) -> Result<Option<Mark>, AppError> {
    Ok(current(store, today)?.as_ref().map(mark_of))
}

/// What both phones offer tonight, as it is now.
pub fn shared(store: &Store, today: Date) -> Result<Option<SharedThree>, AppError> {
    let three = current(store, today)?;
    let view = three.map(|three| view(store, &three, today)).transpose()?;
    Ok(view.filter(|view| !view.offers.is_empty()))
}

fn view(store: &Store, three: &Numbered<Offered>, today: Date) -> Result<SharedThree, AppError> {
    let Offered { meals, by, .. } = &three.offered;
    Ok(SharedThree {
        mark: mark_of(three),
        offers: shown(store, meals, by.who, today)?,
        by: by.clone(),
    })
}

/// Brings other dinners for both phones, unless the other one did so meanwhile. To be run
/// atomically.
pub fn open(
    store: &Store,
    ask: &Open,
    today: Date,
    random: impl FnMut() -> f64,
) -> Result<Opened, AppError> {
    let wish = &ask.wish;
    refuse_past(wish.date, today)?;
    if wish.date != today {
        return Err(AppError::invalid("Tři jídla se nabízejí jen na dnešek."));
    }
    if let Some(three) = shared(store, today)?
        && ask.instead_of != Some(three.mark.number)
    {
        return Ok(Opened {
            three: Some(three),
            is_others: true,
        });
    }
    let found = match &ask.meals {
        Some(meals) => shown(store, meals, wish.who, today)?,
        None => offers(store, wish, today, random)?,
    };
    if found.is_empty() {
        return Ok(Opened {
            three: None,
            is_others: false,
        });
    }
    let last = store.shared_three::<Offered>()?;
    let three = Numbered {
        number: last.map_or(0, |last| last.number) + 1,
        date: today,
        offered: Offered {
            day: revision(find(&store.plan()?, today)),
            meals: found.iter().map(|offer| offer.meal.id).collect(),
            by: GoneBy {
                who: wish.who,
                max_minutes: wish.max_minutes,
                prefer_at_home: wish.prefer_at_home,
                use_up: wish.use_up,
                new_dishes: wish.new_dishes,
            },
            is_sent: ask.is_sent,
            is_meatless: store.is_meatless_evening(today)?,
        },
    };
    checked(&three.offered.meals)?;
    store.set_shared_three(&three)?;
    Ok(Opened {
        three: Some(SharedThree {
            mark: mark_of(&three),
            by: three.offered.by,
            offers: found,
        }),
        is_others: false,
    })
}

/// Somebody else was asked about these. To be run atomically.
pub fn mark_sent(store: &Store, number: i64, today: Date) -> Result<(), AppError> {
    let three = current(store, today)?.filter(|three| three.number == number);
    let Some(mut three) = three else {
        return Err(AppError::conflict(
            "Poslaná jídla už se mezitím nenabízejí. Teď vidíte, co platí.",
        ));
    };
    three.offered.is_sent = true;
    store.set_shared_three(&three)
}

/// Nobody is asked about these any more; other ones stay. To be run atomically.
pub fn close(store: &Store, number: i64, today: Date) -> Result<(), AppError> {
    let three = current(store, today)?.filter(|three| three.number == number);
    let Some(mut three) = three else {
        return Ok(());
    };
    three.offered.meals.clear();
    store.set_shared_three(&three)
}

/// Whoever taps one of the three means one that both phones still offer. When the evening
/// `shown` changed since, that is another matter: whoever plans it says so.
pub fn refuse_gone(store: &Store, meal: i64, shown: i64, today: Date) -> Result<(), AppError> {
    let is_offered = current(store, today)?.is_some_and(|it| it.offered.meals.contains(&meal));
    if is_offered || shown != revision(find(&store.plan()?, today)) {
        return Ok(());
    }
    Err(AppError::conflict(format!(
        "Jídlo „{}“ už se mezitím na dnešek nenabízí, proto se nic nenaplánovalo. Teď vidíte, co platí.",
        store.meal(meal)?.data.name
    )))
}

#[cfg(test)]
mod tests;
