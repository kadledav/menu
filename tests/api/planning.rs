//! Planning a week day by day, refusals, tips and the household.

use super::*;

fn ids(meals: &Value) -> Vec<i64> {
    let meals = meals.as_array().expect("meals");
    meals
        .iter()
        .filter_map(|meal| meal["id"].as_i64())
        .collect()
}

/// A question about the first of the days, as they were agreed on so far.
fn question(days: &[(Date, &str, Option<i64>)], refused: &[i64], new_dishes: bool) -> Value {
    let day = |(date, who, meal): &(Date, &str, Option<i64>)| json!({ "date": date, "who": who, "meal_id": meal });
    json!({
        "date": days[0].0, "days": days.iter().map(day).collect::<Vec<_>>(), "refused": refused,
        "workday_minutes": 60, "prefer_at_home": false, "new_dishes": new_dishes,
    })
}

impl Client {
    async fn status(&self, method: &str, path: &str, body: Value) -> StatusCode {
        self.call(method, path, body).await.status
    }

    async fn ask(&self, question: Value) -> Value {
        let answer = self.call("POST", "/api/planning/offer", question).await;
        assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
        answer.body
    }

    async fn add_tip(&self, name: &str) -> i64 {
        let tip = json!({
            "name": name, "servings": 4, "minutes": 30, "kids_eat": true,
            "ingredients": "", "steps": "", "tip": true,
        });
        let answer = self.call("POST", "/api/meals", tip).await;
        assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
        answer.body["id"].as_i64().expect("an id")
    }

    async fn agree(&self, days: &[(Date, &str, Option<i64>, i64)]) -> StatusCode {
        let day = |(date, who, meal, revision): &(Date, &str, Option<i64>, i64)| json!({ "date": date, "who": who, "meal_id": meal, "revision": revision });
        let days: Vec<Value> = days.iter().map(day).collect();
        self.status("POST", "/api/planning/save", json!({ "days": days }))
            .await
    }

    async fn setup_of(&self, monday: Date) -> Vec<Value> {
        let setup = self.get(&format!("/api/planning?week={monday}")).await;
        let weeks = setup["weeks"].as_array().expect("weeks");
        let week = weeks.iter().find(|week| week["monday"] == json!(monday));
        week.expect("the week")["days"]
            .as_array()
            .expect("days")
            .clone()
    }
}

#[tokio::test]
async fn planning_needs_the_password() {
    let client = Client::new();
    for (method, path) in [
        ("GET", "/api/planning"),
        ("POST", "/api/planning/start"),
        ("POST", "/api/planning/offer"),
        ("POST", "/api/planning/review"),
        ("POST", "/api/planning/save"),
        ("PUT", "/api/refusals/1"),
        ("DELETE", "/api/refusals/1?date=2026-12-24"),
        ("GET", "/api/tips"),
        ("PUT", "/api/meals/1/kids"),
        ("POST", "/api/meals/1/ours"),
        ("GET", "/api/meals/found?words=nic"),
        ("PUT", "/api/meals/1/taste"),
        ("GET", "/api/today"),
        ("POST", "/api/place"),
        ("POST", "/api/today/three"),
        ("GET", "/api/today/three"),
        ("PUT", "/api/today/three"),
        ("POST", "/api/today/three/sent"),
        ("POST", "/api/today/three/close"),
        ("POST", "/api/today/three/shown"),
        ("POST", "/api/today/three/none"),
        ("POST", "/api/today/three/back"),
        ("POST", "/api/today/rest"),
        ("POST", "/api/today/hurry"),
        ("POST", "/api/today/hurry/back"),
        ("POST", "/api/twice"),
        ("POST", "/api/once"),
        ("POST", "/api/undo"),
    ] {
        assert_eq!(client.status(method, path, json!({})).await, 401, "{path}");
    }
}

