//! Random requests: whatever the pages could send, and much that they would not, never
//! ends in a panic or in an error of the server.
//!
//! By default a few fixed seeds, for a few seconds. For a longer search, from another
//! seed when wanted (a failure says which one it was):
//!
//! ```sh
//! MENU_RANDOM_SECONDS=600 MENU_RANDOM_SEED=1000 cargo test --release --test random
//! ```

use std::path::PathBuf;
use std::time::{Duration, Instant};

use axum::Router;
use axum::body::Body;
use axum::http::{Request, header};
use http_body_util::BodyExt;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{ToSpan, Zoned};
use menu::{config::Config, http, store::Store};
use serde_json::{Value, json};
use tower::ServiceExt;

const PASSWORD: &str = "testovaci heslo";
/// How many households are tried when nobody says for how long, and from which seed.
const SEEDS: u64 = 12;
const FIRST_SEED: u64 = 1;
/// Of one household.
const STEPS: usize = 60;
/// No meal has a higher number; many of them are of none.
const MEALS: usize = 12;

const FOODS: &[&str] = &[
    "mouka",
    "hladké mouky",
    "másla",
    "mletého masa",
    "kuřecí",
    "prsa",
    "kuřecí stehna",
    "kuřete",
    "vejce",
    "vajec",
    "cibule",
    "rajčat",
    "brambor",
    "smetana",
    "mléko 2 l",
    "sůl",
    "pepř",
    "voda",
    "vodou",
    "rýže basmati",
    "maso",
    "ryba",
    "houby",
    "bez masa",
    "losos",
];
const FOREIGN: &[&str] = &[
    "Gruyère",
    "piña",
    "phở",
    "Weiß",
    "jalapeño",
    "crème fraîche",
    "bœuf",
    "żurek",
    "biały ser",
    "chèvre",
    "šunka Jamón",
    "ñoki",
    "tőkehal",
    "тесто",
    "味噌",
    "김치",
    "œufs",
    "køkken",
    "smørrebrød",
    "grießu",
    "açaí",
    "è",
    "ø",
    "ß",
    "İ",
    "ŉ",
    "ſ",
    "ﬁ",
    "ǆ",
    "ＡＢ",
    "𐐨",
];
const SIGNS: &[&str] = &[
    "\u{301}",
    "e\u{301}",
    "\u{0}",
    "😀",
    "👩‍🍳",
    "1️⃣",
    "\u{202e}",
    "\u{a0}",
    "\u{feff}",
    "²",
    "٣",
    "Ⅷ",
    ",",
    ", ",
    ".",
    ":",
    "; ",
    "(",
    ")",
    "((",
    "+",
    " + ",
    "×",
    "2×",
    "/",
    "!",
    "?",
    "•",
    "*",
    "-",
    "–",
    "—",
    "x",
    "%",
];
const AMOUNTS: &[&str] = &[
    "2",
    "1,5",
    "1/2",
    "½",
    "1½",
    "3/4",
    "1/0",
    "0",
    "99999",
    "99999999999999999999999999",
    "0,0000001",
    "20",
    "2–3",
    "500g",
    "g",
    "kg",
    "ml",
    "l",
    "ks",
    "lžíce",
    "lžic",
    "PL",
    "čl",
    "špetka",
    "půl",
    "polovinu",
    "čtvrt",
    "tři",
    "čtvrtě",
    "hodiny",
    "minut",
    "°C",
    "až",
    "asi",
    "cca",
];
const WORDS: &[&str] = &[
    "na",
    "k",
    "z",
    "ze",
    "do",
    "a",
    "i",
    "nebo",
    "podle",
    "chuti",
    "na ozdobu",
    "není nutné",
    "Suroviny:",
    "Suroviny na 4 porce",
    "Postup:",
    "Ingredience",
    "Doba přípravy",
    "30 minut",
    "1.",
    "2)",
    "Krok 1",
    "ce",
    "ci",
    "ku",
    "ách",
    "ami",
    "podávejte",
    "smíchejte",
    "přidejte",
    "ě",
    "ř",
];

