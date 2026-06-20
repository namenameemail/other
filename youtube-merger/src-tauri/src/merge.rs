use std::path::{Path, PathBuf};
use std::time::Instant;

use tauri::{AppHandle, Emitter};
use tauri_plugin_shell::process::CommandEvent;
use tauri_plugin_shell::ShellExt;

use crate::job_log;
use crate::state::AppState;
use crate::ytdlp;

#[derive(Debug, Clone)]
pub struct ClipInput {
    pub path: PathBuf,
    pub channel: String,
    pub speed: String,
}

fn target_height(quality: &str) -> Option<u32> {
    quality.parse::<u32>().ok()
}

fn encode_filter(height: u32) -> String {
    format!("scale=-2:'min({height},ih)'")
}

fn is_audio_only(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|e| e.to_str()),
        Some("m4a" | "mp3" | "opus" | "aac")
    )
}

fn audio_filter(channel: &str, speed: &str) -> String {
    let mut parts = vec!["aformat=channel_layouts=stereo".to_string()];
    if speed == "2" {
        parts.push("atempo=2.0".to_string());
    }
    match channel {
        "L" => parts.push("pan=stereo|c0=0.5*FL+0.5*FR|c1=0*FL".to_string()),
        "R" => parts.push("pan=stereo|c0=0*FL|c1=0.5*FL+0.5*FR".to_string()),
        _ => {}
    }
    parts.join(",")
}

fn normalize_video_filter(speed: &str) -> String {
    let scale = "scale=1280:720:force_original_aspect_ratio=decrease,pad=1280:720:(ow-iw)/2:(oh-ih)/2";
    if speed == "2" {
        format!("setpts=0.5*PTS,{scale}")
    } else {
        scale.to_string()
    }
}

fn overlay_video_filter(speed: &str) -> Option<String> {
    if speed == "2" {
        Some("setpts=0.5*PTS".to_string())
    } else {
        None
    }
}

fn needs_process(overlay: bool, channel: &str, speed: &str, audio_only: bool) -> bool {
    if audio_only || speed == "2" || channel != "Both" {
        return true;
    }
    !overlay
}

async fn probe_duration(app: &AppHandle, path: &Path) -> Result<f64, String> {
    let input = path.to_string_lossy().to_string();
    let cmd = app
        .shell()
        .sidecar("ffmpeg")
        .map_err(|_| "ffmpeg sidecar not found".to_string())?
        .args(["-i", &input]);

    let (mut rx, _child) = cmd.spawn().map_err(|e| e.to_string())?;
    let mut stderr = String::new();

    while let Some(event) = rx.recv().await {
        if let CommandEvent::Stderr(line) = event {
            stderr.push_str(&String::from_utf8_lossy(&line));
            if stderr.contains("Duration:") {
                break;
            }
        }
    }

    parse_duration(&stderr)
}

fn parse_duration(text: &str) -> Result<f64, String> {
    for line in text.lines() {
        if let Some(rest) = line.trim().strip_prefix("Duration:") {
            let t = rest.trim().split(',').next().unwrap_or("").trim();
            return parse_hms(t);
        }
    }
    Err("duration not found".into())
}

fn parse_hms(t: &str) -> Result<f64, String> {
    let parts: Vec<&str> = t.split(':').collect();
    if parts.len() != 3 {
        return Err(format!("bad duration: {t}"));
    }
    let h: f64 = parts[0].parse().map_err(|_| "bad duration")?;
    let m: f64 = parts[1].parse().map_err(|_| "bad duration")?;
    let s: f64 = parts[2].parse().map_err(|_| "bad duration")?;
    Ok(h * 3600.0 + m * 60.0 + s)
}

