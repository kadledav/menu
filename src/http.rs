//! Routes, request checks and the JSON API.

mod added;
mod photos;
mod planning;
mod shopping;
mod tonight;

use std::sync::{Arc, Mutex, MutexGuard};

use axum::extract::rejection::JsonRejection;
use axum::extract::{DefaultBodyLimit, Path, Query, Request, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header};
use axum::middleware::{Next, from_fn_with_state};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Extension, Json, Router};
use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::Semaphore;

use self::added::{Added, AddedMeals};
use crate::auth::{Auth, Client, SESSION_SECONDS};
use crate::changing::{DayBefore, Done, put_back};
use crate::config::Config;
use crate::dates::monday_of;
use crate::error::AppError;
use crate::meatless::{HasMeat, has_meat, unsure_foods};
use crate::moving::{Move, move_dinner};
use crate::need::needs_of;
use crate::pasted;
use crate::placing::{Place, place_meal};
use crate::planner::{self, DayChange, DayView, FillRequest, SuggestRequest};
use crate::recipe::{Kitchen, Recipe, recipe};
use crate::sent::also_null;
use crate::server::Peer;
use crate::shopping::{forget_stocked, note_eaten};
use crate::stock::{self, Stock, StockedFood};
use crate::store::{Editor, MealData, PlanDay, Settings, Store, Traits, Twice, Who};
use crate::three::refuse_gone;
use crate::twice::{self, cook_once, cook_twice};
use crate::{assets, changing, search, text, today};

const COOKIE: &str = "menu_session";
const MAX_BODY_BYTES: usize = 256 * 1024;
/// The only body read from somebody who is not logged in.
const MAX_LOGIN_BYTES: usize = 4 * 1024;
const MAX_FORM_KEY_BYTES: usize = 64;
/// Which version of the frontend this server has. By this a page also knows
/// that it was this app that answered, not a proxy in front of it.
const VERSION_HEADER: HeaderName = HeaderName::from_static("menu-version");
/// Sent by the pages. To be raised here and in `web/js/api.js` with every change
/// after which an older page would no longer work.
const API_HEADER: HeaderName = HeaderName::from_static("menu-api");
pub const API_VERSION: &str = "5";

struct App {
    /// Handlers run queries directly on the only thread instead of paying for a pool of
    /// blocking threads. Most take a few milliseconds; planning a week anew takes about 0.1 s
    /// with 200 meals and a year of dinners, and everybody waits for it.
    store: Mutex<Store>,
    auth: Auth,
    time_zone: TimeZone,
    public_host: Option<String>,
    /// One permit for each photo being received.
    uploads: Semaphore,
    added: Mutex<AddedMeals>,
}

type Shared = State<Arc<App>>;
type Answer<T> = Result<Json<T>, AppError>;

impl App {
    fn store(&self) -> Result<MutexGuard<'_, Store>, AppError> {
        self.store
            .lock()
            .map_err(|_| AppError::Internal("the store is poisoned".to_owned()))
    }

    fn added(&self) -> Result<MutexGuard<'_, AddedMeals>, AppError> {
        self.added
            .lock()
            .map_err(|_| AppError::Internal("the added meals are poisoned".to_owned()))
    }

    /// Runs a change of the plan, all of it or nothing.
    fn change_plan<T>(
        &self,
        change: impl FnOnce(&Store, Date) -> Result<T, AppError>,
    ) -> Result<(T, Done), AppError> {
        let today = self.today();
        self.store()?
            .atomically(|store| changing::change(store, today, |store| change(store, today)))
    }

    fn today(&self) -> Date {
        Timestamp::now().to_zoned(self.time_zone.clone()).date()
    }

    fn is_logged_in(&self, headers: &HeaderMap) -> Result<bool, AppError> {
        match session_token(headers) {
            Some(token) => self.auth.is_logged_in(&*self.store()?, token, now()),
            None => Ok(false),
        }
    }

    fn cookie(&self, token: &str, max_age: i64) -> Result<HeaderValue, AppError> {
        // Without a public host the app runs on plain HTTP (development).
        let secure = if self.public_host.is_some() {
            "; Secure"
        } else {
            ""
        };
        format!("{COOKIE}={token}; Path=/; HttpOnly; SameSite=Strict; Max-Age={max_age}{secure}")
            .parse()
            .map_err(|_| AppError::Internal("cookie value".to_owned()))
    }
}

