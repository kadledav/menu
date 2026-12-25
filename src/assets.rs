//! The frontend, embedded in the binary.
//!
//! A service worker keeps the whole of it but the video in the phone, so that
//! the shopping list opens without a connection. All the files it keeps have to
//! be of one version; the version is a digest of them.

mod range;

use std::convert::Infallible;
use std::pin::Pin;
use std::sync::LazyLock;
use std::task::{Context, Poll};

use axum::body::{Body, Bytes};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use hyper::body::{Body as HttpBody, Frame, SizeHint};
use include_dir::{Dir, include_dir};
use sha2::{Digest, Sha256};

use range::Asked;

static WEB: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/web");
const WORKER: &str = "sw.js";
const INDEX: &str = "index.html";
/// Stands for the version in the page.
const VERSION_MARK: &str = "{{version}}";
/// How much of a file is sent at once. A slow phone has the time of a whole request
/// for each part.
const PART_BYTES: usize = 16 * 1024;

struct Built {
    version: HeaderValue,
    index: String,
    worker: String,
}

static BUILT: LazyLock<Built> = LazyLock::new(|| {
    let paths = paths();
    let mut hash = Sha256::new();
    for path in &paths {
        let contents = WEB.get_file(path).map(include_dir::File::contents);
        hash.update(path);
        hash.update([0]);
        hash.update(Sha256::digest(contents.unwrap_or_default()));
    }
    let mut version = hex::encode(hash.finalize());
    version.truncate(16);
    let text = |path| WEB.get_file(path).and_then(|file| file.contents_utf8());
    let shell = paths.iter().filter(|path| ![WORKER, INDEX].contains(path));
    let addresses: Vec<String> = std::iter::once("/".to_owned())
        .chain(shell.map(|path| format!("/{path}")))
        .collect();
    Built {
        index: text(INDEX)
            .unwrap_or_default()
            .replace(VERSION_MARK, &version),
        // A worker differs with every version, by which browsers find out.
        worker: format!(
            "const VERSION = {};\nconst FILES = {};\n{}",
            serde_json::json!(version),
            serde_json::json!(addresses),
            text(WORKER).unwrap_or_default()
        ),
        version: HeaderValue::from_str(&version)
            .unwrap_or_else(|_| HeaderValue::from_static("unknown")),
    }
});

/// The files that a phone keeps, in order.
fn paths() -> Vec<&'static str> {
    fn add(dir: &'static Dir<'static>, paths: &mut Vec<&'static str>) {
        let files = dir.files().filter_map(|file| file.path().to_str());
        paths.extend(files.filter(|path| is_served(path) && is_kept(path)));
        dir.dirs().for_each(|dir| add(dir, paths));
    }
    let mut paths = Vec::new();
    add(&WEB, &mut paths);
    paths.sort_unstable();
    paths
}

/// Not what a computer leaves lying around.
fn is_served(path: &str) -> bool {
    !path.split('/').any(|part| part.starts_with('.'))
}

/// A video is too large for that, and the app works without it.
fn is_kept(path: &str) -> bool {
    extension(path) != Some("mp4")
}

fn extension(path: &str) -> Option<&str> {
    path.rsplit_once('.').map(|(_, extension)| extension)
}

pub fn version() -> &'static HeaderValue {
    &BUILT.version
}

pub async fn serve(method: Method, uri: Uri, headers: HeaderMap) -> Response {
    let path = match uri.path().trim_start_matches('/') {
        "" => INDEX,
        path => path,
    };
    let Some(file) = WEB.get_file(path).filter(|_| is_served(path)) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let content_type = match extension(path) {
        Some("html") => "text/html; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg") => "image/jpeg",
        Some("mp4") => "video/mp4",
        Some("webmanifest") => "application/manifest+json",
        _ => "application/octet-stream",
    };
    let contents = match path {
        INDEX => BUILT.index.as_bytes(),
        WORKER => BUILT.worker.as_bytes(),
        _ => file.contents(),
    };
    // Files have no version of their own to compare, so `If-Range` never matches.
    let range = headers
        .get(header::RANGE)
        .filter(|_| method == Method::GET && !headers.contains_key(header::IF_RANGE))
        .and_then(|range| range.to_str().ok());
    let kind = [
        (header::CONTENT_TYPE, content_type),
        (header::ACCEPT_RANGES, "bytes"),
    ];
    let length = contents.len();
    match range.map_or(Asked::Whole, |range| range::asked(range, length)) {
        Asked::Whole => (kind, Body::new(Sending(contents))).into_response(),
        Asked::Part(part) => (
            StatusCode::PARTIAL_CONTENT,
            kind,
            [(
                header::CONTENT_RANGE,
                format!("bytes {}-{}/{length}", part.start, part.end - 1),
            )],
            Body::new(Sending(&contents[part])),
        )
            .into_response(),
        Asked::Nothing => (
            StatusCode::RANGE_NOT_SATISFIABLE,
            [(header::CONTENT_RANGE, format!("bytes */{length}"))],
        )
            .into_response(),
    }
}

/// What is left to be sent. It stays where it is in the binary, however many phones
/// take it at once.
struct Sending(&'static [u8]);

impl HttpBody for Sending {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        _: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Infallible>>> {
        let (part, rest) = self.0.split_at(self.0.len().min(PART_BYTES));
        self.0 = rest;
        Poll::Ready((!part.is_empty()).then(|| Ok(Frame::data(Bytes::from_static(part)))))
    }

    fn is_end_stream(&self) -> bool {
        self.0.is_empty()
    }

    fn size_hint(&self) -> SizeHint {
        SizeHint::with_exact(self.0.len() as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_worker_keeps_every_file_of_one_version() {
        let version = version().to_str().expect("a version");
        assert_eq!(version.len(), 16);
        assert!(BUILT.index.contains(&format!("content=\"{version}\"")));
        assert!(!BUILT.index.contains(VERSION_MARK));
        let head: Vec<&str> = BUILT.worker.lines().take(2).collect();
        assert_eq!(head[0], format!("const VERSION = \"{version}\";"));
        for path in ["\"/\"", "\"/js/main.js\"", "\"/css/app.css\""] {
            assert!(head[1].contains(path), "{path}");
        }
        assert!(!head[1].contains(WORKER) && !head[1].contains("/."));
    }

    #[test]
    fn the_worker_keeps_the_picture_of_the_video_and_not_the_video() {
        for path in ["video/help.mp4", "video/help.jpg"] {
            assert!(WEB.contains(path), "{path}");
        }
        assert!(BUILT.worker.contains("\"/video/help.jpg\""));
        assert!(!BUILT.worker.contains(".mp4"));
    }

    #[test]
    fn the_page_knows_the_version_of_the_api() {
        let api = WEB
            .get_file("js/api.js")
            .and_then(|file| file.contents_utf8());
        let line = format!("const API_VERSION = '{}';", crate::http::API_VERSION);
        assert!(api.is_some_and(|text| text.contains(&line)), "{line}");
    }
}
