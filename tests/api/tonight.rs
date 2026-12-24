//! The first screen, how the dinners were, what was left of them, planning from
//! a recipe and looking for one.

use super::*;

impl Client {
    async fn question(&self) -> Value {
        self.get("/api/today").await["question"].clone()
    }

    async fn say(&self, meal: i64, taste: Value) -> Answer {
        let path = format!("/api/meals/{meal}/taste");
        self.call("PUT", &path, json!({ "taste": taste })).await
    }

    async fn offered(&self, date: Date) -> Value {
        let ask = json!({
            "date": date, "who": "two", "max_minutes": null, "prefer_at_home": false, "exclude": [],
        });
        self.call("POST", "/api/suggest", ask).await.body["suggestion"].clone()
    }

    async fn place(&self, meal: i64, on: &Value, other_to: Option<&Value>) -> StatusCode {
        let shown = |day: &Value| json!({ "date": day["date"], "revision": day["revision"] });
        let wish = json!({ "meal_id": meal, "on": shown(on), "other_to": other_to.map(shown) });
        self.call("POST", "/api/place", wish).await.status
    }
}

#[tokio::test]
async fn what_nobody_wants_is_not_offered_and_can_come_back() {
    let client = Client::logged_in().await;
    let soup = client.add_meal("Polévka", true, "").await;
    let revision = client.get(&format!("/api/meals/{soup}")).await["revision"].clone();
    assert_eq!(client.offered(today()).await["meal"]["id"], soup);

    let said = client.say(soup, json!("never")).await;
    assert_eq!(
        (said.status, &said.body["before"]),
        (StatusCode::OK, &json!(null))
    );
    assert_eq!(client.offered(today()).await, json!(null));
    // It is still a recipe of theirs, and they may plan it.
    let recipe = client.get(&format!("/api/meals/{soup}")).await;
    assert_eq!(
        (&recipe["taste"], &recipe["revision"]),
        (&json!("never"), &revision)
    );
    client.plan_day(next_monday(), "two", soup).await;

    let said = client.say(soup, json!("often")).await;
    assert_eq!(said.body["before"], "never");
    assert_eq!(client.offered(today()).await["meal"]["id"], soup);
    assert_eq!(client.say(soup, json!(null)).await.body["before"], "often");
    assert_eq!(client.say(soup, json!("nikdy")).await.status, 422);
    assert_eq!(client.say(99, json!("often")).await.status, 404);
}

