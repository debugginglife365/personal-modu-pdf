//! modupdf:// 사용자 정의 URI 스킴: 쪽·썸네일·이미지 바이트를 JSON/base64 없이 WebView에 직접 준다. 규격은 docs/API.md §8.
use crate::state::AppState;
use modupdf_engine::render::{Fmt, RenderOpts};
use tauri::http::{Request, Response};
use tauri::{Manager, UriSchemeContext, Wry};

fn reply(status: u16, mime: &str, body: Vec<u8>) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .header("Content-Type", mime)
        .header("Access-Control-Allow-Origin", "*")
        .header("X-Content-Type-Options", "nosniff")
        .body(body)
        .unwrap()
}

fn fail(status: u16, msg: &str) -> Response<Vec<u8>> {
    reply(status, "application/json", serde_json::json!({ "message": msg }).to_string().into_bytes())
}

fn query(q: Option<&str>) -> std::collections::HashMap<String, String> {
    q.unwrap_or("").split('&').filter_map(|kv| kv.split_once('=')).map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

pub fn handle(ctx: UriSchemeContext<'_, Wry>, req: Request<Vec<u8>>) -> Response<Vec<u8>> {
    let state = ctx.app_handle().state::<AppState>();
    let uri = req.uri();
    let parts: Vec<&str> = uri.path().trim_matches('/').split('/').collect();
    let q = query(uri.query());
    match parts.as_slice() {
        ["page", doc, page] => {
            let (Ok(doc), Ok(page)) = (doc.parse::<u32>(), page.parse::<u64>()) else { return fail(400, "잘못된 경로") };
            let fmt = if q.get("fmt").map(|s| s.as_str()) == Some("png") { Fmt::Png } else { Fmt::Jpg };
            let width_px = q.get("w").and_then(|v| v.parse().ok());
            let scale = if width_px.is_some() { None } else { Some(q.get("s").and_then(|v| v.parse::<f32>().ok()).unwrap_or(1.5)) };
            let o = RenderOpts { width_px, scale, fmt, quality: q.get("q").and_then(|v| v.parse().ok()).unwrap_or(85), overlays: q.get("ov").map(|v| v == "1").unwrap_or(false) };
            let r = match state.session.lock() {
                Ok(s) => s.render_page(doc, page, &o),
                Err(_) => return fail(500, "내부 상태 오류"),
            };
            match r {
                Ok(b) => reply(200, if fmt == Fmt::Png { "image/png" } else { "image/jpeg" }, b),
                Err(e) => fail(if e.code == "TOO_LARGE" { 400 } else if e.code.starts_with("NO_SUCH") { 404 } else { 500 }, &e.message),
            }
        }
        ["thumb", doc, page] => {
            let (Ok(doc), Ok(page)) = (doc.parse::<u32>(), page.parse::<u64>()) else { return fail(400, "잘못된 경로") };
            let w = q.get("w").and_then(|v| v.parse().ok()).unwrap_or(160);
            let r = match state.session.lock() {
                Ok(mut s) => s.render_thumb(doc, page, w),
                Err(_) => return fail(500, "내부 상태 오류"),
            };
            match r {
                Ok(b) => reply(200, "image/jpeg", (*b).clone()),
                Err(e) => fail(if e.code.starts_with("NO_SUCH") { 404 } else { 500 }, &e.message),
            }
        }
        ["image", id] => {
            let Ok(id) = id.parse::<u32>() else { return fail(400, "잘못된 경로") };
            match state.session.lock() {
                Ok(s) => match s.images.get(&id) {
                    Some(im) => reply(200, "image/png", (*im.png).clone()),
                    None => fail(404, "없는 이미지"),
                },
                Err(_) => fail(500, "내부 상태 오류"),
            }
        }
        ["vault", id] => match state.vault.png(id) {
            Ok(b) => reply(200, "image/png", b),
            Err(e) => fail(404, &e.message),
        },
        _ => fail(404, "알 수 없는 경로"),
    }
}
