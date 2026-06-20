use std::path::{Path, PathBuf};
use std::time::Instant;

use regex::Regex;
use serde::Deserialize;
use tauri::{AppHandle, Emitter};
use tauri_plugin_shell::process::CommandEvent;
use tauri_plugin_shell::ShellExt;

use crate::formats::ytdlp_format;
use crate::job_log;
use crate::state::AppState;
use crate::youtube_auth;
use crate::ytdlp;

#[derive(Debug, Clone, Deserialize)]
pub struct DownloadAuth {
    pub use_browser_auth: bool,
    pub browser: Option<String>,
}

fn sidecar(app: &AppHandle, name: &str) -> Result<tauri_plugin_shell::process::Command, String> {
    app.shell()
        .sidecar(name)
        .map_err(|_| format!("sidecar {name} not found, run scripts/fetch-binaries.sh"))
}

fn emit_progress(app: &AppHandle, step: &str, message: &str, percent: Option<f32>) {
    let _ = app.emit(
        "job-progress",
        serde_json::json!({
            "step": step,
            "message": message,
            "percent": percent,
        }),
    );
}

fn parse_percent(line: &str) -> Option<f32> {
    static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"(\d+(?:\.\d+)?)%").unwrap());
    re.captures(line)
        .and_then(|c| c.get(1))
        .and_then(|m| m.as_str().parse().ok())
}

fn emit_merge_progress(app: &AppHandle, message: &str, percent: f32) {
    emit_progress(app, "merge", message, Some(percent.clamp(0.0, 100.0)));
}

fn merge_download_percent(clip_i: usize, clip_n: usize, done_frac: f32) -> f32 {
    65.0 * (clip_i as f32 + done_frac) / clip_n as f32
}