#[tokio::test]
async fn days_and_eaters_are_remembered_for_the_next_time() {
    let client = Client::logged_in().await;
    let soup = client.add_meal("Polévka", true, "").await;
    let monday = next_monday();
    let days = client.setup_of(monday).await;
    let chosen =
        |days: &[Value]| -> Vec<bool> { days.iter().map(|day| day["chosen"] == true).collect() };
    assert_eq!(chosen(&days), [true, true, true, true, true, false, false]);
    assert_eq!(days[0]["eaters"], "family");

    // Tuesday is planned already, Wednesday is without cooking.
    client.plan_day(monday + 1.day(), "family", soup).await;
    let wednesday = client.day(monday + 2.days()).await;
    assert_eq!(client.set_day(&wednesday, "nobody", None).await.status, 200);
    let days = client.setup_of(monday).await;
    assert_eq!(
        chosen(&days),
        [true, false, false, true, true, false, false]
    );
    assert_eq!(days[1]["meal"]["name"], "Polévka");
    assert_eq!(
        (&days[2]["who"], &days[2]["eaters"]),
        (&json!("nobody"), &json!("family"))
    );

    // This time Monday and Saturday, for the two of them.
    let start = |days: Value| json!({ "monday": monday, "days": days });
    let two = |offset: i64| json!({ "date": monday + offset.days(), "who": "two" });
    let begun = start(json!([two(0), two(5)]));
    assert_eq!(
        client.status("POST", "/api/planning/start", begun).await,
        204
    );
    let later = client.setup_of(monday + 7.days()).await;
    // What could not be chosen says nothing about a habit.
    assert_eq!(
        chosen(&later),
        [true, true, true, false, false, true, false]
    );
    assert_eq!(
        (&later[0]["eaters"], &later[5]["eaters"]),
        (&json!("two"), &json!("two"))
    );

    for wrong in [
        start(json!([{ "date": monday, "who": "nobody" }])),
        start(json!([two(7)])),
        start(json!([two(0), two(0)])),
        start(json!([{ "date": today() - 7.days(), "who": "two" }])),
    ] {
        let status = client
            .status("POST", "/api/planning/start", wrong.clone())
            .await;
        assert_eq!(status, 422, "{wrong}");
    }
    // The page was open over midnight.
    let past = today() - 7.days();
    let past = json!({ "monday": past, "days": [{ "date": past, "who": "two" }] });
    assert_eq!(
        client.status("POST", "/api/planning/start", past).await,
        409
    );
}

#[tokio::test]
async fn the_time_for_cooking_on_working_days_is_remembered() {
    let client = Client::logged_in().await;
    client.add_meal("Polévka", true, "").await;
    let monday = next_monday();
    let limit = async || client.get("/api/planning").await["workday_minutes"].clone();
    assert_eq!(limit().await, Value::Null);
    let start = async |more: Value| {
        let mut start = json!({ "monday": monday, "days": [{ "date": monday, "who": "two" }] });
        for (key, value) in more.as_object().expect("an object") {
            start[key] = value.clone();
        }
        let status = client.status("POST", "/api/planning/start", start).await;
        assert_eq!(status, 204);
    };
    start(json!({ "workday_minutes": 30 })).await;
    assert_eq!(limit().await, json!(30));
    // A page of version 0.5 says nothing about it.
    start(json!({})).await;
    assert_eq!(limit().await, json!(30));
    // It does not matter any more.
    start(json!({ "workday_minutes": null })).await;
    assert_eq!(limit().await, Value::Null);
}

#[tokio::test]
async fn an_overview_tells_who_would_eat_on_a_day_without_cooking() {
    let client = Client::logged_in().await;
    let monday = next_monday();
    let day = client.day(monday).await;
    assert_eq!(client.set_day(&day, "nobody", None).await.status, 200);
    let days = json!({ "days": [{ "date": monday, "meal_id": null }] });
    let seen = client.call("POST", "/api/planning/review", days).await;
    assert_eq!(
        (&seen.body[0]["now"]["who"], &seen.body[0]["eaters"]),
        (&json!("nobody"), &json!("family"))
    );
}

