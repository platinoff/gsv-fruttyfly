//! Topcoat UI shell (feature `topcoat-ui`, default off).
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
        <html>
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
