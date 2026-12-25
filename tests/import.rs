//! `tools/import.py` against a real server, with invented meals.

use std::path::{Path, PathBuf};
use std::process::Output;

use jiff::tz::TimeZone;
use menu::config::Config;
use menu::http;
use menu::server::{Limits, serve};
use menu::store::{Editor, Store, Traits};
use serde_json::{Value, json};

const PASSWORD: &str = "testovaci heslo";

/// A folder that goes away with the test.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("menu-{name}-{}", std::process::id()));
        for part in ["photos", "thumbs"] {
            std::fs::create_dir_all(path.join(part)).expect("a folder");
        }
        Self(path)
    }

    fn write(&self, path: &str, content: &[u8]) {
        std::fs::write(self.0.join(path), content).expect("written");
    }

    fn write_meals(&self, meals: &Value) {
        self.write("recipes.json", meals.to_string().as_bytes());
    }

    fn write_photo(&self, name: &str, bytes: usize) {
        let mut picture = vec![7; bytes];
        picture[..3].copy_from_slice(&[0xff, 0xd8, 0xff]);
        self.write(&format!("photos/{name}"), &picture);
        self.write(&format!("thumbs/{name}"), &picture[..100]);
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Starts a server with its database in the folder.
async fn start(folder: &Folder) -> String {
    let config = Config {
        listen: ([127, 0, 0, 1], 0).into(),
        database: folder.0.join("menu.sqlite"),
        time_zone: TimeZone::UTC,
        password: PASSWORD.to_owned(),
        public_host: None,
    };
    let store = Store::open(&config.database).expect("a database");
    let listener = tokio::net::TcpListener::bind(config.listen)
        .await
        .expect("a port");
    let address = listener.local_addr().expect("an address");
    tokio::spawn(serve(
        listener,
        http::router(config, store),
        Limits::default(),
        std::future::pending(),
    ));
    format!("http://{address}")
}

/// Runs the tool; whether it succeeded, and all it printed.
async fn import(folder: &Path, server: &str, options: &[&str]) -> (bool, String) {
    run(folder, server, options, Some(PASSWORD), false).await
}

async fn run(
    folder: &Path,
    server: &str,
    options: &[&str],
    password: Option<&str>,
    closed_stdin: bool,
) -> (bool, String) {
    let tool = concat!(env!("CARGO_MANIFEST_DIR"), "/tools/import.py");
    // Away from the terminal the tests may run in: the tool would ask there.
    let close = if closed_stdin { "os.close(0); " } else { "" };
    let detached = format!(
        "import os, sys; os.setsid(); {close}os.execvp('python3', ['python3', *sys.argv[1:]])"
    );
    let mut command = std::process::Command::new("python3");
    command
        .args(["-c", &detached, tool])
        .args([folder.as_os_str(), server.as_ref()])
        .args(options)
        .env_remove("MENU_PASSWORD")
        .envs(password.map(|password| ("MENU_PASSWORD", password)))
        .stdin(std::process::Stdio::null());
    let run = tokio::task::spawn_blocking(move || command.output());
    let Output {
        status,
        stdout,
        stderr,
    } = run.await.expect("ran").expect("python3");
    let said = [stdout, stderr].concat();
    (
        status.success(),
        String::from_utf8_lossy(&said).into_owned(),
    )
}

fn stored(folder: &Folder) -> Vec<menu::store::Meal> {
    let store = Store::open(&folder.0.join("menu.sqlite")).expect("the database");
    store.meals().expect("meals")
}

fn meal(slug: &str, name: &str, photo: Option<&str>) -> Value {
    json!({
        "slug": slug, "name": name, "servings": 4, "minutes": 30, "kids_eat": true,
        "ingredients": ["mléko 500 ml", "vejce 2 ks"], "steps": "Smíchat.\nUsmažit.",
        "photo": photo, "thumb": photo, "source": "neznámé pole"
    })
}

#[tokio::test]
async fn imports_once_and_updates_only_when_asked() {
    let folder = Folder::new("import");
    let server = start(&folder).await;
    folder.write_photo("palacinky.jpg", 5000);
    let mut meals = json!([
        meal("palacinky", "Palačinky", Some("palacinky.jpg")),
        meal("gulas", "Guláš", None),
    ]);
    folder.write_meals(&meals);

    let (ok, said) = import(&folder.0, &server, &[]).await;
    assert!(ok && said.contains("přidáno: 2"), "{said}");
    let first = stored(&folder);
    assert_eq!(first[1].slug.as_deref(), Some("palacinky"));
    assert_eq!(first[1].data.ingredients, "mléko 500 ml\nvejce 2 ks");
    assert!(first[1].photo.is_some() && first[0].photo.is_none());

    // Again, with a new name, new steps and a photo that was missing.
    folder.write_photo("gulas.jpg", 6000);
    meals[1] = meal("gulas", "Guláš", Some("gulas.jpg"));
    meals[0]["name"] = json!("Palačinky s džemem");
    meals[0]["steps"] = json!(["Jinak."]);
    folder.write_meals(&meals);
    let (ok, said) = import(&folder.0, &server, &[]).await;
    assert!(
        ok && said.contains("doplněno (fotka): 1, přeskočeno: 1"),
        "{said}"
    );
    let second = stored(&folder);
    assert_eq!(second[1].data.steps, "Smíchat.\nUsmažit.");
    assert!(second[0].photo.is_some());

    let (ok, said) = import(&folder.0, &server, &["--update"]).await;
    assert!(ok && said.contains("beze změny: 1, přepsáno: 1"), "{said}");
    let third = stored(&folder);
    assert_eq!(third.len(), 2);
    assert_eq!(third[1].id, first[1].id);
    assert_eq!(third[1].data.name, "Palačinky s džemem");
    assert_eq!(third[1].data.steps, "Jinak.");
    assert_eq!(third[1].photo, first[1].photo);

    // The same files again: nothing is changed, and it says so.
    let (ok, said) = import(&folder.0, &server, &["--update"]).await;
    assert!(ok && said.contains("beze změny: 2"), "{said}");
    let revisions = |meals: &[menu::store::Meal]| -> Vec<i64> {
        meals.iter().map(|meal| meal.revision).collect()
    };
    assert_eq!(revisions(&stored(&folder)), revisions(&third));
    // Of two only the one with another photo is written again.
    folder.write_photo("gulas.jpg", 7000);
    let (ok, said) = import(&folder.0, &server, &["--update"]).await;
    assert!(ok && said.contains("beze změny: 1, přepsáno: 1"), "{said}");
    assert_ne!(stored(&folder)[0].photo, third[0].photo);
}

#[tokio::test]
async fn a_name_does_not_stand_for_another_slug() {
    for options in [&[][..], &["--update"]] {
        let folder = Folder::new(&format!("import-names-{}", options.len()));
        let server = start(&folder).await;
        folder.write_meals(&json!([meal("gulas", "Segedín", None)]));
        assert!(import(&folder.0, &server, &[]).await.0);
        let id = stored(&folder)[0].id;

        folder.write_photo("segedin.jpg", 5000);
        folder.write_meals(&json!([
            meal("segedin", "Segedín", Some("segedin.jpg")),
            meal("gulas", "Guláš", None),
        ]));
        for run in 0..2 {
            let (ok, said) = import(&folder.0, &server, options).await;
            let meals = stored(&folder);
            let gulas = meals.iter().find(|meal| meal.id == id).expect("kept");
            assert_eq!(gulas.slug.as_deref(), Some("gulas"));
            assert_eq!(gulas.photo, None, "the photo is of another meal");
            if options.is_empty() {
                // The stored meal keeps its name, so nobody else can have it.
                assert!(!ok && said.contains("přeskočeno: 1"), "{said}");
                assert!(said.contains("Jídlo „Segedín“ už v seznamu je."), "{said}");
                assert_eq!(meals.len(), 1);
            } else {
                let done = ["přepsáno: 1, přidáno: 1", "beze změny: 2"][run];
                assert!(ok && said.contains(done), "{said}");
                assert_eq!(gulas.data.name, "Guláš");
                assert!(meals.iter().any(|meal| {
                    meal.slug.as_deref() == Some("segedin")
                        && meal.data.name == "Segedín"
                        && meal.photo.is_some()
                }));
            }
        }
    }
}

#[tokio::test]
async fn says_what_is_wrong_with_the_address_or_the_password() {
    let folder = Folder::new("import-address");
    folder.write_photo("gulas.jpg", 5000);
    folder.write_meals(&json!([
        meal("gulas", "Guláš", Some("gulas.jpg")),
        meal("segedin", "Segedín", None),
    ]));
    for address in [
        "http://127.0.0.1:port",
        "http://[",
        "menu.example.com",
        "http://a..b",
        "http://.",
        &format!("http://{}.cz", "a".repeat(64)),
        "http://bad host/",
    ] {
        let (ok, said) = import(&folder.0, address, &[]).await;
        assert!(!ok && said.contains("není adresa jako"), "{said}");
    }

    // Other servers: a page for everything, and other JSON.
    let strangers = [
        "<!doctype html>",
        "{}",
        // Passes for an empty list; only adding a meal gives it away.
        "[]",
        "[5]",
        "[{\"name\": 1}]",
        &"[".repeat(200_000),
    ];
    for (number, answer) in strangers.into_iter().enumerate() {
        let answer = answer.to_owned();
        // Read to the end first: a client that is still sending would get a
        // broken pipe instead of the answer.
        let app = axum::Router::new().fallback(async move |_: axum::body::Bytes| answer);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("a port");
        let address = listener.local_addr().expect("an address");
        tokio::spawn(serve(
            listener,
            app,
            Limits::default(),
            std::future::pending(),
        ));
        for path in ["", "/večeře a oběd"] {
            let (ok, said) = import(&folder.0, &format!("http://{address}{path}"), &[]).await;
            assert!(
                !ok && said.contains("tahle aplikace neběží") && !said.contains("Traceback"),
                "{number}: {said}"
            );
            if said.contains("nepovedlo se") {
                // With a photo and without one.
                assert!(said.contains("nepovedlo se (2)"), "{number}: {said}");
            }
        }
    }

    let server = start(&folder).await;
    for closed_stdin in [false, true] {
        let (ok, said) = run(&folder.0, &server, &[], None, closed_stdin).await;
        assert!(!ok && !said.contains("Traceback"), "{said}");
        assert!(
            said.contains("chybí heslo: nastavte MENU_PASSWORD"),
            "{said}"
        );
    }
}

#[tokio::test]
async fn leaves_no_meal_half_done() {
    let folder = Folder::new("import-failures");
    let server = start(&folder).await;
    // Anything wrong in the files: nothing is sent.
    folder.write_photo("ok.jpg", 5000);
    folder.write("photos/text.jpg", b"no picture");
    folder.write("thumbs/text.jpg", b"no picture");
    folder.write_photo("velka.jpg", 600 * 1024 + 1);
    folder.write_photo("nahled.jpg", 41 * 1024);
    std::fs::copy(
        folder.0.join("photos/nahled.jpg"),
        folder.0.join("thumbs/nahled.jpg"),
    )
    .expect("copied");
    let with_photo = |photo: Value| {
        let mut meal = meal("divna", "Divná fotka", None);
        meal["photo"] = photo.clone();
        meal["thumb"] = photo;
        meal
    };
    for wrong in [
        meal("text", "Text místo fotky", Some("text.jpg")),
        meal("chybi", "Chybějící fotka", Some("chybi.jpg")),
        meal("jinde", "Fotka odjinud", Some("../recipes.json")),
        meal("Špatný klíč", "Klíč", None),
        meal("ok", "Stejný klíč", None),
        meal("jiny", "dobre  jidlo", None),
        meal("velka", "Velká fotka", Some("velka.jpg")),
        meal("nahled", "Velký náhled", Some("nahled.jpg")),
        with_photo(json!(5)),
        with_photo(json!(["ok.jpg"])),
        with_photo(json!("ok\u{0}.jpg")),
        json!({ "name": "Bez porcí", "kids_eat": true }),
        json!("text"),
    ] {
        folder.write_meals(&json!([meal("ok", "Dobré jídlo", Some("ok.jpg")), wrong]));
        let (ok, said) = import(&folder.0, &server, &[]).await;
        assert!(!ok && said.contains("nic se neposlalo"), "{said}");
        assert!(!said.contains("Traceback"), "{said}");
    }
    let too_deep = "[".repeat(200_000);
    folder.write("recipes.json", too_deep.as_bytes());
    let (ok, said) = import(&folder.0, &server, &[]).await;
    assert!(!ok && said.contains("příliš mnoho úrovní"), "{said}");
    assert!(stored(&folder).is_empty());

    // The server refuses one meal: the others get through.
    let mut too_many = meal("porce", "Moc porcí", None);
    too_many["servings"] = json!(500);
    folder.write_meals(&json!([
        too_many,
        meal("ok", "Dobré jídlo", Some("ok.jpg")),
    ]));
    let (ok, said) = import(&folder.0, &server, &[]).await;
    assert!(
        !ok && said.contains("přidáno: 1") && said.contains("nepovedlo se (1)"),
        "{said}"
    );
    let names: Vec<String> = stored(&folder).into_iter().map(|m| m.data.name).collect();
    assert_eq!(names, ["Dobré jídlo"]);
}

fn tips(folder: &Folder) -> Vec<menu::store::Meal> {
    let store = Store::open(&folder.0.join("menu.sqlite")).expect("the database");
    store.tips().expect("tips")
}

#[tokio::test]
async fn tips_and_categories_come_from_their_own_files() {
    let folder = Folder::new("import-tips");
    let server = start(&folder).await;
    folder.write_meals(&json!([
        meal("rizoto", "Rizoto", None),
        meal("gulas", "Guláš", None),
    ]));
    let (ok, said) = import(&folder.0, &server, &[]).await;
    assert!(ok, "{said}");

    let new = json!([meal("kari", "Kari", None), meal("tacos", "Tacos", None)]);
    folder.write("tipy.json", new.to_string().as_bytes());
    let categories = |rice: &str| {
        json!({
            "rizoto": { "base": rice, "protein": "none", "season": "all", "group": null },
            "kari": { "base": "rice", "protein": "chicken", "group": { "id": "curry", "merge_into": null } },
            "neznámé": { "group": "nic" },
        })
        .to_string()
    };
    folder.write("kategorie.json", categories("rice").as_bytes());
    let file = |name: &str| folder.0.join(name).display().to_string();
    let (tips_file, categories_file) = (file("tipy.json"), file("kategorie.json"));
    let options = ["--tips", &tips_file, "--categories", &categories_file];
    let (ok, said) = import(&folder.0, &server, &options).await;
    assert!(ok, "{said}");
    assert!(
        said.contains("Jídel celkem 4: doplněno (kategorie): 1, přeskočeno: 1, přidáno: 2"),
        "{said}"
    );
    let base_of = |meals: &[menu::store::Meal], name: &str| {
        let meal = meals.iter().find(|meal| meal.data.name == name);
        meal.expect("the meal").traits.base.clone()
    };
    assert_eq!(base_of(&stored(&folder), "Rizoto").as_deref(), Some("rice"));
    let new = tips(&folder);
    assert_eq!(new.len(), 2);
    assert_eq!(new[0].traits.group.as_deref(), Some("curry"));
    assert_eq!(new[1].traits.group, None);
    // Again nothing happens.
    let (ok, said) = import(&folder.0, &server, &options).await;
    assert!(
        ok && said.contains("Jídel celkem 4: přeskočeno: 4"),
        "{said}"
    );

    // Somebody takes a tip and corrects a recipe; an update respects both.
    {
        let store = Store::open(&folder.0.join("menu.sqlite")).expect("the database");
        store.adopt(new[0].id).expect("taken");
        let stew = stored(&folder)
            .into_iter()
            .find(|meal| meal.data.name == "Guláš")
            .expect("the stew");
        store
            .set_kids_eat(stew.id, stew.revision, false)
            .expect("changed");
    }
    folder.write("kategorie.json", categories("barley").as_bytes());
    let options = [&options[..], &["--update"]].concat();
    let (ok, said) = import(&folder.0, &server, &options).await;
    assert!(ok, "{said}");
    assert!(
        said.contains("beze změny: 2, ponecháno, jak je upravené v aplikaci: 1, přepsáno: 1"),
        "{said}"
    );
    let ours = stored(&folder);
    let names: Vec<&str> = ours.iter().map(|meal| meal.data.name.as_str()).collect();
    assert_eq!(names, ["Guláš", "Kari", "Rizoto"]);
    assert!(!ours[0].data.kids_eat);
    assert_eq!(base_of(&ours, "Rizoto").as_deref(), Some("barley"));
    assert_eq!(tips(&folder).len(), 1);
}

#[tokio::test]
async fn a_category_taken_away_stays_away() {
    let folder = Folder::new("import-withdrawn");
    let server = start(&folder).await;
    folder.write_meals(&json!([
        meal("rizoto", "Rizoto", None),
        meal("gulas", "Guláš", None),
        meal("kari", "Kari", None),
    ]));
    let word = |group: Value| json!({ "group": group, "base": "rice" });
    let mut categories = json!({ "rizoto": word(json!("a")), "gulas": { "group": "a" }, "kari": word(json!("a")), "preklep": {} });
    folder.write("kategorie.json", categories.to_string().as_bytes());
    let file = folder.0.join("kategorie.json").display().to_string();
    let options = ["--categories", &file];
    let (ok, said) = import(&folder.0, &server, &options).await;
    assert!(ok, "{said}");
    assert!(
        said.contains("Kategorie, ke kterým žádné jídlo není (1): preklep"),
        "{said}"
    );

    // In the app, as its page does it.
    {
        let store = Store::open(&folder.0.join("menu.sqlite")).expect("the database");
        let meals = stored(&folder);
        let stew = meals.iter().find(|meal| meal.data.name == "Guláš");
        let stew = stew.expect("the stew");
        store
            .change_meal(stew.id, stew.revision, &stew.data, Editor::Person)
            .expect("changed");
        let nothing = Traits {
            group: Some(String::new()),
            ..Traits::default()
        };
        store
            .set_traits(stew.id, &nothing, Editor::Person)
            .expect("changed");
    }
    let group_of = |name: &str| {
        let meals = stored(&folder);
        let meal = meals.into_iter().find(|meal| meal.data.name == name);
        meal.expect("the meal")
            .traits
            .group
            .filter(|word| !word.is_empty())
    };
    // And in the file; what the file has no entry for is left alone.
    categories["rizoto"] = word(Value::Null);
    let entries = categories.as_object_mut().expect("an object");
    entries.remove("kari");
    folder.write("kategorie.json", categories.to_string().as_bytes());
    for (update, risotto) in [(&[][..], Some("a")), (&["--update"], None)] {
        let options = [&options[..], update].concat();
        let (ok, said) = import(&folder.0, &server, &options).await;
        assert!(ok, "{said}");
        assert_eq!(group_of("Guláš"), None);
        assert_eq!(group_of("Rizoto").as_deref(), risotto);
        assert_eq!(group_of("Kari").as_deref(), Some("a"));
    }
}

#[tokio::test]
async fn wrong_categories_stop_the_import_before_it_starts() {
    let folder = Folder::new("import-categories");
    let server = start(&folder).await;
    folder.write_meals(&json!([meal("rizoto", "Rizoto", None)]));
    let file = folder.0.join("kategorie.json").display().to_string();
    for wrong in [
        "[]",
        "{",
        r#"{"rizoto": 5}"#,
        r#"{"rizoto": {"base": ["rice"]}}"#,
        r#"{"rizoto": {"group": ""}}"#,
    ] {
        folder.write("kategorie.json", wrong.as_bytes());
        let (ok, said) = import(&folder.0, &server, &["--categories", &file]).await;
        assert!(!ok && said.contains("kategorie.json"), "{wrong}: {said}");
        assert!(!said.contains("Traceback"), "{said}");
    }
    let (ok, said) = import(&folder.0, &server, &["--tips", "/neexistuje.json"]).await;
    assert!(!ok && said.contains("neexistuje.json"), "{said}");
    assert!(stored(&folder).is_empty());
}

#[tokio::test]
async fn a_recipe_can_say_that_it_is_without_meat() {
    let folder = Folder::new("import-meatless");
    let server = start(&folder).await;
    let mut soup = meal("kulajda", "Kulajda", None);
    soup["meatless"] = json!(true);
    folder.write_meals(&json!([soup, meal("gulas", "Guláš", None)]));
    let (ok, said) = import(&folder.0, &server, &[]).await;
    assert!(ok, "{said}");
    let known = || -> Vec<Option<bool>> {
        let meals = stored(&folder).into_iter();
        meals.map(|meal| meal.meatless).collect()
    };
    assert_eq!(known(), [None, Some(true)]);

    // Without the field nothing changes, and null goes by the ingredients again.
    folder.write_meals(&json!([meal("kulajda", "Kulajda", None)]));
    let (ok, said) = import(&folder.0, &server, &["--update"]).await;
    assert!(ok && said.contains("beze změny: 1"), "{said}");
    assert_eq!(known(), [None, Some(true)]);
    soup["meatless"] = json!(null);
    folder.write_meals(&json!([soup]));
    let (ok, said) = import(&folder.0, &server, &["--update"]).await;
    assert!(ok && said.contains("přepsáno: 1"), "{said}");
    assert_eq!(known(), [None, None]);

    soup["meatless"] = json!("ano");
    folder.write_meals(&json!([soup]));
    let (ok, said) = import(&folder.0, &server, &[]).await;
    assert!(!ok && said.contains("meatless"), "{said}");
}