#[tokio::test]
async fn left_food_is_asked_about_and_brings_a_dish_that_needs_it() {
    let client = Client::logged_in().await;
    let curry = client
        .add_meal("Kari", true, "400 g kuřecí prsa\n300 g rýže")
        .await;
    client.plan_day(today(), "family", curry).await;
    let recipe = client.get(&format!("/api/meals/{curry}")).await;
    assert_eq!(recipe["missing"], json!(["kuřecí prsa", "rýže"]));

    let list = client.get("/api/shopping").await["monday"].clone();
    let monday = list
        .as_str()
        .map_or_else(|| today().to_string(), str::to_owned);
    let list = format!("/api/shopping/{monday}");
    let chicken = client.item(&list, "kuřecí prsa").await;
    client.tick(&list, &chicken).await;
    let recipe = client.get(&format!("/api/meals/{curry}")).await;
    assert_eq!(recipe["missing"], json!(["rýže"]));
    assert_eq!(client.question().await, json!(null));

    let day = client.day(today()).await;
    assert_eq!(client.set_day(&day, "nobody", None).await.status, 200);
    let question = client.question().await;
    assert_eq!(question["kind"], "left");
    assert_eq!(question["foods"][0][0]["name"], "kuřecí prsa");

    let key = &question["foods"][0][0]["key"];
    let stamp = &question["stamp"];
    let answer = json!({
        "id": "an answer", "kind": "left", "key": key, "answer": "soon", "stamp": stamp,
    });
    // Sent twice, as from a phone that did not get the answer.
    for _ in 0..2 {
        let changes = json!({ "week": null, "changes": [answer] });
        let made = client.call("POST", "/api/shopping/changes", changes).await;
        assert_eq!(
            (made.status, &made.body["refused"]),
            (StatusCode::OK, &json!([]))
        );
    }
    assert_eq!(client.question().await, json!(null));
    let offered = client.offered(today()).await;
    assert_eq!(offered["uses_up"], json!(["kuřecí prsa"]));

    // A dinner is planned from it, and the other phone, which still asks, says that
    // nothing is left.
    client.plan_day(today(), "family", curry).await;
    let gone = json!({
        "id": "another one", "kind": "left", "key": key, "answer": "gone", "stamp": stamp,
    });
    let changes = json!({ "week": null, "changes": [gone] });
    let made = client.call("POST", "/api/shopping/changes", changes).await;
    assert_eq!(made.body["refused"], json!([]));
    let recipe = client.get(&format!("/api/meals/{curry}")).await;
    assert_eq!(recipe["missing"], json!(["kuřecí prsa", "rýže"]));

    // Late again, when there is a new one: that one stays and the phone is told.
    let chicken = client.item(&list, "kuřecí prsa").await;
    client.tick(&list, &chicken).await;
    let late = json!({
        "id": "a late one", "kind": "left", "key": key, "answer": "gone", "stamp": stamp,
    });
    let changes = json!({ "week": null, "changes": [late] });
    let made = client.call("POST", "/api/shopping/changes", changes).await;
    let told = made.body["refused"][0]["message"].to_string();
    assert!(
        told.contains("„kuřecí prsa“ jste mezitím koupili znovu"),
        "{told}"
    );
    let recipe = client.get(&format!("/api/meals/{curry}")).await;
    assert_eq!(recipe["missing"], json!(["rýže"]));
}

#[tokio::test]
async fn all_that_is_left_but_meat_is_one_question() {
    let client = Client::logged_in().await;
    let lines = "400 g kuřecího masa\n200 g lososa\n100 g čerstvého špenátu\n200 g žampionů";
    let dinner = client.add_meal("Všechno", true, lines).await;
    client.plan_day(today(), "family", dinner).await;
    let recipe = client.get(&format!("/api/meals/{dinner}")).await;
    // What is missing has the names of the list.
    let missing = json!(["čerstvý špenát", "kuřecí maso", "losos", "žampiony"]);
    assert_eq!(recipe["missing"], missing);

    let list = client.get("/api/shopping").await["monday"].clone();
    let monday = list
        .as_str()
        .map_or_else(|| today().to_string(), str::to_owned);
    let list = format!("/api/shopping/{monday}");
    for name in ["kuřecí maso", "losos", "čerstvý špenát", "žampiony"] {
        let item = client.item(&list, name).await;
        client.tick(&list, &item).await;
    }
    let day = client.day(today()).await;
    assert_eq!(client.set_day(&day, "nobody", None).await.status, 200);
    let question = client.question().await;
    let asked = question["foods"].as_array().expect("questions").iter();
    let names = |foods: &Value| -> Vec<String> {
        let foods = foods.as_array().expect("foods").iter();
        foods
            .map(|food| food["name"].as_str().expect("a name").to_owned())
            .collect()
    };
    let mut asked: Vec<_> = asked.map(names).collect();
    asked.iter_mut().for_each(|foods| foods.sort());
    assert_eq!(asked.len(), 3, "{asked:?}");
    assert!(asked[..2].iter().all(|foods| foods.len() == 1), "{asked:?}");
    assert_eq!(asked[2], ["čerstvý špenát", "žampiony"]);
}

