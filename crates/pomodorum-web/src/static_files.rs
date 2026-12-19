//! Servicio de archivos estáticos del frontend (`dist/`), fallback SPA y `/downloads`.

use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use axum::body::Body;
use axum::extract::State;
use axum::http::{header, HeaderValue, StatusCode, Uri};
use axum::response::{Html, IntoResponse, Response};
use axum::Json;
use serde::Serialize;

use crate::error::WebError;
use crate::WebAppState;

const RUNTIME_META_TAG: &str = r#"<meta name="pomodorum-runtime" content="web" />"#;

#[derive(Serialize)]
pub struct DownloadsInfo {
    pub version: &'static str,
    pub releases_url: String,
    pub extension_url: String,
}

/// Endpoint JSON `GET /api/v1/downloads` con enlaces a instaladores y extensión MV3.
pub async fn downloads_json_handler(State(state): State<Arc<WebAppState>>) -> Json<DownloadsInfo> {
    Json(DownloadsInfo {
        version: env!("CARGO_PKG_VERSION"),
        releases_url: state.config.releases_url.clone(),
        extension_url: state.config.extension_url.clone(),
    })
}

/// Página HTML autocontenida `GET /downloads` para descargar clientes nativos y extensión MV3.
pub async fn downloads_page_handler(State(state): State<Arc<WebAppState>>) -> Html<String> {
    let releases = escape_html(&state.config.releases_url);
    let extension = escape_html(&state.config.extension_url);
    let version = escape_html(env!("CARGO_PKG_VERSION"));

    Html(format!(
        r#"<!doctype html>
<html lang="es">
  <head>
    <meta charset="UTF-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1.0" />
    <title>Pomodorum — Descargas (v{version})</title>
    <style>
      :root {{
        color-scheme: light dark;
        --bg: #f8f6f2;
        --card: #ffffff;
        --text: #1c1917;
        --muted: #6b6560;
        --accent: #e85d4a;
        --border: rgba(28, 25, 23, 0.12);
      }}
      @media (prefers-color-scheme: dark) {{
        :root {{
          --bg: #141210;
          --card: #1e1b18;
          --text: #f5f2ed;
          --muted: #a69f98;
          --border: rgba(245, 242, 237, 0.12);
        }}
      }}
      * {{ box-sizing: border-box; }}
      body {{
        margin: 0;
        font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Inter, sans-serif;
        background: var(--bg);
        color: var(--text);
        min-height: 100vh;
        display: flex;
        align-items: center;
        justify-content: center;
        padding: 24px;
      }}
      main {{
        width: 100%;
        max-width: 640px;
        background: var(--card);
        border: 1px solid var(--border);
        border-radius: 18px;
        padding: 28px;
      }}
      h1 {{ margin: 0 0 8px; font-size: 1.5rem; }}
      p {{ margin: 0 0 20px; color: var(--muted); line-height: 1.5; }}
      .grid {{ display: grid; gap: 12px; margin-bottom: 24px; }}
      a.card {{
        display: block;
        padding: 16px;
        border-radius: 12px;
        border: 1px solid var(--border);
        text-decoration: none;
        color: inherit;
      }}
      a.card:hover {{ border-color: var(--accent); }}
      a.card strong {{ display: block; margin-bottom: 4px; }}
      a.card span {{ font-size: 0.9rem; color: var(--muted); }}
      .back {{
        display: inline-block;
        padding: 10px 16px;
        border-radius: 10px;
        background: var(--accent);
        color: #fff;
        text-decoration: none;
        font-weight: 600;
      }}
    </style>
  </head>
  <body>
    <main>
      <h1>Pomodorum v{version} — Aplicaciones y Extensión</h1>
      <p>Descarga los instaladores nativos para escritorio/móvil o la extensión WebExtension MV3 para sincronizar el bloqueo web con tu instancia local.</p>
      <div class="grid">
        <a class="card" href="{releases}" target="_blank" rel="noopener noreferrer">
          <strong>Clientes Nativos (Linux, Windows, macOS)</strong>
          <span>AppImage, .deb, .rpm, instalador NSIS y .dmg universal desde Releases.</span>
        </a>
        <a class="card" href="{extension}" target="_blank" rel="noopener noreferrer">
          <strong>Extensión WebExtension MV3 (Chrome / Brave / Edge / Firefox)</strong>
          <span>Bloqueo granular por ruta y telemetría conectada a tu sesión activa.</span>
        </a>
      </div>
      <a class="back" href="/">Volver a Pomodorum Web</a>
    </main>
  </body>
</html>"#
    ))
}

