//! Routes, request checks and the JSON API.

mod added;
mod photos;
mod planning;

use std::collections::HashSet;
use std::sync::{Arc, Mutex, MutexGuard};

use axum::extract::{DefaultBodyLimit, Path, Query, Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::middleware::{Next, from_fn_with_state};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::Semaphore;

use self::added::{Added, AddedMeals};
use crate::auth::{Auth, SESSION_SECONDS};
use crate::config::Config;
use crate::dates::monday_of;
use crate::error::AppError;
use crate::planner::{self, DayChange, DayView, FillRequest, SuggestRequest};
use crate::recipe::{Recipe, recipe};
use crate::shopping;
use crate::stock::{self, Stock, StockedFood};
use crate::store::{Amounts, Editor, MealData, Settings, Store, Traits, Who};
use crate::{assets, text};

const COOKIE: &str = "menu_session";
const MAX_BODY_BYTES: usize = 256 * 1024;
/// The only body read from somebody who is not logged in.
const MAX_LOGIN_BYTES: usize = 4 * 1024;
const MAX_FORM_KEY_BYTES: usize = 64;

struct App {
    /// Queries take well under a millisecond, so handlers run them directly
    /// on the only thread instead of paying for a pool of blocking threads.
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
        .route("/pantry", get(pantry).post(add_to_pantry))
        .route("/pantry/{id}", put(change_food).delete(remove_from_pantry))
        .route("/staples", get(staples).post(set_staples))
        .route("/shopping", get(nearest_shopping))
        .route("/shopping/{monday}", get(shopping_list).put(set_bought))
        .route("/shopping/{monday}/stock", post(stock_bought))
        .route_layer(from_fn_with_state(app.clone(), require_login));
    Router::new()
        .nest("/api", private.route("/login", login))
        .fallback(get(assets::serve))
        .layer(from_fn_with_state(app.clone(), check_request))
        // Outside the host check: the container asks for it by address.
        .route("/healthz", get(|| async { "ok" }))
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .with_state(app)
}

/// Refuses foreign hosts and cross-site writes; adds the security headers.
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
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    for (name, value) in [
        (
            header::CONTENT_SECURITY_POLICY,
            "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; \
             connect-src 'self'; manifest-src 'self'; form-action 'self'; base-uri 'none'; \
             frame-ancestors 'none'",
        ),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::REFERRER_POLICY, "no-referrer"),
    ] {
        headers.insert(name, HeaderValue::from_static(value));
    }
    headers
        .entry(header::CACHE_CONTROL)
        .or_insert(HeaderValue::from_static("no-cache"));
    response
}

async fn require_login(State(app): Shared, request: Request, next: Next) -> Response {
    match app.is_logged_in(request.headers()) {
        Ok(true) => next.run(request).await,
        Ok(false) => (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "message": "Nejdřív zadej heslo." })),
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

async fn login(State(app): Shared, Json(form): Json<Login>) -> Result<Response, AppError> {
    let token = app.auth.login(&*app.store()?, &form.password, now())?;
    let cookie = app.cookie(&token, SESSION_SECONDS)?;
    Ok(([(header::SET_COOKIE, cookie)], StatusCode::NO_CONTENT).into_response())
}

async fn logout(State(app): Shared, headers: HeaderMap) -> Result<Response, AppError> {
    if let Some(token) = session_token(&headers) {
        app.auth.logout(&*app.store()?, token)?;
    }
    Ok((
        [(header::SET_COOKIE, app.cookie("", 0)?)],
        StatusCode::NO_CONTENT,
    )
        .into_response())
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
    app.store()?.set_settings(&settings)?;
    Ok(StatusCode::NO_CONTENT)
}

// ── meals ──────────────────────────────────────────────────────────────────

async fn meals(State(app): Shared) -> Answer<Value> {
    Ok(Json(json!(app.store()?.meals()?)))
}

async fn tips(State(app): Shared) -> Answer<Value> {
    Ok(Json(json!(app.store()?.tips()?)))
}

#[derive(Deserialize)]
struct Dinner {
    who: Option<Who>,
    /// Its day, today when not given.
    date: Option<Date>,
}

async fn show_meal(
    State(app): Shared,
    Path(id): Path<i64>,
    Query(dinner): Query<Dinner>,
) -> Answer<Recipe> {
    let today = app.today();
    let store = app.store()?;
    let settings = store.settings()?;
    let portions = dinner.who.map(|who| settings.portions(who));
    Ok(Json(recipe(
        store.meal(id)?,
        portions,
        store.names_alike(id)?,
        &Stock::of(&store)?,
        dinner.date.map_or(today, |date| date.max(today)),
    )))
}