#[tokio::test]
async fn more_portions_tonight_lack_the_difference_everywhere() {
    let client = Client::with_big_eaters().await;
    let curry = client
        .add_meal("Kari", true, "400 g kuřecí prsa\n200 g rýže")
        .await;
    client.plan_day(today(), "family", curry).await;
    let monday = today() - i64::from(today().weekday().to_monday_zero_offset()).days();
    let list = format!("/api/shopping/{monday}");
    for name in ["kuřecí prsa", "rýže"] {
        let item = client.item(&list, name).await;
        client.tick(&list, &item).await;
    }
    client.stock(&list, &["rýže"]).await;
    let dinner = format!("/api/meals/{curry}?who=family&date={}", today());
    // Missing on the first screen, to buy on the list, and at home by the recipe.
    let said = async || {
        let recipe = client.get(&dinner).await;
        let scaled = recipe["scaled"].as_array().expect("lines").iter();
        let there = scaled.filter(|line| line["at_home"] == true);
        let there: Vec<Value> = there.map(|line| line["name"].clone()).collect();
        let to_buy = lines(&client.get(&list).await, false);
        (recipe["missing"].clone(), to_buy, there)
    };
    assert_eq!(said().await, (json!([]), vec![], vec![json!("rýže")]));

    let cook_for = async |portions: Value| {
        let day = client.day(today()).await;
        let body = json!({
            "who": "family", "meal_id": curry, "revision": day["revision"], "portions": portions,
        });
        let path = format!("/api/day/{}", today());
        assert_eq!(client.call("PUT", &path, body).await.status, 200);
    };
    cook_for(json!(6)).await;
    let to_buy = ["kuřecí prsa 200 g", "rýže 100 g"].map(str::to_owned);
    let all = json!(["kuřecí prsa", "rýže"]);
    assert_eq!(said().await, (all, to_buy.to_vec(), vec![]));
    // The same from the recipe that is just looked at.
    let recipe = client.get(&format!("/api/meals/{curry}")).await;
    assert_eq!(recipe["portions"], 6.0);
    assert_eq!(recipe["missing"], json!(["kuřecí prsa", "rýže"]));
    // Only the chicken is meat; nothing is left of it until somebody eats less.
    assert_eq!(client.question().await, json!(null));
    cook_for(json!(3)).await;
    assert_eq!(said().await, (json!([]), vec![], vec![json!("rýže")]));
    let question = client.question().await;
    assert_eq!(question["foods"][0][0]["name"], "kuřecí prsa");
    // What they say about a dinner changes nothing of what is there.
    client.say(curry, json!("often")).await;
    assert_eq!(said().await, (json!([]), vec![], vec![json!("rýže")]));
}

#[tokio::test]
async fn who_cooks_after_all_cooks_for_those_who_usually_eat() {
    let client = Client::logged_in().await;
    let soup = client.add_meal("Polévka", true, "").await;
    let monday = next_monday();
    let start = json!({
        "monday": monday, "days": week_days(monday, "family"),
    });
    let answer = client.call("POST", "/api/planning/start", start).await;
    assert!(answer.status.is_success(), "{}", answer.body);
    let day = client.day(today()).await;
    assert_eq!(day["who"], "family");
    assert_eq!(client.set_day(&day, "nobody", None).await.status, 200);
    let today_page = client.get("/api/today").await;
    assert_eq!(today_page["day"]["who"], "nobody");
    assert_eq!(today_page["eaters"], "family");
    let day = client.day(today()).await;
    assert_eq!(client.place(soup, &day, None).await, 204);
    assert_eq!(client.day(today()).await["who"], "family");
}

