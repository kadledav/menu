//! Who gets in, what a phone may remember of it, and how much a list tells.

use std::net::IpAddr;

use axum::http::HeaderValue;
use menu::server::Peer;

use super::*;

const PROXY: [u8; 4] = [172, 18, 0, 2];

impl Client {
    /// A login that a proxy sent for `phone`.
    async fn log_in_from(&self, phone: &str, password: &str) -> Answer {
        // The first one is what the phone itself sent.
        let sent_for = format!("10.0.0.1, {phone}");
        self.log_in(PROXY, &sent_for, password).await
    }

    /// A login that came from the address `peer`.
    async fn log_in(&self, peer: [u8; 4], sent_for: &str, password: &str) -> Answer {
        let mut request = Request::post("/api/login")
            .header(header::HOST, HOST)
            .header(header::CONTENT_TYPE, "application/json")
            .header("x-forwarded-for", sent_for)
            .body(Body::from(json!({ "password": password }).to_string()))
            .expect("a request");
        request.extensions_mut().insert(Peer(IpAddr::from(peer)));
        self.send(request).await
    }

    async fn caching(&self, method: &str, path: &str) -> HeaderValue {
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header(header::HOST, HOST)
            .header(header::COOKIE, &self.cookie)
            .body(Body::empty())
            .expect("a request");
        let response = self.app.clone().oneshot(request).await;
        response.expect("infallible").headers()[header::CACHE_CONTROL].clone()
    }
}

#[tokio::test]
async fn a_guesser_does_not_lock_the_family_out() {
    let client = Client::new();
    let guesser = "192.168.1.66";
    let mut answers = Vec::new();
    for _ in 0..50 {
        let answer = client.log_in_from(guesser, "spatne").await;
        answers.push(answer.body["message"].as_str().expect("a text").to_owned());
    }
    let wrong = |text: &&String| *text == "Heslo nesouhlasí.";
    assert_eq!(answers.iter().filter(wrong).count(), 5);
    let refused = client.log_in_from(guesser, PASSWORD).await;
    assert_eq!(refused.status, StatusCode::UNPROCESSABLE_ENTITY);

    let phone = client.log_in_from("192.168.1.20", PASSWORD).await;
    assert_eq!(phone.status, StatusCode::NO_CONTENT);
    assert!(phone.cookie.is_some());
}