#[tokio::test]
async fn a_long_meal_refused_for_monday_is_offered_for_saturday() {
    let client = Client::logged_in().await;
    let meal = json!({
        "name": "Svíčková", "servings": 4, "minutes": 180, "kids_eat": true,
        "ingredients": "", "steps": "",
    });
    let long = client.call("POST", "/api/meals", meal).await.body["id"].clone();
    client.add_meal("Polévka", true, "").await;
    let (monday, saturday) = (next_monday(), next_monday() + 5.days());
    let path = format!("/api/refusals/{long}");
    let refuse = async |dinner: Value| {
        let mut said = json!({ "during": "planning" });
        if !dinner.is_null() {
            said["dinner"] = dinner;
        }
        client.call("PUT", &path, said).await.body["only_workdays"].clone()
    };
    let offered = async || {
        let mut times = 0;
        for _ in 0..200 {
            let asked = question(&[(saturday, "two", None)], &[], false);
            times += usize::from(client.ask(asked).await["suggestion"]["meal"]["id"] == long);
        }
        times
    };
    assert_eq!(refuse(json!(monday)).await, true);
    let times = offered().await;
    assert!((60..140).contains(&times), "{times}");
    // For Saturday it is the meal nobody feels like.
    assert_eq!(refuse(json!(saturday)).await, false);
    assert!(offered().await < 40);
    // A page of version 0.5 does not say the day.
    assert_eq!(refuse(Value::Null).await, false);
}

#[tokio::test]
async fn a_past_or_odd_week_leads_to_this_one() {
    let client = Client::logged_in().await;
    let setup = client.get("/api/planning").await;
    for week in ["2001-01-01".to_owned(), today().to_string()] {
        assert_eq!(
            client.get(&format!("/api/planning?week={week}")).await,
            setup
        );
    }
    // One further away is offered as the third.
    let far = next_monday() + 21.days();
    let setup = client
        .get(&format!("/api/planning?week={}", far + 2.days()))
        .await;
    assert_eq!(setup["monday"], json!(far));
    assert_eq!(setup["weeks"].as_array().map(Vec::len), Some(3));
    assert_eq!(
        client
            .status("GET", "/api/planning?week=neděle", Value::Null)
            .await,
        400
    );
    let last = client
        .status("GET", "/api/planning?week=9999-12-31", Value::Null)
        .await;
    assert!(!last.is_server_error(), "{last}");
}

#[tokio::test]
async fn an_offer_respects_what_was_agreed_and_refused() {
    let client = Client::logged_in().await;
    let monday = next_monday();
    let tuesday = monday + 1.day();
    let mut meals = Vec::new();
    for name in ["Polévka", "Rizoto", "Guláš"] {
        meals.push(client.add_meal(name, true, "").await);
    }
    for _ in 0..20 {
        let days = [(monday, "two", None), (tuesday, "two", Some(meals[0]))];
        let answer = client.ask(question(&days, &meals[1..2], false)).await;
        assert_eq!(answer["suggestion"]["meal"]["id"], meals[2]);
    }
    let days = [(monday, "two", None), (tuesday, "two", Some(meals[0]))];
    let nothing = client.ask(question(&days, &meals[1..], false)).await;
    assert_eq!(
        (&nothing["suggestion"], &nothing["refused_fit"]),
        (&Value::Null, &json!(2))
    );
    // Nothing of it is in the plan.
    assert_eq!(client.day(tuesday).await["meal"], Value::Null);

    let twice = [(monday, "two", None), (monday, "two", None)];
    let far = [(monday, "two", None), (monday + 7.days(), "two", None)];
    let nobody = [(monday, "nobody", None)];
    let past = [(today() - 1.day(), "two", None)];
    let mut not_asked = question(&days, &[], false);
    not_asked["date"] = json!(monday + 2.days());
    let mut endless = question(&days, &[], false);
    endless["workday_minutes"] = json!(-5);
    for (wrong, status) in [
        (question(&twice, &[], false), 422),
        (question(&far, &[], false), 422),
        (question(&nobody, &[], false), 422),
        (question(&past, &[], false), 409),
        (not_asked, 422),
        (endless, 422),
        (json!({}), 422),
    ] {
        let answer = client
            .call("POST", "/api/planning/offer", wrong.clone())
            .await;
        assert_eq!(answer.status, status, "{wrong}");
    }
    // Meals that are not there do no harm.
    let days = [(monday, "two", None), (tuesday, "two", Some(9999))];
    let answer = client.ask(question(&days, &[-1, 12345], false)).await;
    assert!(answer["suggestion"].is_object());
}