#[derive(Deserialize)]
struct NewMeal {
    /// A random text, the same for every attempt of one form to add the meal.
    form_key: Option<String>,
    /// Sent by the import only.
    slug: Option<String>,
    /// An idea for a new dish, not one of the family's own meals yet.
    #[serde(default)]
    tip: bool,
    #[serde(flatten)]
    traits: Traits,
    #[serde(flatten)]
    data: MealData,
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
    app.store()?.atomically(|store| {
        let editor = if change.imported {
            Editor::Import
        } else {
            Editor::Person
        };
        store.change_meal(id, change.revision, &change.data, editor)?;
        store.set_traits(id, &change.traits, editor)?;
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
    let today = app.today();
    app.store()?
        .atomically(|store| store.remove_meal(id, today))?;
    Ok(StatusCode::NO_CONTENT)
}

// ── plan ───────────────────────────────────────────────────────────────────

async fn suggest(State(app): Shared, Json(request): Json<SuggestRequest>) -> Answer<Value> {
    let today = app.today();
    let suggestion = planner::suggest(&*app.store()?, request, today, random)?;
    Ok(Json(json!({ "suggestion": suggestion })))
}

async fn week(State(app): Shared, Path(monday): Path<Date>) -> Answer<Vec<DayView>> {
    Ok(Json(planner::week(&*app.store()?, monday_of(monday))?))
}

async fn fill_week(
    State(app): Shared,
    Path(monday): Path<Date>,
    Json(request): Json<FillRequest>,
) -> Answer<Vec<DayView>> {
    let today = app.today();
    let monday = monday_of(monday);
    let days = app.store()?.atomically(|store| {
        planner::fill(store, monday, &request, today, random)?;
        planner::week(store, monday)
    })?;
    Ok(Json(days))
}

async fn set_day(
    State(app): Shared,
    Path(date): Path<Date>,
    Json(change): Json<DayChange>,
) -> Answer<DayView> {
    let today = app.today();
    let day = app
        .store()?
        .atomically(|store| planner::change_day(store, date, &change, today))?;
    Ok(Json(day))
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
}

async fn add_to_pantry(State(app): Shared, Json(food): Json<Food>) -> Answer<Vec<StockedFood>> {
    let today = app.today();
    let items = app.store()?.atomically(|store| {
        stock::forget_gone(store, today)?;
        let names = food.names.split([',', '\n']);
        stock::add(store, names.filter(|name| !name.trim().is_empty()), today)?;
        shopping::forget_stocked(store)?;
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
        store.change_pantry(id, change.revision, change.use_up, change.still_there)?;
        if change.still_there {
            shopping::forget_stocked(store)?;
        }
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
    app.store()?
        .atomically(|store| store.remove_from_pantry(id, shown.revision))?;
    Ok(StatusCode::NO_CONTENT)
}

async fn staples(State(app): Shared) -> Answer<Vec<String>> {
    Ok(Json(stock::missing_staples(&*app.store()?)?))
}

#[derive(Deserialize)]
struct Staples {
    /// None when there is nothing they always have.
    names: Vec<String>,
}

/// Writes down what is always at home, and that it was asked about.
async fn set_staples(
    State(app): Shared,
    Json(staples): Json<Staples>,
) -> Result<StatusCode, AppError> {
    let today = app.today();
    app.store()?.atomically(|store| {
        stock::add(store, staples.names.iter().map(String::as_str), today)?;
        shopping::forget_stocked(store)?;
        store.set_staples_known()
    })?;
    Ok(StatusCode::NO_CONTENT)
}

// ── shopping ───────────────────────────────────────────────────────────────

/// Which week to open when nobody chose one.
async fn nearest_shopping(State(app): Shared) -> Answer<Value> {
    let today = app.today();
    let monday = shopping::nearest_week(&*app.store()?, today)?;
    Ok(Json(json!({ "monday": monday })))
}

async fn shopping_list(State(app): Shared, Path(monday): Path<Date>) -> Answer<shopping::List> {
    let today = app.today();
    Ok(Json(shopping::list(
        &*app.store()?,
        monday_of(monday),
        today,
    )?))
}

#[derive(Deserialize)]
struct Bought {
    key: String,
    bought: bool,
    /// With a tick: the need of the item as the page showed it.
    #[serde(default)]
    need: Amounts,
}

async fn set_bought(
    State(app): Shared,
    Path(monday): Path<Date>,
    Json(item): Json<Bought>,
) -> Result<StatusCode, AppError> {
    let today = app.today();
    let monday = monday_of(monday);
    app.store()?.atomically(|store| {
        if item.bought {
            shopping::tick(store, monday, today, &item.key, &item.need)
        } else {
            shopping::untick(store, monday, today, &item.key)
        }
    })?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct Ticked {
    /// The ticked items as the page showed them.
    keys: HashSet<String>,
}

async fn stock_bought(
    State(app): Shared,
    Path(monday): Path<Date>,
    Json(ticked): Json<Ticked>,
) -> Answer<shopping::List> {
    let today = app.today();
    let monday = monday_of(monday);
    let list = app.store()?.atomically(|store| {
        shopping::stock_bought(store, monday, today, &ticked.keys)?;
        shopping::list(store, monday, today)
    })?;
    Ok(Json(list))
}