/// The same numbers for the same seed.
struct Chance(u64);

impl Chance {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    /// From 0 up to, but not including, `end`.
    fn below(&mut self, end: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % end
    }

    /// Once in so many times.
    fn once_in(&mut self, times: usize) -> bool {
        self.below(times) == 0
    }

    fn one<'a, T>(&mut self, all: &'a [T]) -> &'a T {
        &all[self.below(all.len())]
    }

    fn text(&mut self, most: usize) -> String {
        let mut text = String::new();
        for _ in 0..=self.below(most) {
            let kind = *self.one(&[FOODS, FOODS, FOREIGN, SIGNS, AMOUNTS, AMOUNTS, WORDS]);
            text.push_str(self.one(kind));
            match self.below(9) {
                0 => {}
                1 => text.push('\n'),
                2 => text.push_str(". "),
                _ => text.push(' '),
            }
        }
        text
    }

    /// Mostly around today, now and then at the end of all time.
    fn date(&mut self) -> Date {
        let around = i64::try_from(self.below(18)).expect("small") - 5;
        match self.below(24) {
            0 => Date::MAX,
            1 => Date::MIN,
            2 => Date::MAX.saturating_sub(3.days()),
            3 => Date::MIN.saturating_add(4.days()),
            4 => Date::ZERO,
            _ => today().saturating_add(around.days()),
        }
    }

    fn who(&mut self) -> &'static str {
        self.one(&["two", "family", "family", "nobody"])
    }

    fn meal(&mut self) -> Value {
        if self.once_in(5) {
            Value::Null
        } else {
            json!(self.below(MEALS))
        }
    }

    /// Of minutes or portions.
    fn count(&mut self) -> Value {
        match self.below(8) {
            0 => json!(u32::MAX),
            1 => Value::Null,
            2 => json!(0),
            _ => json!(1 + self.below(60)),
        }
    }

    fn revision(&mut self) -> Value {
        match self.below(8) {
            0 => json!(i64::MAX),
            1 => json!(i64::MIN),
            _ => json!(self.below(12)),
        }
    }

    fn day(&mut self) -> Value {
        json!({
            "date": self.date(), "who": self.who(), "revision": 0, "meal_id": self.meal()
        })
    }
}

fn today() -> Date {
    Zoned::now().with_time_zone(TimeZone::UTC).date()
}

/// For an address.
fn encoded(text: &str) -> String {
    text.bytes().map(|byte| format!("%{byte:02X}")).collect()
}

struct Household {
    app: Router,
    cookie: String,
    chance: Chance,
    /// Changes of the shopping so far, for the names of them.
    changes: usize,
    last: LastRequest,
}

/// Is printed when a request ends in a panic: only this knows which one it was.
struct LastRequest {
    seed: u64,
    text: String,
}

impl Drop for LastRequest {
    fn drop(&mut self) {
        if std::thread::panicking() {
            println!("seed {}: {}", self.seed, self.text);
        }
    }
}

