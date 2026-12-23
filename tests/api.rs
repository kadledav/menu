//! The API as the browser sees it, on an in-memory database.

use std::path::PathBuf;

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use http_body_util::BodyExt;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{ToSpan, Zoned};
use menu::{config::Config, http, store::Store};
use serde_json::{Value, json};
use tower::ServiceExt;

const PASSWORD: &str = "testovaci heslo";
const HOST: &str = "menu.example.com";

struct Client {
    app: Router,
    cookie: String,
}

struct Answer {
    status: StatusCode,
    cookie: Option<String>,
    body: Value,
}

impl Client {
    fn new() -> Self {
        let config = Config {
            listen: ([127, 0, 0, 1], 0).into(),
            database: PathBuf::new(),
            time_zone: TimeZone::UTC,
            password: PASSWORD.to_owned(),
            public_host: Some(HOST.to_owned()),
        };
        let store = Store::in_memory().expect("in-memory database");
        Self {
            app: http::router(config, store),
            cookie: String::new(),
        }
    }

    async fn logged_in() -> Self {
        let mut client = Self::new();
        let answer = client
            .call("POST", "/api/login", json!({ "password": PASSWORD }))
            .await;
        assert_eq!(answer.status, StatusCode::NO_CONTENT);
        client.cookie = answer.cookie.expect("a session cookie");
        client
    }

    async fn call(&self, method: &str, path: &str, body: Value) -> Answer {
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header(header::HOST, HOST)
            .header(header::COOKIE, &self.cookie)
            .header(header::CONTENT_TYPE, "application/json");
        self.send(
            request
                .body(Body::from(body.to_string()))
                .expect("a request"),
        )
        .await
    }

    async fn get(&self, path: &str) -> Value {
        let answer = self.call("GET", path, Value::Null).await;
        assert_eq!(answer.status, StatusCode::OK, "{path}: {}", answer.body);
        answer.body
    }

    async fn send(&self, request: Request<Body>) -> Answer {
        let response = self.app.clone().oneshot(request).await.expect("infallible");
        let cookie = response
            .headers()
            .get(header::SET_COOKIE)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.split(';').next())
            .map(str::to_owned);
        let status = response.status();
        let bytes = response
            .into_body()
            .collect()
            .await
            .expect("a body")
            .to_bytes();
        Answer {
            status,
            cookie,
            body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        }
    }

    async fn add_meal(&self, name: &str, kids_eat: bool, ingredients: &str) -> i64 {
        let answer = self
            .call(
                "POST",
                "/api/meals",
                json!({
                    "name": name, "servings": 4, "minutes": 30, "kids_eat": kids_eat,
                    "ingredients": ingredients, "steps": "Uvařit."
                }),
            )
            .await;
        assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
        answer.body["id"].as_i64().expect("an id")
    }

    /// The day as a page shows it now.
    async fn day(&self, date: Date) -> Value {
        let week = self.get(&format!("/api/week/{date}")).await;
        let days = week.as_array().expect("days");
        days.iter()
            .find(|day| day["date"] == json!(date))
            .cloned()
            .expect("the day")
    }

    /// Changes a day from what the page shows, which may be out of date.
    async fn set_day(&self, shown: &Value, who: &str, meal: Option<i64>, locked: bool) -> Answer {
        let path = format!("/api/day/{}", shown["date"].as_str().expect("a date"));
        let body = json!({
            "who": who, "meal_id": meal, "locked": locked, "revision": shown["revision"]
        });
        self.call("PUT", &path, body).await
    }

    async fn plan_day(&self, date: Date, who: &str, meal: i64) {
        let shown = self.day(date).await;
        let answer = self.set_day(&shown, who, Some(meal), true).await;
        assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
    }

    async fn item(&self, list: &str, name: &str) -> Value {
        let items = self.get(list).await;
        let items = items.as_array().expect("a list");
        items
            .iter()
            .find(|item| item["name"] == name)
            .cloned()
            .unwrap_or_default()
    }

    /// Moves the items with these names, all listed, to the food at home.
    async fn stock(&self, list: &str, names: &[&str]) -> Answer {
        let shown = self.get(list).await;
        let items = shown.as_array().expect("a list").iter();
        let keys: Vec<&Value> = items
            .filter(|item| item["name"].as_str().is_some_and(|n| names.contains(&n)))
            .map(|item| &item["key"])
            .collect();
        assert_eq!(keys.len(), names.len());
        self.call("POST", &format!("{list}/stock"), json!({ "keys": keys }))
            .await
    }

    async fn tick(&self, list: &str, shown: &Value) -> StatusCode {
        let body = json!({ "key": shown["key"], "bought": true, "need": shown["need"] });
        self.call("PUT", list, body).await.status
    }
}

fn today() -> Date {
    Zoned::now().with_time_zone(TimeZone::UTC).date()
}