pub fn router(config: Config, store: Store) -> Router {
    let app = Arc::new(App {
        store: Mutex::new(store),
        auth: Auth::new(config.password),
        time_zone: config.time_zone,
        public_host: config.public_host,
        uploads: Semaphore::new(photos::UPLOADS_AT_ONCE),
        added: Mutex::default(),
    });
    let login = post(login).layer(DefaultBodyLimit::max(MAX_LOGIN_BYTES));
    let private = Router::new()
        .route("/start", get(start))
        .route("/logout", post(logout))
        .route("/settings", put(set_settings))
        .route("/meals", get(meals).post(add_meal))
        .route("/meals/names", post(add_names))
        .route("/meals/read", post(read_recipe))
        .route("/meals/found", get(find_meals))
        .route("/tips", get(tips))
        .route(
            "/meals/{id}",
            get(show_meal).put(change_meal).delete(remove_meal),
        )
        .route(
            "/meals/{id}/photo",
            put(photos::upload).delete(photos::remove),
        )
        .route("/meals/{id}/photo/{version}", get(photos::large))
        .route("/meals/{id}/thumb/{version}", get(photos::small))
        .route("/meals/{id}/kids", put(set_kids_eat))
        .route("/meals/{id}/ours", post(adopt))
        .route("/meals/{id}/taste", put(tonight::say))
        .route("/today", get(tonight::today))
        .route("/today/swaps", get(tonight::swaps))
        .route(
            "/today/three",
            get(tonight::shared_three)
                .put(tonight::open_three)
                .post(tonight::three),
        )
        .route("/today/three/sent", post(tonight::sent_three))
        .route("/today/three/close", post(tonight::close_three))
        .route("/today/three/shown", post(tonight::three_shown))
        .route("/today/three/none", post(tonight::none_of_three))
        .route("/today/three/back", post(tonight::three_again))
        .route("/today/rest", post(tonight::rest))
        .route("/today/hurry", post(tonight::hurry))
        .route("/today/hurry/back", post(tonight::plan_back))
        .route("/evening/{date}", get(tonight::evening))
        .route("/suggest", post(suggest))
        .route(
            "/refusals/{meal_id}",
            put(planning::refuse).delete(planning::take_back),
        )
        .route("/planning", get(planning::setup))
        .route("/planning/start", post(planning::start))
        .route("/planning/offer", post(planning::offer))
        .route("/planning/review", post(planning::review))
        .route("/planning/save", post(planning::save))
        .route("/week/{monday}", get(week).post(fill_week))
        .route("/day/{date}", put(set_day))
        .route("/move", post(change_place))
        .route("/place", post(place))
        .route("/twice", post(set_twice))
        .route("/once", post(set_once))
        .route("/undo", post(undo))
        .route("/pantry", get(pantry).post(add_to_pantry))
        .route("/pantry/{id}", put(change_food).delete(remove_from_pantry))
        .route("/staples", get(staples).post(set_staples))
        .route("/shopping", get(shopping::nearest))
        .route("/shopping/changes", post(shopping::change))
        // Version 0.3 ticked by a PUT there.
        .route(
            "/shopping/{monday}",
            get(shopping::week)
                .put(async || reopen("Aplikace se aktualizovala. Zavřete ji a otevřete znovu.")),
        )
        .route("/shopping/{monday}/stock", post(shopping::put_away))
        .route_layer(from_fn_with_state(app.clone(), require_login));
    Router::new()
        .nest("/api", private.route("/login", login))
        .fallback(get(assets::serve))
        .layer(from_fn_with_state(app.clone(), check_request))
        // Outside the host check: the container asks for it by address. It says only
        // that the server answers, not that the disk is well: a restart would not mend
        // that, and a proxy that leaves out unhealthy containers would take away the
        // recipes too, which can still be read then.
        .route("/healthz", get(|| async { "ok" }))
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .with_state(app)
}