async fn process_clip(
    app: &AppHandle,
    state: &AppState,
    input: &Path,
    output: &Path,
    channel: &str,
    speed: &str,
    overlay: bool,
    audio_out: bool,
) -> Result<(), String> {
    let audio_only = is_audio_only(input);
    let afilter = audio_filter(channel, speed);

    if audio_out {
        let mut args = vec![
            "-y".to_string(),
            "-i".to_string(),
            input.to_string_lossy().to_string(),
            "-vn".to_string(),
        ];
        if afilter.is_empty() {
            args.extend(["-c:a".into(), "aac".into()]);
        } else {
            args.extend([
                "-af".into(),
                afilter,
                "-c:a".into(),
                "aac".into(),
                "-b:a".into(),
                "192k".into(),
            ]);
        }
        args.push(output.to_string_lossy().to_string());
        let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
        return run_ffmpeg(app, state, &arg_refs, "process_clip").await;
    }

    if !needs_process(overlay, channel, speed, audio_only) {
        std::fs::copy(input, output).map_err(|e| e.to_string())?;
        return Ok(());
    }

    let input_arg = input.to_string_lossy().to_string();
    let output_arg = output.to_string_lossy().to_string();

    let args: Vec<String> = if audio_only && overlay {
        let mut a = vec!["-y".into(), "-i".into(), input_arg];
        if afilter.is_empty() {
            a.extend(["-vn".into(), "-c:a".into(), "aac".into()]);
        } else {
            a.extend([
                "-af".into(),
                afilter,
                "-c:a".into(),
                "aac".into(),
                "-b:a".into(),
                "192k".into(),
            ]);
        }
        a.push(output_arg);
        a
    } else if audio_only {
        let mut a = vec![
            "-y".into(),
            "-loop".into(),
            "1".into(),
            "-f".into(),
            "lavfi".into(),
            "-i".into(),
            "color=c=black:s=1280x720:r=30".into(),
            "-i".into(),
            input_arg.clone(),
        ];
        if afilter.is_empty() {
            a.extend(["-map".into(), "0:v".into(), "-map".into(), "1:a".into()]);
        } else {
            a.extend([
                "-filter_complex".into(),
                format!("[1:a]{afilter}[a]"),
                "-map".into(),
                "0:v".into(),
                "-map".into(),
                "[a]".into(),
            ]);
        }
        a.extend([
            "-c:v".into(),
            "libx264".into(),
            "-pix_fmt".into(),
            "yuv420p".into(),
            "-shortest".into(),
            "-c:a".into(),
            "aac".into(),
            "-b:a".into(),
            "192k".into(),
            output_arg,
        ]);
        a
    } else if overlay {
        let vfilter = overlay_video_filter(speed);
        if vfilter.is_none() && !afilter.is_empty() {
            vec![
                "-y".into(),
                "-i".into(),
                input_arg,
                "-c:v".into(),
                "copy".into(),
                "-af".into(),
                afilter,
                "-c:a".into(),
                "aac".into(),
                "-b:a".into(),
                "192k".into(),
                output_arg,
            ]
        } else {
            let vf = vfilter.unwrap_or_else(|| "null".to_string());
            let mut fc = format!("[0:v]{vf}[v]");
            if afilter.is_empty() {
                fc.push_str(";[0:a]anull[a]");
            } else {
                fc.push_str(&format!(";[0:a]{afilter}[a]"));
            }
            vec![
                "-y".into(),
                "-i".into(),
                input_arg,
                "-filter_complex".into(),
                fc,
                "-map".into(),
                "[v]".into(),
                "-map".into(),
                "[a]".into(),
                "-c:v".into(),
                "libx264".into(),
                "-crf".into(),
                "23".into(),
                "-pix_fmt".into(),
                "yuv420p".into(),
                "-c:a".into(),
                "aac".into(),
                "-b:a".into(),
                "192k".into(),
                output_arg,
            ]
        }
    } else {
        let vfilter = normalize_video_filter(speed);
        let mut fc = format!("[0:v]{vfilter}[v]");
        if afilter.is_empty() {
            fc.push_str(";[0:a]anull[a]");
        } else {
            fc.push_str(&format!(";[0:a]{afilter}[a]"));
        }
        vec![
            "-y".into(),
            "-i".into(),
            input_arg,
            "-filter_complex".into(),
            fc,
            "-map".into(),
            "[v]".into(),
            "-map".into(),
            "[a]".into(),
            "-c:v".into(),
            "libx264".into(),
            "-crf".into(),
            "23".into(),
            "-pix_fmt".into(),
            "yuv420p".into(),
            "-c:a".into(),
            "aac".into(),
            "-b:a".into(),
            "192k".into(),
            output_arg,
        ]
    };

    let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
    run_ffmpeg(app, state, &arg_refs, "process_clip").await
}