pub async fn download_video(
    app: &AppHandle,
    state: &AppState,
    url: &str,
    output_dir: &Path,
    label: &str,
    auth: &DownloadAuth,
    quality: &str,
    clip_i: usize,
    clip_n: usize,
) -> Result<PathBuf, String> {
    if state.is_cancelled() {
        return Err("cancelled".into());
    }

    std::fs::create_dir_all(output_dir).map_err(|e| e.to_string())?;
    let output_template = output_dir.join("%(id)s.%(ext)s");
    let format = ytdlp_format(quality);
    let audio_only = quality == "audio";

    let mut args = ytdlp::js_runtime_args();
    args.extend([
        "-f".into(),
        format,
        "--newline".into(),
        "--progress".into(),
        "--no-playlist".into(),
        "-o".into(),
        output_template.to_string_lossy().to_string(),
    ]);

    if audio_only {
        args.extend(["--extract-audio".into(), "--audio-format".into(), "m4a".into()]);
    } else {
        args.extend(["--merge-output-format".into(), "mp4".into()]);
    }

    args.extend(ytdlp::cookie_auth_args(
        auth.use_browser_auth,
        auth.browser.as_deref(),
    ));

    args.push(url.to_string());

    let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
    job_log::write_app(
        app,
        &format!(
            "[{label}] download queued url={url} quality={quality} browser_auth={} browser={:?}",
            auth.use_browser_auth,
            auth.browser
        ),
    );
    job_log::write_app(
        app,
        &format!("[{label}] cmd: {}", job_log::format_cmd("yt-dlp", &arg_refs)),
    );

    let mut cmd = sidecar(app, "yt-dlp")?;
    cmd = cmd.args(args);

    let spawn_started = Instant::now();
    let (mut rx, child) = cmd.spawn().map_err(|e| {
        job_log::write_app(app, &format!("[{label}] spawn failed: {e}"));
        e.to_string()
    })?;
    job_log::write_app(
        app,
        &format!(
            "[{label}] spawn ok in {}ms",
            spawn_started.elapsed().as_millis()
        ),
    );
    state.set_child(Some(child));

    emit_merge_progress(
        app,
        &format!("Скачивание {}/{}…", clip_i + 1, clip_n),
        merge_download_percent(clip_i, clip_n, 0.0),
    );

    let started = Instant::now();
    let mut first_output = false;
    let mut first_progress = false;
    let mut bytes_started = false;
    let mut stderr_lines: Vec<String> = Vec::new();

    let result = async {
        while let Some(event) = rx.recv().await {
            if state.is_cancelled() {
                return Err("cancelled".into());
            }
            match event {
                CommandEvent::Stdout(line) => {
                    let text = String::from_utf8_lossy(&line);
                    if !first_output {
                        first_output = true;
                        job_log::write_app(
                            app,
                            &format!(
                                "[{label}] first output in {}ms",
                                started.elapsed().as_millis()
                            ),
                        );
                    }
                    for part in text.lines() {
                        if part.trim().is_empty() {
                            continue;
                        }
                        job_log::write(&format!("[{label}] stdout: {part}"));
                        ytdlp::log_ytdlp_line(app, "merge", started, part, &mut bytes_started);
                        if part.contains("[download]") || part.contains('%') {
                            if !first_progress {
                                first_progress = true;
                                job_log::write_app(
                                    app,
                                    &format!(
                                        "[{label}] download progress in {}ms",
                                        started.elapsed().as_millis()
                                    ),
                                );
                            }
                            if let Some(pct) = parse_percent(part) {
                                emit_merge_progress(
                                    app,
                                    &format!("Скачивание {}/{}: {part}", clip_i + 1, clip_n),
                                    merge_download_percent(clip_i, clip_n, pct / 100.0),
                                );
                            }
                        }
                    }
                }
                CommandEvent::Stderr(line) => {
                    let text = String::from_utf8_lossy(&line);
                    if !first_output {
                        first_output = true;
                        job_log::write_app(
                            app,
                            &format!(
                                "[{label}] first output in {}ms",
                                started.elapsed().as_millis()
                            ),
                        );
                    }
                    for part in text.lines() {
                        if part.trim().is_empty() {
                            continue;
                        }
                        stderr_lines.push(part.to_string());
                        if stderr_lines.len() > 80 {
                            stderr_lines.remove(0);
                        }
                        job_log::write(&format!("[{label}] stderr: {part}"));
                        ytdlp::log_ytdlp_line(app, "merge", started, part, &mut bytes_started);
                        if part.contains("[download]") || part.contains('%') {
                            if !first_progress {
                                first_progress = true;
                                job_log::write_app(
                                    app,
                                    &format!(
                                        "[{label}] download progress in {}ms",
                                        started.elapsed().as_millis()
                                    ),
                                );
                            }
                            if let Some(pct) = parse_percent(part) {
                                emit_merge_progress(
                                    app,
                                    &format!("Скачивание {}/{}: {part}", clip_i + 1, clip_n),
                                    merge_download_percent(clip_i, clip_n, pct / 100.0),
                                );
                            }
                        }
                    }
                }
                CommandEvent::Terminated(payload) => {
                    if payload.code.unwrap_or(1) != 0 {
                        let tail = job_log::fail_tail(&stderr_lines, 12);
                        job_log::write_app(
                            app,
                            &format!(
                                "[{label}] failed code={:?} after {}ms",
                                payload.code,
                                started.elapsed().as_millis()
                            ),
                        );
                        let msg = if payload.code == Some(1) && stderr_lines.iter().any(|l| youtube_auth::is_auth_error(l)) {
                            "нужен вход в YouTube — нажмите «Войти в YouTube» и войдите в браузере".to_string()
                        } else if payload.code == Some(1) {
                            format!(
                                "download failed (age-restricted? enable browser cookies or yt-dlp oauth)\n{tail}"
                            )
                        } else {
                            format!("yt-dlp [{label}] code {:?}\n{tail}", payload.code)
                        };
                        return Err(job_log::append_file_note(&msg));
                    }
                }
                _ => {}
            }
        }

        let path = find_media_file(output_dir)
            .ok_or_else(|| "downloaded file not found".to_string())?;
        emit_merge_progress(
            app,
            &format!("Скачано {}/{}", clip_i + 1, clip_n),
            merge_download_percent(clip_i + 1, clip_n, 0.0),
        );
        job_log::write_app(
            app,
            &format!(
                "[{label}] done in {}ms -> {}",
                started.elapsed().as_millis(),
                path.display()
            ),
        );
        Ok(path)
    }
    .await;

    state.set_child(None);
    result
}

fn find_media_file(dir: &Path) -> Option<PathBuf> {
    let mut best: Option<(u64, PathBuf)> = None;
    for entry in std::fs::read_dir(dir).ok()? {
        let entry = entry.ok()?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        if !matches!(
            ext,
            "mp4" | "mkv" | "webm" | "mov" | "m4a" | "mp3" | "opus" | "aac"
        ) {
            continue;
        }
        let size = entry.metadata().ok()?.len();
        if best.as_ref().map(|(s, _)| size > *s).unwrap_or(true) {
            best = Some((size, path));
        }
    }
    best.map(|(_, p)| p)
}