/// Refuses foreign hosts, cross-site writes and pages of another version of the
/// API; adds the security headers.
async fn check_request(State(app): Shared, request: Request, next: Next) -> Response {
    let headers = request.headers();
    let text = |name| {
        headers
            .get(name)
            .and_then(|value: &HeaderValue| value.to_str().ok())
    };
    let host = text(header::HOST).unwrap_or_default().to_lowercase();
    if app
        .public_host
        .as_ref()
        .is_some_and(|expected| *expected != host)
    {
        return StatusCode::MISDIRECTED_REQUEST.into_response();
    }
    if !matches!(*request.method(), Method::GET | Method::HEAD)
        && let Some(origin) = text(header::ORIGIN)
        && origin.split_once("://").map(|(_, origin)| origin) != Some(host.as_str())
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    // Nobody else gets to read about the household from what a browser or a proxy keeps.
    // The pages keep what they need offline themselves.
    let caching = if request.uri().path().starts_with("/api/") {
        "no-store"
    } else {
        "no-cache"
    };
    let is_outdated = text(API_HEADER).is_some_and(|version| version != API_VERSION);
    let mut response = if is_outdated {
        reopen("Aplikace je na serveru v jiné verzi. Načtěte stránku znovu.")
    } else {
        next.run(request).await
    };
    let headers = response.headers_mut();
    headers.insert(VERSION_HEADER, assets::version().clone());
    for (name, value) in [
        (
            header::CONTENT_SECURITY_POLICY,
            "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; \
             media-src 'self'; \
             connect-src 'self'; manifest-src 'self'; worker-src 'self'; form-action 'self'; \
             base-uri 'none'; \
             frame-ancestors 'none'",
        ),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::REFERRER_POLICY, "no-referrer"),
    ] {
        headers.insert(name, HeaderValue::from_static(value));
    }
    headers
        .entry(header::CACHE_CONTROL)
        .or_insert(HeaderValue::from_static(caching));
    response
}

/// A page kept in a phone from before an update, or from after one that was
/// taken back. It loads the right one and sends what it has again; one from before
/// version 0.4 only shows the message.
fn reopen(message: &str) -> Response {
    (
        StatusCode::UPGRADE_REQUIRED,
        Json(json!({ "message": message })),
    )
        .into_response()
}

async fn require_login(State(app): Shared, request: Request, next: Next) -> Response {
    match app.is_logged_in(request.headers()) {
        Ok(true) => next.run(request).await,
        Ok(false) => (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "message": "Nejdřív zadejte heslo." })),
        )
            .into_response(),
        Err(error) => error.into_response(),
    }
}

fn session_token(headers: &HeaderMap) -> Option<&str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|cookies| cookies.split(';'))
        .find_map(|cookie| cookie.trim().strip_prefix(COOKIE)?.strip_prefix('='))
}

fn now() -> i64 {
    Timestamp::now().as_second()
}

/// Evenly from 0.0 up to, but not including, 1.0.
fn random() -> f64 {
    // Without system randomness the choice is merely less surprising.
    let bits = getrandom::u64().unwrap_or(u64::MAX / 2);
    (bits >> 11) as f64 / (1_u64 << 53) as f64
}

// ── login ──────────────────────────────────────────────────────────────────

#[derive(Deserialize)]
struct Login {
    password: String,
}