#[tokio::test]
async fn a_walk_is_saved_whole_or_not_at_all() {
    let client = Client::logged_in().await;
    let monday = next_monday();
    let day = |offset: i64| monday + offset.days();
    let soup = client.add_meal("Polévka", true, "").await;
    let stew = client.add_meal("Guláš", true, "").await;
    let rice = client.add_meal("Rizoto", true, "").await;

    // Another phone was faster with Tuesday.
    client.plan_day(day(1), "two", rice).await;
    let walk = [
        (day(0), "family", Some(soup), 0),
        (day(1), "two", Some(stew), 0),
        (day(2), "nobody", None, 0),
    ];
    assert_eq!(client.agree(&walk).await, 409);
    assert_eq!(client.day(day(0)).await["meal"], Value::Null);

    // The page finds out what changed.
    let asked = json!({ "days": [
        { "date": day(0), "meal_id": soup }, { "date": day(1), "meal_id": stew }, { "date": day(2), "meal_id": null },
    ] });
    let found = client
        .call("POST", "/api/planning/review", asked)
        .await
        .body;
    assert_eq!(found[0]["now"]["revision"], 0);
    assert_eq!(found[1]["now"]["meal"]["id"], rice);
    assert_eq!(found[1]["meal"]["id"], stew);
    assert_eq!(
        (&found[0]["past"], &found[2]["meal"]),
        (&json!(false), &Value::Null)
    );

    let revision = found[1]["now"]["revision"].as_i64().expect("a revision");
    let walk = [
        (day(0), "family", Some(soup), 0),
        (day(1), "two", Some(stew), revision),
        (day(2), "nobody", None, 0),
    ];
    assert_eq!(client.agree(&walk).await, 200);
    assert_eq!(client.day(day(0)).await["who"], "family");
    assert_eq!(client.day(day(1)).await["meal"]["id"], stew);
    assert_eq!(client.day(day(2)).await["who"], "nobody");
    // The same again, by a double tap or after a lost answer.
    assert_eq!(client.agree(&walk).await, 409);

    // A meal removed meanwhile.
    assert_eq!(
        client
            .status("DELETE", &format!("/api/meals/{rice}"), Value::Null)
            .await,
        204
    );
    assert_eq!(
        client
            .agree(&[
                (day(3), "two", Some(soup), 0),
                (day(4), "two", Some(rice), 0)
            ])
            .await,
        409
    );
    assert_eq!(client.day(day(3)).await["meal"], Value::Null);
    let asked = json!({ "days": [{ "date": day(4), "meal_id": rice }] });
    let found = client
        .call("POST", "/api/planning/review", asked)
        .await
        .body;
    assert_eq!(found[0]["meal"], Value::Null);

    // Days that are over, twice the same, of two weeks; and nothing at all.
    let yesterday = today() - 1.day();
    assert_eq!(
        client.agree(&[(yesterday, "two", Some(soup), 0)]).await,
        409
    );
    assert_eq!(
        client
            .agree(&[
                (day(3), "two", Some(soup), 0),
                (day(3), "two", Some(stew), 0)
            ])
            .await,
        422
    );
    assert_eq!(
        client
            .agree(&[
                (day(3), "two", Some(soup), 0),
                (day(8), "two", Some(stew), 0)
            ])
            .await,
        422
    );
    assert_eq!(client.agree(&[]).await, 200);
    let past = json!({ "days": [{ "date": yesterday, "meal_id": null }] });
    let found = client.call("POST", "/api/planning/review", past).await.body;
    assert_eq!(found[0]["past"], true);
}

