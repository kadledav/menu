//! The API as the browser sees it, on an in-memory database.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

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

#[path = "api/access.rs"]
mod access;
#[path = "api/planning.rs"]
mod planning;
#[path = "api/tonight.rs"]
mod tonight;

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
        Self::at(Some(HOST))
    }

    /// Of a server that is told its public host, or is not.
    fn at(public_host: Option<&str>) -> Self {
        let config = Config {
            listen: ([127, 0, 0, 1], 0).into(),
            database: PathBuf::new(),
            time_zone: TimeZone::UTC,
            password: PASSWORD.to_owned(),
            public_host: public_host.map(str::to_owned),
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

    /// Two adults and two children who eat as much: four portions for the family.
    async fn with_big_eaters() -> Self {
        let client = Self::logged_in().await;
        let settings = json!({ "adults": 2, "children": 2, "child_eats_whole": true });
        let answer = client.call("PUT", "/api/settings", settings).await;
        assert_eq!(answer.status, StatusCode::NO_CONTENT);
        client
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
    async fn set_day(&self, shown: &Value, who: &str, meal: Option<i64>) -> Answer {
        let path = format!("/api/day/{}", shown["date"].as_str().expect("a date"));
        let body = json!({
            "who": who, "meal_id": meal, "revision": shown["revision"]
        });
        self.call("PUT", &path, body).await
    }

    async fn plan_day(&self, date: Date, who: &str, meal: i64) {
        let shown = self.day(date).await;
        let answer = self.set_day(&shown, who, Some(meal)).await;
        assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
    }

    /// Everything on a shopping list.
    async fn items(&self, list: &str) -> Vec<Value> {
        let list = self.get(list).await;
        let mut items = list["items"].as_array().expect("a list").clone();
        // What a phone sends with a tick.
        for item in &mut items {
            item["stamp"] = list["stamp"].clone();
        }
        items
    }

    async fn item(&self, list: &str, name: &str) -> Value {
        let items = self.items(list).await;
        items
            .iter()
            .find(|item| item["name"] == name)
            .cloned()
            .unwrap_or_default()
    }

    /// Moves the items with these names, all listed, to the food at home.
    async fn stock(&self, list: &str, names: &[&str]) -> Answer {
        let shown = self.items(list).await;
        let mut keys: Vec<&Value> = shown
            .iter()
            .filter(|item| item["name"].as_str().is_some_and(|n| names.contains(&n)))
            .map(|item| &item["key"])
            .collect();
        // The same food may be there twice, at home and to be bought.
        keys.dedup();
        assert_eq!(keys.len(), names.len());
        self.call("POST", &format!("{list}/stock"), json!({ "keys": keys }))
            .await
    }

    /// Removes a food at home as the page shows it.
    async fn eat(&self, food: &Value) -> StatusCode {
        let path = format!("/api/pantry/{}?revision={}", food["id"], food["revision"]);
        self.call("DELETE", &path, Value::Null).await.status
    }

    /// Sends one change of the shopping, as a phone does. Returns the list.
    async fn change(&self, list: &str, mut change: Value) -> Value {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let week = list.rsplit('/').next();
        if change["id"].is_null() {
            change["id"] = json!(format!("c{}", NEXT.fetch_add(1, Ordering::Relaxed)));
        }
        change["week"] = json!(week);
        let sent = json!({ "week": week, "changes": [change] });
        let answer = self.call("POST", "/api/shopping/changes", sent).await;
        assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
        assert_eq!(answer.body["refused"], json!([]));
        answer.body
    }

    async fn tick(&self, list: &str, shown: &Value) -> Value {
        let mut tick = shown.clone();
        tick["kind"] = json!("tick");
        tick["since"] = json!(today());
        self.change(list, tick).await
    }

    async fn untick(&self, list: &str, shown: &Value) -> Value {
        let untick = json!({ "kind": "untick", "key": shown["key"], "marks": shown["marks"] });
        self.change(list, untick).await
    }
}

/// Lines of a list that are to be bought, or those in the basket.
fn lines(list: &Value, bought: bool) -> Vec<String> {
    let items = list["items"].as_array().expect("a list").iter();
    items
        .filter(|item| item["at_home"] == false && item["bought"] == bought)
        .map(|item| {
            let words = [&item["name"], &item["quantity"]];
            let words = words.iter().filter_map(|word| word.as_str());
            words.collect::<Vec<_>>().join(" ")
        })
        .collect()
}

fn today() -> Date {
    Zoned::now().with_time_zone(TimeZone::UTC).date()
}

/// The Monday after this week: all its days are ahead, whatever day it is.
fn this_monday() -> Date {
    next_monday() - 7.days()
}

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
async fn fills_a_week_without_repeats_and_keeps_what_is_planned() {
    let client = Client::logged_in().await;
    for n in 0..7 {
        client.add_meal(&format!("Jídlo {n}"), true, "").await;
    }
    let planned = client.add_meal("Dané", true, "").await;
    let monday = next_monday();
    let friday = monday + 4.days();
    client.plan_day(friday, "two", planned).await;

    let mut days = week_days(monday, "family");
    days[4]["revision"] = json!(1);
    days[6]["who"] = json!("nobody");
    let request = json!({ "days": days, "workday_minutes": 45, "prefer_at_home": false });
    let week = client
        .call("POST", &format!("/api/week/{monday}"), request)
        .await
        .body["days"]
        .take();

    let mut ids: Vec<i64> = (0..6)
        .map(|n| week[n]["meal"]["id"].as_i64().expect("a meal"))
        .collect();
    assert_eq!(ids[4], planned);
    assert_eq!(week[4]["who"], "two");
    assert_eq!(week[6]["meal"], Value::Null);
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), 6, "no meal twice");
}

#[tokio::test]
async fn adds_up_the_shopping_for_the_people_who_eat() {
    let client = Client::with_big_eaters().await;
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
    let list = client.items(&path).await;
    let item = |name: &str| {
        list.iter()
            .find(|item| item["name"] == name)
            .cloned()
            .unwrap_or_default()
    };
    // Two portions of soup are half the recipe.
    assert_eq!(item("cibule")["quantity"], "5×");
    assert_eq!(item("cibule")["meals"], json!(["Polévka", "Guláš"]));
    // "mrkve" is the same food.
    assert_eq!(item("mrkev")["quantity"], "300 g");
    assert_eq!(item("sůl")["at_home"], true);

    client.tick(&path, &item("cibule")).await;
    let after = client.stock(&path, &["cibule"]).await.body;
    let onion = after["items"]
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
        let answer = client.set_day(shown, "two", Some(meal)).await;
        assert_eq!(answer.status, StatusCode::CONFLICT);
    }
    assert_eq!(client.day(planned).await, after);
    // The name is free again.
    client.add_meal("Rizoto", true, "").await;
}

