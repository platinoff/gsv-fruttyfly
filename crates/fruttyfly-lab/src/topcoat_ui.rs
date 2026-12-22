//! Topcoat UI shell (feature `topcoat-ui`, default on).
//!
//! Serves the lab page `/` through Topcoat while the existing axum app stays
//! mounted inside via `TowerRoute`, so the API, `app.js` and the websocket are
//! unchanged.

use std::future::Future;

use topcoat::{
    context::Cx,
    router::{page, tower::TowerRoute, Router as TopcoatRouter},
    view::{view, NodeViewParts, PartsWriter, View},
};

const UI_HTML: &str = include_str!("../../../web/index.html");

/// Trusted raw HTML node: renders repo-owned markup verbatim.
/// Never pass user input through this (XSS).
struct RawHtml(String);

impl NodeViewParts for RawHtml {
    fn into_view_parts(self, _cx: &Cx, parts: &mut PartsWriter<'_>) {
        parts.push_str_unescaped(&self.0);
    }
}

/// Splits the UI document into `<head>` inner and `<body>` inner content.
fn split_doc(html: &str) -> (&str, &str) {
    let head_open = html.find("<head>").map(|i| i + "<head>".len()).unwrap_or(0);
    let head_close = html.find("</head>").unwrap_or(html.len());
    let body_open = html
        .find("<body")
        .and_then(|i| html[i..].find('>').map(|j| i + j + 1))
        .unwrap_or(html.len());
    let body_close = html.find("</body>").unwrap_or(html.len());
    (&html[head_open..head_close], &html[body_open..body_close])
}

#[page("/")]
async fn ui(cx: &Cx) -> topcoat::Result<impl View + '_> {
    let _ = cx;
    let (head, body) = split_doc(UI_HTML);
    Ok(view! {
        <!DOCTYPE html>
        <html lang="en">
            <head>(RawHtml(head.to_string()))</head>
            <body>(RawHtml(body.to_string()))</body>
        </html>
    })
}

/// Topcoat outer router with the existing axum app mounted inside.
pub fn topcoat_router(app: axum::Router) -> TopcoatRouter {
    TopcoatRouter::builder()
        .page(ui)
        // A catch-all does not match the bare prefix, so "/" is already the page.
        .route(TowerRoute::any("/{*rest}", app))
        .build()
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use axum::body::Body as AxumBody;
    use axum::http::Request as AxumRequest;
    use topcoat::router::{request::Request as TopcoatRequest, to_bytes, Body};
    use tower::ServiceExt;

    use super::*;

    fn test_lab() -> crate::SharedLab {
        Arc::new(Mutex::new(crate::LabState::new(7)))
    }

    async fn axum_get(uri: &str) -> (u16, String) {
        let app = crate::router(test_lab());
        let resp = app
            .oneshot(
                AxumRequest::builder()
                    .uri(uri)
                    .body(AxumBody::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = resp.status().as_u16();
        let bytes = axum::body::to_bytes(resp.into_body(), usize::MAX)
            .await
            .unwrap();
        (status, String::from_utf8_lossy(&bytes).into_owned())
    }

    async fn topcoat_get(uri: &str) -> (u16, String) {
        let router = topcoat_router(crate::router(test_lab()));
        let resp = router
            .handle(
                TopcoatRequest::builder()
                    .uri(uri)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await;
        let status = resp.status().as_u16();
        let bytes = to_bytes(resp.into_body(), usize::MAX).await.unwrap();
        (status, String::from_utf8_lossy(&bytes).into_owned())
    }

    fn inner<'a>(html: &'a str, open: &str, close: &str) -> &'a str {
        let start = html.find(open).map(|i| i + open.len()).unwrap_or(0);
        let end = html.find(close).unwrap_or(html.len());
        &html[start..end]
    }

    #[tokio::test]
    async fn topcoat_index_renders_the_same_page_as_axum() {
        let (ax_status, ax_body) = axum_get("/").await;
        let (tc_status, tc_body) = topcoat_get("/").await;
        assert_eq!(ax_status, 200);
        assert_eq!(tc_status, 200);
        assert_eq!(
            inner(&tc_body, "<head>", "</head>"),
            inner(&ax_body, "<head>", "</head>"),
            "head content must match the axum page"
        );
        assert_eq!(
            inner(&tc_body, "<body>", "</body>"),
            inner(&ax_body, "<body>", "</body>"),
            "body content must match the axum page"
        );
        assert!(tc_body.contains("<html lang=\"en\">"), "{tc_body}");
    }

    #[tokio::test]
    async fn topcoat_outer_router_passes_lab_routes_to_axum() {
        let (health, _) = topcoat_get("/health").await;
        assert_eq!(health, 200);
        let (js, body) = topcoat_get("/app.js").await;
        assert_eq!(js, 200);
        assert!(!body.is_empty(), "app.js body");
    }
}
