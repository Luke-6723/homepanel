use axum::{
    http::{Method, Uri, header},
    response::{IntoResponse, Response},
};
use rust_embed::{EmbeddedFile, RustEmbed};

use crate::error::ApiError;

const INDEX: &str = "index.html";
/// Vite puts a hash of the contents in the name of every file in this folder.
const HASHED_FOLDER: &str = "assets/";

#[derive(RustEmbed)]
#[folder = "../../web/dist"]
struct Frontend;

/// Any path without a file extension is a page, which the frontend routes itself.
pub async fn serve(method: Method, uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    let is_read = matches!(method, Method::GET | Method::HEAD);
    if !is_read || path == "api" || path.starts_with("api/") {
        return ApiError::not_found().into_response();
    }

    if let Some(file) = Frontend::get(path) {
        return respond(path, file);
    }
    if path.contains('.') {
        return ApiError::not_found().into_response();
    }
    let Some(index) = Frontend::get(INDEX) else {
        tracing::error!("this build does not contain the frontend");
        return ApiError::internal().into_response();
    };

    respond(INDEX, index)
}

fn respond(path: &str, file: EmbeddedFile) -> Response {
    let content_type = mime_guess::from_path(path).first_or_octet_stream();
    let mut cache_control = "no-cache";
    if path.starts_with(HASHED_FOLDER) {
        cache_control = "public, max-age=31536000, immutable";
    }

    (
        [
            (header::CONTENT_TYPE, content_type.as_ref()),
            (header::CACHE_CONTROL, cache_control),
        ],
        file.data,
    )
        .into_response()
}
