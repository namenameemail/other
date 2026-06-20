use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use reqwest::Client;
use reqwest::header::{CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE, LOCATION, RANGE};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

use crate::auth;
use crate::state::AppState;

#[derive(Debug, Clone, Deserialize)]
pub struct UploadMetadata {
    pub title: String,
    pub description: String,
    pub privacy: String,
}

#[derive(Debug, Serialize)]
struct VideoInsertBody {
    snippet: Snippet,
    status: Status,
}

#[derive(Debug, Serialize)]
struct Snippet {
    title: String,
    description: String,
}

#[derive(Debug, Serialize)]
struct Status {
    privacy_status: String,
}

#[derive(Debug, Deserialize)]
struct VideoInsertResponse {
    id: Option<String>,
}

const CHUNK_SIZE: usize = 8 * 1024 * 1024;

fn emit_progress(app: &AppHandle, message: &str, percent: f32) {
    let _ = app.emit(
        "job-progress",
        serde_json::json!({
            "step": "upload",
            "message": message,
            "percent": percent,
        }),
    );
}

pub async fn upload_video(
    app: &AppHandle,
    state: &AppState,
    path: &Path,
    metadata: &UploadMetadata,
) -> Result<String, String> {
    if state.is_cancelled() {
        return Err("cancelled".into());
    }

    let token = auth::access_token(app).await?;
    let client = Client::new();
    let file_len = std::fs::metadata(path).map_err(|e| e.to_string())?.len();

    let body = VideoInsertBody {
        snippet: Snippet {
            title: metadata.title.clone(),
            description: metadata.description.clone(),
        },
        status: Status {
            privacy_status: metadata.privacy.clone(),
        },
    };

    emit_progress(app, "starting upload", 0.0);

    let init = client
        .post("https://www.googleapis.com/upload/youtube/v3/videos")
        .query(&[
            ("uploadType", "resumable"),
            ("part", "snippet,status"),
        ])
        .header(CONTENT_TYPE, "application/json; charset=UTF-8")
        .bearer_auth(&token)
        .json(&body)
        .send()
        .await
        .map_err(|e| e.to_string())?;

    if !init.status().is_success() {
        let text = init.text().await.unwrap_or_default();
        return Err(format!("upload init failed: {text}"));
    }

    let upload_url = init
        .headers()
        .get(LOCATION)
        .ok_or("missing upload location")?
        .to_str()
        .map_err(|e| e.to_string())?
        .to_string();

    let mut file = File::open(path).map_err(|e| e.to_string())?;
    let mut offset: u64 = 0;

    while offset < file_len {
        if state.is_cancelled() {
            return Err("cancelled".into());
        }

        let chunk_len = std::cmp::min(CHUNK_SIZE as u64, file_len - offset) as usize;
        let mut buffer = vec![0u8; chunk_len];
        file.read_exact(&mut buffer).map_err(|e| e.to_string())?;

        let end = offset + chunk_len as u64 - 1;
        let range = format!("bytes {offset}-{end}/{file_len}");

        let resp = client
            .put(&upload_url)
            .header(CONTENT_LENGTH, chunk_len)
            .header(CONTENT_RANGE, range)
            .header(CONTENT_TYPE, "video/*")
            .body(buffer)
            .send()
            .await
            .map_err(|e| e.to_string())?;

        let status = resp.status();
        if status.is_success() {
            let video: VideoInsertResponse = resp.json().await.map_err(|e| e.to_string())?;
            let id = video.id.ok_or("missing video id")?;
            emit_progress(app, "upload complete", 100.0);
            return Ok(format!("https://www.youtube.com/watch?v={id}"));
        }

        if status.as_u16() == 308 {
            if let Some(range_hdr) = resp.headers().get(RANGE) {
                if let Ok(s) = range_hdr.to_str() {
                    if let Some(end_str) = s.strip_prefix("bytes=0-") {
                        offset = end_str.parse::<u64>().unwrap_or(end) + 1;
                    } else {
                        offset = end + 1;
                    }
                }
            } else {
                offset = end + 1;
            }
            let pct = (offset as f32 / file_len as f32) * 100.0;
            emit_progress(app, "uploading", pct);
            file.seek(SeekFrom::Start(offset)).map_err(|e| e.to_string())?;
            continue;
        }

        let text = resp.text().await.unwrap_or_default();
        return Err(format!("upload chunk failed: {status} {text}"));
    }

    Err("upload incomplete".into())
}
