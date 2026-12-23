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
        .map(|n| json!({ "date": monday + n.days(), "who": who }))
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
    let path = format!("/api/day/{friday}");
    client
        .call(
            "PUT",
            &path,
            json!({ "who": "two", "meal_id": locked, "locked": true }),
        )
        .await;

    let mut days = week_days(monday, "family");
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
        let path = format!("/api/day/{}", monday + i64::from(offset).days());
        client
            .call(
                "PUT",
                &path,
                json!({ "who": who, "meal_id": meal, "locked": true }),
            )
            .await;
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

    let bought = json!({ "key": item("cibule")["key"], "bought": true });
    client.call("PUT", &path, bought).await;
    let after = client
        .call("POST", &format!("{path}/stock"), Value::Null)
        .await
        .body;
    let onion = after
        .as_array()
        .and_then(|items| items.iter().find(|i| i["name"] == "cibule"));
    assert_eq!(
        onion.map(|i| (&i["at_home"], &i["bought"])),
        Some((&json!(true), &json!(false)))
    );
}

#[tokio::test]
async fn removed_meal_leaves_the_future_but_not_the_past() {
    let client = Client::logged_in().await;
    let meal = client.add_meal("Rizoto", true, "").await;
    let (past, future) = (today() - 7.days(), today() + 7.days());
    for date in [past, future] {
        let body = json!({ "who": "two", "meal_id": meal, "locked": true });
        client.call("PUT", &format!("/api/day/{date}"), body).await;
    }
    client
        .call("DELETE", &format!("/api/meals/{meal}"), Value::Null)
        .await;
    assert_eq!(client.get("/api/meals").await, json!([]));
    for (date, name) in [(past, json!("Rizoto")), (future, Value::Null)] {
        let week = client.get(&format!("/api/week/{date}")).await;
        let days = week.as_array().expect("days");
        let day = days
            .iter()
            .find(|day| day["date"] == json!(date))
            .expect("the day");
        assert_eq!(day["meal"]["name"], name);
    }
    // The name is free again.
    client.add_meal("Rizoto", true, "").await;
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