#[tokio::test]
async fn a_refused_meal_comes_less_often_until_it_is_taken_back() {
    let client = Client::logged_in().await;
    let monday = next_monday();
    let soup = client.add_meal("Polévka", true, "").await;
    client.add_meal("Guláš", true, "").await;
    let path = format!("/api/refusals/{soup}");
    let offers = async || {
        let mut soups = 0;
        for _ in 0..300 {
            let answer = client
                .ask(question(&[(monday, "two", None)], &[], false))
                .await;
            soups += usize::from(answer["suggestion"]["meal"]["id"] == soup);
        }
        soups
    };
    let usual = offers().await;
    assert!((90..210).contains(&usual), "{usual}");
    let mut date = Value::Null;
    for _ in 0..3 {
        let answer = client
            .call("PUT", &path, json!({ "during": "planning" }))
            .await;
        assert_eq!(answer.status, 200);
        date = answer.body["date"].clone();
    }
    let refused = offers().await;
    // Seldom, but it did not disappear.
    assert!((1..50).contains(&refused), "{refused}");

    let back = format!("{path}?date={}", date.as_str().expect("a date"));
    for _ in 0..2 {
        assert_eq!(client.status("DELETE", &back, Value::Null).await, 204);
    }
    assert!(offers().await > 80);

    // Cooked after all: the refusal is over.
    client
        .call("PUT", &path, json!({ "during": "planning" }))
        .await;
    client.plan_day(monday, "two", soup).await;
    let shown = client.day(monday).await;
    client.set_day(&shown, "two", None).await;
    assert!(offers().await > 80);

    assert_eq!(
        client
            .status("PUT", &path, json!({ "during": "lunch" }))
            .await,
        422
    );
    assert_eq!(client.status("DELETE", &path, Value::Null).await, 400);
    assert_eq!(
        client
            .status("DELETE", &format!("{path}?date=včera"), Value::Null)
            .await,
        400
    );
    let unknown = client
        .status("PUT", "/api/refusals/999", json!({ "during": "tonight" }))
        .await;
    assert!(unknown.is_success());
}

#[tokio::test]
async fn a_tip_becomes_ours_when_it_is_planned() {
    let client = Client::logged_in().await;
    let monday = next_monday();
    let soup = client.add_meal("Polévka", true, "").await;
    let (curry, tacos) = (client.add_tip("Kari").await, client.add_tip("Tacos").await);
    assert_eq!(ids(&client.get("/api/meals").await), [soup]);
    assert_eq!(ids(&client.get("/api/tips").await), [curry, tacos]);
    let start = client.get("/api/start").await;
    assert_eq!(
        (&start["meal_count"], &start["tip_count"]),
        (&json!(1), &json!(2))
    );
    assert_eq!(client.get("/api/planning").await["has_tips"], true);
    assert_eq!(
        client.get(&format!("/api/meals/{curry}")).await["tip"],
        true
    );

    let days = [(monday, "two", None)];
    // Not asked for, not even when nothing else is left.
    let nothing = client.ask(question(&days, &[soup], false)).await;
    assert_eq!(
        (&nothing["suggestion"], &nothing["refused_fit"]),
        (&Value::Null, &json!(1))
    );
    let tonight = json!({ "date": monday, "who": "two", "max_minutes": null, "prefer_at_home": false, "exclude": [soup] });
    let answer = client.call("POST", "/api/suggest", tonight).await;
    assert_eq!(answer.body["suggestion"], Value::Null);
    let offered = client.ask(question(&days, &[], true)).await;
    assert_eq!(offered["suggestion"]["meal"]["tip"], true);

    assert_eq!(client.agree(&[(monday, "two", Some(curry), 0)]).await, 200);
    assert_eq!(ids(&client.get("/api/tips").await), [tacos]);
    assert_eq!(client.day(monday).await["meal"]["tip"], false);

    // By hand, and twice; a name typed in is the tip of that name.
    let ours = format!("/api/meals/{tacos}/ours");
    for _ in 0..2 {
        assert_eq!(client.status("POST", &ours, Value::Null).await, 204);
    }
    assert_eq!(
        client.get("/api/meals").await.as_array().map(Vec::len),
        Some(3)
    );
    assert_eq!(
        client
            .status("POST", "/api/meals/999/ours", Value::Null)
            .await,
        404
    );
    let ramen = client.add_tip("Rámen").await;
    let names = json!({ "names": "Rámen", "kids_eat": true });
    client.call("POST", "/api/meals/names", names).await;
    assert!(ids(&client.get("/api/meals").await).contains(&ramen));
    assert_eq!(client.get("/api/tips").await, json!([]));
}

#[tokio::test]
async fn planning_at_once_adds_two_new_dishes_at_most() {
    let client = Client::logged_in().await;
    for n in 0..12 {
        client.add_meal(&format!("Jídlo {n}"), true, "").await;
        client.add_tip(&format!("Tip {n}")).await;
    }
    for week in 1..=6 {
        let monday = next_monday() + (7 * week).days();
        let body = json!({
            "days": week_days(monday, "two"), "workday_minutes": null, "prefer_at_home": false, "new_dishes": week > 1,
        });
        let before = client.get("/api/tips").await.as_array().map_or(0, Vec::len);
        let planned = client
            .call("POST", &format!("/api/week/{monday}"), body)
            .await;
        assert_eq!(planned.status, 200);
        let after = client.get("/api/tips").await.as_array().map_or(0, Vec::len);
        let new = before - after;
        if week == 1 {
            assert_eq!(new, 0);
        } else {
            assert!((1..=2).contains(&new), "{new}");
        }
    }
}