/// The Monday after this week: all its days are ahead, whatever day it is.
fn next_monday() -> Date {
    let today = today();
    today + (7 - i64::from(today.weekday().to_monday_zero_offset())).days()
}

fn week_days(monday: Date, who: &str) -> Vec<Value> {
    (0..7)
        .map(|n| json!({ "date": monday + n.days(), "who": who, "revision": 0 }))
        .collect()
}

#[tokio::test]
async fn needs_the_password() {
    let mut client = Client::new();
    assert_eq!(
        client.call("GET", "/api/meals", Value::Null).await.status,
        StatusCode::UNAUTHORIZED
    );
    for _ in 0..5 {
        let answer = client
            .call("POST", "/api/login", json!({ "password": "spatne" }))
            .await;
        assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(answer.cookie, None);
    }
    // Now even the right one has to wait.
    let answer = client
        .call("POST", "/api/login", json!({ "password": PASSWORD }))
        .await;
    assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY);

    client = Client::logged_in().await;
    client.get("/api/meals").await;
    client.call("POST", "/api/logout", Value::Null).await;
    assert_eq!(
        client.call("GET", "/api/meals", Value::Null).await.status,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn refuses_foreign_hosts_and_origins() {
    let client = Client::logged_in().await;
    let request = |host: &str, origin: &str| {
        Request::builder()
            .method("POST")
            .uri("/api/logout")
            .header(header::HOST, host)
            .header(header::ORIGIN, origin)
            .header(header::COOKIE, &client.cookie)
            .body(Body::empty())
            .expect("a request")
    };
    let foreign_host = client
        .send(request("evil.example", "http://evil.example"))
        .await;
    assert_eq!(foreign_host.status, StatusCode::MISDIRECTED_REQUEST);
    let foreign_page = client.send(request(HOST, "https://evil.example")).await;
    assert_eq!(foreign_page.status, StatusCode::FORBIDDEN);
    let own_page = client.send(request(HOST, "https://menu.example.com")).await;
    assert_eq!(own_page.status, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn suggests_only_what_fits_and_was_not_refused() {
    let client = Client::logged_in().await;
    let hot = client.add_meal("Pálivé kari", false, "").await;
    let mild = client.add_meal("Těstoviny", true, "").await;
    let ask = |who: &str, exclude: Vec<i64>| {
        json!({
            "date": today(), "who": who, "max_minutes": 30,
            "prefer_at_home": false, "exclude": exclude
        })
    };
    let family = client
        .call("POST", "/api/suggest", ask("family", vec![]))
        .await;
    assert_eq!(family.body["suggestion"]["meal"]["id"], mild);
    let two = client
        .call("POST", "/api/suggest", ask("two", vec![mild]))
        .await;
    assert_eq!(two.body["suggestion"]["meal"]["id"], hot);
    let nothing = client
        .call("POST", "/api/suggest", ask("family", vec![mild]))
        .await;
    assert_eq!(nothing.body["suggestion"], Value::Null);
}

#[tokio::test]
async fn fills_a_week_without_repeats_and_keeps_locked_days() {
    let client = Client::logged_in().await;
    for n in 0..7 {
        client.add_meal(&format!("Jídlo {n}"), true, "").await;
    }
    let locked = client.add_meal("Zamčené", true, "").await;
    let monday = next_monday();
    let friday = monday + 4.days();
    client.plan_day(friday, "two", locked).await;

    let mut days = week_days(monday, "family");
    days[4]["revision"] = json!(1);
    days[6]["who"] = json!("nobody");
    let request = json!({ "days": days, "workday_minutes": 45, "prefer_at_home": false });
    let week = client
        .call("POST", &format!("/api/week/{monday}"), request)
        .await
        .body;

    let mut ids: Vec<i64> = (0..6)
        .map(|n| week[n]["meal"]["id"].as_i64().expect("a meal"))
        .collect();
    assert_eq!(ids[4], locked);
    assert_eq!(week[4]["who"], "two");
    assert_eq!(week[6]["meal"], Value::Null);
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), 6, "no meal twice");
}

#[tokio::test]
async fn adds_up_the_shopping_for_the_people_who_eat() {
    let client = Client::logged_in().await;
    let soup = client
        .add_meal("Polévka", true, "400 g mrkev\n2 cibule\nsůl")
        .await;
    let stew = client
        .add_meal("Guláš", true, "1 kg hovězí\ncibule 4 ks\nmrkve 100 g")
        .await;
    client
        .call("POST", "/api/pantry", json!({ "names": "Sůl, pepř" }))
        .await;
    let monday = next_monday();
    for (offset, who, meal) in [(0, "two", soup), (1, "family", stew)] {
        let date = monday + i64::from(offset).days();
        client.plan_day(date, who, meal).await;
    }

    let path = format!("/api/shopping/{monday}");
    let list = client.get(&path).await;
    let item = |name: &str| {
        let items = list.as_array().expect("a list");
        items
            .iter()
            .find(|item| item["name"] == name)
            .cloned()
            .unwrap_or_default()
    };
    // Two portions of soup are half the recipe.
    assert_eq!(item("cibule")["quantity"], "5×");
    assert_eq!(item("cibule")["meals"], json!(["Polévka", "Guláš"]));
    assert_eq!(item("mrkev")["quantity"], "200 g");
    assert_eq!(item("sůl")["at_home"], true);

    assert_eq!(client.tick(&path, &item("cibule")).await, 204);
    let after = client.stock(&path, &["cibule"]).await.body;
    let onion = after
        .as_array()
        .and_then(|items| items.iter().find(|i| i["name"] == "cibule"));
    assert_eq!(
        onion.map(|i| (&i["at_home"], &i["bought"])),
        Some((&json!(true), &json!(false)))
    );
}

#[tokio::test]
async fn a_removed_meal_leaves_the_plan_and_does_not_come_back() {
    let client = Client::logged_in().await;
    let meal = client.add_meal("Rizoto", true, "").await;
    let (planned, other) = (today() + 7.days(), today() + 8.days());
    client.plan_day(planned, "two", meal).await;
    let before = client.day(planned).await;
    client
        .call("DELETE", &format!("/api/meals/{meal}"), Value::Null)
        .await;
    assert_eq!(client.get("/api/meals").await, json!([]));
    let after = client.day(planned).await;
    assert_eq!(after["meal"], Value::Null);

    // A page from before the removal, and one that only kept the meal.
    for shown in [&before, &after, &client.day(other).await] {
        let answer = client.set_day(shown, "two", Some(meal), true).await;
        assert_eq!(answer.status, StatusCode::CONFLICT);
    }
    assert_eq!(client.day(planned).await, after);
    // The name is free again.
    client.add_meal("Rizoto", true, "").await;
}

#[tokio::test]
async fn a_stale_page_cannot_change_a_day() {
    let client = Client::logged_in().await;
    let stew = client.add_meal("Guláš", true, "").await;
    let fish = client.add_meal("Losos", true, "").await;
    let shown = client.day(today()).await;
    assert_eq!(shown["revision"], 0);

    // Two phones answer tonight's question at once.
    let (first, second) = tokio::join!(
        client.set_day(&shown, "family", Some(stew), true),
        client.set_day(&shown, "family", Some(fish), true),
    );
    assert_eq!(first.status, StatusCode::OK);
    assert_eq!(second.status, StatusCode::CONFLICT);
    assert!(second.body["message"].is_string());
    let stored = client.day(today()).await;
    assert_eq!(stored, first.body);
    assert_eq!(stored["meal"]["id"], stew);

    // Then one of them changes it, and the other only taps the lock.
    let changed = client.set_day(&stored, "two", Some(fish), true).await;
    let tap = client.set_day(&stored, "family", Some(stew), false).await;
    assert_eq!(tap.status, StatusCode::CONFLICT);
    assert_eq!(client.day(today()).await, changed.body);
    // A revision nobody has seen is wrong too.
    let mut future = changed.body.clone();
    future["revision"] = json!(99);
    let answer = client.set_day(&future, "two", Some(stew), true).await;
    assert_eq!(answer.status, StatusCode::CONFLICT);
}

#[tokio::test]
async fn past_days_do_not_change() {
    let client = Client::logged_in().await;
    let meal = client.add_meal("Guláš", true, "").await;
    let yesterday = today() - 1.day();
    let shown = client.day(yesterday).await;
    let answer = client.set_day(&shown, "two", Some(meal), true).await;
    assert_eq!(answer.status, StatusCode::CONFLICT);
    let day = json!({ "date": yesterday, "who": "two", "revision": 0 });
    let request = json!({ "days": [day], "workday_minutes": null, "prefer_at_home": false });
    let answer = client
        .call("POST", &format!("/api/week/{yesterday}"), request)
        .await;
    assert_eq!(answer.status, StatusCode::CONFLICT);
    assert_eq!(client.day(yesterday).await, shown);
}

#[tokio::test]
async fn a_week_is_planned_whole_or_not_at_all() {
    let client = Client::logged_in().await;
    for n in 0..8 {
        client.add_meal(&format!("Jídlo {n}"), true, "").await;
    }
    let monday = next_monday();
    let path = format!("/api/week/{monday}");
    let request = |days: Vec<Value>| json!({ "days": days, "workday_minutes": null, "prefer_at_home": false });
    let days = week_days(monday, "two");

    // Two phones plan the same week at once.
    let (first, second) = tokio::join!(
        client.call("POST", &path, request(days.clone())),
        client.call("POST", &path, request(days.clone())),
    );
    assert_eq!(first.status, StatusCode::OK);
    assert_eq!(second.status, StatusCode::CONFLICT);
    assert_eq!(client.get(&path).await, first.body);

    // One day changed since: the other six stay too.
    let mut days = days;
    for day in &mut days {
        day["revision"] = json!(1);
    }
    let sunday = client.day(monday + 6.days()).await;
    client.set_day(&sunday, "nobody", None, true).await;
    let before = client.get(&path).await;
    let answer = client.call("POST", &path, request(days.clone())).await;
    assert_eq!(answer.status, StatusCode::CONFLICT);
    assert_eq!(client.get(&path).await, before);

    // Nor can a request ask for a day twice, or for more than a week.
    for wrong in [
        vec![days[0].clone(), days[0].clone()],
        vec![days[0].clone(); 1000],
        week_days(monday + 1.day(), "two"),
    ] {
        let answer = client.call("POST", &path, request(wrong)).await;
        assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY);
    }
}

