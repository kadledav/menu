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
    assert_eq!(client.place(soup, &day, None).await, 200);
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
    assert_eq!(client.place(soup, &empty, None).await, 200);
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
    assert_eq!(client.place(pasta, &day, Some(&tuesday)).await, 200);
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
    assert_eq!(client.place(rice, &first, None).await, 200);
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
        StatusCode::OK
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
        200
    );
    assert_eq!(client.day(today()).await["meal"]["id"], salmon);
    assert_eq!(client.day(tomorrow).await["meal"]["id"], soup);
    // The other phone shows it as it was before.
    assert_eq!(client.call("POST", "/api/move", swap).await.status, 409);
}

#[tokio::test]
async fn three_are_offered_and_refused_together() {
    let client = Client::logged_in().await;
    let mut meals = Vec::new();
    for name in ["Polévka", "Rizoto", "Losos", "Pizza", "Kari"] {
        meals.push(client.add_meal(name, true, "").await);
    }
    let offers = async |exclude: &[i64]| -> Vec<i64> {
        let ask = json!({
            "date": today(), "who": "family", "max_minutes": 30, "prefer_at_home": false,
            "exclude": exclude,
        });
        let answer = client.call("POST", "/api/today/three", ask).await;
        assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
        let offers = answer.body["offers"].as_array().expect("offers").clone();
        let ids = offers
            .iter()
            .map(|offer| offer["meal"]["id"].as_i64().expect("an id"));
        ids.collect()
    };
    let first = offers(&[]).await;
    assert_eq!(first.len(), 3);
    let said = client
        .call("POST", "/api/today/three/none", json!({ "meals": first }))
        .await;
    assert_eq!(
        (said.status, &said.body["date"]),
        (StatusCode::OK, &json!(today()))
    );
    // The next ones are others, until there are no more.
    let second = offers(&first).await;
    assert_eq!(second.len(), 2);
    assert!(second.iter().all(|id| !first.contains(id)));
    assert_eq!(offers(&meals).await, Vec::<i64>::new());

    let back = json!({ "meals": first, "date": today() });
    let taken = client.call("POST", "/api/today/three/back", back).await;
    assert_eq!(taken.status, StatusCode::NO_CONTENT);
    let all = client
        .call("POST", "/api/today/three/none", json!({ "meals": meals }))
        .await;
    assert_eq!(all.status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn something_quick_comes_instead_and_goes_back() {
    let client = Client::logged_in().await;
    let is_sunday = today() + 1.day() == next_monday();
    let goulash = client.add_meal("Guláš", true, "500 g hovězí maso").await;
    let toast = client.add_meal("Topinky", true, "chleba\nsýr").await;
    client.plan_day(today(), "family", goulash).await;
    let recipe = client.get(&format!("/api/meals/{toast}")).await;
    let mut quick = recipe.clone();
    quick["minutes"] = json!(15);
    let changed = client
        .call("PUT", &format!("/api/meals/{toast}"), quick)
        .await;
    assert_eq!(changed.status, StatusCode::OK, "{}", changed.body);

    let hurry = async |day: &Value, instead: Value| {
        let wish = json!({
            "date": day["date"], "revision": day["revision"], "instead": instead,
        });
        client.call("POST", "/api/today/hurry", wish).await
    };
    let planned = client.day(today()).await;
    // Nothing is ready, and looking for it changes nothing.
    let answer = hurry(&planned, json!(null)).await;
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
    assert_eq!(answer.body["done"], json!(null));
    assert_eq!(answer.body["nearest"]["meal"]["id"], toast);
    assert_eq!(answer.body["nearest"]["missing"], json!(["chléb", "sýr"]));
    assert_eq!(client.day(today()).await, planned);

    let food = json!({ "names": "chleba, sýr" });
    assert_eq!(client.call("POST", "/api/pantry", food).await.status, 200);
    let answer = hurry(&planned, json!(null)).await;
    assert_eq!(client.day(today()).await["meal"]["id"], toast);
    let tomorrow = today() + 1.day();
    if is_sunday {
        assert_eq!(answer.body["done"]["moved_to"], json!(null));
    } else {
        assert_eq!(answer.body["done"]["moved_to"], json!(tomorrow));
        assert_eq!(client.day(tomorrow).await["meal"]["id"], goulash);
    }
    // The other phone, which still shows the goulash, hurries as well.
    assert_eq!(hurry(&planned, json!("nobody")).await.status, 409);
    assert_eq!(client.day(today()).await["meal"]["id"], toast);

    // Both phones know what the toast stands in for, and take it back.
    let seen = client.get("/api/today").await;
    assert_eq!(seen["waiting"]["meal"]["id"], goulash);
    assert_eq!(seen["waiting"]["moved_to"], answer.body["done"]["moved_to"]);
    let back = json!({ "date": seen["day"]["date"], "revision": seen["day"]["revision"] });
    let put_back = client
        .call("POST", "/api/today/hurry/back", back.clone())
        .await;
    assert_eq!(put_back.status, StatusCode::NO_CONTENT);
    assert_eq!(client.day(today()).await["meal"]["id"], goulash);
    assert_eq!(client.day(tomorrow).await["meal"], json!(null));
    let again = client.call("POST", "/api/today/hurry/back", back).await;
    assert_eq!(again.status, StatusCode::CONFLICT);

    // Agreed with the one that lacks something, or with nothing at all.
    let day = client.day(today()).await;
    let answer = hurry(&day, json!({ "meal": toast })).await;
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
    let day = client.day(today()).await;
    assert_eq!(day["meal"]["id"], toast);
    assert_eq!(hurry(&day, json!("nobody")).await.status, 200);
    assert_eq!(client.day(today()).await["who"], "nobody");
}

#[tokio::test]
async fn a_second_hurry_replaces_the_first() {
    let client = Client::logged_in().await;
    let goulash = client.add_meal("Guláš", true, "500 g hovězí maso").await;
    let toast = client.add_meal("Topinky", true, "chleba").await;
    let eggs = client.add_meal("Vejce", true, "vejce").await;
    client.plan_day(today(), "family", goulash).await;
    let hurry = async |instead: i64| {
        let day = client.day(today()).await;
        let wish = json!({
            "date": day["date"], "revision": day["revision"], "instead": { "meal": instead },
        });
        client.call("POST", "/api/today/hurry", wish).await
    };
    let first = hurry(toast).await.body["done"].clone();
    let second = hurry(eggs).await;
    assert_eq!(second.status, StatusCode::OK, "{}", second.body);
    let second = second.body["done"].clone();
    assert_eq!(second["moved_to"], first["moved_to"]);
    assert_eq!(client.day(today()).await["meal"]["id"], eggs);
    let day = client.day(today()).await;
    let back = json!({ "date": day["date"], "revision": day["revision"] });
    let taken = client.call("POST", "/api/today/hurry/back", back).await;
    assert_eq!(taken.status, StatusCode::NO_CONTENT);
    assert_eq!(client.day(today()).await["meal"]["id"], goulash);
    let tomorrow = client.day(today() + 1.day()).await;
    assert_eq!(tomorrow["meal"], json!(null));
}

#[tokio::test]
async fn the_same_offers_are_shown_again_as_they_are_now() {
    let client = Client::logged_in().await;
    let mut meals = Vec::new();
    for name in ["Polévka", "Rizoto", "Losos", "Pizza"] {
        meals.push(client.add_meal(name, true, "mrkev").await);
    }
    let shown = [meals[2], meals[0], meals[1]];
    let look = async || {
        let ask = json!({ "who": "family", "meals": shown });
        let answer = client.call("POST", "/api/today/three/shown", ask).await;
        assert_eq!(answer.status, StatusCode::OK, "{}", answer.body);
        let offers = answer.body["offers"].as_array().expect("offers").clone();
        let seen = offers
            .iter()
            .map(|offer| (offer["meal"]["id"].clone(), offer["missing"].clone()));
        seen.collect::<Vec<_>>()
    };
    let lacks = |id: i64| (json!(id), json!(["mrkev"]));
    assert_eq!(look().await, shown.map(lacks));
    // Somebody bought the carrots and took one dish off the list.
    let food = json!({ "names": "mrkev" });
    assert_eq!(client.call("POST", "/api/pantry", food).await.status, 200);
    let recipe = client.get(&format!("/api/meals/{}", meals[0])).await;
    let path = format!("/api/meals/{}?revision={}", meals[0], recipe["revision"]);
    let removed = client.call("DELETE", &path, json!(null)).await;
    assert_eq!(removed.status, StatusCode::NO_CONTENT, "{}", removed.body);
    let ready = |id: i64| (json!(id), json!([]));
    assert_eq!(look().await, [ready(meals[2]), ready(meals[1])]);
    let many = json!({ "who": "family", "meals": meals });
    let answer = client.call("POST", "/api/today/three/shown", many).await;
    assert_eq!(answer.status, StatusCode::UNPROCESSABLE_ENTITY);
}

/// The day as somebody sees it, to be sent back.
fn shown(day: &Value) -> Value {
    json!({ "date": day["date"], "revision": day["revision"] })
}

#[tokio::test]
async fn a_dish_is_cooked_for_tomorrow_too_and_not_offered_or_filled_over() {
    let client = Client::logged_in().await;
    let tomorrow = today() + 1.day();
    let goulash = client.add_meal("Guláš", true, "400 g hovězího masa").await;
    let salmon = client.add_meal("Losos", true, "300 g lososa").await;
    client.plan_day(today(), "family", goulash).await;
    let portions = async |date: Date, who: &str| {
        let path = format!("/api/meals/{goulash}?who={who}&date={date}");
        client.get(&path).await["portions"]
            .as_f64()
            .expect("a number")
    };
    let one = portions(today(), "family").await;
    let wish = json!({
        "cooked": shown(&client.day(today()).await), "again": shown(&client.day(tomorrow).await),
    });
    // Both phones say it at once.
    let (first, second) = tokio::join!(
        client.call("POST", "/api/twice", wish.clone()),
        client.call("POST", "/api/twice", wish),
    );
    let mut said = [first.status.as_u16(), second.status.as_u16()];
    said.sort_unstable();
    assert_eq!(said, [200, 409]);
    let answer = if first.status == 200 { first } else { second };

    let evenings = [client.day(today()).await, client.day(tomorrow).await];
    assert_eq!(evenings[0]["again"], json!(tomorrow));
    assert_eq!(evenings[1]["cooked_on"], json!(today()));
    assert_eq!(evenings[1]["meal"]["id"], goulash);
    let other = portions(tomorrow, evenings[1]["who"].as_str().expect("who")).await;
    assert!((portions(today(), "family").await - one - other).abs() < 1e-9);
    let path = format!("/api/meals/{goulash}?who=family&date={tomorrow}");
    assert_eq!(client.get(&path).await["missing"], json!([]));
    // It cannot be had tonight in place of itself.
    client.plan_day(today(), "family", goulash).await;
    assert_eq!(client.get("/api/today/swaps").await, json!([]));
    assert_eq!(client.day(tomorrow).await["cooked_on"], json!(today()));

    // Filling the week leaves that evening alone.
    let day = client.day(tomorrow).await;
    let fill = json!({
        "days": [{ "date": tomorrow, "who": day["who"], "revision": day["revision"] }],
        "workday_minutes": null, "prefer_at_home": false,
    });
    let path = format!(
        "/api/week/{}",
        tomorrow - i64::from(tomorrow.weekday().to_monday_zero_offset()).days()
    );
    let filled = client.call("POST", &path, fill).await;
    assert_eq!(filled.status, 200, "{}", filled.body);
    assert_eq!(client.day(tomorrow).await["cooked_on"], json!(today()));

    // Back it goes only as long as nobody changed the days.
    let undo = json!({ "days": answer.body["undo"] });
    let undone = client.call("POST", "/api/undo", undo.clone()).await;
    assert_eq!(undone.status, 200, "{}", undone.body);
    assert_eq!(client.day(tomorrow).await["meal"], json!(null));
    assert_eq!(client.call("POST", "/api/undo", undo).await.status, 409);

    // Something else instead of the dish: tomorrow has no dinner either.
    let wish = json!({
        "cooked": shown(&client.day(today()).await), "again": shown(&client.day(tomorrow).await),
    });
    assert_eq!(client.call("POST", "/api/twice", wish).await.status, 200);
    client.plan_day(today(), "family", salmon).await;
    assert_eq!(client.day(tomorrow).await["meal"], json!(null));
    assert_eq!(client.day(today()).await["again"], json!(null));
}

impl Client {
    /// What a phone sends of the first screen; answers what was refused.
    async fn answer(&self, id: &str, mut change: Value) -> Value {
        change["id"] = json!(id);
        let changes = json!({ "week": null, "changes": [change] });
        let made = self.call("POST", "/api/shopping/changes", changes).await;
        assert_eq!(made.status, StatusCode::OK, "{}", made.body);
        made.body["refused"].clone()
    }
}

#[tokio::test]
async fn only_a_dinner_of_the_past_may_not_have_been_cooked() {
    let client = Client::logged_in().await;
    let soup = client.add_meal("Polévka", true, "").await;
    client.plan_day(today(), "two", soup).await;
    // Neither tonight nor a day of which nothing is known.
    for offset in [0, -1] {
        let date = today() + offset.days();
        let evening = client.get(&format!("/api/evening/{date}")).await;
        assert_eq!(evening, json!(null));
    }
    assert_eq!(client.question().await, json!(null));

    let tonight = json!({ "kind": "uncooked", "date": today(), "meal_id": soup });
    let refused = client.answer("a", tonight).await;
    assert_eq!(refused[0]["id"], "a");
    let yesterday = today() - 1.days();
    for kind in ["uncooked", "cooked"] {
        let change = json!({ "kind": kind, "date": yesterday, "meal_id": soup });
        assert_eq!(client.answer(kind, change).await, json!([]));
    }
    assert_eq!(client.day(today()).await["meal"]["id"], soup);
}

#[tokio::test]
async fn cooking_it_once_leaves_the_dinner_of_the_other_phone() {
    let client = Client::logged_in().await;
    let tomorrow = today() + 1.day();
    let goulash = client.add_meal("Guláš", true, "").await;
    let salmon = client.add_meal("Losos", true, "").await;
    client.plan_day(today(), "family", goulash).await;
    let twice = async || {
        let wish = json!({
            "cooked": shown(&client.day(today()).await), "again": shown(&client.day(tomorrow).await),
        });
        client.call("POST", "/api/twice", wish).await
    };
    assert_eq!(twice().await.status, 200);
    // One phone shows both evenings, and the other one plans something else.
    let once = json!({ "cooked": shown(&client.day(today()).await), "again": tomorrow });
    client.plan_day(tomorrow, "family", salmon).await;
    let answer = client.call("POST", "/api/once", once).await;
    assert_eq!(answer.status, 409);
    assert_eq!(client.day(tomorrow).await["meal"]["id"], salmon);

    assert_eq!(twice().await.status, 200);
    let once = json!({ "cooked": shown(&client.day(today()).await), "again": tomorrow });
    let answer = client.call("POST", "/api/once", once).await;
    assert_eq!(answer.status, 200, "{}", answer.body);
    assert_eq!(client.day(tomorrow).await["meal"], json!(null));
    assert_eq!(client.day(today()).await["meal"]["id"], goulash);
}

/// Two phones of one household, each with its own page.
#[tokio::test]
async fn both_phones_offer_the_same_three_and_either_can_choose() {
    let client = Client::logged_in().await;
    for name in ["Polévka", "Rizoto", "Losos", "Pizza", "Kari", "Guláš"] {
        client.add_meal(name, true, "").await;
    }
    let open = async |instead_of: Value, exclude: &[i64]| {
        let ask = json!({
            "date": today(), "who": "family", "max_minutes": 30, "prefer_at_home": false,
            "exclude": exclude, "instead_of": instead_of,
        });
        client.call("PUT", "/api/today/three", ask).await
    };
    let ids = |three: &Value| -> Vec<i64> {
        let offers = three["offers"].as_array().expect("offers");
        let ids = offers.iter().map(|offer| offer["meal"]["id"].as_i64());
        ids.map(|id| id.expect("an id")).collect()
    };
    assert_eq!(client.get("/api/today/three").await, json!(null));
    assert_eq!(client.get("/api/today").await["three"], json!(null));

    // Both open the app at the same moment.
    let (first, second) = tokio::join!(open(json!(null), &[]), open(json!(null), &[]));
    assert_eq!(first.status, StatusCode::OK, "{}", first.body);
    assert_eq!(first.body["three"], second.body["three"]);
    let others = [&first, &second].map(|answer| answer.body["is_others"] == true);
    assert_eq!(others.iter().filter(|is_others| **is_others).count(), 1);
    let old = first.body["three"].clone();
    assert_eq!(client.get("/api/today/three").await, old);
    assert_eq!(old["max_minutes"], 30);
    let mark = json!({ "number": old["number"], "is_sent": false });
    assert_eq!(client.get("/api/today").await["three"], mark);

    // One wants other ones, and the other taps on one that is not there any more.
    let day = client.day(today()).await;
    let gone = ids(&old);
    let new = open(old["number"].clone(), &gone).await.body["three"].clone();
    let tap = async |meal: i64| {
        let path = format!("/api/day/{}", today());
        let body = json!({
            "who": "family", "meal_id": meal, "revision": day["revision"], "of_three": true,
        });
        client.call("PUT", &path, body).await
    };
    let refused = tap(gone[0]).await;
    assert_eq!(refused.status, StatusCode::CONFLICT);
    assert!(
        refused.body["message"]
            .to_string()
            .contains("nic nenaplánovalo")
    );
    assert_eq!(client.day(today()).await, day);
    let wish = json!({ "meal_id": gone[0], "on": shown(&day), "of_three": true });
    assert_eq!(
        client.call("POST", "/api/place", wish).await.status,
        StatusCode::CONFLICT
    );

    // The question was sent before and after.
    let sent = async |three: &Value| {
        let those = json!({ "number": three["number"] });
        let answer = client.call("POST", "/api/today/three/sent", those).await;
        answer.status
    };
    assert_eq!(sent(&old).await, StatusCode::CONFLICT);
    assert_eq!(sent(&new).await, StatusCode::NO_CONTENT);
    assert_eq!(client.get("/api/today").await["three"]["is_sent"], true);

    // Both choose at the same moment: one of them hears of the other.
    let wanted = ids(&new);
    let (one, other) = tokio::join!(tap(wanted[0]), tap(wanted[1]));
    let mut both = [one.status.as_u16(), other.status.as_u16()];
    both.sort_unstable();
    assert_eq!(both, [200, 409]);
    assert_eq!(client.get("/api/today/three").await, json!(null));
    // A page from before knows nothing of them and plans as it did.
    let day = client.day(today()).await;
    assert_eq!(
        client.set_day(&day, "family", Some(gone[0])).await.status,
        200
    );
}

#[tokio::test]
async fn the_dinner_of_yesterday_is_offered_for_tonight_only_when_there_was_one() {
    let client = Client::logged_in().await;
    let soup = client.add_meal("Polévka", true, "").await;
    assert_eq!(client.get("/api/today").await["yesterday"], json!(null));
    // Past days cannot be planned, so a rest of nothing is refused, and so is a tomorrow.
    let on = shown(&client.day(today()).await);
    let rest = async |cooked: Date, on: Value| {
        let wish = json!({ "cooked": cooked, "meal_id": soup, "on": on });
        client.call("POST", "/api/today/rest", wish).await.status
    };
    assert_eq!(
        rest(today() - 1.day(), on.clone()).await,
        StatusCode::CONFLICT
    );
    assert_eq!(
        rest(today() + 1.day(), on).await,
        StatusCode::UNPROCESSABLE_ENTITY
    );
    assert_eq!(client.day(today()).await["meal"], json!(null));
}

#[tokio::test]
async fn an_evening_without_meat_offers_none_and_says_what_is_planned() {
    let client = Client::logged_in().await;
    let chicken = client.add_meal("Kuře", true, "1 kuře").await;
    client.plan_day(today(), "two", chicken).await;
    let say = async |id: &str, is_on: bool| {
        let change = json!({ "id": id, "kind": "meatless", "date": today(), "is_on": is_on });
        let changes = json!({ "week": null, "changes": [change] });
        let made = client.call("POST", "/api/shopping/changes", changes).await;
        assert_eq!(made.body["refused"], json!([]));
    };
    let day = client.day(today()).await;
    assert_eq!(
        (&day["is_meatless"], &day["clash"]),
        (&json!(false), &json!(null))
    );
    say("on", true).await;
    let now = client.get("/api/today").await["day"].clone();
    assert_eq!(
        (&now["is_meatless"], &now["clash"]),
        (&json!(true), &json!("yes"))
    );
    // The day itself did not change: a page that shows it may still change it.
    assert_eq!(
        (&now["meal"], &now["revision"]),
        (&day["meal"], &day["revision"])
    );
    assert_eq!(client.offered(today()).await, json!(null));

    // A page from before knows nothing of it, and what it plans takes nothing away.
    assert_eq!(
        client.set_day(&day, "family", Some(chicken)).await.status,
        200
    );
    assert_eq!(client.day(today()).await["is_meatless"], true);
    say("off", false).await;
    assert_eq!(client.day(today()).await["clash"], json!(null));
}

#[tokio::test]
async fn a_recipe_names_the_foods_nobody_is_sure_of() {
    let client = Client::logged_in().await;
    let strips = client
        .add_meal("Asijská pánev", true, "500 g nudličky\n200 g rýže")
        .await;
    let recipe = client.get(&format!("/api/meals/{strips}")).await;
    assert_eq!(
        (&recipe["has_meat"], &recipe["unsure_foods"]),
        (&json!("unknown"), &json!(["nudličky"]))
    );
}

#[tokio::test]
async fn a_person_says_whether_a_meal_is_without_meat() {
    let client = Client::logged_in().await;
    let soup = client
        .add_meal("Kulajda", true, "1 l vývar\n200 g houby")
        .await;
    let path = format!("/api/meals/{soup}");
    let recipe = client.get(&path).await;
    assert_eq!(
        (&recipe["meatless"], &recipe["has_meat"]),
        (&json!(null), &json!("yes"))
    );
    let found = async || client.get("/api/meals/found?words=bez%20masa").await;
    assert_eq!(found().await, json!([]));

    let change = async |meatless: Option<Value>| {
        let mut meal = json!({
            "name": "Kulajda", "servings": 4, "minutes": 30, "kids_eat": true,
            "ingredients": "1 l vývar\n200 g houby", "steps": "",
            "revision": client.get(&path).await["revision"],
        });
        if let Some(meatless) = meatless {
            meal["meatless"] = meatless;
        }
        assert_eq!(client.call("PUT", &path, meal).await.status, 200);
        let recipe = client.get(&path).await;
        (recipe["meatless"].clone(), recipe["has_meat"].clone())
    };
    assert_eq!(change(Some(json!(true))).await, (json!(true), json!("no")));
    assert_eq!(found().await[0]["id"], soup);
    // A page from before does not send it.
    assert_eq!(change(None).await, (json!(true), json!("no")));
    assert_eq!(change(Some(json!(null))).await, (json!(null), json!("yes")));
}