async fn login(
    State(app): Shared,
    peer: Option<Extension<Peer>>,
    headers: HeaderMap,
    Json(form): Json<Login>,
) -> Result<Response, AppError> {
    let peer = peer.map(|Extension(Peer(address))| address);
    // With a public host the cookie needs HTTPS, so there is a proxy.
    let client = Client::new(peer, &headers, app.public_host.is_some());
    let token = app
        .auth
        .login(&*app.store()?, client, &form.password, now())?;
    let cookie = app.cookie(&token, SESSION_SECONDS)?;
    Ok(([(header::SET_COOKIE, cookie)], StatusCode::NO_CONTENT).into_response())
}

async fn logout(State(app): Shared, headers: HeaderMap) -> Result<Response, AppError> {
    if let Some(token) = session_token(&headers) {
        app.auth.logout(&*app.store()?, token)?;
    }
    // Photos would stay in the phone otherwise.
    let nothing_kept = HeaderValue::from_static("\"cache\"");
    let headers = [
        (header::SET_COOKIE, app.cookie("", 0)?),
        (HeaderName::from_static("clear-site-data"), nothing_kept),
    ];
    Ok((headers, StatusCode::NO_CONTENT).into_response())
}

// ── start and settings ─────────────────────────────────────────────────────

async fn start(State(app): Shared) -> Answer<Value> {
    let today = app.today();
    let store = app.store()?;
    let settings = store.settings()?;
    let counts = store.counts()?;
    Ok(Json(json!({
        "today": today,
        "monday": monday_of(today),
        "week": planner::week_ahead(&store.plan()?, today),
        "settings": settings,
        "portions": {
            "two": settings.portions(Who::Two),
            "family": settings.portions(Who::Family),
            "recipe": settings.usual_servings(),
        },
        "meal_count": counts.meals,
        "tip_count": counts.tips,
    })))
}

async fn set_settings(
    State(app): Shared,
    Json(settings): Json<Settings>,
) -> Result<StatusCode, AppError> {
    let today = app.today();
    app.store()?.atomically(|store| {
        note_eaten(store, today)?;
        store.set_settings(&settings)
    })?;
    Ok(StatusCode::NO_CONTENT)
}

// ── meals ──────────────────────────────────────────────────────────────────

#[derive(Deserialize)]
struct Listing {
    /// Without the recipes, which the pages do not need in a list. The import and pages
    /// from before version 0.7 do not ask for it and get everything.
    #[serde(default)]
    brief: bool,
}

async fn meals(State(app): Shared, Query(listing): Query<Listing>) -> Result<Response, AppError> {
    let store = app.store()?;
    Ok(if listing.brief {
        Json(store.meals_in_brief()?).into_response()
    } else {
        Json(store.meals()?).into_response()
    })
}

async fn tips(State(app): Shared, Query(listing): Query<Listing>) -> Result<Response, AppError> {
    let store = app.store()?;
    Ok(if listing.brief {
        Json(store.tips_in_brief()?).into_response()
    } else {
        Json(store.tips()?).into_response()
    })
}

#[derive(Deserialize)]
struct Wanted {
    words: String,
}

async fn find_meals(
    State(app): Shared,
    Query(wanted): Query<Wanted>,
) -> Answer<Vec<search::Found>> {
    Ok(Json(search::find(&*app.store()?, &wanted.words)?))
}

#[derive(Deserialize)]
struct Dinner {
    /// Not given for a recipe that is just looked at. When it is for dinner that
    /// day, it is counted for those who eat then all the same.
    who: Option<Who>,
    /// Its day, today when not given.
    date: Option<Date>,
}

#[derive(Serialize)]
struct ShownMeal {
    #[serde(flatten)]
    recipe: Recipe,
    has_meat: HasMeat,
    /// When that is not known, the foods to blame.
    unsure_foods: Vec<String>,
}