/// The answer to a change has the day, and more.
fn assert_answered(day: &Value, answer: &Value) {
    for (key, value) in day.as_object().expect("a day") {
        assert_eq!(value, &answer[key], "{key}");
    }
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
        client.set_day(&shown, "family", Some(stew)),
        client.set_day(&shown, "family", Some(fish)),
    );
    assert_eq!(first.status, StatusCode::OK);
    assert_eq!(second.status, StatusCode::CONFLICT);
    assert!(second.body["message"].is_string());
    let stored = client.day(today()).await;
    assert_answered(&stored, &first.body);
    assert_eq!(stored["meal"]["id"], stew);

    // Then one of them changes it, and the other changes only who eats.
    let changed = client.set_day(&stored, "two", Some(fish)).await;
    let tap = client.set_day(&stored, "family", Some(stew)).await;
    assert_eq!(tap.status, StatusCode::CONFLICT);
    assert_answered(&client.day(today()).await, &changed.body);
    // A revision nobody has seen is wrong too.
    let mut future = changed.body.clone();
    future["revision"] = json!(99);
    let answer = client.set_day(&future, "two", Some(stew)).await;
    assert_eq!(answer.status, StatusCode::CONFLICT);
}

#[tokio::test]
async fn past_days_do_not_change() {
    let client = Client::logged_in().await;
    let meal = client.add_meal("Guláš", true, "").await;
    let yesterday = today() - 1.day();
    let shown = client.day(yesterday).await;
    let answer = client.set_day(&shown, "two", Some(meal)).await;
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
    assert_eq!(client.get(&path).await, first.body["days"]);

    // One day changed since: the other six stay too.
    let mut days = days;
    for day in &mut days {
        day["revision"] = json!(1);
    }
    let sunday = client.day(monday + 6.days()).await;
    client.set_day(&sunday, "nobody", None).await;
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
async fn what_was_bought_counts_and_the_rest_is_still_to_be_bought() {
    let client = Client::with_big_eaters().await;
    let pancakes = client.add_meal("Palačinky", true, "300 g mouka").await;
    let buns = client.add_meal("Buchty", true, "500 g mouka").await;
    let monday = next_monday();
    let list = format!("/api/shopping/{monday}");
    client.plan_day(monday, "family", pancakes).await;
    let shown = client.item(&list, "mouka").await;
    let bought = client.tick(&list, &shown).await;
    assert_eq!(lines(&bought, true), ["mouka 300 g"]);

    // Somebody plans one more dinner: 300 g is not enough for both.
    let thursday = monday + 3.days();
    client.plan_day(thursday, "family", buns).await;
    let split = (
        vec!["mouka 500 g".to_owned()],
        vec!["mouka 300 g".to_owned()],
    );
    let now = client.get(&list).await;
    assert_eq!((lines(&now, false), lines(&now, true)), split);
    // A phone that still shows 300 g ticks no more than that.
    let now = client.tick(&list, &shown).await;
    assert_eq!((lines(&now, false), lines(&now, true)), split);
    // Without that dinner what was bought is enough again.
    let day = client.day(thursday).await;
    client.set_day(&day, "nobody", None).await;
    assert_eq!(client.item(&list, "mouka").await["bought"], true);

    // The same food in another unit: nobody can tell, so it is not bought.
    let path = format!("/api/meals/{pancakes}");
    let mut meal = client.get(&path).await;
    meal["ingredients"] = json!("2 hrnky mouka");
    client.call("PUT", &path, meal).await;
    assert_eq!(client.item(&list, "mouka").await["bought"], false);
}

#[tokio::test]
async fn a_tick_that_comes_late_buys_nothing_twice() {
    let client = Client::logged_in().await;
    let risotto = client.add_meal("Rizoto", true, "300 g rýže\nsůl").await;
    let monday = next_monday();
    let list = format!("/api/shopping/{monday}");
    client.plan_day(monday, "family", risotto).await;
    let rice = client.item(&list, "rýže").await;

    // One phone buys the rice and puts it away, another ticks it only then.
    client.tick(&list, &rice).await;
    assert_eq!(client.stock(&list, &["rýže"]).await.status, 200);
    let late = client.tick(&list, &rice).await;
    assert_eq!(lines(&late, true), [""; 0]);

    // The salt is ticked and also written down at home by hand.
    let salt = client.item(&list, "sůl").await;
    client.tick(&list, &salt).await;
    client
        .call("POST", "/api/pantry", json!({ "names": "sůl" }))
        .await;

    // Both are used up: they have to be bought again.
    for food in client.get("/api/pantry").await.as_array().expect("foods") {
        client.eat(food).await;
    }
    for name in ["rýže", "sůl"] {
        let item = client.item(&list, name).await;
        assert_eq!(
            (&item["at_home"], &item["bought"]),
            (&json!(false), &json!(false))
        );
    }

    // The dinner is called off while somebody has the rice in the basket.
    let rice = client.item(&list, "rýže").await;
    let day = client.day(monday).await;
    client.set_day(&day, "nobody", None).await;
    assert_eq!(client.items(&list).await, [json!(null); 0]);
    let late = client.tick(&list, &rice).await;
    assert_eq!(lines(&late, true).len(), 1);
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
        client.tick(&list, &item).await;
    }
    // Somebody takes the rice back, but the page still shows it as bought.
    client.plan_day(monday + 1.day(), "family", second).await;
    let shown = client.items(&list).await;
    let rice = shown
        .iter()
        .find(|item| item["name"] == "rýže" && item["bought"] == true);
    client.untick(&list, rice.expect("the rice bought")).await;
    let refused = client.stock(&list, &["rýže", "sůl"]).await;
    assert_eq!(refused.status, StatusCode::CONFLICT);
    assert_eq!(client.get("/api/pantry").await, json!([]));
    assert_eq!(client.item(&list, "sůl").await["bought"], true);

    // What another phone ticked meanwhile stays where it is.
    let rice = client.item(&list, "rýže").await;
    client.tick(&list, &rice).await;
    assert_eq!(client.stock(&list, &["sůl"]).await.status, 200);
    assert_eq!(client.item(&list, "rýže").await["bought"], true);
    assert_eq!(client.item(&list, "sůl").await["at_home"], true);
    // And what it has moved already cannot be moved or unticked again.
    let mut salt = client.item(&list, "sůl").await;
    assert_eq!(client.stock(&list, &["sůl"]).await.status, 409);
    salt["marks"] = json!(["c0", "c1", "c2", ""]);
    let after = client.untick(&list, &salt).await;
    assert_eq!(lines(&after, false), [""; 0]);
    let rice = client.item(&list, "rýže").await;
    let after = client.untick(&list, &rice).await;
    assert_eq!(lines(&after, false).len(), 1);
}