#[tokio::test]
async fn children_do_not_eat_it_and_then_they_do() {
    let client = Client::logged_in().await;
    let monday = next_monday();
    let soup = client.add_meal("Polévka", true, "voda 1 l").await;
    let path = format!("/api/meals/{soup}/kids");
    let said = client
        .call("PUT", &path, json!({ "kids_eat": false, "revision": 1 }))
        .await;
    assert_eq!(said.status, 200, "{}", said.body);
    let family = question(&[(monday, "family", None)], &[], false);
    assert_eq!(client.ask(family.clone()).await["suggestion"], Value::Null);
    let two = question(&[(monday, "two", None)], &[], false);
    assert!(client.ask(two).await["suggestion"].is_object());

    // From a page that does not know about it.
    assert_eq!(
        client
            .status("PUT", &path, json!({ "kids_eat": true, "revision": 1 }))
            .await,
        409
    );
    let back = json!({ "kids_eat": true, "revision": said.body["revision"] });
    assert_eq!(client.status("PUT", &path, back).await, 200);
    let offered = client.ask(family).await;
    assert_eq!(offered["suggestion"]["meal"]["id"], soup);
    // The rest of the recipe is as it was.
    assert_eq!(
        client.get(&format!("/api/meals/{soup}")).await["ingredients"],
        "voda 1 l"
    );
    let unknown = json!({ "kids_eat": true, "revision": 1 });
    assert_eq!(
        client.status("PUT", "/api/meals/999/kids", unknown).await,
        404
    );
}

#[tokio::test]
async fn portions_follow_from_the_household() {
    let client = Client::logged_in().await;
    let start = client.get("/api/start").await;
    assert_eq!(
        start["portions"],
        json!({ "two": 2.0, "family": 3.0, "recipe": 3 })
    );
    let set = async |adults: i64, children: i64, whole: bool| {
        let settings = json!({ "adults": adults, "children": children, "child_eats_whole": whole });
        client.status("PUT", "/api/settings", settings).await
    };
    assert_eq!(set(2, 1, false).await, 204);
    assert_eq!(client.get("/api/start").await["portions"]["family"], 2.5);
    let soup = client.add_meal("Polévka", true, "800 ml vývar").await;
    let recipe = client.get(&format!("/api/meals/{soup}?who=family")).await;
    assert_eq!(recipe["scaled"][0]["quantity"], "500 ml");
    assert_eq!(set(3, 2, true).await, 204);
    assert_eq!(client.get("/api/start").await["portions"]["family"], 5.0);
    for (adults, children, status) in [(0, 2, 422), (1000, 0, 422), (2, 1000, 422), (-1, 0, 422)] {
        assert_eq!(
            set(adults, children, false).await,
            status,
            "{adults} {children}"
        );
    }
    assert_eq!(client.get("/api/start").await["settings"]["adults"], 3);
}

#[tokio::test]
async fn two_phones_with_the_same_meal_learn_of_it() {
    let client = Client::logged_in().await;
    let monday = next_monday();
    let day = |offset: i64| monday + offset.days();
    let soup = client.add_meal("Polévka", true, "").await;
    let stew = client.add_meal("Guláš", true, "").await;
    let save = async |days: Value| {
        let answer = client
            .call("POST", "/api/planning/save", json!({ "days": days }))
            .await;
        assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
        answer.body["doubles"].clone()
    };
    let agreed = |date: Date, meal: i64, revision: i64| json!({ "date": date, "who": "two", "meal_id": meal, "revision": revision });

    assert_eq!(save(json!([agreed(day(3), soup, 0)])).await, json!([]));
    // Not the next week, and not a day that this very walk changes.
    client.plan_day(day(8), "two", stew).await;
    let doubles = save(json!([agreed(day(0), stew, 0), agreed(day(1), soup, 0)])).await;
    assert_eq!(
        doubles,
        json!([{ "name": "Polévka", "days": [day(1), day(3)] }])
    );
    assert_eq!(client.day(day(1)).await["meal"]["id"], soup);
    let doubles = save(json!([agreed(day(3), stew, 1), agreed(day(0), soup, 1)])).await;
    assert_eq!(
        doubles,
        json!([{ "name": "Polévka", "days": [day(0), day(1)] }])
    );
}