async fn show_meal(
    State(app): Shared,
    Path(id): Path<i64>,
    Query(dinner): Query<Dinner>,
) -> Answer<ShownMeal> {
    let today = app.today();
    let store = app.store()?;
    let settings = store.settings()?;
    let date = dinner.date.unwrap_or(today);
    let plan = store.plan()?;
    let planned = planner::find(&plan, date).filter(|day| day.meal_id == Some(id));
    let who = dinner.who.or(planned.map(|day| day.who));
    let portions = who.map(|who| {
        let evening = PlanDay {
            date,
            who,
            meal_id: Some(id),
            revision: 0,
            portions: planner::portions_kept(planned, who),
            twice: planned.map_or(Twice::No, |day| day.twice),
        };
        settings.portions_on(&evening)
    });
    // What a dinner of the past was cooked from does not matter, nor what one takes that
    // was cooked before.
    let is_cooked = |day: &&PlanDay| !matches!(day.twice, Twice::Again(_));
    let ahead = planned.filter(|day| day.date >= today).filter(is_cooked);
    let kitchen = Kitchen {
        stock: &Stock::of(&store)?,
        date: date.max(today),
        needs: &needs_of(&store, ahead.into_iter())?,
        is_as_planned: portions == ahead.map(|day| settings.portions_on(day)),
    };
    let meal = store.meal(id)?;
    let placements = store.placements()?;
    let has_meat = has_meat(&meal, &placements);
    let unsure_foods = unsure_foods(&meal, &placements);
    let mut recipe = recipe(meal, portions, store.names_alike(id)?, &kitchen);
    if planned.is_some_and(|day| day.date == today) {
        recipe.missing = today::missing(&store, today)?;
    }
    Ok(Json(ShownMeal {
        recipe,
        has_meat,
        unsure_foods,
    }))
}

#[derive(Deserialize)]
struct NewMeal {
    /// A random text, the same for every attempt of one form to add the meal.
    form_key: Option<String>,
    /// Sent by the import only.
    slug: Option<String>,
    /// Is it without meat? Not sent, or null, while its ingredients say it.
    #[serde(default)]
    meatless: Option<bool>,
    /// An idea for a new dish, not one of the family's own meals yet.
    #[serde(default)]
    tip: bool,
    #[serde(flatten)]
    traits: Traits,
    #[serde(flatten)]
    data: MealData,
}

#[derive(Deserialize)]
struct Text {
    text: String,
}

/// Only takes the text apart for the form, nothing is saved.
async fn read_recipe(text: Result<Json<Text>, JsonRejection>) -> Response {
    let read = match text {
        Ok(Json(Text { text })) => pasted::read(&text),
        // Too long for any request.
        Err(refused) if refused.status() == StatusCode::PAYLOAD_TOO_LARGE => None,
        Err(refused) => return refused.into_response(),
    };
    let too_long = || AppError::invalid("Text je příliš dlouhý. Vložte jen jeden recept.");
    read.map(Json).ok_or_else(too_long).into_response()
}

/// Answers `again` when an earlier attempt of the form already added the meal.
/// Nothing is changed then; the form goes on with a change of that meal, made
/// from the revision it was added with.
async fn add_meal(State(app): Shared, Json(new): Json<NewMeal>) -> Answer<Value> {
    if new
        .form_key
        .as_ref()
        .is_some_and(|key| key.len() > MAX_FORM_KEY_BYTES)
    {
        return Err(AppError::invalid("Klíč formuláře je příliš dlouhý."));
    }
    // Held to the end, so that two attempts cannot meet in the middle.
    let store = app.store()?;
    let answer = |added: Added, again: bool| {
        Ok(Json(json!({
            "id": added.id, "revision": added.revision, "again": again
        })))
    };
    if let Some(key) = &new.form_key
        && let Some(added) = app.added()?.find(key)
        && store.offers_meal(added.id)?
    {
        return answer(added, true);
    }
    let added = store.atomically(|store| {
        let id = store.add_meal(&new.data)?;
        if let Some(slug) = &new.slug {
            store.set_slug(id, slug)?;
        }
        store.set_traits(id, &new.traits, Editor::Import)?;
        store.set_meatless(id, new.meatless)?;
        if new.tip {
            store.make_tip(id)?;
        }
        Ok(Added {
            id,
            revision: store.meal(id)?.revision,
        })
    })?;
    if let Some(key) = new.form_key {
        app.added()?.remember(key, added);
    }
    answer(added, false)
}