#[tokio::test]
async fn a_stale_page_removes_no_other_food() {
    let client = Client::logged_in().await;
    let add = async |name: &str| {
        let food = json!({ "names": name });
        client.call("POST", "/api/pantry", food).await.body[0].clone()
    };
    let rice = add("rýže").await;
    assert_eq!(client.eat(&rice).await, 204);
    add("vejce").await;
    // Another phone still shows the rice.
    assert_eq!(client.eat(&rice).await, 204);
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
    let shown = client.items(&list).await;
    assert_eq!(shown.len(), 5);
    for item in &shown {
        client.tick(&list, item).await;
    }
    let names: Vec<&str> = shown.iter().filter_map(|i| i["name"].as_str()).collect();
    let answer = client.stock(&list, &names).await;
    assert_eq!(answer.status, StatusCode::OK);
    for item in answer.body["items"].as_array().expect("a list") {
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
    let client = Client::with_big_eaters().await;
    let buns = client.add_meal("Buchty", true, "hladká mouka 500 g").await;
    let sauce = client
        .add_meal("Omáčka", true, "hladká mouka 2 lžíce, na jíšku")
        .await;
    let monday = next_monday();
    let list = format!("/api/shopping/{monday}");
    client.plan_day(monday, "family", buns).await;
    client.plan_day(monday + 1.day(), "family", sauce).await;
    let flour = client.item(&list, "hladká mouka").await;
    assert_eq!(flour["quantity"], "500 g + trochu");
    client.tick(&list, &flour).await;
    assert_eq!(client.item(&list, "hladká mouka").await["bought"], true);

    // More of one unit is not made up for by the other one.
    client.plan_day(monday + 2.days(), "family", sauce).await;
    let more = client.item(&list, "hladká mouka").await;
    assert_eq!(more["need"], json!({ "g": 500.0, "lžíce": 4.0 }));
    assert_eq!(more["bought"], false);
    client.tick(&list, &more).await;
    // Less is enough, also without one of the units.
    let day = client.day(monday).await;
    client.set_day(&day, "nobody", None).await;
    let less = client.item(&list, "hladká mouka").await;
    assert_eq!(
        (&less["quantity"], &less["bought"]),
        (&json!(null), &json!(true))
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
    assert_eq!(recipe["portions"], 2.0);
    assert_eq!(recipe["scaled"][0]["quantity"], "250 ml");
    assert_eq!(recipe["scaled"][1]["quantity"], "1×");
    assert_eq!(recipe["scaled"][1]["note"], "větší");
}

#[tokio::test]
async fn planning_a_week_never_wipes_it() {
    let client = Client::logged_in().await;
    for n in 0..9 {
        client.add_meal(&format!("Jídlo {n}"), true, "").await;
    }
    let chosen = client.add_meal("Vybrané", true, "").await;
    let monday = next_monday();
    let path = format!("/api/week/{monday}");
    client.plan_day(monday, "two", chosen).await;
    let tuesday = client.day(monday + 1.day()).await;
    client.set_day(&tuesday, "nobody", None).await;

    // Asked for all the days, as they are now.
    let ask = async |replan: Option<bool>| {
        let shown = client.get(&path).await;
        let days: Vec<Value> = shown
            .as_array()
            .expect("days")
            .iter()
            .map(|day| json!({ "date": day["date"], "who": "family", "revision": day["revision"] }))
            .collect();
        let mut request = json!({ "days": days, "workday_minutes": null, "prefer_at_home": false });
        if let Some(replan) = replan {
            request["replan"] = json!(replan);
        }
        let mut answer = client.call("POST", &path, request).await;
        assert_eq!(answer.status, StatusCode::OK);
        answer.body["days"].take()
    };
    let planned = ask(None).await;
    assert_eq!(planned[0]["meal"]["id"], chosen);
    assert_eq!(planned[0]["who"], "two");
    assert_eq!(
        (&planned[1]["who"], &planned[1]["meal"]),
        (&json!("nobody"), &Value::Null)
    );
    for day in 2..7 {
        assert!(planned[day]["meal"].is_object(), "{day}");
    }
    // Once more there is nothing to fill in.
    assert_eq!(ask(Some(false)).await, planned);

    let again = ask(Some(true)).await;
    assert_eq!(again[0]["who"], "family");
    // Also a day without cooking, when it was asked for on purpose.
    for day in 0..7 {
        assert!(again[day]["meal"].is_object(), "{day}");
        assert_eq!(again[day]["revision"], 2, "{day}");
    }
}

#[tokio::test]
async fn planning_again_keeps_a_meal_that_nothing_else_replaces() {
    let client = Client::logged_in().await;
    let goulash = client.add_meal("Guláš", false, "").await;
    let monday = next_monday();
    client.plan_day(monday, "two", goulash).await;
    let shown = client.day(monday).await;
    // Children do not eat it and there is no other meal.
    let request = json!({
        "days": [{ "date": monday, "who": "family", "revision": shown["revision"] }],
        "workday_minutes": null, "prefer_at_home": false, "replan": true
    });
    let path = format!("/api/week/{monday}");
    let planned = client.call("POST", &path, request).await;
    assert_eq!(planned.status, StatusCode::OK);
    assert_eq!(planned.body["days"][0]["meal"]["id"], goulash);
}

#[tokio::test]
async fn dinners_that_change_places_do_not_ask_to_buy_again() {
    let client = Client::logged_in().await;
    let gratin = client
        .add_meal("Zapékaná brokolice", true, "2 brokolice")
        .await;
    let soup = client.add_meal("Polévka", true, "1 mrkev").await;
    let monday = next_monday();
    let friday = monday + 4.days();
    let list = format!("/api/shopping/{monday}");
    client.plan_day(monday, "two", gratin).await;
    client.plan_day(friday, "two", soup).await;
    let broccoli = client.item(&list, "brokolice").await;
    client.tick(&list, &broccoli).await;
    client.stock(&list, &["brokolice"]).await;
    assert_eq!(client.pantry().await[0]["until"], json!(monday));

    client.plan_day(monday, "two", soup).await;
    // Between the two edits no dinner needs it.
    let waiting = client.pantry().await[0].clone();
    assert_eq!(
        (&waiting["until"], &waiting["likely_gone"]),
        (&Value::Null, &json!(false))
    );
    client.plan_day(friday, "two", gratin).await;
    assert_eq!(client.item(&list, "brokolice").await["at_home"], true);
    assert_eq!(client.pantry().await[0]["until"], json!(friday));
}

#[tokio::test]
async fn a_day_planned_meanwhile_stops_the_planning_of_the_week() {
    let client = Client::logged_in().await;
    let meal = client.add_meal("Guláš", true, "").await;
    let monday = next_monday();
    let path = format!("/api/week/{monday}");
    let shown = client.day(monday).await;
    let request = json!({
        "days": week_days(monday, "two"), "workday_minutes": null, "prefer_at_home": false
    });
    let (day, week) = tokio::join!(
        client.set_day(&shown, "family", Some(meal)),
        client.call("POST", &path, request.clone()),
    );
    assert_eq!(
        (day.status, week.status),
        (StatusCode::OK, StatusCode::CONFLICT)
    );
    let week = client.get(&path).await;
    assert_eq!(week[0]["meal"]["id"], meal);
    assert_eq!(week[1]["meal"], Value::Null);
}

impl Client {
    async fn pantry(&self) -> Vec<Value> {
        let foods = self.get("/api/pantry").await;
        foods.as_array().expect("foods").clone()
    }

    async fn change_food(&self, food: &Value, mut change: Value) -> Answer {
        change["revision"] = food["revision"].clone();
        let path = format!("/api/pantry/{}", food["id"]);
        self.call("PUT", &path, change).await
    }
}

#[tokio::test]
async fn food_moved_from_shopping_lasts_for_its_dinners_only() {
    let client = Client::logged_in().await;
    let gratin = client
        .add_meal("Zapékaná brokolice", true, "2 brokolice\n1 lžíce olej")
        .await;
    let monday = next_monday();
    let (tuesday, friday) = (monday + 1.day(), monday + 4.days());
    let list = format!("/api/shopping/{monday}");
    client.plan_day(tuesday, "family", gratin).await;
    let broccoli = client.item(&list, "brokolice").await;
    client.tick(&list, &broccoli).await;
    assert_eq!(client.stock(&list, &["brokolice"]).await.status, 200);
    let food = &client.pantry().await[0];
    assert_eq!(
        (&food["until"], &food["likely_gone"], &food["use_up"]),
        (&json!(tuesday), &json!(false), &json!(false))
    );

    // A later dinner, in this week and in the next one.
    let next = monday + 8.days();
    for date in [friday, next] {
        client.plan_day(date, "two", gratin).await;
    }
    let items = client.items(&list).await;
    let shown: Vec<_> = items
        .iter()
        .filter(|item| item["name"] == "brokolice")
        .map(|item| (item["at_home"].as_bool(), item["quantity"].as_str()))
        .collect();
    assert_eq!(shown, [(Some(false), Some("1×")), (Some(true), Some("2×"))]);
    let next_list = format!("/api/shopping/{next}");
    assert_eq!(client.item(&next_list, "brokolice").await["at_home"], false);

    // The same in the suggestion for a day and in the recipe of its dinner.
    let ask = json!({
        "date": tuesday, "who": "two", "max_minutes": null, "prefer_at_home": false
    });
    for (date, at_home) in [(tuesday, 1), (friday, 0)] {
        let mut ask = ask.clone();
        ask["date"] = json!(date);
        let answer = client.call("POST", "/api/suggest", ask.clone()).await;
        let suggestion = &answer.body["suggestion"];
        assert_eq!(suggestion["at_home"], at_home);
        // Oil is no reason to cook something else.
        assert_eq!(suggestion["ingredients"], 1);
        let missing = if at_home == 1 {
            json!([])
        } else {
            json!(["brokolice"])
        };
        assert_eq!(suggestion["missing"], missing);
        // Only from what is at home there is none on Friday.
        ask["prefer_at_home"] = json!(true);
        let answer = client.call("POST", "/api/suggest", ask).await;
        assert_eq!(answer.body["suggestion"].is_null(), at_home == 0);
        let path = format!("/api/meals/{gratin}?who=two&date={date}");
        let line = client.get(&path).await["scaled"][0].clone();
        assert_eq!(line["at_home"], at_home == 1);
    }

    // Written by hand it is there for all of them.
    client
        .call("POST", "/api/pantry", json!({ "names": "brokolici" }))
        .await;
    let items = client.items(&list).await;
    let broccoli: Vec<_> = items.iter().filter(|i| i["name"] == "brokolice").collect();
    assert_eq!(broccoli.len(), 1);
    assert_eq!(broccoli[0]["at_home"], true);
    let foods = client.pantry().await;
    assert_eq!((foods.len(), &foods[0]["until"]), (1, &Value::Null));
}

#[tokio::test]
async fn the_kitchen_holds_as_much_as_was_bought() {
    let client = Client::with_big_eaters().await;
    let risotto = client.add_meal("Rizoto", true, "320 g rýže").await;
    let monday = next_monday();
    let list = format!("/api/shopping/{monday}");
    client.plan_day(monday, "two", risotto).await;
    let recipe = format!("/api/meals/{risotto}?who=two&date={monday}");
    let rice = async |list: &str| {
        let items = client.items(list).await;
        let of = |at_home: bool| {
            let item = items.iter().find(|item| item["at_home"] == at_home);
            item.map(|item| item["quantity"].as_str().unwrap_or_default().to_owned())
        };
        let recipe = client.get(&recipe).await;
        let is_at_home = recipe["scaled"][0]["at_home"] == true;
        (of(false), of(true), is_at_home)
    };
    let amount = |amount: &str| Some(amount.to_owned());
    let shown = client.item(&list, "rýže").await;
    client.tick(&list, &shown).await;
    assert_eq!(client.stock(&list, &["rýže"]).await.status, 200);
    assert_eq!(rice(&list).await, (None, amount("160 g"), true));

    // Three adults, then twice as much rice in the recipe.
    let settings = json!({ "adults": 3, "children": 2, "child_eats_whole": true });
    client.call("PUT", "/api/settings", settings).await;
    let partly = (amount("80 g"), amount("160 g"), false);
    assert_eq!(rice(&list).await, partly);
    let path = format!("/api/meals/{risotto}");
    let mut meal = client.get(&path).await;
    meal["ingredients"] = json!("640 g rýže");
    client.call("PUT", &path, meal).await;
    let partly = (amount("320 g"), amount("160 g"), false);
    assert_eq!(rice(&list).await, partly);

    // They have the rest, whatever it becomes.
    let items = client.items(&list).await;
    let shown = items.iter().find(|item| item["at_home"] == false);
    let mut had = shown.expect("the rest").clone();
    had["had"] = json!(true);
    client.tick(&list, &had).await;
    let settings = json!({ "adults": 4, "children": 2, "child_eats_whole": true });
    client.call("PUT", "/api/settings", settings).await;
    assert_eq!(client.get(&recipe).await["scaled"][0]["at_home"], true);
    let items = client.items(&list).await;
    let to_buy = |item: &&Value| item["at_home"] == false && item["bought"] == false;
    assert_eq!(items.iter().filter(to_buy).count(), 0);
}

#[tokio::test]
async fn two_phones_at_the_shopping_list() {
    let client = Client::logged_in().await;
    let risotto = client
        .add_meal("Rizoto", true, "300 g rýže\n1 cibule")
        .await;
    let monday = next_monday();
    let list = format!("/api/shopping/{monday}");
    client.plan_day(monday, "family", risotto).await;
    let rice = client.item(&list, "rýže").await;
    // Both tick the same: no harm.
    tokio::join!(client.tick(&list, &rice), client.tick(&list, &rice));
    assert_eq!(client.item(&list, "rýže").await["bought"], true);

    // Both move it: once is enough, and the second one learns about it.
    let keys = json!({ "keys": [rice["key"]] });
    let path = format!("{list}/stock");
    let (first, second) = tokio::join!(
        client.call("POST", &path, keys.clone()),
        client.call("POST", &path, keys.clone()),
    );
    assert_eq!(
        (first.status, second.status),
        (StatusCode::OK, StatusCode::CONFLICT)
    );
    assert_eq!(client.pantry().await.len(), 1);

    // One moves the onion while the other unticks it.
    let onion = client.item(&list, "cibule").await;
    client.tick(&list, &onion).await;
    let onion = client.item(&list, "cibule").await;
    let (_, moved) = tokio::join!(
        client.untick(&list, &onion),
        client.stock(&list, &["cibule"]),
    );
    assert_eq!(moved.status, StatusCode::CONFLICT);
    assert_eq!(client.pantry().await.len(), 1);
}

#[tokio::test]
async fn a_stale_page_does_not_remove_food_bought_again() {
    let client = Client::logged_in().await;
    let soup = client.add_meal("Polévka", true, "1 pórek").await;
    let monday = next_monday();
    let list = format!("/api/shopping/{monday}");
    let buy = async |date: Date| {
        client.plan_day(date, "two", soup).await;
        let leek = client.item(&list, "pórek").await;
        client.tick(&list, &leek).await;
        assert_eq!(client.stock(&list, &["pórek"]).await.status, 200);
        client.pantry().await[0].clone()
    };
    let shown = buy(monday).await;
    let newer = buy(monday + 2.days()).await;
    assert_eq!(newer["id"], shown["id"]);
    for answer in [
        client.eat(&shown).await,
        client
            .change_food(&shown, json!({ "use_up": true }))
            .await
            .status,
        client
            .change_food(&shown, json!({ "still_there": true }))
            .await
            .status,
    ] {
        assert_eq!(answer, StatusCode::CONFLICT);
    }
    assert_eq!(client.pantry().await, std::slice::from_ref(&newer));

    // Two phones mark it at once.
    let mark = json!({ "use_up": true });
    let (first, second) = tokio::join!(
        client.change_food(&newer, mark.clone()),
        client.change_food(&newer, mark.clone()),
    );
    assert_eq!(
        (first.status, second.status),
        (StatusCode::OK, StatusCode::CONFLICT)
    );
    let marked = &first.body[0];
    assert_eq!(
        (&marked["use_up"], &marked["until"]),
        (&json!(true), &newer["until"])
    );
    // "It is still there" is for the next dinner that needs it, and leaves the mark.
    let kept = client
        .change_food(marked, json!({ "still_there": true }))
        .await
        .body;
    assert_eq!(
        (&kept[0]["use_up"], &kept[0]["until"]),
        (&json!(true), &json!(monday))
    );
    assert_eq!(client.eat(&kept[0]).await, StatusCode::NO_CONTENT);
    let late = client
        .change_food(&kept[0], json!({ "use_up": false }))
        .await;
    assert_eq!(late.status, StatusCode::CONFLICT);
}

#[tokio::test]
async fn food_to_be_used_up_decides_what_is_offered() {
    let client = Client::logged_in().await;
    for n in 0..20 {
        client
            .add_meal(&format!("Jídlo {n}"), true, "1 mrkev")
            .await;
    }
    let gratin = client
        .add_meal(
            "Zapékaná brokolice",
            true,
            "1 čerstvá brokolice\n600 ml voda",
        )
        .await;
    let foods = client
        .call(
            "POST",
            "/api/pantry",
            json!({ "names": "mrkev, brokolice" }),
        )
        .await
        .body;
    client
        .change_food(&foods[0], json!({ "use_up": true }))
        .await;
    let ask = async |use_up: bool, exclude: Vec<i64>| {
        let ask = json!({
            "date": today(), "who": "two", "max_minutes": null,
            "prefer_at_home": false, "use_up": use_up, "exclude": exclude
        });
        client.call("POST", "/api/suggest", ask).await.body["suggestion"].clone()
    };
    let offered = ask(true, vec![]).await;
    assert_eq!(offered["meal"]["id"], gratin);
    assert_eq!(offered["uses_up"], json!(["brokolice"]));
    // Nobody has to have water at home.
    assert_eq!(
        (&offered["at_home"], &offered["ingredients"]),
        (&json!(1), &json!(1))
    );
    let other = ask(true, vec![gratin]).await;
    assert_eq!(other["uses_up"], json!([]));
    // Nobody asked for it, but it is worth saying.
    let others = client.get("/api/meals").await;
    let others = others.as_array().expect("meals").iter();
    let others = others.filter_map(|meal| meal["id"].as_i64());
    let others = others.filter(|id| *id != gratin).collect();
    let offered = ask(false, others).await;
    assert_eq!(offered["meal"]["id"], gratin);
    assert_eq!(offered["uses_up"], json!(["brokolice"]));
}

#[tokio::test]
async fn water_is_in_the_recipe_but_never_bought() {
    let client = Client::logged_in().await;
    let soup = client
        .add_meal(
            "Vývar",
            true,
            "600 ml voda, horká\n1 cibule\n500 ml perlivá voda",
        )
        .await;
    let monday = next_monday();
    client.plan_day(monday, "two", soup).await;
    let recipe = client.get(&format!("/api/meals/{soup}?who=two")).await;
    assert_eq!(recipe["scaled"][0]["quantity"], "300 ml");
    assert_eq!(recipe["scaled"][1]["quantity"], "½×");
    let items = client.items(&format!("/api/shopping/{monday}")).await;
    let names: Vec<_> = items.iter().map(|item| &item["name"]).collect();
    assert_eq!(names, ["cibule", "perlivá voda"]);
    assert_eq!(items[0]["quantity"], "1×");
    assert_eq!(items[0]["need"], json!({ "ks": 0.5 }));
}

#[tokio::test]
async fn shopping_opens_where_there_is_something_to_do() {
    let client = Client::with_big_eaters().await;
    let next = next_monday();
    let this = next - 7.days();
    let opened = async || client.get("/api/shopping").await["monday"].clone();
    assert_eq!(opened().await, json!(this));

    let soup = client.add_meal("Polévka", true, "mrkev 2 ks").await;
    client.plan_day(next + 2.days(), "family", soup).await;
    assert_eq!(opened().await, json!(next));

    // Everything is bought: it is to be put away.
    let list = format!("/api/shopping/{next}");
    let carrots = client.item(&list, "mrkev").await;
    client.tick(&list, &carrots).await;
    assert_eq!(opened().await, json!(next));

    // More to buy goes first, and the list of that week tells of the other one
    // only when it is an older one.
    let rice = client.add_meal("Rizoto", true, "rýže 300 g").await;
    client.plan_day(today(), "family", rice).await;
    assert_eq!(opened().await, json!(this));
    let this_list = format!("/api/shopping/{this}");
    let shown = client.get(&this_list).await;
    assert_eq!(shown["not_put_away"], json!([]));
    let later = client
        .get(&format!("/api/shopping/{}", next + 7.days()))
        .await;
    assert_eq!(later["not_put_away"], json!([next]));

    client.stock(&list, &["mrkev"]).await;
    let later = client
        .get(&format!("/api/shopping/{}", next + 7.days()))
        .await;
    assert_eq!(later["not_put_away"], json!([]));

    // Somebody opens the list of the new week from the plan. The other phone stays in
    // this week as long as that lacks something, and hears of the other list.
    client
        .change(&list, json!({ "kind": "open", "day": today() }))
        .await;
    assert_eq!(opened().await, json!(this));
    assert_eq!(client.get("/api/shopping").await["opened"], json!(next));
    let rice = client.item(&this_list, "rýže").await;
    client.tick(&this_list, &rice).await;
    assert_eq!(opened().await, json!(next));
}

#[tokio::test]
async fn own_things_are_on_the_list_of_every_week_until_they_are_put_away() {
    let client = Client::with_big_eaters().await;
    let next = next_monday();
    let this = next - 7.days();
    let soup = client.add_meal("Polévka", true, "mléko 500 ml").await;
    client.plan_day(next, "family", soup).await;
    let (list, other) = (
        format!("/api/shopping/{next}"),
        format!("/api/shopping/{this}"),
    );
    for text in ["mléko 2 l", "Papírové utěrky"] {
        client
            .change(&list, json!({ "kind": "add", "text": text }))
            .await;
    }
    let shown = client.get(&list).await;
    assert_eq!(lines(&shown, false), ["mléko 2,5 l", "Papírové utěrky"]);
    assert_eq!(
        client.item(&list, "Papírové utěrky").await["department"],
        "household"
    );
    let elsewhere = client.get(&other).await;
    assert_eq!(lines(&elsewhere, false), ["mléko 2 l", "Papírové utěrky"]);

    for item in shown["items"].as_array().expect("items") {
        client.tick(&list, item).await;
    }
    let shown = client.get(&list).await;
    assert_eq!(lines(&shown, false), [""; 0]);
    let items = shown["items"].as_array().expect("items").iter();
    let own: Vec<&Value> = items
        .flat_map(|item| item["own"].as_array().expect("wishes"))
        .flat_map(|wish| wish["ids"].as_array().expect("ids"))
        .collect();
    let keys: Vec<&Value> = shown["items"]
        .as_array()
        .expect("items")
        .iter()
        .filter(|item| item["for_dinners"] == true)
        .map(|item| &item["key"])
        .collect();
    assert_eq!((own.len(), keys.len()), (2, 1));
    let path = format!("{list}/stock");
    let answer = client
        .call("POST", &path, json!({ "keys": keys, "own": own }))
        .await;
    assert_eq!(answer.status, StatusCode::OK);
    assert_eq!(lines(&answer.body, true), [""; 0]);
    let foods = client.pantry().await;
    let names: Vec<&Value> = foods.iter().map(|food| &food["name"]).collect();
    assert_eq!(names, ["mléko"]);
    // Both are offered next time.
    let offered = answer.body["offered"].as_array().map(Vec::len);
    assert_eq!(offered, Some(2));
}

#[tokio::test]
async fn a_change_that_comes_twice_is_made_once() {
    let client = Client::logged_in().await;
    let list = format!("/api/shopping/{}", next_monday());
    let add = json!({ "id": "from a phone", "kind": "add", "text": "mléko" });
    let first = client.change(&list, add.clone()).await;
    let second = client.change(&list, add).await;
    assert_eq!(lines(&second, false), ["mléko"]);
    assert_eq!(first["stamp"], second["stamp"]);

    let nonsense = json!({ "changes": [{ "id": "x", "kind": "dance" }] });
    let answer = client.call("POST", "/api/shopping/changes", nonsense).await;
    assert_eq!(answer.status, StatusCode::OK);
    assert_eq!(answer.body["refused"][0]["id"], "x");
    let flood: Vec<Value> = (0..300).map(|n| json!({ "id": n.to_string() })).collect();
    let answer = client
        .call("POST", "/api/shopping/changes", json!({ "changes": flood }))
        .await;
    assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn staples_are_asked_about_once() {
    let client = Client::with_big_eaters().await;
    let monday = next_monday();
    let ingredients = "sůl\npepř\nolej 2 lžíce\nhladká mouka 200 g\nmrkev 2 ks";
    let soup = client.add_meal("Polévka", true, ingredients).await;
    client.add_meal("Guláš", true, "kmín\nsůl").await;
    client.plan_day(monday, "family", soup).await;
    let list = format!("/api/shopping/{monday}");
    let staples = client.get(&list).await["staples"].clone();
    // All of their dishes at once, what most of them need first.
    let all = json!(["sůl", "hladká mouka", "kmín", "olej", "pepř"]);
    assert_eq!(staples, all);
    let known = client.get("/api/staples").await;
    assert_eq!(known, json!({ "always": [], "missing": all }));

    // Pepper was bought already; what is at home for good is not bought again.
    let pepper = client.item(&list, "pepř").await;
    client.tick(&list, &pepper).await;
    let names = json!({ "names": ["sůl", "olej", "pepř"] });
    assert_eq!(client.call("POST", "/api/staples", names).await.status, 204);
    let shown = client.get(&list).await;
    assert_eq!(shown["staples"], json!([]));
    let to_buy: Vec<&str> = shown["items"]
        .as_array()
        .expect("items")
        .iter()
        .filter(|item| item["at_home"] == false)
        .filter_map(|item| item["name"].as_str())
        .collect();
    assert_eq!(to_buy, ["hladká mouka", "mrkev"]);
    let pantry = client.pantry().await;
    assert!(pantry.iter().all(|food| food["until"] == Value::Null));
    let rest = json!(["hladká mouka", "kmín"]);
    let known = client.get("/api/staples").await;
    assert_eq!(known["missing"], rest);
    // One of them is not there always after all, and another one is.
    assert_eq!(known["always"][1]["name"], "pepř");
    let pepper =
        json!({ "id": known["always"][1]["id"], "revision": known["always"][1]["revision"] });
    let change = json!({ "names": ["kmín"], "removed": [pepper] });
    let answer = client.call("POST", "/api/staples", change.clone()).await;
    assert_eq!(answer.status, 204);
    let known = client.get("/api/staples").await;
    let names: Vec<&Value> = known["always"]
        .as_array()
        .expect("foods")
        .iter()
        .map(|food| &food["name"])
        .collect();
    assert_eq!(names, ["kmín", "olej", "sůl"]);
    assert_eq!(known["missing"], json!(["hladká mouka", "pepř"]));
    // Two phones at once say the same.
    let answer = client.call("POST", "/api/staples", change).await;
    assert_eq!(answer.status, 204);
    assert_eq!(client.get("/api/staples").await, known);

    // A new dish brings a new one: just this one is asked about, and today nobody says
    // that it is surely missing.
    let curry = client
        .add_meal(
            "Kari",
            true,
            "1 lžička kurkuma\nolej na smažení\nsůl\n2 cibule",
        )
        .await;
    client.plan_day(today(), "family", curry).await;
    let this_week = format!("/api/shopping/{}", this_monday());
    let shown = client.get(&this_week).await;
    assert_eq!(shown["staples"], json!(["kurkuma"]));
    assert!(lines(&shown, false).contains(&"kurkuma".to_owned()));
    let missing = client.get(&format!("/api/meals/{curry}")).await["missing"].clone();
    assert_eq!(missing, json!(["cibule"]));
    let none = json!({ "names": [], "asked": ["kurkuma"] });
    assert_eq!(client.call("POST", "/api/staples", none).await.status, 204);
    assert_eq!(client.get(&this_week).await["staples"], json!([]));
    let missing = client.get(&format!("/api/meals/{curry}")).await["missing"].clone();
    assert_eq!(missing, json!(["cibule", "kurkuma"]));

    // Whoever has none of it is not asked again either.
    let other = Client::with_big_eaters().await;
    let soup = other.add_meal("Polévka", true, ingredients).await;
    other.plan_day(monday, "family", soup).await;
    let none = json!({ "names": [] });
    assert_eq!(other.call("POST", "/api/staples", none).await.status, 204);
    assert_eq!(other.get(&list).await["staples"], json!([]));
    assert!(other.pantry().await.is_empty());

    // Who says it of some is asked about the others next.
    let third = Client::with_big_eaters().await;
    let soup = third.add_meal("Polévka", true, ingredients).await;
    assert_eq!(
        third.get(&list).await["staples"],
        json!([]),
        "nothing to buy"
    );
    third.plan_day(monday, "family", soup).await;
    let some = json!({ "names": ["sůl"], "asked": ["sůl", "pepř"] });
    assert_eq!(third.call("POST", "/api/staples", some).await.status, 204);
    let rest = json!(["hladká mouka", "olej"]);
    assert_eq!(third.get(&list).await["staples"], rest);
}

#[tokio::test]
async fn typed_food_is_there_for_a_while_and_basics_for_good() {
    let client = Client::with_big_eaters().await;
    let add = async |food: Value| {
        let answer = client.call("POST", "/api/pantry", food).await;
        assert!(answer.status.is_success(), "{}", answer.body);
    };
    add(json!({ "names": "vejce, sůl" })).await;
    add(json!({ "names": "rýže", "always": true })).await;
    let known = async || -> Vec<(String, Value, Value)> {
        let foods = client.pantry().await.into_iter();
        foods
            .map(|food| {
                let name = food["name"].as_str().expect("a name").to_owned();
                (name, food["always"].clone(), food["said_for"].clone())
            })
            .collect()
    };
    let food = |name: &str, always: bool, said_for: Option<u32>| {
        (name.to_owned(), json!(always), json!(said_for))
    };
    let all = [
        food("rýže", true, None),
        food("sůl", true, None),
        food("vejce", false, Some(4)),
    ];
    assert_eq!(known().await, all);

    // "Koupit" and back, and the same change twice.
    let omelette = client.add_meal("Omeleta", true, "4 vejce\nsůl").await;
    client.plan_day(today(), "family", omelette).await;
    let list = format!("/api/shopping/{}", this_monday());
    let shown = client.get(&list).await;
    let is_there = |shown: &Value| -> Value {
        let items = shown["items"].as_array().expect("items").iter();
        let eggs = items.filter(|item| item["name"] == "vejce");
        eggs.map(|item| item["at_home"].clone()).collect()
    };
    assert_eq!(is_there(&shown), json!([true]));
    let buy = json!({ "id": "b", "kind": "buy", "key": "vejce", "stamp": shown["stamp"] });
    client.change(&list, buy.clone()).await;
    let shown = client.change(&list, buy).await;
    assert_eq!(is_there(&shown), json!([false]));
    assert_eq!(known().await, all[..2]);
    let back = json!({
        "id": "c", "kind": "untick", "week": this_monday(), "key": "vejce", "marks": ["b"],
    });
    assert_eq!(is_there(&client.change(&list, back).await), json!([true]));
    assert_eq!(known().await, all);
}

#[tokio::test]
async fn a_recipe_says_what_it_is_like_and_forgets_it_for_good() {
    let client = Client::logged_in().await;
    let add = async |name: &str| {
        let meal = json!({
            "name": name, "servings": 4, "minutes": 30, "kids_eat": true, "ingredients": "",
            "steps": "", "group": "x-7",
        });
        client.call("POST", "/api/meals", meal).await.body["id"].clone()
    };
    let (first, second) = (add("Guláš").await, add("Perkelt").await);
    let path = format!("/api/meals/{first}");
    let mut shown = client.get(&path).await;
    assert_eq!(shown["alike"], json!(["Perkelt"]));

    shown["group"] = json!("");
    let answer = client.call("PUT", &path, shown).await;
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
    let shown = client.get(&path).await;
    assert_eq!((&shown["alike"], &shown["group"]), (&json!([]), &json!("")));
    let other = client.get(&format!("/api/meals/{second}")).await;
    assert_eq!(other["alike"], json!([]));
}

#[tokio::test]
async fn pages_and_the_server_know_each_others_version() {
    let client = Client::logged_in().await;
    let ask = async |method: &str, path: &str, api: Option<&str>| {
        let mut request = Request::builder()
            .method(method)
            .uri(path)
            .header(header::HOST, HOST)
            .header(header::COOKIE, &client.cookie);
        if let Some(api) = api {
            request = request.header("menu-api", api);
        }
        let request = request.body(Body::empty()).expect("a request");
        client
            .app
            .clone()
            .oneshot(request)
            .await
            .expect("infallible")
    };
    // Every answer says it, errors too: that is how pages know them from those
    // of a proxy.
    let version = ask("GET", "/", None).await.headers()["menu-version"].clone();
    for path in [
        "/js/main.js",
        "/sw.js",
        "/api/start",
        "/api/nothing",
        "/nothing",
    ] {
        let answer = ask("GET", path, None).await;
        assert_eq!(answer.headers()["menu-version"], version, "{path}");
    }
    let current = ask("GET", "/api/shopping", Some(http::API_VERSION)).await;
    assert_eq!(current.status(), StatusCode::OK);
    let older = ask("GET", "/api/shopping", Some("3")).await;
    assert_eq!(older.status(), StatusCode::UPGRADE_REQUIRED);

    // Version 0.3 says no version, ticks like this and shows the message.
    let tick = ask("PUT", "/api/shopping/2026-12-21", None).await;
    assert_eq!(tick.status(), StatusCode::UPGRADE_REQUIRED);
    let body = tick.into_body().collect().await.expect("a body").to_bytes();
    let body: Value = serde_json::from_slice(&body).expect("JSON");
    assert_eq!(
        body["message"],
        "Aplikace se aktualizovala. Zavřete ji a otevřete znovu."
    );

    let logout = ask("POST", "/api/logout", None).await;
    assert_eq!(logout.headers()["clear-site-data"], "\"cache\"");
}

#[tokio::test]
async fn a_recipe_in_natural_czech_makes_a_list_in_basic_forms() {
    const WRITTEN: &str = "300 g mletého masa\n2 stroužky česneku\n1 kg brambor\nšpetka soli\n\
                           200 ml smetany ke šlehání\n2 lžíce petrželky";
    let client = Client::logged_in().await;
    let salt = json!({ "names": ["sůl"] });
    assert_eq!(client.call("POST", "/api/staples", salt).await.status, 204);
    let meal = client.add_meal("Placky", true, WRITTEN).await;
    let other = client
        .add_meal("Pyré", true, "500 g brambory\nčesnek")
        .await;
    let monday = next_monday();
    let list = format!("/api/shopping/{monday}");
    client.plan_day(monday, "family", meal).await;
    client.plan_day(monday + 1.day(), "family", other).await;

    let items = client.items(&list).await;
    let to_buy = items.iter().filter(|item| item["at_home"] == false);
    let names: Vec<&Value> = to_buy.map(|item| &item["name"]).collect();
    let wanted = [
        "brambory",
        "česnek",
        "mleté maso",
        "petrželka",
        "smetana ke šlehání",
    ];
    assert_eq!(names, wanted);
    let garlic = client.item(&list, "česnek").await;
    client.tick(&list, &garlic).await;
    assert_eq!(client.stock(&list, &["česnek"]).await.status, 200);
    let pantry = client.pantry().await;
    let names: Vec<&Value> = pantry.iter().map(|food| &food["name"]).collect();
    assert_eq!(names, ["česnek", "sůl"]);
    // The recipe says what they wrote.
    let recipe = client.get(&format!("/api/meals/{meal}")).await;
    assert_eq!(recipe["ingredients"], WRITTEN);
    let lines = recipe["scaled"].as_array().expect("lines").iter();
    let names: Vec<&Value> = lines.map(|line| &line["name"]).collect();
    assert_eq!(names[1..4], ["česneku", "brambor", "soli"]);
    assert_eq!(recipe["scaled"][3]["quantity"], "špetka");
}

#[tokio::test]
async fn a_pasted_recipe_is_taken_apart_and_its_titles_are_not_bought() {
    let client = Client::logged_in().await;
    let text = "Placky\nIngredience (4 porce)\nNa směs:\n40 g mouky\nsůl a pepř podle chuti\n\
                Na přílohu:\n1 zelí\nPostup:\nPřidejte mouku.";
    let answer = client
        .call("POST", "/api/meals/read", json!({ "text": text }))
        .await;
    let read = answer.body;
    assert_eq!(
        (&read["name"], &read["servings"], &read["food_count"]),
        (&json!("Placky"), &json!(4), &json!(3))
    );
    let meal = json!({
        "name": read["name"], "servings": 4, "minutes": null, "kids_eat": true,
        "ingredients": read["ingredients"], "steps": read["steps"], "group": "",
    });
    let id = client.call("POST", "/api/meals", meal).await.body["id"]
        .as_i64()
        .expect("an id");
    let monday = next_monday();
    client.plan_day(monday, "two", id).await;
    let items = client.items(&format!("/api/shopping/{monday}")).await;
    let mut names: Vec<_> = items.iter().filter_map(|i| i["name"].as_str()).collect();
    names.sort_unstable();
    assert!(names.contains(&"zelí"), "{names:?}");
    assert!(
        !names
            .iter()
            .any(|name| name.contains(':') || name.contains("chuti")),
        "{names:?}"
    );

    // The recipe still has the titles, and an amount for its step.
    let recipe = client
        .get(&format!("/api/meals/{id}?who=two&date={monday}"))
        .await;
    let titles: Vec<_> = recipe["scaled"]
        .as_array()
        .expect("lines")
        .iter()
        .filter(|line| line["is_title"] == true)
        .map(|line| line["name"].as_str().expect("a name"))
        .collect();
    assert_eq!(titles, ["Na směs:", "Na přílohu:"]);
    let expected = json!([{
        "text": "Přidejte mouku.",
        "foods": [{ "line": 1, "name": "mouka", "is_total": false }]
    }]);
    assert_eq!(recipe["spoken"], expected);
    assert_eq!(recipe["scaled"][1]["quantity"], "20 g");
}

#[tokio::test]
async fn a_text_that_nobody_would_write_is_refused_and_stops_nothing() {
    let client = Client::logged_in().await;
    let read = async |text: String| {
        let text = json!({ "text": text });
        client.call("POST", "/api/meals/read", text).await.status
    };
    let endless = format!("Suroviny:\n{}", "asi ".repeat(60_000));
    assert_eq!(read(endless).await, 422);
    assert_eq!(read("a\n".repeat(80_000)).await, 422);
    // More than any request may have.
    let text = json!({ "text": "Smažte. ".repeat(40_000) });
    let refused = client.call("POST", "/api/meals/read", text).await;
    assert_eq!(refused.status, 422);
    let message = refused.body["message"].as_str().expect("a message");
    assert!(message.starts_with("Text je příliš dlouhý."), "{message}");
    // As long as is allowed, and all of it one amount.
    for part in ["asi ", "2 – ", "1 a + ", "1-"] {
        let text = format!("Suroviny:\n{}", part.repeat(59_000 / part.len()));
        assert_eq!(read(text).await, 200, "{part}");
    }

    let save = async |ingredients: String| {
        let meal = json!({
            "name": "Moc", "servings": 4, "minutes": null, "kids_eat": true,
            "ingredients": ingredients, "steps": "", "group": "",
        });
        client.call("POST", "/api/meals", meal).await
    };
    assert_eq!(save("a\n".repeat(201)).await.status, 422);
    let saved = save("asi ".repeat(4_900)).await;
    assert_eq!(saved.status, 200);
    let meal = client
        .get(&format!("/api/meals/{}", saved.body["id"]))
        .await;
    assert_eq!(meal["scaled"].as_array().map(Vec::len), Some(1));
}