#[tokio::test]
async fn what_the_other_open_days_have_in_the_plan_is_not_offered() {
    let client = Client::logged_in().await;
    let monday = next_monday();
    let soup = client.add_meal("Polévka", true, "").await;
    let stew = client.add_meal("Guláš", true, "").await;
    let tuesday = monday + 1.day();
    client.plan_day(tuesday, "two", stew).await;
    let days = [(monday, "two", None), (tuesday, "two", None)];
    for _ in 0..30 {
        let offer = client.ask(question(&days, &[], false)).await;
        assert_eq!(offer["suggestion"]["meal"]["id"], soup);
    }
    // Rather that one than nothing.
    let offer = client.ask(question(&days, &[soup], false)).await;
    assert_eq!(offer["suggestion"]["meal"]["id"], stew);
}

#[tokio::test]
async fn never_eaten_is_said_only_with_a_history() {
    let client = Client::logged_in().await;
    let monday = next_monday();
    client.add_meal("Polévka", true, "").await;
    let stew = client.add_meal("Guláš", true, "").await;
    let offer = client
        .ask(question(&[(monday, "two", None)], &[stew], false))
        .await;
    assert_eq!(offer["suggestion"]["never_eaten"], false);
    client.plan_day(monday, "two", stew).await;
    let later = |days: i64| question(&[(monday + days.days(), "two", None)], &[stew], false);
    let offer = client.ask(later(7)).await;
    assert_eq!(offer["suggestion"]["never_eaten"], false);
}

#[tokio::test]
async fn a_dinner_is_moved_once_however_many_phones_do_it() {
    let client = Client::with_big_eaters().await;
    let monday = next_monday();
    let soup = client.add_meal("Polévka", true, "1 pórek").await;
    client.plan_day(monday, "family", soup).await;
    let week = client.get(&format!("/api/week/{monday}")).await;
    let shown =
        |index: usize| json!({ "date": week[index]["date"], "revision": week[index]["revision"] });
    let wish = |to: usize| json!({ "from": shown(0), "to": shown(to), "nobody_cooks": true });
    let (first, second) = tokio::join!(
        client.call("POST", "/api/move", wish(1)),
        client.call("POST", "/api/move", wish(2)),
    );
    assert_eq!(
        (first.status, second.status),
        (StatusCode::OK, StatusCode::CONFLICT)
    );
    let week = client.get(&format!("/api/week/{monday}")).await;
    assert_eq!(week[0]["who"], "nobody");
    assert_eq!(week[1]["meal"]["id"], soup);
    assert_eq!(week[2]["meal"], Value::Null);
}

