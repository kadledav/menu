//! The frontend, embedded in the binary.
//!
//! A service worker keeps the whole of it in the phone, so that the shopping
//! list opens without a connection. All its files have to be of one version;
//! the version is a digest of them.

use std::sync::LazyLock;

use axum::http::{HeaderValue, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use include_dir::{Dir, include_dir};
use sha2::{Digest, Sha256};

static WEB: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/web");
const WORKER: &str = "sw.js";
const INDEX: &str = "index.html";
/// Stands for the version in the page.
const VERSION_MARK: &str = "{{version}}";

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

/// All files of the frontend in order, without those a computer leaves lying
/// around.
fn paths() -> Vec<&'static str> {
    fn add(dir: &'static Dir<'static>, paths: &mut Vec<&'static str>) {
        let files = dir.files().filter_map(|file| file.path().to_str());
        paths.extend(files.filter(|path| is_served(path)));
        dir.dirs().for_each(|dir| add(dir, paths));
    }
    let mut paths = Vec::new();
    add(&WEB, &mut paths);
    paths.sort_unstable();
    paths
}

fn is_served(path: &str) -> bool {
    !path.split('/').any(|part| part.starts_with('.'))
}

pub fn version() -> &'static HeaderValue {
    &BUILT.version
}

pub async fn serve(uri: Uri) -> Response {
    let path = match uri.path().trim_start_matches('/') {
        "" => INDEX,
        path => path,
    };
    let Some(file) = WEB.get_file(path).filter(|_| is_served(path)) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let content_type = match path.rsplit_once('.').map(|(_, extension)| extension) {
        Some("html") => "text/html; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("webmanifest") => "application/manifest+json",
        _ => "application/octet-stream",
    };
    let contents = match path {
        INDEX => BUILT.index.as_bytes(),
        WORKER => BUILT.worker.as_bytes(),
        _ => file.contents(),
    };
    ([(header::CONTENT_TYPE, content_type)], contents).into_response()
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
    fn the_page_knows_the_version_of_the_api() {
        let api = WEB
            .get_file("js/api.js")
            .and_then(|file| file.contents_utf8());
        let line = format!("const API_VERSION = '{}';", crate::http::API_VERSION);
        assert!(api.is_some_and(|text| text.contains(&line)), "{line}");
    }
}