fn escape_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Handler fallback para servir archivos estáticos del frontend o `index.html` (SPA).
pub async fn spa_fallback_handler(State(state): State<Arc<WebAppState>>, uri: Uri) -> Response {
    let path = uri.path();
    if path == "/api" || path.starts_with("/api/") {
        return WebError::NotFound(format!("Endpoint no encontrado: {path}")).into_response();
    }

    let dist_dir = &state.config.dist_dir;
    if let Some(rel) = sanitize_relative_path(path) {
        if !rel.as_os_str().is_empty() {
            let candidate = dist_dir.join(&rel);
            if let Ok(resolved) = tokio::fs::canonicalize(&candidate).await {
                if let Ok(dist_canon) = tokio::fs::canonicalize(dist_dir).await {
                    if resolved.starts_with(&dist_canon) {
                        if let Ok(meta) = tokio::fs::metadata(&resolved).await {
                            if meta.is_file() {
                                return serve_file(&resolved, path).await;
                            }
                        }
                    }
                }
            }
        }
    }

    serve_spa_index(dist_dir).await
}

fn sanitize_relative_path(raw: &str) -> Option<PathBuf> {
    if raw.contains('\0') || raw.contains('\\') {
        return None;
    }
    let trimmed = raw.trim_start_matches('/');
    let mut clean = PathBuf::new();
    for comp in Path::new(trimmed).components() {
        match comp {
            Component::Normal(seg) => clean.push(seg),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(clean)
}

async fn serve_file(path: &Path, request_path: &str) -> Response {
    let bytes = match tokio::fs::read(path).await {
        Ok(b) => b,
        Err(err) => {
            return WebError::Internal(format!("No se pudo leer archivo estático: {err}"))
                .into_response();
        }
    };

    if path.file_name().and_then(|n| n.to_str()) == Some("index.html") {
        let html = inject_web_runtime_meta(&String::from_utf8_lossy(&bytes));
        return build_html_response(html);
    }

    let mime = mime_for_path(path);
    let cache = if request_path.starts_with("/assets/") {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };

    let mut resp = Response::new(Body::from(bytes));
    *resp.status_mut() = StatusCode::OK;
    if let Ok(hv) = HeaderValue::from_str(mime) {
        resp.headers_mut().insert(header::CONTENT_TYPE, hv);
    }
    if let Ok(hv) = HeaderValue::from_str(cache) {
        resp.headers_mut().insert(header::CACHE_CONTROL, hv);
    }
    resp
}

async fn serve_spa_index(dist_dir: &Path) -> Response {
    let index_path = dist_dir.join("index.html");
    match tokio::fs::read_to_string(&index_path).await {
        Ok(html) => build_html_response(inject_web_runtime_meta(&html)),
        Err(_) => WebError::NotFound(
            "Frontend compilado no encontrado en WEB_DIST_DIR (falta index.html)".to_string(),
        )
        .into_response(),
    }
}

fn build_html_response(html: String) -> Response {
    let mut resp = Response::new(Body::from(html));
    *resp.status_mut() = StatusCode::OK;
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/html; charset=utf-8"),
    );
    resp.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    resp
}

pub fn inject_web_runtime_meta(html: &str) -> String {
    if html.contains(r#"name="pomodorum-runtime""#) {
        return html.to_string();
    }
    if let Some(pos) = html.find("</head>") {
        let mut out = String::with_capacity(html.len() + RUNTIME_META_TAG.len() + 6);
        out.push_str(&html[..pos]);
        out.push_str("  ");
        out.push_str(RUNTIME_META_TAG);
        out.push('\n');
        out.push_str(&html[pos..]);
        out
    } else {
        format!("{RUNTIME_META_TAG}\n{html}")
    }
}

fn mime_for_path(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "application/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "map" => "application/json; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "wasm" => "application/wasm",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}