#[tokio::test]
async fn an_evening_with_guests_has_its_own_number_of_portions() {
    let client = Client::with_big_eaters().await;
    let monday = next_monday();
    let soup = client.add_meal("Polévka", true, "4 ks mrkev").await;
    let set = async |change: Value| {
        let address = format!("/api/day/{monday}");
        client.call("PUT", &address, change).await
    };
    let guests = json!({ "who": "family", "meal_id": soup, "revision": 0, "portions": 7 });
    let day = set(guests).await.body;
    assert_eq!(day["portions"], 7);
    let portions = async |who: &str, date: Date| {
        let address = format!("/api/meals/{soup}?who={who}&date={date}");
        client.get(&address).await["portions"].clone()
    };
    assert_eq!(portions("family", monday).await, 7.0);
    // Not on another day, nor for other people.
    assert_eq!(portions("family", monday + 1.days()).await, 4.0);
    assert_eq!(portions("two", monday).await, 2.0);
    let carrots = client
        .item(&format!("/api/shopping/{monday}"), "mrkev")
        .await;
    assert_eq!(carrots["quantity"], "7×");
    let nobody = json!({ "who": "nobody", "meal_id": null, "revision": 1, "portions": 7 });
    assert_eq!(set(nobody).await.body["portions"], Value::Null);
    let crowd = json!({ "who": "family", "meal_id": soup, "revision": 2, "portions": 51 });
    assert_eq!(set(crowd).await.status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn planning_anew_says_which_other_evening_went_away_and_takes_it_back() {
    let client = Client::logged_in().await;
    let goulash = client.add_meal("Guláš", true, "").await;
    let salmon = client.add_meal("Losos", true, "").await;
    let monday = next_monday();
    let tuesday = monday + 1.day();
    client.plan_day(monday, "two", goulash).await;
    let shown = |day: &Value| json!({ "date": day["date"], "revision": day["revision"] });
    let wish = json!({
        "cooked": shown(&client.day(monday).await), "again": shown(&client.day(tuesday).await),
    });
    assert_eq!(client.call("POST", "/api/twice", wish).await.status, 200);

    for path in [
        "/api/planning/save".to_owned(),
        format!("/api/week/{monday}"),
    ] {
        let day = client.day(monday).await;
        let request = json!({
            "days": [{ "date": monday, "who": "two", "meal_id": salmon, "revision": day["revision"] }],
            "workday_minutes": null, "prefer_at_home": false, "replan": true,
        });
        let answer = client.call("POST", &path, request).await;
        assert_eq!(answer.status, 200, "{path} {}", answer.body);
        assert_eq!(client.day(monday).await["meal"]["id"], salmon, "{path}");
        assert_eq!(client.day(tuesday).await["meal"], Value::Null, "{path}");
        let lost = json!({ "meal_id": goulash, "name": "Guláš", "again": true, "to": null });
        let moved = answer.body["moved"].as_array().expect("dinners");
        assert!(moved.contains(&lost), "{path} {}", answer.body);

        let undo = json!({ "days": answer.body["undo"] });
        assert_eq!(client.call("POST", "/api/undo", undo).await.status, 200);
        assert_eq!(client.day(monday).await["again"], json!(tuesday), "{path}");
        assert_eq!(client.day(tuesday).await["meal"]["id"], goulash, "{path}");
    }
}

#[tokio::test]
async fn the_walk_offers_no_meat_for_an_evening_without_it() {
    let client = Client::logged_in().await;
    let monday = next_monday();
    let day = |offset: i64| monday + offset.days();
    let beef = client.add_meal("Guláš", true, "500 g hovězí maso").await;
    let say = async |id: &str, is_on: bool| {
        let change = json!({ "id": id, "kind": "meatless", "date": day(1), "is_on": is_on });
        let changes = json!({ "week": null, "changes": [change] });
        let made = client.call("POST", "/api/shopping/changes", changes).await;
        assert_eq!(made.body["refused"], json!([]));
    };
    let asked = |at| question(&[(day(at), "family", None)], &[], false);
    say("on", true).await;
    let without = client.ask(asked(1)).await;
    assert_eq!(
        (&without["suggestion"], &without["is_meatless"]),
        (&Value::Null, &json!(true))
    );
    let other = client.ask(asked(2)).await;
    assert_eq!(
        (&other["suggestion"]["meal"]["id"], &other["is_meatless"]),
        (&json!(beef), &json!(false))
    );

    // What was agreed on before is told of in the overview.
    let agreed = json!({ "days": [{ "date": day(1), "meal_id": beef }, { "date": day(2), "meal_id": beef }] });
    let seen = client.call("POST", "/api/planning/review", agreed).await;
    assert_eq!(
        (&seen.body[0]["clash"], &seen.body[1]["clash"]),
        (&json!("yes"), &Value::Null)
    );

    // In an open sheet it is said before it is saved, and goes before what is written down.
    let suggest = async |date, is_meatless: Option<bool>| {
        let mut ask = json!({ "date": date, "who": "family", "max_minutes": null, "prefer_at_home": false, "exclude": [] });
        if let Some(is_meatless) = is_meatless {
            ask["is_meatless"] = json!(is_meatless);
        }
        let answer = client.call("POST", "/api/suggest", ask).await;
        answer.body["suggestion"]["meal"]["id"].clone()
    };
    assert_eq!(suggest(day(1), None).await, Value::Null);
    assert_eq!(suggest(day(1), Some(false)).await, beef);
    assert_eq!(suggest(day(2), Some(true)).await, Value::Null);
    assert_eq!(suggest(day(2), None).await, beef);
}