#[derive(Deserialize)]
struct Names {
    /// One meal per line.
    names: String,
    kids_eat: bool,
}

/// Adds many meals by name only; the ones already on the list are skipped. A
/// tip with such a name becomes one of them.
async fn add_names(State(app): Shared, Json(form): Json<Names>) -> Answer<Value> {
    let (added, skipped) = app.store()?.atomically(|store| {
        let (mut added, mut skipped) = (0, 0);
        for name in form
            .names
            .lines()
            .filter(|name| !text::fold(name).is_empty())
        {
            if let Some(tip) = store.tip_named(name)? {
                store.adopt(tip)?;
                added += 1;
                continue;
            }
            if store.has_meal_named(name)? {
                skipped += 1;
                continue;
            }
            store.add_meal(&MealData {
                name: name.to_owned(),
                servings: store.settings()?.usual_servings(),
                minutes: None,
                kids_eat: form.kids_eat,
                ingredients: String::new(),
                steps: String::new(),
            })?;
            added += 1;
        }
        Ok((added, skipped))
    })?;
    Ok(Json(json!({ "added": added, "skipped": skipped })))
}

#[derive(Deserialize)]
struct MealChange {
    /// The revision of the meal the change was made from.
    revision: i64,
    /// Sent by the import only; for a meal that has none yet.
    slug: Option<String>,
    /// Sent by the import, which is no change made by a person.
    #[serde(default)]
    imported: bool,
    /// The same as in `NewMeal`. A page from before version 0.9 does not send it, and then it
    /// stays as it is.
    #[serde(default, deserialize_with = "also_null")]
    meatless: Option<Option<bool>>,
    #[serde(flatten)]
    traits: Traits,
    #[serde(flatten)]
    data: MealData,
}

async fn change_meal(
    State(app): Shared,
    Path(id): Path<i64>,
    Json(change): Json<MealChange>,
) -> Answer<Value> {
    let today = app.today();
    app.store()?.atomically(|store| {
        note_eaten(store, today)?;
        let editor = if change.imported {
            Editor::Import
        } else {
            Editor::Person
        };
        store.change_meal(id, change.revision, &change.data, editor)?;
        store.set_traits(id, &change.traits, editor)?;
        if let Some(is_meatless) = change.meatless {
            store.set_meatless(id, is_meatless)?;
        }
        if let Some(slug) = &change.slug {
            store.set_slug(id, slug)?;
        }
        // What the page needs to go on editing.
        let revision = store.meal(id)?.revision;
        Ok(Json(json!({ "id": id, "revision": revision })))
    })
}

#[derive(Deserialize)]
struct KidsEat {
    kids_eat: bool,
    /// The revision of the meal the change was made from.
    revision: i64,
}

/// Said over an offer, without opening the whole recipe.
async fn set_kids_eat(
    State(app): Shared,
    Path(id): Path<i64>,
    Json(change): Json<KidsEat>,
) -> Answer<Value> {
    let revision = app
        .store()?
        .atomically(|store| store.set_kids_eat(id, change.revision, change.kids_eat))?;
    Ok(Json(json!({ "id": id, "revision": revision })))
}

/// Puts a tip among the family's own meals. Nothing is overwritten by it, and
/// with one that already is there nothing happens, so no revision is needed.
async fn adopt(State(app): Shared, Path(id): Path<i64>) -> Result<StatusCode, AppError> {
    app.store()?.atomically(|store| {
        if !store.offers_meal(id)? {
            return Err(AppError::NotFound);
        }
        store.adopt(id)
    })?;
    Ok(StatusCode::NO_CONTENT)
}

