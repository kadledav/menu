//! Receiving and sending photos without holding many of them in memory.

use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use axum::body::{Body, Bytes, to_bytes};
use axum::extract::{Path, Query, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::{Extension, Json};
use hyper::body::{Body as HttpBody, Frame, SizeHint};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Answer, App, Shared};
use crate::error::AppError;
use crate::photo::{MAX_UPLOAD, Photo, Size};
use crate::server::Pace;

/// Uploads are the largest bodies the app reads; more of them wait.
pub const UPLOADS_AT_ONCE: usize = 2;
/// How much of a photo is read from the database at once.
const PART_BYTES: usize = 16 * 1024;

/// The photo the page showed when it was changed: its version, or `none`.
#[derive(Deserialize)]
pub struct Shown {
    shown: String,
}

impl Shown {
    fn version(&self) -> Option<&str> {
        Some(self.shown.as_str()).filter(|shown| *shown != "none")
    }
}

#[derive(Deserialize)]
pub struct Upload {
    /// Length of the thumbnail, which comes first in the body.
    thumb: usize,
}

pub async fn upload(
    State(app): Shared,
    Path(meal_id): Path<i64>,
    Query(query): Query<Upload>,
    Query(shown): Query<Shown>,
    pace: Option<Extension<Pace>>,
    request: Request,
) -> Answer<Value> {
    let too_large = || AppError::invalid("Fotka je příliš velká nebo nedorazila celá.");
    if declared_length(request.headers()).is_some_and(|length| length > MAX_UPLOAD) {
        return Err(too_large());
    }
    let _permit = app
        .uploads
        .acquire()
        .await
        .map_err(|error| AppError::Internal(error.to_string()))?;
    // Only from now on: the wait was not the fault of this phone.
    if let Some(Extension(pace)) = pace {
        pace.receiving();
    }
    let body = to_bytes(request.into_body(), MAX_UPLOAD)
        .await
        .map_err(|_| too_large())?;
    let photo = Photo::from_upload(&body, query.thumb)?;
    let version = app
        .store()?
        .atomically(|store| store.set_photo(meal_id, shown.version(), &photo))?;
    Ok(Json(json!({ "photo": version })))
}

fn declared_length(headers: &HeaderMap) -> Option<usize> {
    headers
        .get(header::CONTENT_LENGTH)?
        .to_str()
        .ok()?
        .parse()
        .ok()
}

pub async fn remove(
    State(app): Shared,
    Path(meal_id): Path<i64>,
    Query(shown): Query<Shown>,
) -> Result<StatusCode, AppError> {
    app.store()?
        .atomically(|store| store.remove_photo(meal_id, shown.version()))?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn large(
    State(app): Shared,
    Path((meal_id, version)): Path<(i64, String)>,
) -> Result<Response, AppError> {
    send(app, meal_id, &version, Size::Large)
}

pub async fn small(
    State(app): Shared,
    Path((meal_id, version)): Path<(i64, String)>,
) -> Result<Response, AppError> {
    send(app, meal_id, &version, Size::Small)
}

fn send(app: Arc<App>, meal_id: i64, asked: &str, size: Size) -> Result<Response, AppError> {
    let stored = app.store()?.photo(meal_id, size)?;
    // An old page may ask for a photo that was replaced. It gets the new one,
    // but must not remember it under the old address.
    let caching = if stored.version == asked {
        "private, max-age=31536000, immutable"
    } else {
        "no-store"
    };
    let headers = [
        (header::CONTENT_TYPE, HeaderValue::from_static("image/jpeg")),
        (header::CACHE_CONTROL, HeaderValue::from_static(caching)),
    ];
    let body = Body::new(Sending {
        app,
        meal_id,
        size,
        version: stored.version,
        sent: 0,
        bytes: stored.bytes,
    });
    Ok((headers, body).into_response())
}

/// A photo on its way, read part by part as the phone takes it. However many
/// phones are slow, each costs only a part.
struct Sending {
    app: Arc<App>,
    meal_id: i64,
    size: Size,
    version: String,
    sent: usize,
    bytes: usize,
}

impl Sending {
    fn next_part(&mut self) -> Result<Bytes, AppError> {
        let part = self.app.store()?.photo_part(
            self.meal_id,
            self.size,
            &self.version,
            self.sent,
            PART_BYTES,
        )?;
        self.sent += part.len();
        Ok(part.into())
    }
}

impl HttpBody for Sending {
    type Data = Bytes;
    type Error = AppError;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        _: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, AppError>>> {
        let part = (self.sent < self.bytes).then(|| self.next_part().map(Frame::data));
        Poll::Ready(part)
    }

    fn is_end_stream(&self) -> bool {
        self.sent >= self.bytes
    }

    fn size_hint(&self) -> SizeHint {
        SizeHint::with_exact((self.bytes - self.sent) as u64)
    }
}
