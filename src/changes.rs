//! Changes of the shopping as phones send them, also long after they were made:
//! a shop is a place without a signal.
//!
//! Each has a name given by the phone. One that comes again, because its answer
//! got lost, is not made twice. None is refused because something else happened
//! meanwhile: what was bought is bought, and a tick is taken back only by
//! somebody who saw it.

use std::collections::HashSet;

use jiff::ToSpan;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::amounts::Amounts;
use crate::dates::monday_of;
use crate::department::Department;
use crate::error::AppError;
use crate::own::{self, Known};
use crate::shopping;
use crate::store::{PANTRY_NAME_CHARS, Store};
use crate::text::whole_words;

/// No phone is without a connection for longer.
const REMEMBERED_DAYS: i64 = 90;
const MAX_ID_BYTES: usize = 64;
/// Longer than any line of a recipe that makes sense.
const MAX_KEY_BYTES: usize = 1000;

#[derive(Debug, Deserialize)]
struct Sent {
    id: String,
    #[serde(flatten)]
    change: Change,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum Change {
    /// Something to buy, written by hand.
    Add {
        text: String,
        #[serde(default)]
        known: Known,
    },
    Edit {
        ids: Vec<String>,
        text: String,
    },
    Remove {
        ids: Vec<String>,
    },
    /// A line was bought: what the dinners need of it and what was added.
    Tick {
        week: Date,
        #[serde(flatten)]
        seen: shopping::Seen,
        #[serde(default)]
        own: Vec<own::Seen>,
    },
    Untick {
        week: Date,
        key: String,
        /// Of the ticks somebody saw and takes back.
        marks: HashSet<String>,
    },
    /// From now on the food is in another department.
    Place {
        key: String,
        /// In place of the key, when the phone does not know it yet.
        #[serde(default)]
        name: String,
        department: Department,
    },
}

/// A change that cannot be made, now or later.
#[derive(Debug, Serialize)]
pub struct Refused {
    pub id: String,
    pub message: String,
}

/// Makes the changes one after another. One that is refused does not stop the
/// others.
pub fn make(store: &Store, changes: Vec<Value>, today: Date) -> Result<Vec<Refused>, AppError> {
    let mut refused = Vec::new();
    for change in changes {
        let id = change["id"].as_str().unwrap_or_default().to_owned();
        let made = read(change).and_then(|sent| {
            store.atomically(|store| {
                if store.note_change(&sent.id, today)? {
                    apply(store, sent, today)
                } else {
                    Ok(())
                }
            })
        });
        match made {
            Ok(()) => {}
            // The server is to blame: the phone keeps them all and tries again.
            Err(error @ (AppError::Db(_) | AppError::Internal(_))) => return Err(error),
            Err(error) => refused.push(Refused {
                id,
                message: error.to_string(),
            }),
        }
    }
    let oldest = today.saturating_sub(REMEMBERED_DAYS.days());
    store.atomically(|store| store.forget_changes_before(oldest))?;
    Ok(refused)
}

fn read(change: Value) -> Result<Sent, AppError> {
    let unknown =
        || AppError::invalid("Jedné změně z telefonu server nerozumí, zkus ji udělat znovu.");
    let mut sent: Sent = serde_json::from_value(change).map_err(|_| unknown())?;
    let is_short = |key: &str| key.len() <= MAX_KEY_BYTES;
    let is_sound = match &mut sent.change {
        Change::Add { .. } | Change::Edit { .. } | Change::Remove { .. } => true,
        Change::Tick { seen, own, .. } => {
            seen.name = whole_words(&seen.name, PANTRY_NAME_CHARS * 2);
            keep_sound(&mut seen.need);
            own.iter_mut()
                .filter_map(|wish| wish.amounts.as_mut())
                .for_each(keep_sound);
            is_short(&seen.key)
        }
        Change::Untick { key, .. } | Change::Place { key, .. } => is_short(key),
    };
    if !is_sound || !(1..=MAX_ID_BYTES).contains(&sent.id.len()) {
        return Err(unknown());
    }
    Ok(sent)
}

fn keep_sound(amounts: &mut Amounts) {
    amounts.retain(|_, amount| *amount > 0.0 && *amount < 1e9);
}

fn apply(store: &Store, sent: Sent, today: Date) -> Result<(), AppError> {
    let id = sent.id;
    match sent.change {
        Change::Add { text, known } => own::add_typed(store, &id, &text, &known, today),
        Change::Edit { ids, text } => own::edit(store, &ids, &text, today),
        Change::Remove { ids } => own::remove(store, &ids, today),
        Change::Tick { week, seen, own } => {
            own::tick(store, &seen.key, &seen.name, &own, &id)?;
            shopping::tick(store, monday_of(week), today, &seen, &id)
        }
        Change::Untick { week, key, marks } => {
            own::untick(store, &marks)?;
            shopping::untick(store, monday_of(week), today, &key, &marks)
        }
        Change::Place {
            key,
            name,
            department,
        } => {
            let key = match key.is_empty() {
                true => own::typed_key(&name)?,
                false => key,
            };
            store.place(&key, department.code())
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::own::put_away;
    use crate::shopping::{Item, list, stock_bought};
    use crate::store::{MealData, PlanDay, Settings, Who};

    /// A household and what its phones send, in a week from Monday 21 December
    /// 2026. It is Monday unless said otherwise.
    struct Home {
        store: Store,
        monday: Date,
        today: Date,
    }

    /// What is left on the list and what is in the basket, "name quantity".
    type Lines = (Vec<String>, Vec<String>);

    fn lines(to_buy: &[&str], basket: &[&str]) -> Lines {
        let owned = |lines: &[&str]| lines.iter().map(|line| (*line).to_owned()).collect();
        (owned(to_buy), owned(basket))
    }

    impl Home {
        fn new() -> Self {
            let monday = "2026-12-21".parse().expect("a date");
            let store = Store::in_memory().expect("in-memory database");
            let home = Settings {
                adults: 2,
                children: 2,
                child_eats_whole: true,
            };
            store.set_settings(&home).expect("set");
            Self {
                store,
                monday,
                today: monday,
            }
        }

        fn day(&self, offset: i32) -> Date {
            self.monday + offset.days()
        }

        /// Plans a dinner for four, or none.
        fn plan(&self, offset: i32, ingredients: Option<&str>) {
            let meal_id = ingredients.map(|ingredients| {
                let count = self.store.counts().expect("counts").meals;
                let meal = MealData {
                    name: format!("Jídlo {count}"),
                    servings: 4,
                    minutes: None,
                    kids_eat: true,
                    ingredients: ingredients.to_owned(),
                    steps: String::new(),
                };
                self.store.add_meal(&meal).expect("added")
            });
            let plan = self.store.plan().expect("a plan");
            let date = self.day(offset);
            let before = plan.iter().find(|day| day.date == date);
            let day = PlanDay {
                date,
                who: if meal_id.is_some() {
                    Who::Family
                } else {
                    Who::Nobody
                },
                meal_id,
                revision: before.map_or(0, |day| day.revision),
            };
            self.store.set_day(&day).expect("planned");
        }

        fn items(&self) -> Vec<Item> {
            list(&self.store, self.monday, self.today)
                .expect("a list")
                .items
        }

        fn lines(&self) -> Lines {
            let mut lines = Lines::default();
            for item in self.items().into_iter().filter(|item| !item.at_home) {
                let words = [Some(item.name), item.quantity];
                let line = words.into_iter().flatten().collect::<Vec<_>>().join(" ");
                if item.bought {
                    &mut lines.1
                } else {
                    &mut lines.0
                }
                .push(line);
            }
            lines
        }

        /// The line as a phone shows it now.
        fn shown(&self, name: &str) -> Value {
            let items = self.items().into_iter().filter(|item| !item.at_home);
            let mut found: Vec<Item> = items.filter(|item| item.name == name).collect();
            json!(found.remove(0))
        }

        fn send(&self, change: Value) {
            let refused = make(&self.store, vec![change], self.today).expect("made");
            assert!(refused.is_empty(), "{refused:?}");
        }

        fn add(&self, id: &str, text: &str) {
            let stamp = self.store.last_change().expect("a number");
            self.send(
                json!({ "id": id, "kind": "add", "text": text, "known": { "stamp": stamp } }),
            );
        }

        fn put_away(&self, keys: &[&str]) {
            let keys = keys.iter().map(|key| (*key).to_owned()).collect();
            stock_bought(&self.store, self.monday, self.today, &keys).expect("moved");
            let own = self.items().into_iter().filter(|item| item.bought);
            let own = own.flat_map(|item| item.own).flat_map(|wish| wish.ids);
            put_away(&self.store, &own.collect()).expect("put away");
        }

        fn at_home(&self) -> Vec<String> {
            let foods = self.store.pantry().expect("a pantry").into_iter();
            foods.map(|food| food.name).collect()
        }
    }

    /// What a phone sends when somebody ticks the line it shows.
    fn tick(id: &str, shown: &Value) -> Value {
        json!({
            "id": id, "kind": "tick", "week": "2026-12-21", "key": shown["key"],
            "name": shown["name"], "need": shown["need"], "days": shown["days"],
            "own": shown["own"], "already": shown["already"],
        })
    }

    fn untick(id: &str, shown: &Value, marks: &[&str]) -> Value {
        json!({ "id": id, "kind": "untick", "week": "2026-12-21", "key": shown["key"], "marks": marks })
    }

    #[test]
    fn a_change_sent_again_is_not_made_twice() {
        let home = Home::new();
        home.add("a", "mléko 2 l");
        home.add("a", "mléko 2 l");
        assert_eq!(home.lines(), lines(&["mléko 2 l"], &[]));
        let bought = tick("b", &home.shown("mléko"));
        home.send(bought.clone());
        home.send(untick("c", &home.shown("mléko"), &["b"]));
        // The answer to the tick got lost; the untick is newer.
        home.send(bought);
        assert_eq!(home.lines(), lines(&["mléko 2 l"], &[]));
    }

    #[test]
    fn own_things_and_the_same_food_for_a_dinner_are_one_line() {
        let home = Home::new();
        home.plan(1, Some("500 ml mléko\n2 lžíce cukr\n125 g máslo"));
        home.add("a", "Mléka 2 l");
        home.add("b", "papírové utěrky");
        home.add("c", "máslo");
        home.add("d", "cukr 1 kg");
        home.add("e", "vejce 2x");
        assert_eq!(
            home.lines().0,
            [
                "cukr 1 kg + trochu",
                "máslo 130 g a víc",
                "mléko 2,5 l",
                "papírové utěrky",
                "vejce 2×"
            ]
        );
        // Two people thought of the same; one of them of more.
        home.add("f", "mléko 2l");
        home.add("g", "mléko 1 l");
        assert_eq!(home.shown("mléko")["quantity"], "3,5 l");

        for (at, name) in ["mléko", "papírové utěrky"].iter().enumerate() {
            home.send(tick(&format!("tick{at}"), &home.shown(name)));
        }
        assert_eq!(home.lines().1, ["mléko 3,5 l", "papírové utěrky"]);
        // Only what a dinner needs gets home; the rest just leaves the list.
        home.put_away(&["mlek"]);
        assert_eq!(home.lines().1, [""; 0]);
        assert_eq!(home.at_home(), ["mléko"]);
        let items = home.items();
        let milk: Vec<&Item> = items.iter().filter(|item| item.key == "mlek").collect();
        assert_eq!((milk.len(), milk[0].at_home), (1, true));
        // More of it is another line.
        home.add("h", "mléko");
        assert!(home.lines().0.contains(&"mléko".to_owned()));
    }

    #[test]
    fn only_who_saw_a_tick_takes_it_back() {
        let home = Home::new();
        home.plan(1, Some("300 g rýže"));
        home.add("a", "mléko");
        for name in ["rýže", "mléko"] {
            let shown = home.shown(name);
            // Both phones buy it, the second one without a connection.
            home.send(tick(&format!("{name} 1"), &shown));
            home.send(tick(&format!("{name} 2"), &shown));
            // The second one ticked and unticked it: the first one has it.
            home.send(untick(
                &format!("{name} 3"),
                &shown,
                &[&format!("{name} 2")],
            ));
            assert!(home.lines().1.iter().any(|line| line.starts_with(name)));
            home.send(untick(
                &format!("{name} 4"),
                &shown,
                &[&format!("{name} 1")],
            ));
            assert!(!home.lines().1.iter().any(|line| line.starts_with(name)));
        }
    }

    #[test]
    fn a_late_tick_leaves_the_rest_to_be_bought() {
        let home = Home::new();
        home.plan(1, Some("300 g mouka"));
        let shown = home.shown("mouka");
        // Somebody plans one more dinner meanwhile.
        home.plan(3, Some("250 g mouka"));
        home.send(tick("a", &shown));
        assert_eq!(home.lines(), lines(&["mouka 250 g"], &["mouka 300 g"]));
        // The same on the other phone changes nothing.
        home.send(tick("b", &shown));
        assert_eq!(home.lines(), lines(&["mouka 250 g"], &["mouka 300 g"]));
        // What was bought can be put away; the second dinner still needs its own.
        home.put_away(&["mouk"]);
        assert_eq!(home.lines(), lines(&["mouka 250 g"], &[]));
        home.send(tick("c", &home.shown("mouka")));
        home.put_away(&["mouk"]);
        assert_eq!(home.lines(), lines(&[], &[]));

        // Not enough for a single dinner: it waits for the rest.
        home.plan(4, Some("2 cibule"));
        let shown = home.shown("cibule");
        home.plan(4, Some("3 cibule"));
        home.send(tick("d", &shown));
        assert_eq!(home.lines(), lines(&["cibule 1×"], &["cibule 2×"]));
        home.put_away(&["cibul"]);
        assert_eq!(home.lines(), lines(&["cibule 1×"], &["cibule 2×"]));
        home.send(tick("e", &home.shown("cibule")));
        assert_eq!(home.lines(), lines(&[], &["cibule 3×"]));
    }

    #[test]
    fn what_no_dinner_needs_any_more_is_bought_all_the_same() {
        let mut home = Home::new();
        home.plan(3, Some("1 brokolice"));
        let shown = home.shown("brokolice");
        home.plan(3, None);
        assert_eq!(home.lines(), lines(&[], &[]));
        home.send(tick("a", &shown));
        assert_eq!(home.lines().1, ["brokolice"]);
        home.put_away(&["brokolic"]);
        // It waits for another dinner.
        home.plan(5, Some("1 brokolice"));
        assert_eq!(home.lines(), lines(&[], &[]));

        // The dinner moved to another day: it is bought for that one.
        home.plan(4, Some("1 pórek"));
        let shown = home.shown("pórek");
        home.plan(4, None);
        home.plan(6, Some("1 pórek"));
        home.today = home.day(5);
        home.send(tick("b", &shown));
        assert_eq!(home.lines().1, ["pórek 1×"]);
    }

    #[test]
    fn what_the_other_phone_put_away_is_not_bought_for_another_dinner() {
        let mut home = Home::new();
        home.plan(1, Some("300 g rýže"));
        home.add("own", "rohlíky 10 ks");
        let (rice, rolls) = (home.shown("rýže"), home.shown("rohlíky"));
        home.send(tick("a", &rice));
        home.send(tick("b", &rolls));
        home.put_away(&["ryz"]);
        home.plan(3, Some("200 g rýže"));
        home.send(tick("c", &rice));
        home.send(tick("d", &rolls));
        assert_eq!(home.lines(), lines(&["rýže 200 g"], &[]));

        // Bought for Thursday, and only the day after the phone could tell.
        let shown = home.shown("rýže");
        home.today = home.day(4);
        home.plan(5, Some("200 g rýže"));
        home.send(tick("e", &shown));
        assert_eq!(home.lines(), lines(&["rýže 200 g"], &[]));
    }

    #[test]
    fn wishes_changed_while_somebody_bought_them() {
        let home = Home::new();
        for (id, text) in [
            ("a", "mléko 2 l"),
            ("b", "kečup"),
            ("c", "sýr 1 ks"),
            ("d", "džus"),
        ] {
            home.add(id, text);
        }
        let shown = ["mléko", "kečup", "sýr", "džus"].map(|name| home.shown(name));
        let edit = |id: &str, own: &str, text: &str| {
            home.send(json!({ "id": id, "kind": "edit", "ids": [own], "text": text }));
        };
        edit("e", "a", "mléko 3 l");
        home.send(json!({ "id": "f", "kind": "remove", "ids": ["b"] }));
        edit("g", "c", "tvaroh");
        for (at, shown) in shown.iter().enumerate() {
            home.send(tick(&format!("tick{at}"), shown));
        }
        assert_eq!(
            home.lines(),
            lines(
                &["mléko 1 l", "tvaroh"],
                &["džus", "kečup", "mléko 2 l", "sýr 1×"]
            )
        );
        // What is in the basket is not edited or removed from another phone.
        edit("h", "d", "džus 5 l");
        home.send(json!({ "id": "i", "kind": "remove", "ids": ["d"] }));
        assert!(home.lines().1.contains(&"džus".to_owned()));
        // One that was removed and edited is wanted.
        home.send(json!({ "id": "j", "kind": "remove", "ids": ["a"] }));
        edit("k", "a", "mléko 4 l");
        assert_eq!(home.lines().0, ["mléko 4 l", "tvaroh"]);
    }

    #[test]
    fn the_same_wish_that_another_phone_bought_meanwhile_is_fulfilled() {
        let home = Home::new();
        let stamp = home.store.last_change().expect("a number");
        let add = |id: &str, sent: &[&str]| {
            home.send(json!({
                "id": id, "kind": "add", "text": "mléko", "known": { "stamp": stamp, "sent": sent }
            }));
        };
        // One phone adds and buys it, the other one knew nothing and adds it too.
        add("a", &[]);
        home.send(tick("b", &home.shown("mléko")));
        add("c", &[]);
        assert_eq!(home.lines(), lines(&[], &["mléko"]));
        // Who did buy it wants more.
        add("d", &["b"]);
        assert_eq!(home.lines(), lines(&["mléko"], &["mléko"]));

        // Or the wish of the other one comes first.
        home.add("e", "chleba");
        let shown = json!({
            "key": "chleb", "name": "chleba", "need": {}, "days": [],
            "own": [{ "ids": ["f"], "amounts": {} }]
        });
        home.add("f", "chleba");
        home.send(tick("g", &shown));
        assert_eq!(home.lines(), lines(&["mléko"], &["chleba", "mléko"]));
    }

    #[test]
    fn a_thing_stays_in_the_department_somebody_put_it_to() {
        let home = Home::new();
        home.add("a", "granule");
        home.plan(1, Some("2 mrkve"));
        assert_eq!(home.shown("granule")["department"], "other");
        for (id, name, key) in [("b", "granule", "granul"), ("c", "mrkve", "mrkv")] {
            home.send(json!({ "id": id, "kind": "place", "key": key, "department": "drinks" }));
            assert_eq!(home.shown(name)["department"], "drinks");
        }
    }

    #[test]
    fn a_phone_without_a_connection_works_with_what_it_has_just_added() {
        let home = Home::new();
        home.plan(1, Some("500 ml mléko"));
        let own = json!([{ "ids": ["a"], "amounts": null }]);
        let ticked = json!({ "key": "", "name": "Mléko 2 l", "need": {}, "days": [], "own": own });
        home.add("a", "Mléko 2 l");
        home.send(tick("b", &ticked));
        assert_eq!(home.lines(), lines(&["mléko 500 ml"], &["Mléko 2 l"]));
        home.send(untick("c", &ticked, &["b"]));
        assert_eq!(home.lines(), lines(&["mléko 2,5 l"], &[]));

        home.add("d", "granule 2 ks");
        home.send(json!({
            "id": "e", "kind": "place", "key": "", "name": "granule 2 ks", "department": "household"
        }));
        assert_eq!(home.shown("granule")["department"], "household");
    }

    #[test]
    fn a_broken_change_does_not_hold_up_the_others() {
        let home = Home::new();
        let long = "a".repeat(81);
        let refused = make(
            &home.store,
            vec![
                json!({ "id": "a", "kind": "dance" }),
                json!("nonsense"),
                json!({ "id": "", "kind": "add", "text": "mléko" }),
                json!({ "id": "b", "kind": "add", "text": "  " }),
                json!({ "id": "c", "kind": "add", "text": long }),
                json!({ "id": "d", "kind": "place", "key": "mlek", "department": "moon" }),
                json!({ "id": "e", "kind": "add", "text": "mléko" }),
            ],
            home.today,
        );
        assert_eq!(refused.expect("made").len(), 6);
        assert_eq!(home.lines().0, ["mléko"]);
    }

    #[test]
    fn names_are_offered_again_unless_they_were_a_mistake() {
        let home = Home::new();
        home.add("a", "mléko 2 l");
        home.add("b", "mléko");
        home.add("c", "kefír");
        home.add("d", "rohlýky");
        home.send(json!({ "id": "e", "kind": "edit", "ids": ["d"], "text": "rohlíky" }));
        home.send(json!({ "id": "f", "kind": "remove", "ids": ["c"] }));
        let names = home.store.own_names(10).expect("names").into_iter();
        let names: Vec<String> = names.map(|(_, name)| name).collect();
        assert_eq!(names, ["mléko", "rohlíky"]);
    }

    #[test]
    fn old_changes_are_forgotten() {
        let mut home = Home::new();
        home.add("a", "mléko");
        home.send(json!({ "id": "b", "kind": "remove", "ids": ["a"] }));
        home.today = home.day(100);
        home.add("c", "chleba");
        assert_eq!(home.store.change_number("a").expect("asked"), None);
        let own = home.store.own_items().expect("items").into_iter();
        assert_eq!(own.map(|item| item.id).collect::<Vec<_>>(), ["c"]);
        assert_eq!(home.store.last_change().expect("a number"), 3);
    }
}