async fn audio_merge(
    app: &AppHandle,
    state: &AppState,
    inputs: &[PathBuf],
    output: &Path,
    simultaneous: bool,
) -> Result<(), String> {
    if inputs.len() < 2 {
        return Err("need at least 2 clips".into());
    }

    let mut args = vec!["-y".to_string()];
    for input in inputs {
        args.extend(["-i".into(), input.to_string_lossy().to_string()]);
    }

    let n = inputs.len();
    let fc = if simultaneous {
        let labels: String = (0..n).map(|i| format!("[{i}:a]")).collect();
        format!("{labels}amix=inputs={n}:duration=longest:dropout_transition=0[aout]")
    } else {
        let labels: String = (0..n).map(|i| format!("[{i}:a]")).collect();
        format!("{labels}concat=n={n}:v=0:a=1[aout]")
    };

    args.extend([
        "-filter_complex".to_string(),
        fc,
        "-map".to_string(),
        "[aout]".to_string(),
        "-c:a".to_string(),
        "libmp3lame".to_string(),
        "-b:a".to_string(),
        "192k".to_string(),
        output.to_string_lossy().to_string(),
    ]);

    let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
    run_ffmpeg(app, state, &arg_refs, "audio_merge").await
}

async fn overlay_merge(
    app: &AppHandle,
    state: &AppState,
    clips: &[ClipInput],
    inputs: &[PathBuf],
    output: &Path,
    output_quality: &str,
) -> Result<(), String> {
    if inputs.len() < 2 {
        return Err("need at least 2 clips".into());
    }

    let mut max_dur = 0.0_f64;
    for path in inputs {
        max_dur = max_dur.max(probe_duration(app, path).await?);
    }
    let dur = format!("{max_dur:.3}");

    let mut args = vec!["-y".to_string()];
    for path in inputs {
        args.extend(["-i".into(), path.to_string_lossy().to_string()]);
    }

    let mut fc = format!("color=c=black:s=1280x720:r=30:d={dur}[canvas];");
    let mut stage = "canvas".to_string();

    for (i, (path, clip)) in inputs.iter().zip(clips.iter()).enumerate() {
        let (vw, ox) = match clip.channel.as_str() {
            "L" => (640, 0),
            "R" => (640, 640),
            _ => (1280, 0),
        };
        let next = format!("s{i}");

        if is_audio_only(path) {
            let (bw, bx) = if clip.channel == "R" {
                (640, 640)
            } else if clip.channel == "L" {
                (640, 0)
            } else {
                (1280, 0)
            };
            fc.push_str(&format!(
                "color=c=black:s={bw}x720:r=30:d={dur}[blk{i}];\
                 [{stage}][blk{i}]overlay={bx}:0:repeatlast=1[{next}];"
            ));
        } else {
            fc.push_str(&format!(
                "[{i}:v]scale={vw}:720:force_original_aspect_ratio=decrease,\
                 pad={vw}:720:(ow-iw)/2:(oh-ih)/2,setpts=PTS-STARTPTS[v{i}];\
                 [{stage}][v{i}]overlay={ox}:0:repeatlast=1:eof_action=pass[{next}];"
            ));
        }
        stage = next;
    }

    let n = inputs.len();
    let audio_labels: String = (0..n).map(|i| format!("[{i}:a]")).collect();
    fc.push_str(&format!(
        "{audio_labels}amix=inputs={n}:duration=longest:dropout_transition=0[aout]"
    ));

    let video_map = if let Some(h) = target_height(output_quality) {
        fc.push_str(&format!(";[{stage}]{}[vout]", encode_filter(h)));
        "[vout]"
    } else {
        &format!("[{stage}]")
    };

    args.extend([
        "-filter_complex".to_string(),
        fc.clone(),
        "-map".to_string(),
        video_map.to_string(),
        "-map".to_string(),
        "[aout]".to_string(),
        "-c:v".to_string(),
        "libx264".to_string(),
        "-crf".to_string(),
        "23".to_string(),
    ]);

    job_log::write(&format!("[overlay_merge] filter_complex: {fc}"));

    args.extend([
        "-pix_fmt".to_string(),
        "yuv420p".to_string(),
        "-c:a".to_string(),
        "aac".to_string(),
        "-b:a".to_string(),
        "192k".to_string(),
        output.to_string_lossy().to_string(),
    ]);

    let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
    run_ffmpeg(app, state, &arg_refs, "overlay_merge").await
}