#[tokio::test]
async fn without_a_public_host_only_the_address_itself_tells_who_it_is() {
    let client = Client::at(None);
    let mut wrong = 0;
    for number in 0..20 {
        let forged = format!("10.0.0.{number}");
        let answer = client.log_in([192, 168, 1, 66], &forged, "spatne").await;
        wrong += usize::from(answer.body["message"] == "Heslo nesouhlasí.");
    }
    assert_eq!(wrong, 5);

    let phone = client.log_in([192, 168, 1, 20], "10.0.0.1", PASSWORD).await;
    assert_eq!(phone.status, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn nothing_of_the_household_is_kept_by_a_browser() {
    let mut client = Client::new();
    assert_eq!(client.caching("GET", "/api/start").await, "no-store");
    client = Client::logged_in().await;
    let meal = client.add_meal("Buchty", true, "").await;
    let recipe = format!("/api/meals/{meal}");
    for path in ["/api/start", "/api/today", "/api/shopping", &recipe] {
        assert_eq!(client.caching("GET", path).await, "no-store", "{path}");
    }
    assert_eq!(client.caching("POST", "/api/logout").await, "no-store");
    // The app itself is no secret, and a worker keeps it for the time without a signal.
    for path in ["/", "/sw.js", "/js/main.js"] {
        assert_eq!(client.caching("GET", path).await, "no-cache", "{path}");
    }
}

#[tokio::test]
async fn a_list_of_meals_goes_without_recipes_to_who_wants_it_so() {
    let client = Client::logged_in().await;
    let buns = client.add_meal("Buchty", false, "500 g mouka").await;
    client.add_meal("Čočka", true, " ").await;
    let taste = json!({ "taste": "never" });
    client
        .call("PUT", &format!("/api/meals/{buns}/taste"), taste)
        .await;
    let photo = client.put_photo(buns, &picture(1, 9), &picture(2, 9)).await;
    let tip = json!({
        "name": "Kari", "servings": 4, "minutes": null, "kids_eat": true, "tip": true,
        "ingredients": "rýže", "steps": "Uvařit."
    });
    client.call("POST", "/api/meals", tip).await;

    let brief = client.get("/api/meals?brief=true").await;
    let expected = json!({
        "id": buns, "revision": 1, "tip": false, "name": "Buchty", "minutes": 30,
        "kids_eat": false, "photo": photo.body["photo"], "taste": "never",
        "has_ingredients": true
    });
    assert_eq!(brief[0], expected);
    assert_eq!(brief[1]["name"], "Čočka");
    assert_eq!(brief[1]["has_ingredients"], false);
    let tips = client.get("/api/tips?brief=true").await;
    assert_eq!(
        (&tips[0]["name"], &tips[0]["tip"]),
        (&json!("Kari"), &json!(true))
    );
    assert_eq!(tips[0].get("steps"), None);

    // Pages of version 0.6 and every import ask without it and need all of this.
    for (path, meals) in [("/api/meals", 2), ("/api/tips", 1)] {
        let whole = client.get(path).await;
        assert_eq!(whole.as_array().map(Vec::len), Some(meals));
        for part in [
            "id",
            "revision",
            "tip",
            "edited",
            "group",
            "base",
            "protein",
            "taste",
            "meatless",
            "slug",
            "photo",
            "name",
            "servings",
            "minutes",
            "kids_eat",
            "ingredients",
            "steps",
        ] {
            assert!(whole[0].get(part).is_some(), "{path}: {part}");
        }
    }
    let whole = client.get("/api/meals").await;
    assert_eq!(whole[0]["ingredients"], "500 g mouka");

    // What was removed is in no list.
    for (list, id) in [
        ("/api/meals", &brief[0]["id"]),
        ("/api/tips", &tips[0]["id"]),
    ] {
        let list = format!("{list}?brief=true");
        let meal = format!("/api/meals/{id}");
        let before = client.get(&list).await;
        let removed = client.call("DELETE", &meal, Value::Null).await;
        assert_eq!(removed.status, StatusCode::NO_CONTENT);
        let after = client.get(&list).await;
        let ids = |meals: &Value| -> Vec<Value> {
            let meals = meals.as_array().expect("meals");
            meals.iter().map(|meal| meal["id"].clone()).collect()
        };
        let mut left = ids(&before);
        left.retain(|other| other != id);
        assert_eq!(ids(&after), left, "{list}");
    }
}

/// The video of the help, or a part of it, as a phone asks for it.
async fn video(method: &str, headers: &[(&str, &str)]) -> axum::response::Response {
    let mut request = Request::builder()
        .method(method)
        .uri("/video/help.mp4")
        .header(header::HOST, HOST);
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let request = request.body(Body::empty()).expect("a request");
    let app = Client::new().app;
    app.oneshot(request).await.expect("infallible")
}

async fn bytes(answer: axum::response::Response) -> Vec<u8> {
    let body = answer.into_body().collect().await.expect("a body");
    body.to_bytes().to_vec()
}

#[tokio::test]
async fn a_video_is_sent_in_the_parts_that_safari_asks_for() {
    let whole = video("GET", &[]).await;
    assert_eq!(whole.status(), StatusCode::OK);
    assert_eq!(whole.headers()[header::CONTENT_TYPE], "video/mp4");
    assert_eq!(whole.headers()[header::ACCEPT_RANGES], "bytes");
    assert_eq!(whole.headers()[header::CACHE_CONTROL], "no-cache");
    let whole = bytes(whole).await;
    let length = whole.len();
    assert_eq!(&whole[4..8], b"ftyp");

    // Safari begins with these two bytes and plays nothing without a 206.
    for (range, from, to) in [
        ("bytes=0-1".to_owned(), 0, 2),
        ("bytes=1000-".to_owned(), 1000, length),
        (format!("bytes=20000-{}", length + 5), 20000, length),
        ("bytes=-500".to_owned(), length - 500, length),
    ] {
        let part = video("GET", &[("range", &range)]).await;
        assert_eq!(part.status(), StatusCode::PARTIAL_CONTENT, "{range}");
        let headers = part.headers();
        assert_eq!(headers[header::CONTENT_TYPE], "video/mp4");
        let said = format!("bytes {from}-{}/{length}", to - 1);
        assert_eq!(headers[header::CONTENT_RANGE], said);
        assert_eq!(bytes(part).await, whole[from..to], "{range}");
    }

    let past = video("GET", &[("range", &format!("bytes={length}-"))]).await;
    assert_eq!(past.status(), StatusCode::RANGE_NOT_SATISFIABLE);
    let said = format!("bytes */{length}");
    assert_eq!(past.headers()[header::CONTENT_RANGE], said);
    assert!(bytes(past).await.is_empty());
}

#[tokio::test]
async fn a_range_that_cannot_be_kept_gets_the_whole_video() {
    for (method, headers) in [
        ("GET", vec![("range", "bytes=0-1,5-6")]),
        (
            "GET",
            vec![("range", "bytes=0-1"), ("if-range", "\"older\"")],
        ),
        ("HEAD", vec![("range", "bytes=0-1")]),
    ] {
        let answer = video(method, &headers).await;
        assert_eq!(answer.status(), StatusCode::OK, "{method} {headers:?}");
        assert!(!answer.headers().contains_key(header::CONTENT_RANGE));
    }
}

#[tokio::test]
async fn pages_may_play_only_what_the_app_itself_has() {
    let answer = video("GET", &[]).await;
    let policy = answer.headers()[header::CONTENT_SECURITY_POLICY]
        .to_str()
        .expect("text");
    let parts: Vec<&str> = policy.split(';').map(str::trim).collect();
    assert!(parts.contains(&"default-src 'none'"));
    assert!(parts.contains(&"media-src 'self'"));
    for part in parts {
        let (_, from) = part.split_once(' ').expect("sources");
        assert!(["'self'", "'none'"].contains(&from), "{part}");
    }
}