#[tokio::test]
async fn a_recipe_changed_by_somebody_else_is_not_overwritten() {
    let client = Client::logged_in().await;
    let id = client.add_meal("Čočka", true, "400 g čočka").await;
    let path = format!("/api/meals/{id}");
    let shown = client.get(&path).await;
    let (mut first, mut second) = (shown.clone(), shown);
    first["steps"] = json!("Uvařit čočku.");
    second["ingredients"] = json!("400 g čočka\n1 cibule");
    let saved = client.call("PUT", &path, first).await;
    assert_eq!(saved.status, StatusCode::OK);
    let refused = client.call("PUT", &path, second.clone()).await;
    assert_eq!(refused.status, StatusCode::CONFLICT);
    let stored = client.get(&path).await;
    assert_eq!(stored["steps"], "Uvařit čočku.");
    assert_eq!(stored["ingredients"], "400 g čočka");

    // After a look at the newer version it can be saved.
    second["revision"] = stored["revision"].clone();
    let saved = client.call("PUT", &path, second.clone()).await;
    assert_eq!(saved.status, StatusCode::OK);
    client.call("DELETE", &path, Value::Null).await;
    let gone = client.call("PUT", &path, second).await;
    assert_eq!(gone.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_tick_counts_while_enough_was_bought() {
    let client = Client::logged_in().await;
    let pancakes = client.add_meal("Palačinky", true, "300 g mouka").await;
    let buns = client.add_meal("Buchty", true, "500 g mouka").await;
    let monday = next_monday();
    let list = format!("/api/shopping/{monday}");
    client.plan_day(monday, "family", pancakes).await;
    let shown = client.item(&list, "mouka").await;
    assert_eq!(client.tick(&list, &shown).await, 204);
    assert_eq!(client.item(&list, "mouka").await["bought"], true);

    // Somebody plans one more dinner: 300 g is not enough for both.
    let thursday = monday + 3.days();
    client.plan_day(thursday, "family", buns).await;
    let more = client.item(&list, "mouka").await;
    assert_eq!(
        (&more["quantity"], &more["bought"]),
        (&json!("800 g"), &json!(false))
    );
    // A page that still shows 300 g cannot tick 800 g.
    assert_eq!(client.tick(&list, &shown).await, 409);
    assert_eq!(client.item(&list, "mouka").await["bought"], false);
    // Without that dinner what was bought is enough again.
    let day = client.day(thursday).await;
    client.set_day(&day, "nobody", None, true).await;
    assert_eq!(client.item(&list, "mouka").await["bought"], true);

    // The same food in another unit: nobody can tell, so it is not bought.
    let path = format!("/api/meals/{pancakes}");
    let mut meal = client.get(&path).await;
    meal["ingredients"] = json!("2 hrnky mouka");
    client.call("PUT", &path, meal).await;
    assert_eq!(client.item(&list, "mouka").await["bought"], false);
}

#[tokio::test]
async fn a_late_tick_has_no_lasting_effect() {
    let client = Client::logged_in().await;
    let risotto = client.add_meal("Rizoto", true, "300 g rýže\nsůl").await;
    let monday = next_monday();
    let list = format!("/api/shopping/{monday}");
    client.plan_day(monday, "family", risotto).await;
    let rice = client.item(&list, "rýže").await;

    // One phone buys the rice and puts it away, another ticks it only then.
    assert_eq!(client.tick(&list, &rice).await, 204);
    assert_eq!(client.stock(&list, &["rýže"]).await.status, 200);
    assert_eq!(client.tick(&list, &rice).await, 409);

    // The salt is ticked and also written down at home by hand.
    let salt = client.item(&list, "sůl").await;
    assert_eq!(client.tick(&list, &salt).await, 204);
    client
        .call("POST", "/api/pantry", json!({ "names": "sůl" }))
        .await;

    // Both are used up: they have to be bought again.
    for food in client.get("/api/pantry").await.as_array().expect("foods") {
        let path = format!("/api/pantry/{}", food["id"]);
        client.call("DELETE", &path, Value::Null).await;
    }
    for name in ["rýže", "sůl"] {
        let item = client.item(&list, name).await;
        assert_eq!(
            (&item["at_home"], &item["bought"]),
            (&json!(false), &json!(false))
        );
    }

    // And what is not on the list any more cannot be ticked.
    let day = client.day(monday).await;
    client.set_day(&day, "nobody", None, true).await;
    assert_eq!(client.tick(&list, &rice).await, 409);
    assert_eq!(client.get(&list).await, json!([]));
}

#[tokio::test]
async fn only_what_the_page_showed_as_bought_moves_to_the_pantry() {
    let client = Client::logged_in().await;
    let first = client.add_meal("Rizoto", true, "300 g rýže\nsůl").await;
    let second = client.add_meal("Nákyp", true, "200 g rýže").await;
    let monday = next_monday();
    let list = format!("/api/shopping/{monday}");
    client.plan_day(monday, "family", first).await;
    for name in ["rýže", "sůl"] {
        let item = client.item(&list, name).await;
        assert_eq!(client.tick(&list, &item).await, 204);
    }
    // One more dinner: the rice bought is not enough, but the page shows it so.
    client.plan_day(monday + 1.day(), "family", second).await;
    let refused = client.stock(&list, &["rýže", "sůl"]).await;
    assert_eq!(refused.status, StatusCode::CONFLICT);
    assert_eq!(client.get("/api/pantry").await, json!([]));
    assert_eq!(client.item(&list, "sůl").await["bought"], true);

    // What another phone ticked meanwhile stays where it is.
    let rice = client.item(&list, "rýže").await;
    assert_eq!(client.tick(&list, &rice).await, 204);
    assert_eq!(client.stock(&list, &["sůl"]).await.status, 200);
    assert_eq!(client.item(&list, "rýže").await["bought"], true);
    assert_eq!(client.item(&list, "sůl").await["at_home"], true);
    // And what it has moved already cannot be moved or unticked again.
    let salt = client.item(&list, "sůl").await;
    assert_eq!(client.stock(&list, &["sůl"]).await.status, 409);
    let untick = json!({ "key": salt["key"], "bought": false });
    assert_eq!(client.call("PUT", &list, untick).await.status, 409);
    let untick = json!({ "key": rice["key"], "bought": false });
    assert_eq!(client.call("PUT", &list, untick).await.status, 204);
}

#[tokio::test]
async fn a_stale_page_removes_no_other_food() {
    let client = Client::logged_in().await;
    let add = async |name: &str| {
        let food = json!({ "names": name });
        client.call("POST", "/api/pantry", food).await.body[0]["id"].clone()
    };
    let rice = format!("/api/pantry/{}", add("rýže").await);
    client.call("DELETE", &rice, Value::Null).await;
    add("vejce").await;
    // Another phone still shows the rice.
    client.call("DELETE", &rice, Value::Null).await;
    assert_eq!(client.get("/api/pantry").await[0]["name"], "vejce");
}

#[tokio::test]
async fn strange_names_do_not_stop_the_move_to_the_pantry() {
    let client = Client::logged_in().await;
    let long = "kvalitní hovězí maso z přední části nebo ze zadní části podle toho, co zrovna mají";
    let long = long.replace(',', " všechno a");
    assert!(long.chars().count() > 80);
    let endless = "a".repeat(100);
    let ingredients = format!("1 kg {long}\n2 brambory\n???\n🍎\n{endless}");
    let meal = client.add_meal("Dlouhé", true, &ingredients).await;
    let monday = next_monday();
    let list = format!("/api/shopping/{monday}");
    client.plan_day(monday, "family", meal).await;
    let shown = client.get(&list).await;
    let shown = shown.as_array().expect("a list");
    assert_eq!(shown.len(), 5);
    for item in shown {
        assert_eq!(client.tick(&list, item).await, 204, "{item}");
    }
    let names: Vec<&str> = shown.iter().filter_map(|i| i["name"].as_str()).collect();
    let answer = client.stock(&list, &names).await;
    assert_eq!(answer.status, StatusCode::OK);
    for item in answer.body.as_array().expect("a list") {
        let name = item["name"].as_str().expect("a name");
        // What the pantry cannot hold stays ticked.
        let kept = !["???", "🍎", &endless].contains(&name);
        assert_eq!(item["at_home"], kept, "{name}");
        assert_eq!(item["bought"], !kept, "{name}");
    }
    assert_eq!(
        client.get("/api/pantry").await.as_array().map(Vec::len),
        Some(2)
    );
}

#[tokio::test]
async fn food_in_two_units_is_listed_and_ticked_with_both() {
    let client = Client::logged_in().await;
    let buns = client.add_meal("Buchty", true, "hladká mouka 500 g").await;
    let sauce = client
        .add_meal("Omáčka", true, "hladká mouka 2 lžíce, na jíšku")
        .await;
    let monday = next_monday();
    let list = format!("/api/shopping/{monday}");
    client.plan_day(monday, "family", buns).await;
    client.plan_day(monday + 1.day(), "family", sauce).await;
    let flour = client.item(&list, "hladká mouka").await;
    assert_eq!(flour["quantity"], "500 g + 2 lžíce");
    assert_eq!(client.tick(&list, &flour).await, 204);
    assert_eq!(client.item(&list, "hladká mouka").await["bought"], true);

    // More of one unit is not made up for by the other one.
    client.plan_day(monday + 2.days(), "family", sauce).await;
    let more = client.item(&list, "hladká mouka").await;
    assert_eq!(more["quantity"], "500 g + 4 lžíce");
    assert_eq!(more["bought"], false);
    assert_eq!(client.tick(&list, &more).await, 204);
    // Less is enough, also without one of the units.
    let day = client.day(monday).await;
    client.set_day(&day, "nobody", None, true).await;
    let less = client.item(&list, "hladká mouka").await;
    assert_eq!(
        (&less["quantity"], &less["bought"]),
        (&json!("4 lžíce"), &json!(true))
    );
}

/// Something that begins like a JPEG.
fn picture(fill: u8, bytes: usize) -> Vec<u8> {
    let mut picture = vec![fill; bytes];
    picture[..3].copy_from_slice(&[0xff, 0xd8, 0xff]);
    picture
}

impl Client {
    /// Changes the photo from what the page shows now.
    async fn put_photo(&self, meal: i64, small: &[u8], large: &[u8]) -> Answer {
        let path = format!("/api/meals/{meal}");
        let shown = self.call("GET", &path, Value::Null).await.body;
        let shown = shown["photo"].as_str().unwrap_or("none");
        self.replace_photo(meal, shown, small, large).await
    }

    async fn replace_photo(&self, meal: i64, shown: &str, small: &[u8], large: &[u8]) -> Answer {
        let thumb = small.len();
        let path = format!("/api/meals/{meal}/photo?shown={shown}&thumb={thumb}");
        let request = Request::builder()
            .method("PUT")
            .uri(path)
            .header(header::HOST, HOST)
            .header(header::COOKIE, &self.cookie)
            .body(Body::from([small, large].concat()))
            .expect("a request");
        self.send(request).await
    }

    async fn picture(&self, path: &str) -> (StatusCode, Vec<String>, Vec<u8>) {
        let request = Request::builder()
            .uri(path)
            .header(header::HOST, HOST)
            .header(header::COOKIE, &self.cookie)
            .body(Body::empty())
            .expect("a request");
        let response = self.app.clone().oneshot(request).await.expect("infallible");
        let headers = [
            header::CONTENT_TYPE,
            header::CACHE_CONTROL,
            header::X_CONTENT_TYPE_OPTIONS,
        ]
        .map(|name| match response.headers().get(name) {
            Some(value) => value.to_str().expect("text").to_owned(),
            None => String::new(),
        });
        let status = response.status();
        let body = response.into_body().collect().await.expect("a body");
        (status, headers.to_vec(), body.to_bytes().to_vec())
    }
}

#[tokio::test]
async fn a_meal_has_one_photo_in_two_sizes() {
    let client = Client::logged_in().await;
    let id = client.add_meal("Buchty", true, "").await;
    let path = format!("/api/meals/{id}");
    assert_eq!(client.get(&path).await["photo"], Value::Null);

    let (small, large) = (picture(1, 9000), picture(2, 100_001));
    let answer = client.put_photo(id, &small, &large).await;
    assert_eq!(answer.status, StatusCode::OK);
    let version = answer.body["photo"].as_str().expect("a version").to_owned();

    // Everything that shows a meal knows the version, nothing more.
    client.plan_day(today(), "two", id).await;
    let ask = json!({
        "date": today(), "who": "two", "max_minutes": null, "prefer_at_home": false
    });
    let suggestion = client.call("POST", "/api/suggest", ask).await.body;
    for shown in [
        &client.get("/api/meals").await[0],
        &client.get(&path).await,
        &client.day(today()).await["meal"],
        &suggestion["suggestion"]["meal"],
    ] {
        assert_eq!(shown["photo"], json!(version));
    }

    for (kind, content) in [("thumb", &small), ("photo", &large)] {
        let (status, headers, body) = client.picture(&format!("{path}/{kind}/{version}")).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(headers[0], "image/jpeg");
        assert_eq!(headers[1], "private, max-age=31536000, immutable");
        assert_eq!(headers[2], "nosniff");
        assert!(body == *content, "{kind}");
    }

    // The same photo keeps its version, another one gets another. The old
    // address then shows the new photo but is not to be remembered.
    let same = client.put_photo(id, &small, &large).await;
    assert_eq!(same.body["photo"], json!(version));
    let other = client.put_photo(id, &small, &picture(3, 500)).await;
    assert_ne!(other.body["photo"], json!(version));
    let (_, headers, body) = client.picture(&format!("{path}/photo/{version}")).await;
    assert_eq!((headers[1].as_str(), body.len()), ("no-store", 500));

    let shown = other.body["photo"].as_str().expect("a version");
    client
        .call(
            "DELETE",
            &format!("{path}/photo?shown={shown}"),
            Value::Null,
        )
        .await;
    assert_eq!(client.get(&path).await["photo"], Value::Null);
    let (status, _, _) = client.picture(&format!("{path}/photo/{version}")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_photo_changed_by_somebody_else_is_not_overwritten() {
    let client = Client::logged_in().await;
    let id = client.add_meal("Buchty", true, "").await;
    let path = format!("/api/meals/{id}");
    let small = picture(0, 100);
    let (first, second) = (picture(1, 1000), picture(2, 1000));
    let version = |answer: &Answer| answer.body["photo"].as_str().map(str::to_owned);
    let one = client.replace_photo(id, "none", &small, &first).await;
    let one = version(&one).expect("saved");

    // Another phone still shows the meal without a photo.
    let late = client.replace_photo(id, "none", &small, &second).await;
    assert_eq!(late.status, StatusCode::CONFLICT);
    assert_eq!(client.get(&path).await["photo"], json!(one));
    // The same request again, because its answer got lost, is no conflict.
    let again = client.replace_photo(id, "none", &small, &first).await;
    assert_eq!(version(&again).as_ref(), Some(&one));

    // Once it knows the photo, it may replace it.
    let two = client.replace_photo(id, &one, &small, &second).await;
    let two = version(&two).expect("saved");
    let remove = async |shown: &str| {
        let path = format!("{path}/photo?shown={shown}");
        client.call("DELETE", &path, Value::Null).await.status
    };
    assert_eq!(remove(&one).await, StatusCode::CONFLICT);
    assert_eq!(client.get(&path).await["photo"], json!(two));
    assert_eq!(remove(&two).await, StatusCode::NO_CONTENT);
    assert_eq!(remove(&two).await, StatusCode::NO_CONTENT);
    let late = client.replace_photo(id, &two, &small, &first).await;
    assert_eq!(late.status, StatusCode::CONFLICT);
    // A page must say what it showed.
    let silent = client
        .call("DELETE", &format!("{path}/photo"), Value::Null)
        .await;
    assert_eq!(silent.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn refuses_what_is_not_a_small_jpeg() {
    let client = Client::logged_in().await;
    let id = client.add_meal("Buchty", true, "").await;
    let good = picture(1, 1000);
    for (small, large) in [
        (&good, &b"<svg onload=alert(1)>".to_vec()),
        (&b"GIF89a".to_vec(), &good),
        (&good, &Vec::new()),
        (&picture(1, 41 * 1024), &good),
        (&good, &picture(1, 601 * 1024)),
        (&good, &picture(1, 2_000_000)),
    ] {
        let answer = client.put_photo(id, small, large).await;
        assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY);
    }
    // The biggest allowed one is more than other requests may send.
    let (small, large) = (picture(1, 40 * 1024), picture(1, 600 * 1024));
    let answer = client.put_photo(id, &small, &large).await;
    assert_eq!(answer.status, StatusCode::OK);
    assert_eq!(client.put_photo(999, &good, &good).await.status, 404);

    // A removed meal takes its photo along, and nobody else sees any.
    let version = answer.body["photo"].as_str().expect("a version");
    let path = format!("/api/meals/{id}/photo/{version}");
    let stranger = Client {
        app: client.app.clone(),
        cookie: String::new(),
    };
    assert_eq!(stranger.picture(&path).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(stranger.put_photo(id, &good, &good).await.status, 401);
    client
        .call("DELETE", &format!("/api/meals/{id}"), Value::Null)
        .await;
    assert_eq!(client.picture(&path).await.0, StatusCode::NOT_FOUND);
    assert_eq!(client.put_photo(id, &good, &good).await.status, 404);
}

#[tokio::test]
async fn a_new_meal_sent_again_is_not_added_twice() {
    let client = Client::logged_in().await;
    let add = async |name: &str, key: Value| {
        let meal = json!({
            "name": name, "servings": 4, "minutes": null, "kids_eat": true,
            "ingredients": "", "steps": "", "form_key": key
        });
        client.call("POST", "/api/meals", meal).await
    };
    let first = add("Buchty", json!("one")).await.body;
    assert_eq!(first["again"], false);

    // The answer got lost and the name was even changed meanwhile.
    let again = add("Buchty s mákem", json!("one")).await.body;
    assert_eq!(again["again"], true);
    assert_eq!(again["id"], first["id"]);
    let path = format!("/api/meals/{}", first["id"]);
    assert_eq!(client.get(&path).await["name"], "Buchty");
    let mut change = client.get(&path).await;
    change["name"] = json!("Buchty s mákem");
    change["revision"] = again["revision"].clone();
    let changed = client.call("PUT", &path, change.clone()).await;
    assert_eq!(changed.status, StatusCode::OK);

    // Somebody changed the meal since then: the form learns about it.
    let late = add("Buchty", json!("one")).await.body;
    assert_eq!(late["revision"], first["revision"]);
    let late = client.call("PUT", &path, change).await;
    assert_eq!(late.status, StatusCode::CONFLICT);

    // Another form, or none, is another meal.
    for key in [json!("two"), Value::Null] {
        let taken = add("Buchty s mákem", key).await;
        assert_eq!(taken.status, StatusCode::UNPROCESSABLE_ENTITY);
    }
    let long = add("Koláč", json!("k".repeat(65))).await;
    assert_eq!(long.status, StatusCode::UNPROCESSABLE_ENTITY);
    // A refused attempt leaves nothing behind, and a removed meal is gone.
    assert_eq!(add("Koláč", json!("two")).await.body["again"], false);
    client.call("DELETE", &path, Value::Null).await;
    let new = add("Buchty", json!("one")).await.body;
    assert_eq!(new["again"], false);
    assert_ne!(new["id"], first["id"]);
}

#[tokio::test]
async fn an_imported_meal_keeps_its_key() {
    let client = Client::logged_in().await;
    let meal = |name: &str, slug: Value| {
        json!({
            "name": name, "servings": 4, "minutes": null, "kids_eat": true,
            "ingredients": "", "steps": "", "slug": slug
        })
    };
    let added = client
        .call("POST", "/api/meals", meal("Svíčková", json!("svickova")))
        .await;
    let path = format!("/api/meals/{}", added.body["id"]);

    // The form knows nothing about keys; another key does not replace it.
    let mut change = meal("Svíčková na smetaně", Value::Null);
    change["revision"] = added.body["revision"].clone();
    let changed = client.call("PUT", &path, change).await;
    let mut change = meal("Svíčková od babičky", json!("jina"));
    change["revision"] = changed.body["revision"].clone();
    client.call("PUT", &path, change).await;
    let stored = client.get(&path).await;
    assert_eq!(
        (&stored["slug"], &stored["name"]),
        (&json!("svickova"), &json!("Svíčková od babičky"))
    );

    // Nobody else gets the key while the meal is there; nor a strange one.
    for slug in ["svickova", "Svíčková", "../x", ""] {
        let answer = client
            .call("POST", "/api/meals", meal("Jiná", json!(slug)))
            .await;
        assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY, "{slug}");
    }
    assert_eq!(
        client.get("/api/meals").await.as_array().map(Vec::len),
        Some(1)
    );
    client.call("DELETE", &path, Value::Null).await;
    let again = client
        .call("POST", "/api/meals", meal("Svíčková", json!("svickova")))
        .await;
    assert_eq!(again.status, StatusCode::OK);
}

#[tokio::test]
async fn a_long_login_is_refused_unread() {
    let client = Client::new();
    let body = json!({ "password": "a".repeat(5000) });
    let answer = client.call("POST", "/api/login", body).await;
    assert_eq!(answer.status, StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
async fn adds_names_in_bulk_and_checks_meals() {
    let client = Client::logged_in().await;
    client.add_meal("Čočka na kyselo", true, "").await;
    let names = json!({ "names": "cocka na kyselo\n\n Palačinky \nPalačinky", "kids_eat": true });
    let answer = client.call("POST", "/api/meals/names", names).await;
    assert_eq!(answer.body, json!({ "added": 1, "skipped": 2 }));

    let bad = json!({
        "name": "X", "servings": 0, "minutes": null, "kids_eat": true,
        "ingredients": "", "steps": ""
    });
    let answer = client.call("POST", "/api/meals", bad).await;
    assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(answer.body["message"], "Počet porcí musí být 1 až 50.");
}

#[tokio::test]
async fn recipe_is_counted_for_the_eaters() {
    let client = Client::logged_in().await;
    let meal = client
        .add_meal("Lívance", true, "500 ml mléko\n2 vejce, větší")
        .await;
    let recipe = client.get(&format!("/api/meals/{meal}?who=two")).await;
    assert_eq!(recipe["portions"], 2);
    assert_eq!(recipe["scaled"][0]["quantity"], "250 ml");
    assert_eq!(recipe["scaled"][1]["quantity"], "1×");
    assert_eq!(recipe["scaled"][1]["note"], "větší");
}