async fn remove_meal(State(app): Shared, Path(id): Path<i64>) -> Result<StatusCode, AppError> {
    app.change_plan(|store, today| store.remove_meal(id, today))?;
    Ok(StatusCode::NO_CONTENT)
}

// ── plan ───────────────────────────────────────────────────────────────────

async fn suggest(State(app): Shared, Json(request): Json<SuggestRequest>) -> Answer<Value> {
    let today = app.today();
    let suggestion = planner::suggest(&*app.store()?, &request, today, random)?;
    Ok(Json(json!({ "suggestion": suggestion })))
}

async fn week(State(app): Shared, Path(monday): Path<Date>) -> Answer<Vec<DayView>> {
    Ok(Json(planner::week(&*app.store()?, monday_of(monday))?))
}

async fn fill_week(
    State(app): Shared,
    Path(monday): Path<Date>,
    Json(request): Json<FillRequest>,
) -> Answer<FilledWeek> {
    let monday = monday_of(monday);
    let (days, done) = app.change_plan(|store, today| {
        planner::fill(store, monday, &request, today, random)?;
        planner::week(store, monday)
    })?;
    Ok(Json(FilledWeek { days, done }))
}

#[derive(Serialize)]
struct FilledWeek {
    days: Vec<DayView>,
    #[serde(flatten)]
    done: Done,
}

/// A change of a day that may come of a tap on one of the three offered for tonight.
#[derive(Deserialize)]
struct Tapped<T> {
    #[serde(default)]
    of_three: bool,
    #[serde(flatten)]
    change: T,
}

async fn set_day(
    State(app): Shared,
    Path(date): Path<Date>,
    Json(tapped): Json<Tapped<DayChange>>,
) -> Answer<ChangedDay> {
    let Tapped { of_three, change } = tapped;
    let (day, done) = app.change_plan(|store, today| {
        if let Some(meal) = change.meal_id.filter(|_| of_three) {
            refuse_gone(store, meal, change.revision, today)?;
        }
        planner::change_day(store, date, &change, today)
    })?;
    Ok(Json(ChangedDay { day, done }))
}

#[derive(Serialize)]
struct ChangedDay {
    #[serde(flatten)]
    day: DayView,
    #[serde(flatten)]
    done: Done,
}

/// Moves a dinner. Both days are loaded again by whoever asked.
async fn change_place(State(app): Shared, Json(wish): Json<Move>) -> Answer<Done> {
    let ((), done) = app.change_plan(|store, today| move_dinner(store, &wish, today))?;
    Ok(Json(done))
}

/// Plans a meal from its recipe.
async fn place(State(app): Shared, Json(tapped): Json<Tapped<Place>>) -> Answer<Done> {
    let Tapped { of_three, change } = tapped;
    let ((), done) = app.change_plan(|store, today| {
        if of_three {
            refuse_gone(store, change.meal_id, change.on.revision, today)?;
        }
        place_meal(store, &change, today)
    })?;
    Ok(Json(done))
}

/// Cooks a dinner for the next evening, too.
async fn set_twice(State(app): Shared, Json(wish): Json<twice::Wish>) -> Answer<Done> {
    let ((), done) = app.change_plan(|store, today| cook_twice(store, &wish, today))?;
    Ok(Json(done))
}

/// Cooks it for that evening only.
async fn set_once(State(app): Shared, Json(wish): Json<twice::Once>) -> Answer<Done> {
    let ((), done) = app.change_plan(|store, today| cook_once(store, &wish, today))?;
    Ok(Json(done))
}

#[derive(Deserialize)]
struct Undo {
    /// As `Done` said.
    days: Vec<DayBefore>,
}

async fn undo(State(app): Shared, Json(undo): Json<Undo>) -> Answer<Done> {
    let ((), done) = app.change_plan(|store, today| put_back(store, &undo.days, today))?;
    Ok(Json(done))
}