#[tokio::test]
async fn a_meal_is_planned_from_its_recipe() {
    let client = Client::logged_in().await;
    let soup = client.add_meal("Polévka", true, "").await;
    let pasta = client.add_meal("Těstoviny", true, "").await;
    let rice = client.add_meal("Rizoto", true, "").await;
    let monday = next_monday();
    let empty = client.day(monday).await;
    assert_eq!(client.place(soup, &empty, None).await, 204);
    let day = client.day(monday).await;
    assert_eq!(
        (&day["meal"]["id"], &day["who"]),
        (&json!(soup), &json!("family"))
    );
    // From a page that did not know of it.
    assert_eq!(client.place(pasta, &empty, None).await, 409);

    // The one that is there goes to a day without cooking.
    let tuesday = client.day(monday + 1.day()).await;
    assert_eq!(client.set_day(&tuesday, "nobody", None).await.status, 200);
    let tuesday = client.day(monday + 1.day()).await;
    assert_eq!(client.place(pasta, &day, Some(&tuesday)).await, 204);
    let (first, second) = (client.day(monday).await, client.day(monday + 1.day()).await);
    assert_eq!(first["meal"]["id"], pasta);
    assert_eq!(
        (&second["meal"]["id"], &second["who"]),
        (&json!(soup), &json!("family"))
    );

    // To a taken one it does not go, and nothing changes.
    assert_eq!(client.place(rice, &first, Some(&second)).await, 409);
    assert_eq!(client.day(monday).await, first);
    // Dropped knowingly.
    assert_eq!(client.place(rice, &first, None).await, 204);
    assert_eq!(client.day(monday).await["meal"]["id"], rice);
    let past = json!({ "date": today() - 1.day(), "revision": 0 });
    assert_eq!(client.place(rice, &past, None).await, 409);

    // Tonight something else is wanted, for others than whom it was planned for.
    let day = client.day(monday).await;
    let free = client.day(monday + 2.day()).await;
    let shown = |day: &Value| json!({ "date": day["date"], "revision": day["revision"] });
    let wish = json!({
        "meal_id": pasta, "on": shown(&day), "other_to": shown(&free), "who": "two",
    });
    assert_eq!(
        client.call("POST", "/api/place", wish).await.status,
        StatusCode::NO_CONTENT
    );
    let (first, third) = (client.day(monday).await, client.day(monday + 2.day()).await);
    assert_eq!(
        (&first["meal"]["id"], &first["who"]),
        (&json!(pasta), &json!("two"))
    );
    assert_eq!(
        (&third["meal"]["id"], &third["who"]),
        (&json!(rice), &json!("family"))
    );
}

#[tokio::test]
async fn a_meal_is_found_by_what_is_in_it() {
    let client = Client::logged_in().await;
    let goulash = client
        .add_meal("Guláš", true, "500 g brambor\n2 cibule")
        .await;
    let mash = client.add_meal("Bramborová kaše", true, "").await;
    let found = client.get("/api/meals/found?words=brambora").await;
    assert_eq!(
        found,
        json!([{ "id": mash, "because": [] }, { "id": goulash, "because": ["brambory"] }])
    );
}

#[tokio::test]
async fn dinners_of_the_week_change_places_and_go_back() {
    let client = Client::logged_in().await;
    // Only within one week, so there is none on a Sunday.
    let is_sunday = today() + 1.day() == next_monday();
    let soup = client.add_meal("Polévka", true, "2 mrkve").await;
    let salmon = client.add_meal("Losos", true, "300 g lososa").await;
    let tomorrow = today() + 1.day();
    client.plan_day(tomorrow, "two", salmon).await;
    let swaps = client.get("/api/today/swaps").await;
    if is_sunday {
        assert_eq!(swaps, json!([]));
        return;
    }
    // Also when nothing is planned for tonight.
    assert_eq!(swaps[0]["day"]["meal"]["name"], "Losos");
    assert_eq!(swaps[0]["missing"], json!(["losos"]));
    client.plan_day(today(), "two", soup).await;
    let swaps = client.get("/api/today/swaps").await;
    let shown = |day: &Value| json!({ "date": day["date"], "revision": day["revision"] });
    let swap = json!({
        "from": shown(&swaps[0]["day"]), "to": shown(&client.day(today()).await),
        "nobody_cooks": false,
    });
    assert_eq!(
        client.call("POST", "/api/move", swap.clone()).await.status,
        204
    );
    assert_eq!(client.day(today()).await["meal"]["id"], salmon);
    assert_eq!(client.day(tomorrow).await["meal"]["id"], soup);
    // The other phone shows it as it was before.
    assert_eq!(client.call("POST", "/api/move", swap).await.status, 409);
}