async fn concat_merge(
    app: &AppHandle,
    state: &AppState,
    inputs: &[PathBuf],
    output: &Path,
    output_quality: &str,
) -> Result<(), String> {
    if inputs.len() < 2 {
        return Err("need at least 2 clips".into());
    }

    let list_path = output.with_extension("concat.txt");
    let mut list = String::new();
    for input in inputs {
        let escaped = input.to_string_lossy().replace('\'', "'\\''");
        list.push_str(&format!("file '{escaped}'\n"));
    }
    std::fs::write(&list_path, list).map_err(|e| e.to_string())?;

    let list_arg = list_path.to_string_lossy().to_string();
    let output_arg = output.to_string_lossy().to_string();

    if output_quality == "copy" {
        if run_ffmpeg(
            app,
            state,
            &[
                "-f",
                "concat",
                "-safe",
                "0",
                "-i",
                &list_arg,
                "-c",
                "copy",
                "-y",
                &output_arg,
            ],
            "concat_merge_copy",
        )
        .await
        .is_ok()
        {
            let _ = std::fs::remove_file(&list_path);
            return Ok(());
        }
    }

    let mut args = vec![
        "-f".to_string(),
        "concat".to_string(),
        "-safe".to_string(),
        "0".to_string(),
        "-i".to_string(),
        list_arg,
    ];

    if let Some(h) = target_height(output_quality) {
        args.extend([
            "-vf".to_string(),
            encode_filter(h),
            "-c:v".to_string(),
            "libx264".to_string(),
            "-crf".to_string(),
            "23".to_string(),
            "-c:a".to_string(),
            "aac".to_string(),
            "-b:a".to_string(),
            "192k".to_string(),
        ]);
    } else {
        args.extend([
            "-c:v".to_string(),
            "libx264".to_string(),
            "-c:a".to_string(),
            "aac".to_string(),
        ]);
    }

    args.extend(["-y".to_string(), output_arg]);

    let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
    run_ffmpeg(app, state, &arg_refs, "concat_merge").await?;
    let _ = std::fs::remove_file(list_path);
    Ok(())
}