impl Household {
    async fn new(seed: u64) -> Self {
        let config = Config {
            listen: ([127, 0, 0, 1], 0).into(),
            database: PathBuf::new(),
            time_zone: TimeZone::UTC,
            password: PASSWORD.to_owned(),
            public_host: None,
        };
        let store = Store::in_memory().expect("in-memory database");
        let app = http::router(config, store);
        let login = Request::post("/api/login")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json!({ "password": PASSWORD }).to_string()))
            .expect("a request");
        let answer = app.clone().oneshot(login).await.expect("infallible");
        let cookie = answer.headers()[header::SET_COOKIE].to_str();
        let cookie = cookie.expect("text").split(';').next();
        Self {
            app,
            cookie: cookie.expect("a session cookie").to_owned(),
            chance: Chance::new(seed),
            changes: 0,
            last: LastRequest {
                seed,
                text: String::new(),
            },
        }
    }

    /// What was answered; nothing for an answer that is no JSON.
    async fn call(&mut self, method: &str, path: &str, body: Value) -> Value {
        let body = body.to_string();
        self.last.text = format!("{method} {path} {body}");
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header(header::COOKIE, &self.cookie)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body))
            .expect("a request");
        let answer = self.app.clone().oneshot(request).await.expect("infallible");
        let status = answer.status();
        assert!(!status.is_server_error(), "{status}");
        let body = answer.into_body().collect().await.expect("a body");
        serde_json::from_slice(&body.to_bytes()).unwrap_or_default()
    }

    async fn get(&mut self, path: &str) -> Value {
        self.call("GET", path, Value::Null).await
    }

    async fn step(&mut self) {
        match self.chance.below(18) {
            0 | 1 => self.write_recipe().await,
            2 => self.paste_recipe().await,
            3..=5 => self.plan_day().await,
            6 => {
                let names = self.chance.text(8);
                let names = json!({ "names": names, "always": self.chance.once_in(4) });
                self.call("POST", "/api/pantry", names).await;
            }
            15 => self.look_into_the_pantry().await,
            16 => self.answer_about_staples().await,
            7..=9 => self.shop().await,
            10 => self.put_away().await,
            11 => self.move_dinner().await,
            12 => self.plan_week().await,
            13 => self.change_mind().await,
            14 => {
                let words = encoded(&self.chance.text(6));
                self.get(&format!("/api/meals/found?words={words}")).await;
            }
            _ => {
                let (who, date) = (self.chance.who(), self.chance.date());
                let meal = self.chance.below(MEALS);
                self.get(&format!("/api/meals/{meal}?who={who}&date={date}"))
                    .await;
            }
        }
    }

    async fn look_around(&mut self) {
        for path in [
            "/api/today",
            "/api/today/swaps",
            "/api/shopping",
            "/api/pantry",
            "/api/start",
            "/api/staples",
            "/api/meals",
            "/api/meals?brief=true",
        ] {
            self.get(path).await;
        }
    }

    async fn write_recipe(&mut self) {
        let chance = &mut self.chance;
        let meal = json!({
            "name": chance.text(4), "servings": 1 + chance.below(6), "minutes": chance.count(),
            "kids_eat": chance.once_in(2), "ingredients": chance.text(60),
            "steps": chance.text(120), "group": chance.text(2), "base": "rýže",
            "tip": chance.once_in(5)
        });
        self.save_recipe(meal).await;
    }

    /// And opens it, which looks for its foods in the steps.
    async fn save_recipe(&mut self, meal: Value) {
        let saved = self.call("POST", "/api/meals", meal).await;
        if let Some(id) = saved["id"].as_i64() {
            let who = self.chance.who();
            self.get(&format!("/api/meals/{id}?who={who}")).await;
        }
    }

    async fn paste_recipe(&mut self) {
        let text = json!({ "text": self.chance.text(150) });
        let read = self.call("POST", "/api/meals/read", text).await;
        let meal = json!({
            "name": self.chance.text(4), "servings": 4, "kids_eat": true,
            "ingredients": read["ingredients"], "steps": read["steps"]
        });
        self.save_recipe(meal).await;
    }

    async fn plan_day(&mut self) {
        let date = self.chance.date();
        let week = self.get(&format!("/api/week/{date}")).await;
        let mut days = week.as_array().into_iter().flatten();
        let shown = days.find(|day| day["date"] == json!(date));
        let day = json!({
            "who": self.chance.who(), "meal_id": self.chance.meal(),
            "revision": shown.map_or(json!(0), |day| day["revision"].clone()),
            "portions": self.chance.count()
        });
        self.call("PUT", &format!("/api/day/{date}"), day).await;
    }

    async fn shop(&mut self) {
        let date = self.chance.date();
        let list = self.get(&format!("/api/shopping/{date}")).await;
        let mut changes = Vec::new();
        for _ in 0..=self.chance.below(4) {
            changes.push(self.shopping_change(&list, date));
        }
        let changes = json!({ "week": date, "changes": changes });
        self.call("POST", "/api/shopping/changes", changes).await;
    }

    fn shopping_change(&mut self, list: &Value, date: Date) -> Value {
        self.changes += 1;
        let chance = &mut self.chance;
        let item = match list["items"].as_array() {
            Some(items) if !items.is_empty() => chance.one(items).clone(),
            _ => json!({
                "key": "cibul", "name": "cibule", "need": { "ks": 2.0 }, "days": [date],
                "already": null, "marks": [], "own": []
            }),
        };
        let mut change = match chance.below(15) {
            0 | 1 => json!({ "kind": "add", "text": chance.text(4) }),
            2..=4 => {
                let absurd = json!({
                    "marks": item["marks"], "dinners": u32::MAX,
                    "amounts": { "g": chance.one(&[-1.7e308, 1.7e308, -1.0]), "ks": -1.7e308 }
                });
                let is_absurd = chance.once_in(3);
                json!({
                    "kind": "tick", "week": list["monday"], "key": item["key"],
                    "name": item["name"], "need": item["need"], "days": item["days"],
                    "meals": item["meals"], "own": item["own"], "stamp": list["stamp"],
                    "already": if is_absurd { &absurd } else { &item["already"] },
                    "since": today(), "had": chance.once_in(4)
                })
            }
            5 => json!({
                "kind": "untick", "week": list["monday"], "key": item["key"],
                "marks": item["marks"]
            }),
            6 => json!({
                "kind": "always", "key": item["key"], "name": item["name"], "own": item["own"]
            }),
            7 => json!({
                "kind": "left", "key": item["key"], "stamp": chance.revision(),
                "answer": chance.one(&["soon", "frozen", "gone"])
            }),
            8 => {
                let stamp = match chance.once_in(4) {
                    true => chance.revision(),
                    false => list["stamp"].clone(),
                };
                json!({ "kind": "buy", "key": item["key"], "stamp": stamp })
            }
            9 => json!({
                "kind": "still", "key": item["key"], "name": item["name"], "days": item["days"]
            }),
            10 => {
                // Of this list or of none.
                let mark = json!(format!("c{}", 1 + chance.below(self.changes + 2)));
                json!({
                    "kind": "untick", "week": list["monday"], "key": item["key"], "marks": [mark]
                })
            }
            11 | 12 => json!({
                "kind": chance.one(&["uncooked", "cooked"]), "date": chance.date(),
                "meal_id": 1 + chance.below(12),
                "to": if chance.once_in(2) { json!(chance.date()) } else { json!(null) }
            }),
            13 => json!({
                "kind": "freezer", "date": chance.date(), "meal_id": 1 + chance.below(12),
                "keys": [item["key"]], "out": !chance.once_in(3)
            }),
            _ => json!({
                "kind": "edit", "ids": item["own"][0]["ids"], "text": chance.text(3)
            }),
        };
        change["id"] = json!(format!("c{}", self.changes));
        change
    }

    async fn put_away(&mut self) {
        let date = self.chance.date();
        let list = self.get(&format!("/api/shopping/{date}")).await;
        let items = list["items"].as_array().into_iter().flatten();
        let bought: Vec<&Value> = items.filter(|item| item["bought"] == true).collect();
        let dinners = bought.iter();
        let keys: Vec<&Value> = dinners
            .filter(|item| item["had"] == false && item["for_dinners"] == true)
            .map(|item| &item["key"])
            .collect();
        let wishes = bought.iter().filter_map(|item| item["own"].as_array());
        let own: Vec<&Value> = wishes
            .flatten()
            .filter_map(|wish| wish["ids"].as_array())
            .flatten()
            .collect();
        let shown = json!({ "keys": keys, "own": own });
        self.call("POST", &format!("/api/shopping/{date}/stock"), shown)
            .await;
    }

    /// Changes a food at home, or takes it away.
    async fn look_into_the_pantry(&mut self) {
        let foods = self.get("/api/pantry").await;
        let food = match foods.as_array() {
            Some(foods) if !foods.is_empty() => self.chance.one(foods).clone(),
            _ => json!({ "id": 1, "revision": 0 }),
        };
        let revision = match self.chance.once_in(6) {
            true => self.chance.revision(),
            false => food["revision"].clone(),
        };
        let path = format!("/api/pantry/{}", food["id"]);
        if self.chance.once_in(3) {
            let path = format!("{path}?revision={revision}");
            self.call("DELETE", &path, Value::Null).await;
        } else {
            let use_up = self.chance.one(&[json!(true), json!(false), Value::Null]);
            let change = json!({
                "revision": revision, "use_up": use_up, "still_there": self.chance.once_in(2)
            });
            self.call("PUT", &path, change).await;
        }
    }

    /// Says which basics they always have, as pages of this version and of older ones do.
    async fn answer_about_staples(&mut self) {
        let known = self.get("/api/staples").await;
        let missing = known["missing"].as_array().cloned().unwrap_or_default();
        let always = known["always"].as_array().cloned().unwrap_or_default();
        let chance = &mut self.chance;
        let mut some = |of: &[Value]| -> Vec<Value> {
            let chosen = of.iter().filter(|_| chance.once_in(2));
            chosen.cloned().collect()
        };
        let (mut names, asked, removed) = (some(&missing), some(&missing), some(&always));
        names.push(json!(self.chance.text(3)));
        let asked = match self.chance.once_in(3) {
            true => Value::Null,
            false => json!(asked),
        };
        let answer = json!({ "names": names, "asked": asked, "removed": removed });
        self.call("POST", "/api/staples", answer).await;
    }

    async fn move_dinner(&mut self) {
        let chance = &mut self.chance;
        let mut day = || json!({ "date": chance.date(), "revision": chance.below(4) });
        let (from, to, on) = (day(), day(), day());
        let wish = json!({ "from": from, "to": to, "nobody_cooks": chance.once_in(2) });
        let place = json!({ "meal_id": chance.below(MEALS), "on": on, "who": chance.who() });
        self.call("POST", "/api/move", wish).await;
        self.call("POST", "/api/place", place).await;
        self.cook_twice().await;
    }

    /// No time tonight, and sometimes there is after all.
    async fn hurry(&mut self) {
        let shown = self.get("/api/today").await;
        let mut wish = json!({ "date": today(), "revision": shown["day"]["revision"] });
        let instead = [
            json!(null),
            json!("nobody"),
            json!({ "meal": self.chance.meal() }),
            json!({ "dinner": { "date": self.chance.date(), "revision": 1 } }),
        ];
        wish["instead"] = self.chance.one(&instead).clone();
        self.call("POST", "/api/today/hurry", wish).await;
        if self.chance.once_in(2) {
            let shown = self.get("/api/today").await;
            let back = json!({ "date": today(), "revision": shown["day"]["revision"] });
            self.call("POST", "/api/today/hurry/back", back).await;
        }
    }

    /// The dinner of a day for the next evening, too, sometimes as the page shows them, and
    /// something that takes a change back.
    async fn cook_twice(&mut self) {
        let chance = &mut self.chance;
        let day = today() + i64::try_from(chance.below(6)).expect("small").days();
        let next = day.saturating_add(1.day());
        let mut shown = Vec::new();
        for date in [day, next] {
            let week = self.get(&format!("/api/week/{date}")).await;
            let days = week.as_array().cloned().unwrap_or_default();
            let known = days.into_iter().find(|day| day["date"] == json!(date));
            shown.push(
                json!({ "date": date, "revision": known.map(|day| day["revision"].clone()) }),
            );
        }
        let chance = &mut self.chance;
        let other = json!({ "date": chance.date(), "revision": chance.below(4) });
        let other = if chance.once_in(3) {
            other
        } else {
            Value::Null
        };
        let wish = json!({ "cooked": shown[0], "again": shown[1], "other_to": other });
        let cooked_on = if chance.once_in(2) {
            json!(chance.date())
        } else {
            Value::Null
        };
        let before = json!({
            "date": next, "who": chance.who(), "meal_id": chance.meal(), "portions": chance.below(9),
            "cooked_on": cooked_on, "revision": chance.below(4)
        });
        self.call("POST", "/api/twice", wish.clone()).await;
        if self.chance.once_in(4) {
            let week = self.get(&format!("/api/week/{day}")).await;
            let days = week.as_array().cloned().unwrap_or_default();
            let known = days.into_iter().find(|known| known["date"] == json!(day));
            let revision = known.map(|day| day["revision"].clone());
            let once = json!({ "cooked": { "date": day, "revision": revision }, "again": next });
            self.call("POST", "/api/once", once).await;
        }
        self.call("POST", "/api/undo", json!({ "days": [before] }))
            .await;
        if self.chance.once_in(3) {
            self.hurry().await;
        }
    }

    async fn plan_week(&mut self) {
        let chance = &mut self.chance;
        let (date, minutes) = (chance.date(), chance.count());
        let days: Vec<Value> = (0..=chance.below(8)).map(|_| chance.day()).collect();
        let suggest = json!({
            "date": date, "who": chance.who(), "max_minutes": minutes, "use_up": true,
            "prefer_at_home": chance.once_in(2), "exclude": [chance.below(MEALS)]
        });
        let offer = json!({
            "date": date, "days": days, "refused": [1], "workday_minutes": minutes,
            "prefer_at_home": true, "new_dishes": true
        });
        let fill = json!({
            "days": days, "workday_minutes": minutes, "prefer_at_home": true, "replan": true,
            "new_dishes": true
        });
        let start = json!({ "monday": date, "days": days, "workday_minutes": minutes });
        let days = json!({ "days": days });
        self.get(&format!("/api/planning?week={date}")).await;
        self.call("POST", "/api/suggest", suggest).await;
        self.call("POST", "/api/planning/start", start).await;
        self.call("POST", "/api/planning/offer", offer).await;
        self.call("POST", "/api/planning/review", days.clone())
            .await;
        self.call("POST", "/api/planning/save", days).await;
        self.call("POST", &format!("/api/week/{date}"), fill).await;
    }

    /// About a meal, or about the household.
    async fn change_mind(&mut self) {
        let chance = &mut self.chance;
        let meal = chance.below(MEALS);
        let (method, path, body) = match chance.below(7) {
            0 => ("DELETE", format!("/api/meals/{meal}"), Value::Null),
            1 | 2 => {
                let during = chance.one(&["planning", "tonight"]);
                let refusal = json!({ "during": during, "dinner": chance.date() });
                ("PUT", format!("/api/refusals/{meal}"), refusal)
            }
            3 | 4 => {
                let taste = json!({ "taste": chance.one(&["often", "sometimes", "never"]) });
                ("PUT", format!("/api/meals/{meal}/taste"), taste)
            }
            _ => {
                let settings = json!({
                    "adults": 1 + chance.below(20), "children": chance.below(21),
                    "child_eats_whole": chance.once_in(2)
                });
                ("PUT", "/api/settings".to_owned(), settings)
            }
        };
        self.call(method, &path, body).await;
    }
}

fn from_env(name: &str) -> Option<u64> {
    let text = std::env::var(name).ok()?;
    Some(text.parse().unwrap_or_else(|_| panic!("{name}={text}")))
}

#[tokio::test]
async fn nothing_that_anybody_sends_breaks_the_server() {
    let first = from_env("MENU_RANDOM_SEED").unwrap_or(FIRST_SEED);
    let time = from_env("MENU_RANDOM_SECONDS").map(Duration::from_secs);
    let start = Instant::now();
    let is_enough = |seed| match time {
        Some(time) => start.elapsed() >= time,
        None => seed == first + SEEDS,
    };
    for seed in (first..).take_while(|seed| !is_enough(*seed)) {
        let mut household = Household::new(seed).await;
        for step in 0..STEPS {
            household.step().await;
            if step % 5 == 0 {
                household.look_around().await;
            }
        }
    }
}