// ── food at home ───────────────────────────────────────────────────────────

async fn pantry(State(app): Shared) -> Answer<Vec<StockedFood>> {
    let today = app.today();
    Ok(Json(stock::foods(&*app.store()?, today)?))
}

#[derive(Deserialize)]
struct Food {
    /// One or more foods, separated by commas or lines.
    names: String,
    /// They have it all the time. Otherwise it is there now.
    #[serde(default)]
    always: bool,
}

async fn add_to_pantry(State(app): Shared, Json(food): Json<Food>) -> Answer<Vec<StockedFood>> {
    let today = app.today();
    let items = app.store()?.atomically(|store| {
        stock::forget_gone(store, today)?;
        note_eaten(store, today)?;
        let names = food.names.split([',', '\n']);
        let names = names.filter(|name| !name.trim().is_empty());
        match food.always {
            true => stock::keep_always(store, names, today)?,
            false => stock::say(store, names, today)?,
        }
        forget_stocked(store)?;
        stock::foods(store, today)
    })?;
    Ok(Json(items))
}

#[derive(Deserialize)]
struct FoodChange {
    /// The revision of the food the change was made from.
    revision: i64,
    use_up: Option<bool>,
    /// It was most likely gone, but it is not.
    #[serde(default)]
    still_there: bool,
}

async fn change_food(
    State(app): Shared,
    Path(id): Path<i64>,
    Json(change): Json<FoodChange>,
) -> Answer<Vec<StockedFood>> {
    let today = app.today();
    let items = app.store()?.atomically(|store| {
        let FoodChange {
            revision,
            use_up,
            still_there,
        } = change;
        note_eaten(store, today)?;
        stock::change(store, id, revision, use_up, still_there, today)?;
        stock::foods(store, today)
    })?;
    Ok(Json(items))
}

#[derive(Deserialize)]
struct Shown {
    /// The revision the page showed.
    revision: i64,
}

async fn remove_from_pantry(
    State(app): Shared,
    Path(id): Path<i64>,
    Query(shown): Query<Shown>,
) -> Result<StatusCode, AppError> {
    let today = app.today();
    app.store()?.atomically(|store| {
        note_eaten(store, today)?;
        store.remove_from_pantry(id, shown.revision)
    })?;
    Ok(StatusCode::NO_CONTENT)
}

/// What is always at home, and staples that could be.
async fn staples(State(app): Shared) -> Answer<Value> {
    let today = app.today();
    let store = app.store()?;
    let missing = stock::missing_staples(&store)?.into_iter();
    let missing: Vec<String> = missing.map(|staple| staple.name).collect();
    Ok(Json(json!({
        "always": stock::always_there(&store, today)?,
        "missing": missing,
    })))
}

#[derive(Deserialize)]
struct Staples {
    /// None when there is nothing they always have.
    names: Vec<String>,
    /// What they do not have always any more.
    #[serde(default)]
    removed: Vec<Removed>,
    /// Names of all that was asked about. None when that was every one missing: in the
    /// list of what they always have, and on pages from before version 0.7.
    asked: Option<Vec<String>>,
}

#[derive(Deserialize)]
struct Removed {
    id: i64,
    /// The revision the page showed.
    revision: i64,
}

/// Writes down what is always at home, and that it was asked about.
async fn set_staples(
    State(app): Shared,
    Json(staples): Json<Staples>,
) -> Result<StatusCode, AppError> {
    let today = app.today();
    app.store()?.atomically(|store| {
        note_eaten(store, today)?;
        for food in &staples.removed {
            store.remove_from_pantry(food.id, food.revision)?;
        }
        let asked = staples.asked.as_deref();
        stock::note_asked(store, asked)?;
        stock::keep_always(store, staples.names.iter().map(String::as_str), today)?;
        forget_stocked(store)
    })?;
    Ok(StatusCode::NO_CONTENT)
}