pub async fn merge_clips(
    app: &AppHandle,
    state: &AppState,
    clips: &[ClipInput],
    work_dir: &Path,
    output: &Path,
    mode: &str,
    output_quality: &str,
) -> Result<PathBuf, String> {
    if clips.len() < 2 {
        return Err("need at least 2 clips".into());
    }

    let overlay = mode == "overlay";
    let audio_out = output_quality == "audio";

    let mut processed = Vec::with_capacity(clips.len());
    for (i, clip) in clips.iter().enumerate() {
        ytdlp::emit_stage(app, "merge", "process");
        let _ = app.emit(
            "job-progress",
            serde_json::json!({
                "step": "merge",
                "message": format!("Обработка {}/{}…", i + 1, clips.len()),
                "percent": 65.0 + 20.0 * i as f32 / clips.len() as f32,
            }),
        );

        let ext = if audio_out {
            "m4a"
        } else if overlay && is_audio_only(&clip.path) {
            "m4a"
        } else {
            "mp4"
        };
        let out = work_dir.join(format!("processed_{i}.{ext}"));
        process_clip(
            app,
            state,
            &clip.path,
            &out,
            &clip.channel,
            &clip.speed,
            overlay,
            audio_out,
        )
        .await?;
        processed.push(out);
    }

    ytdlp::emit_stage(app, "merge", "merge");
    let _ = app.emit(
        "job-progress",
        serde_json::json!({
            "step": "merge",
            "message": "Склейка…",
            "percent": 88.0,
        }),
    );

    if audio_out {
        audio_merge(app, state, &processed, output, overlay).await?;
        return Ok(output.to_path_buf());
    }

    match mode {
        "overlay" => overlay_merge(app, state, clips, &processed, output, output_quality).await?,
        "concat" => concat_merge(app, state, &processed, output, output_quality).await?,
        other => return Err(format!("unknown merge mode: {other}")),
    }

    ytdlp::emit_stage(app, "merge", "save");
    let _ = app.emit(
        "job-progress",
        serde_json::json!({
            "step": "merge",
            "message": "Сохранение…",
            "percent": 98.0,
        }),
    );

    Ok(output.to_path_buf())
}

async fn run_ffmpeg(app: &AppHandle, state: &AppState, args: &[&str], ctx: &str) -> Result<(), String> {
    let cmd_line = job_log::format_cmd("ffmpeg", args);
    job_log::write_app(app, &format!("[{ctx}] start: {cmd_line}"));

    let cmd = app
        .shell()
        .sidecar("ffmpeg")
        .map_err(|_| "ffmpeg sidecar not found, run scripts/fetch-binaries.sh".to_string())?
        .args(args);

    let (mut rx, child) = cmd.spawn().map_err(|e| e.to_string())?;
    state.set_child(Some(child));

    let started = Instant::now();
    let mut stderr_lines: Vec<String> = Vec::new();

    let result = async {
        while let Some(event) = rx.recv().await {
            if state.is_cancelled() {
                return Err("cancelled".into());
            }
            match event {
                CommandEvent::Stderr(line) => {
                    let text = String::from_utf8_lossy(&line);
                    for part in text.lines() {
                        if part.trim().is_empty() {
                            continue;
                        }
                        stderr_lines.push(part.to_string());
                        if stderr_lines.len() > 80 {
                            stderr_lines.remove(0);
                        }
                        job_log::write(&format!("[{ctx}] stderr: {part}"));
                    }
                }
                CommandEvent::Stdout(line) => {
                    let text = String::from_utf8_lossy(&line);
                    for part in text.lines() {
                        if part.trim().is_empty() {
                            continue;
                        }
                        job_log::write(&format!("[{ctx}] stdout: {part}"));
                    }
                }
                CommandEvent::Terminated(payload) => {
                    if payload.code.unwrap_or(1) != 0 {
                        let tail = job_log::fail_tail(&stderr_lines, 12);
                        job_log::write_app(
                            app,
                            &format!(
                                "[{ctx}] failed code={:?} after {}ms",
                                payload.code,
                                started.elapsed().as_millis()
                            ),
                        );
                        return Err(job_log::append_file_note(&format!(
                            "ffmpeg [{ctx}] code {:?}\n{tail}",
                            payload.code
                        )));
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
    .await;

    state.set_child(None);
    if result.is_ok() {
        job_log::write_app(
            app,
            &format!("[{ctx}] ok in {}ms", started.elapsed().as_millis()),
        );
    }
    result
}
