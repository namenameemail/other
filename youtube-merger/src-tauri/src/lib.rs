mod auth;
mod download;
mod formats;
mod job_log;
mod merge;
mod state;
mod upload;
mod ytdlp;
mod youtube_auth;

use std::fs;
use std::path::{Path, PathBuf};

use download::DownloadAuth;
use formats::ProbeAuthOptions;
use serde::{Deserialize, Serialize};
use state::{job_dir, AppState};
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_shell::ShellExt;
use upload::UploadMetadata;
use uuid::Uuid;

#[derive(Debug, Clone, Deserialize)]
pub struct ClipSpec {
    pub url: String,
    pub download_quality: String,
    pub channel: String,
    pub speed: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MergeRequest {
    pub clips: Vec<ClipSpec>,
    pub output_dir: String,
    pub download: DownloadAuth,
    pub merge_mode: String,
    pub output_quality: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct MergeResult {
    pub output_path: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UploadRequest {
    pub file_path: String,
    pub metadata: UploadMetadata,
}

#[derive(Debug, Clone, Serialize)]
pub struct UploadResult {
    pub video_url: String,
}

#[tauri::command]
fn get_oauth_settings_cmd() -> Result<auth::OAuthSettings, String> {
    auth::get_oauth_settings()
}

#[tauri::command]
fn save_oauth_settings_cmd(config: auth::OAuthConfig) -> Result<(), String> {
    auth::save_oauth_settings(config)
}

#[tauri::command]
async fn auth_status_cmd() -> Result<auth::AuthStatus, String> {
    auth::auth_status().await
}

#[tauri::command]
async fn auth_login(app: AppHandle) -> Result<(), String> {
    auth::login(app).await
}

#[tauri::command]
fn auth_logout() -> Result<(), String> {
    auth::logout()
}

#[tauri::command]
async fn probe_video(
    app: AppHandle,
    url: String,
    auth: ProbeAuthOptions,
) -> Result<formats::VideoProbe, String> {
    formats::probe_url(&app, &url, &auth).await
}

#[tauri::command]
async fn pick_output_folder(app: AppHandle) -> Result<Option<String>, String> {
    let folder = app
        .dialog()
        .file()
        .blocking_pick_folder();
    Ok(folder.map(|p| p.to_string()))
}

#[tauri::command]
async fn pick_video_file(app: AppHandle) -> Result<Option<String>, String> {
    let file = app
        .dialog()
        .file()
        .add_filter("Media", &["mp4", "mkv", "webm", "mov", "mp3", "m4a"])
        .blocking_pick_file();
    Ok(file.map(|p| p.to_string()))
}

#[tauri::command]
fn get_last_merged(state: State<'_, AppState>) -> Option<String> {
    state
        .get_last_merged()
        .map(|p| p.to_string_lossy().into_owned())
}

#[tauri::command]
fn clear_youtube_session() {
    ytdlp::clear_cookie_cache();
}

#[tauri::command]
async fn start_youtube_login(
    app: AppHandle,
    state: State<'_, AppState>,
    verify_urls: Vec<String>,
) -> Result<youtube_auth::YoutubeLoginResult, String> {
    youtube_auth::start_login(app, &state, verify_urls).await
}

#[tauri::command]
async fn run_merge(
    app: AppHandle,
    state: State<'_, AppState>,
    request: MergeRequest,
) -> Result<MergeResult, String> {
    state.reset_cancel();
    let job_id = Uuid::new_v4();
    job_log::section(&format!("merge {job_id}"));
    job_log::write_app(
        &app,
        &format!(
            "clips={} mode={} output_quality={} output_dir={}",
            request.clips.len(),
            request.merge_mode,
            request.output_quality,
            request.output_dir
        ),
    );
    *state.active_job.lock().map_err(|e| e.to_string())? = Some(job_id);

    let dir = job_dir(job_id);
    if dir.exists() {
        let _ = fs::remove_dir_all(&dir);
    }
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;

    let result = run_merge_inner(&app, &state, &request, &dir).await;
    *state.active_job.lock().map_err(|e| e.to_string())? = None;
    result
}

async fn run_merge_inner(
    app: &AppHandle,
    state: &AppState,
    request: &MergeRequest,
    dir: &PathBuf,
) -> Result<MergeResult, String> {
    if request.clips.len() < 2 {
        return Err("need at least 2 clips".into());
    }

    let clip_count = request.clips.len();
    ytdlp::emit_stage(app, "merge", "merge_start");
    let _ = app.emit(
        "job-progress",
        serde_json::json!({
            "step": "merge",
            "message": "Начало…",
            "percent": 0.0,
        }),
    );

    let output_dir = Path::new(&request.output_dir);
    if !output_dir.is_dir() {
        return Err("output folder not found".into());
    }

    let mut clip_inputs = Vec::with_capacity(request.clips.len());

    for (i, clip) in request.clips.iter().enumerate() {
        let clip_dir = dir.join(format!("clip_{i}"));
        let downloaded = download::download_video(
            app,
            state,
            &clip.url,
            &clip_dir,
            &format!("download{}", i + 1),
            &request.download,
            &clip.download_quality,
            i,
            clip_count,
        )
        .await?;

        clip_inputs.push(merge::ClipInput {
            path: downloaded,
            channel: clip.channel.clone(),
            speed: clip.speed.clone(),
        });
    }

    let ext = if request.output_quality == "audio" {
        "mp3"
    } else {
        "mp4"
    };
    let merged_tmp = dir.join(format!("merged.{ext}"));
    merge::merge_clips(
        app,
        state,
        &clip_inputs,
        dir,
        &merged_tmp,
        &request.merge_mode,
        &request.output_quality,
    )
    .await?;

    let ts = chrono::Utc::now().format("%Y%m%d-%H%M%S");
    let output = output_dir.join(format!("merged-{ts}.{ext}"));
    if output.exists() {
        fs::remove_file(&output).map_err(|e| e.to_string())?;
    }
    fs::copy(&merged_tmp, &output).map_err(|e| e.to_string())?;
    fs::remove_dir_all(dir).ok();

    state.set_last_merged(output.clone());

    ytdlp::emit_stage(app, "merge", "done");
    let _ = app.emit(
        "job-progress",
        serde_json::json!({
            "step": "merge",
            "message": "Готово",
            "percent": 100.0,
        }),
    );

    Ok(MergeResult {
        output_path: output.to_string_lossy().into_owned(),
    })
}

#[tauri::command]
async fn run_upload(
    app: AppHandle,
    state: State<'_, AppState>,
    request: UploadRequest,
) -> Result<UploadResult, String> {
    state.reset_cancel();
    *state.active_job.lock().map_err(|e| e.to_string())? = Some(Uuid::new_v4());

    let path = PathBuf::from(&request.file_path);
    if !path.is_file() {
        *state.active_job.lock().map_err(|e| e.to_string())? = None;
        return Err("video file not found".into());
    }

    let status = auth::auth_status().await?;
    if !status.oauth_configured {
        *state.active_job.lock().map_err(|e| e.to_string())? = None;
        return Err("save OAuth settings first".into());
    }
    if !status.logged_in {
        *state.active_job.lock().map_err(|e| e.to_string())? = None;
        return Err("sign in with Google first".into());
    }

    let url = upload::upload_video(&app, &state, &path, &request.metadata).await?;
    *state.active_job.lock().map_err(|e| e.to_string())? = None;

    Ok(UploadResult { video_url: url })
}

#[tauri::command]
fn cancel_job(state: State<'_, AppState>) -> Result<(), String> {
    state.request_cancel();
    Ok(())
}

#[tauri::command]
fn get_merger_log_path() -> String {
    job_log::log_path_display()
}

#[tauri::command]
fn get_merger_log_tail(lines: Option<usize>) -> Result<String, String> {
    Ok(job_log::tail_lines(lines.unwrap_or(120)))
}

#[tauri::command]
async fn check_sidecars(app: AppHandle) -> Result<serde_json::Value, String> {
    let ytdlp = app.shell().sidecar("yt-dlp").map_err(|e| e.to_string())?;
    let ffmpeg = app.shell().sidecar("ffmpeg").map_err(|e| e.to_string())?;

    Ok(serde_json::json!({
        "ytdlp": ytdlp.args(["--version"]).spawn().is_ok(),
        "ffmpeg": ffmpeg.args(["-version"]).spawn().is_ok(),
    }))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    job_log::init();
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState::new())
        .invoke_handler(tauri::generate_handler![
            get_oauth_settings_cmd,
            save_oauth_settings_cmd,
            auth_status_cmd,
            auth_login,
            auth_logout,
            pick_output_folder,
            probe_video,
            pick_video_file,
            get_last_merged,
            clear_youtube_session,
            start_youtube_login,
            run_merge,
            run_upload,
            cancel_job,
            check_sidecars,
            get_merger_log_path,
            get_merger_log_tail,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
