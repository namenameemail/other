const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const MIN_CLIPS = 2;
const CHANNELS = [
  { value: "L", label: "L" },
  { value: "R", label: "R" },
  { value: "Both", label: "Both" },
];
const SPEEDS = [
  { value: "1", label: "×1" },
  { value: "2", label: "×2" },
];

const OUTPUT_DIR_KEY = "youtube-merger-output-dir";
const YOUTUBE_AUTH_KEY = "youtube-merger-youtube-auth";
const YOUTUBE_BROWSER_KEY = "youtube-merger-youtube-browser";

const clipsBody = document.getElementById("clips-body");
const btnAddClip = document.getElementById("btn-add-clip");
const outputDir = document.getElementById("output-dir");
const uploadFilePath = document.getElementById("upload-file-path");
const uploadAuthStatus = document.getElementById("upload-auth-status");
const youtubeLoginCheck = document.getElementById("youtube-login-check");
const oauthClientId = document.getElementById("oauth-client-id");
const oauthClientSecret = document.getElementById("oauth-client-secret");
const probeStatus = document.getElementById("probe-status");
const outputHeightsEl = document.getElementById("output-heights");

const btnPickFolder = document.getElementById("btn-pick-folder");
const btnPickFile = document.getElementById("btn-pick-file");
const btnYoutubeLogin = document.getElementById("btn-youtube-login");
const btnMerge = document.getElementById("btn-merge");
const mergeDoneCheck = document.getElementById("merge-done-check");
const mergeResultRow = document.getElementById("merge-result-row");
const mergeProgress = document.getElementById("merge-progress");
const btnCancelMerge = document.getElementById("btn-cancel-merge");
const btnSaveOAuth = document.getElementById("btn-save-oauth");
const btnLogin = document.getElementById("btn-login");
const btnLogout = document.getElementById("btn-logout");
const btnUpload = document.getElementById("btn-upload");
const btnCancelUpload = document.getElementById("btn-cancel-upload");

const mergeProgressMsg = document.getElementById("merge-progress-msg");
const mergeProgressBar = document.getElementById("merge-progress-bar");
const mergeResult = document.getElementById("merge-result");
const mergeError = document.getElementById("merge-error");
const mergeLog = document.getElementById("merge-log");
const mergeLogPath = document.getElementById("merge-log-path");

const uploadProgressStep = document.getElementById("upload-progress-step");
const uploadProgressMsg = document.getElementById("upload-progress-msg");
const uploadProgressBar = document.getElementById("upload-progress-bar");
const uploadResult = document.getElementById("upload-result");
const uploadError = document.getElementById("upload-error");

let nextClipId = 1;
let clips = [];
let selectedOutput = null;
let mergeRunning = false;
let uploadRunning = false;
const stageTimers = new Map();

function stopStageStatus(el) {
  const timer = stageTimers.get(el);
  if (timer) {
    clearInterval(timer);
    stageTimers.delete(el);
  }
  if (el) el.classList.remove("stage-active");
}

function setStageStatus(el, text, animate = true) {
  if (!el) return;
  stopStageStatus(el);
  if (!text) {
    el.textContent = "";
    return;
  }
  el.classList.add("stage-active");
  if (!animate) {
    el.textContent = text;
    return;
  }
  const base = text.replace(/\.+$/, "");
  let dot = 0;
  el.textContent = `${base}.`;
  const timer = setInterval(() => {
    dot = (dot + 1) % 3;
    el.textContent = base + ".".repeat(dot + 1);
  }, 450);
  stageTimers.set(el, timer);
}

function createClip(index = 0) {
  return {
    id: nextClipId++,
    probe: null,
    selectedQuality: null,
    channel: index === 0 ? "L" : index === 1 ? "R" : "Both",
    speed: "1",
    probeSeq: 0,
    probeTimer: null,
  };
}

function loadOutputDir() {
  const saved = localStorage.getItem(OUTPUT_DIR_KEY);
  if (saved) outputDir.value = saved;
}

function saveOutputDir(path) {
  localStorage.setItem(OUTPUT_DIR_KEY, path);
}

function isYoutubeLoggedIn() {
  return localStorage.getItem(YOUTUBE_AUTH_KEY) === "1";
}

function youtubeBrowser() {
  return localStorage.getItem(YOUTUBE_BROWSER_KEY) || "chrome";
}

function setYoutubeLoggedIn(browser) {
  if (browser) {
    localStorage.setItem(YOUTUBE_AUTH_KEY, "1");
    localStorage.setItem(YOUTUBE_BROWSER_KEY, browser);
  } else {
    localStorage.removeItem(YOUTUBE_AUTH_KEY);
    localStorage.removeItem(YOUTUBE_BROWSER_KEY);
  }
  refreshMergeAuth();
}

function downloadAuthOptions() {
  return {
    use_browser_auth: isYoutubeLoggedIn(),
    browser: youtubeBrowser(),
  };
}

function probeAuthOptions() {
  return {
    use_browser_auth: isYoutubeLoggedIn(),
    browser: youtubeBrowser(),
  };
}

function showMergeResult(text, done) {
  mergeResult.textContent = text;
  if (!mergeResultRow) return;
  mergeResultRow.classList.toggle("visible", Boolean(text));
  if (mergeDoneCheck) {
    if (done) {
      mergeDoneCheck.textContent = "✓";
      mergeDoneCheck.hidden = false;
      mergeDoneCheck.removeAttribute("aria-hidden");
    } else {
      mergeDoneCheck.textContent = "";
      mergeDoneCheck.hidden = true;
      mergeDoneCheck.setAttribute("aria-hidden", "true");
    }
  }
}

function refreshMergeAuth() {
  if (!btnYoutubeLogin) return;
  if (isYoutubeLoggedIn()) {
    btnYoutubeLogin.classList.add("logged-in");
    if (youtubeLoginCheck) {
      youtubeLoginCheck.textContent = "✓";
      youtubeLoginCheck.removeAttribute("aria-hidden");
    }
  } else {
    btnYoutubeLogin.classList.remove("logged-in");
    if (youtubeLoginCheck) {
      youtubeLoginCheck.textContent = "";
      youtubeLoginCheck.setAttribute("aria-hidden", "true");
    }
  }
  btnYoutubeLogin.title = "";
}

function clipVerifyUrls() {
  return clips
    .map((c) => (c.url || "").trim())
    .filter((url) => looksLikeYoutube(url));
}

function looksLikeYoutube(url) {
  return /youtube\.com|youtu\.be/.test(url);
}

function defaultQuality(probe) {
  if (probe.heights.length) return String(probe.heights[0]);
  return "audio";
}

function qualityValid(probe, quality) {
  if (quality === "audio") return true;
  return probe.heights.includes(Number(quality));
}

function renderChips(container, options, selected, onSelect) {
  container.innerHTML = "";
  for (const opt of options) {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "quality-chip";
    btn.textContent = opt.label;
    if (opt.value === selected) btn.classList.add("active");
    btn.onclick = () => onSelect(opt.value);
    container.appendChild(btn);
  }
}

function renderQualityChips(container, probe, selected, onSelect) {
  container.innerHTML = "";
  for (const h of probe.heights) {
    const value = String(h);
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "quality-chip";
    btn.textContent = `${h}p`;
    if (value === selected) btn.classList.add("active");
    btn.onclick = () => onSelect(value);
    container.appendChild(btn);
  }
  const audioBtn = document.createElement("button");
  audioBtn.type = "button";
  audioBtn.className = "quality-chip";
  audioBtn.textContent = "Аудио";
  if (selected === "audio") audioBtn.classList.add("active");
  audioBtn.onclick = () => onSelect("audio");
  container.appendChild(audioBtn);
}

function outputOptions() {
  if (clips.length < MIN_CLIPS) return null;
  if (!clips.every((c) => c.probe && c.selectedQuality)) return null;

  const qualities = clips.map((c) => c.selectedQuality);
  if (qualities.every((q) => q === "audio")) {
    return [
      { value: "copy", label: "Без перекодирования" },
      { value: "audio", label: "Аудио (mp3)" },
    ];
  }
  if (qualities.some((q) => q === "audio")) {
    const videoQs = qualities.filter((q) => q !== "audio").map((q) => parseInt(q, 10));
    const cap = Math.min(...videoQs);
    return [
      { value: String(cap), label: `${cap}p` },
      { value: "audio", label: "Аудио (mp3)" },
    ];
  }
  const cap = Math.min(...qualities.map((q) => parseInt(q, 10)));
  const heights = [
    ...new Set(clips.flatMap((c) => c.probe.heights).filter((h) => h <= cap)),
  ].sort((a, b) => b - a);
  const options = [{ value: "copy", label: "Без перекодирования" }];
  for (const h of heights) {
    options.push({ value: String(h), label: `${h}p` });
  }
  options.push({ value: "audio", label: "Аудио (mp3)" });
  return options;
}

function refreshOutputUi() {
  const options = outputOptions();
  if (!options) {
    outputHeightsEl.innerHTML = "";
    selectedOutput = null;
    return;
  }
  if (!options.some((o) => o.value === selectedOutput)) {
    selectedOutput = options[0].value;
  }
  renderChips(outputHeightsEl, options, selectedOutput, (value) => {
    selectedOutput = value;
    refreshOutputUi();
  });
}

function refreshClipRow(clip) {
  const qualitiesEl = document.querySelector(`[data-qualities="${clip.id}"]`);
  if (!qualitiesEl) return;

  if (!clip.probe) {
    qualitiesEl.innerHTML = "";
    return;
  }
  if (!clip.selectedQuality || !qualityValid(clip.probe, clip.selectedQuality)) {
    clip.selectedQuality = defaultQuality(clip.probe);
  }
  renderQualityChips(qualitiesEl, clip.probe, clip.selectedQuality, (value) => {
    clip.selectedQuality = value;
    refreshClipRow(clip);
    refreshOutputUi();
  });
}

function renderClipsTable() {
  clipsBody.innerHTML = "";
  clips.forEach((clip, index) => {
    const mainRow = document.createElement("tr");
    mainRow.innerHTML = `
      <td>${index + 1}</td>
      <td><input type="url" data-url="${clip.id}" placeholder="https://youtube.com/watch?v=…" /></td>
      <td><div class="chip-group" data-channel="${clip.id}"></div></td>
      <td><div class="chip-group" data-speed="${clip.id}"></div></td>
      <td><button type="button" class="secondary btn-icon" data-remove="${clip.id}">×</button></td>
    `;

    const subRow = document.createElement("tr");
    subRow.className = "quality-subrow";
    subRow.innerHTML = `
      <td></td>
      <td colspan="4">
        <p class="hint chip-hint">Качество</p>
        <div class="quality-row selectable" data-qualities="${clip.id}"></div>
      </td>
    `;

    clipsBody.appendChild(mainRow);
    clipsBody.appendChild(subRow);

    const urlInput = mainRow.querySelector(`[data-url="${clip.id}"]`);
    urlInput.value = clip.url || "";
    urlInput.addEventListener("input", () => {
      clip.url = urlInput.value;
      scheduleProbe(clip);
    });

    const channelEl = mainRow.querySelector(`[data-channel="${clip.id}"]`);
    const refreshChannel = () => {
      renderChips(channelEl, CHANNELS, clip.channel, (value) => {
        clip.channel = value;
        refreshChannel();
      });
    };
    refreshChannel();

    const speedEl = mainRow.querySelector(`[data-speed="${clip.id}"]`);
    const refreshSpeed = () => {
      renderChips(speedEl, SPEEDS, clip.speed, (value) => {
        clip.speed = value;
        refreshSpeed();
      });
    };
    refreshSpeed();

    const removeBtn = mainRow.querySelector(`[data-remove="${clip.id}"]`);
    removeBtn.disabled = clips.length <= MIN_CLIPS || mergeRunning;
    removeBtn.addEventListener("click", () => {
      if (clips.length <= MIN_CLIPS) return;
      clearTimeout(clip.probeTimer);
      clips = clips.filter((c) => c.id !== clip.id);
      renderClipsTable();
    });

    refreshClipRow(clip);
  });

  btnAddClip.disabled = mergeRunning;
  refreshOutputUi();
}

function clearClipProbe(clip) {
  clip.probe = null;
  clip.probedUrl = null;
  clip.selectedQuality = null;
  refreshClipRow(clip);
  refreshOutputUi();
}

async function probeClip(clip) {
  const input = document.querySelector(`[data-url="${clip.id}"]`);
  const qualitiesEl = document.querySelector(`[data-qualities="${clip.id}"]`);
  if (!input || !qualitiesEl) return;

  const url = input.value.trim();

  if (!url || !looksLikeYoutube(url)) {
    clip.url = url;
    clearClipProbe(clip);
    return;
  }

  if (clip.probe && clip.probedUrl === url) {
    clip.url = url;
    refreshClipRow(clip);
    return;
  }

  clip.url = url;
  clip.probeSeq += 1;
  const seq = clip.probeSeq;
  qualitiesEl.innerHTML = "";
  probeStatus.textContent = "";
  setStageStatus(probeStatus, "Проверка качества");

  try {
    const probe = await invoke("probe_video", { url, auth: probeAuthOptions() });
    if (seq !== clip.probeSeq) return;
    clip.probe = probe;
    clip.probedUrl = url;
    stopStageStatus(probeStatus);
    probeStatus.textContent = "";
    refreshClipRow(clip);
    refreshOutputUi();
  } catch (e) {
    if (seq !== clip.probeSeq) return;
    clearClipProbe(clip);
    stopStageStatus(probeStatus);
    probeStatus.textContent = String(e);
  }
}

function scheduleProbe(clip) {
  const input = document.querySelector(`[data-url="${clip.id}"]`);
  const url = input?.value.trim() || "";
  if (clip.probe && clip.probedUrl === url) return;

  clearTimeout(clip.probeTimer);
  clip.probeTimer = setTimeout(() => probeClip(clip), 600);
}

function scheduleAllProbes() {
  for (const clip of clips) {
    scheduleProbe(clip);
  }
}

function setMergeRunning(value) {
  mergeRunning = value;
  btnMerge.disabled = value;
  btnCancelMerge.disabled = !value;
  btnPickFolder.disabled = value;
  if (btnYoutubeLogin) btnYoutubeLogin.disabled = value;
  btnAddClip.disabled = value;
  if (mergeProgress) {
    mergeProgress.classList.toggle("active", value);
  }
  if (value) {
    showMergeResult("", false);
    mergeProgressBar.value = 0;
    setStageStatus(mergeProgressMsg, "Начало");
  } else {
    stopStageStatus(mergeProgressMsg);
  }
  renderClipsTable();
}

function setUploadRunning(value) {
  uploadRunning = value;
  btnUpload.disabled = value;
  btnCancelUpload.disabled = !value;
  btnSaveOAuth.disabled = value;
  btnLogin.disabled = value;
  btnLogout.disabled = value;
  btnPickFile.disabled = value;
}

function appendMergeLog(line) {
  if (!mergeLog) return;
  mergeLog.textContent += `${line}\n`;
  mergeLog.scrollTop = mergeLog.scrollHeight;
}

function clearMergeLog() {
  if (mergeLog) mergeLog.textContent = "";
}

async function refreshMergeLogPath() {
  try {
    const path = await invoke("get_merger_log_path");
    if (mergeLogPath) mergeLogPath.textContent = path;
  } catch {
    if (mergeLogPath) mergeLogPath.textContent = "";
  }
}

async function loadMergeLogTail() {
  try {
    const tail = await invoke("get_merger_log_tail", { lines: 120 });
    if (mergeLog) mergeLog.textContent = tail || "";
  } catch {
    clearMergeLog();
  }
}

function clearMergeOutput() {
  showMergeResult("", false);
  mergeError.textContent = "";
  stopStageStatus(probeStatus);
  stopStageStatus(mergeProgressMsg);
  probeStatus.textContent = "";
  mergeProgressMsg.textContent = "";
  mergeProgressBar.value = 0;
  if (mergeProgress) mergeProgress.classList.remove("active");
  clearMergeLog();
}

function clearUploadOutput() {
  uploadResult.textContent = "";
  uploadError.textContent = "";
  uploadProgressStep.textContent = "";
  uploadProgressMsg.textContent = "";
  uploadProgressBar.value = 0;
}

async function loadOAuthSettings() {
  const settings = await invoke("get_oauth_settings_cmd");
  oauthClientId.value = settings.client_id || "";
  oauthClientSecret.value = settings.client_secret || "";
}

async function refreshUploadAuth() {
  const status = await invoke("auth_status_cmd");
  if (status.logged_in) {
    uploadAuthStatus.textContent = status.channel_title
      ? `Вход выполнен: ${status.channel_title}`
      : "Вход выполнен";
  } else if (status.oauth_configured) {
    uploadAuthStatus.textContent = "";
  } else {
    uploadAuthStatus.textContent = "Перед первым входом откройте настройку Google OAuth ниже.";
  }
}

async function refreshLastMerged() {
  const path = await invoke("get_last_merged");
  if (path) {
    uploadFilePath.value = path;
  }
}

btnAddClip.addEventListener("click", () => {
  clips.push(createClip(clips.length));
  renderClipsTable();
});

btnPickFolder.addEventListener("click", async () => {
  try {
    const folder = await invoke("pick_output_folder");
    if (folder) {
      outputDir.value = folder;
      saveOutputDir(folder);
    }
  } catch (e) {
    mergeError.textContent = String(e);
  }
});

btnPickFile.addEventListener("click", async () => {
  try {
    const file = await invoke("pick_video_file");
    if (file) uploadFilePath.value = file;
  } catch (e) {
    uploadError.textContent = String(e);
  }
});

btnYoutubeLogin.addEventListener("click", async () => {
  clearMergeOutput();
  setMergeRunning(true);
  setStageStatus(probeStatus, "Проверка сессии");
  try {
    const res = await invoke("start_youtube_login", {
      verifyUrls: clipVerifyUrls(),
    });
    if (res.status === "ok") {
      setYoutubeLoggedIn(res.browser);
      stopStageStatus(probeStatus);
      probeStatus.textContent = "";
      showMergeResult(`Вход выполнен (${res.browser})`, false);
      scheduleAllProbes();
    } else {
      setStageStatus(probeStatus, res.message);
      if (btnYoutubeLogin) btnYoutubeLogin.title = res.message;
    }
  } catch (e) {
    setYoutubeLoggedIn(null);
    stopStageStatus(probeStatus);
    mergeError.textContent = String(e);
    loadMergeLogTail();
  } finally {
    setMergeRunning(false);
    if (isYoutubeLoggedIn()) refreshMergeAuth();
  }
});

btnMerge.addEventListener("click", async () => {
  clearMergeOutput();
  const dir = outputDir.value.trim();

  if (clips.length < MIN_CLIPS) {
    mergeError.textContent = "Нужно минимум 2 видео";
    return;
  }

  const payloadClips = [];
  for (const clip of clips) {
    const input = document.querySelector(`[data-url="${clip.id}"]`);
    const url = input?.value.trim() || "";
    if (!url) {
      mergeError.textContent = "Заполните URL во всех строках";
      return;
    }
    if (!clip.selectedQuality) {
      mergeError.textContent = "Выберите качество для каждого видео";
      return;
    }
    payloadClips.push({
      url,
      download_quality: clip.selectedQuality,
      channel: clip.channel,
      speed: clip.speed,
    });
  }

  if (!dir) {
    mergeError.textContent = "Выберите папку для сохранения";
    return;
  }
  if (!selectedOutput) {
    mergeError.textContent = "Выберите качество результата";
    return;
  }

  setMergeRunning(true);
  try {
    const result = await invoke("run_merge", {
      request: {
        clips: payloadClips,
        output_dir: dir,
        download: downloadAuthOptions(),
        merge_mode: "overlay",
        output_quality: selectedOutput,
      },
    });
    showMergeResult(`Готово: ${result.output_path}`, true);
    uploadFilePath.value = result.output_path;
    mergeProgressBar.value = 100;
    stopStageStatus(mergeProgressMsg);
    mergeProgressMsg.textContent = "Готово";
  } catch (e) {
    mergeError.textContent = String(e);
    showMergeResult("", false);
    loadMergeLogTail();
  } finally {
    setMergeRunning(false);
  }
});

btnCancelMerge.addEventListener("click", async () => {
  try {
    await invoke("cancel_job");
    mergeProgressMsg.textContent = "Отмена…";
  } catch (e) {
    mergeError.textContent = String(e);
  }
});

btnSaveOAuth.addEventListener("click", async () => {
  clearUploadOutput();
  try {
    await invoke("save_oauth_settings_cmd", {
      config: {
        client_id: oauthClientId.value.trim(),
        client_secret: oauthClientSecret.value.trim(),
      },
    });
    await refreshUploadAuth();
  } catch (e) {
    uploadError.textContent = String(e);
  }
});

btnLogin.addEventListener("click", async () => {
  clearUploadOutput();
  uploadAuthStatus.textContent = "Откроется браузер для входа…";
  try {
    const settings = await invoke("get_oauth_settings_cmd");
    if (!settings.configured) {
      uploadError.textContent = "Сначала сохраните Client ID и Secret в настройке ниже.";
      uploadAuthStatus.textContent = "";
      return;
    }
    await invoke("auth_login");
    await refreshUploadAuth();
  } catch (e) {
    uploadError.textContent = String(e);
    await refreshUploadAuth();
  }
});

btnLogout.addEventListener("click", async () => {
  try {
    await invoke("auth_logout");
    await refreshUploadAuth();
  } catch (e) {
    uploadError.textContent = String(e);
  }
});

btnUpload.addEventListener("click", async () => {
  clearUploadOutput();
  const filePath = uploadFilePath.value.trim();
  if (!filePath) {
    uploadError.textContent = "Выберите файл для загрузки";
    return;
  }

  setUploadRunning(true);
  try {
    const result = await invoke("run_upload", {
      request: {
        file_path: filePath,
        metadata: {
          title: document.getElementById("title").value.trim() || "Merged video",
          description: document.getElementById("description").value,
          privacy: document.getElementById("privacy").value,
        },
      },
    });
    uploadResult.innerHTML = `Загружено: <a href="${result.video_url}">${result.video_url}</a>`;
  } catch (e) {
    uploadError.textContent = String(e);
  } finally {
    setUploadRunning(false);
  }
});

btnCancelUpload.addEventListener("click", async () => {
  try {
    await invoke("cancel_job");
    uploadProgressMsg.textContent = "Отмена…";
  } catch (e) {
    uploadError.textContent = String(e);
  }
});

listen("job-progress", (event) => {
  const { step, message, percent } = event.payload;
  if (step === "upload") {
    uploadProgressStep.textContent = step || "";
    uploadProgressMsg.textContent = message || "";
    if (typeof percent === "number") {
      uploadProgressBar.value = Math.min(100, Math.max(0, percent));
    }
    return;
  }
  if (!mergeRunning) return;
  if (typeof percent === "number") {
    mergeProgressBar.value = Math.min(100, Math.max(0, percent));
  }
  if (message === "Готово" && percent === 100) {
    stopStageStatus(mergeProgressMsg);
    mergeProgressMsg.textContent = message;
  }
});

listen("job-stage", (event) => {
  const { context, message } = event.payload;
  if (!message) return;
  if (context === "probe") {
    if (message === "Готово") {
      stopStageStatus(probeStatus);
      probeStatus.textContent = "";
    } else {
      setStageStatus(probeStatus, message);
    }
    return;
  }
  if (context === "login" && mergeRunning) {
    setStageStatus(probeStatus, message);
    if (btnYoutubeLogin) btnYoutubeLogin.title = message;
    return;
  }
  if (context === "merge" && mergeRunning) {
    if (message === "Готово") {
      stopStageStatus(mergeProgressMsg);
      mergeProgressMsg.textContent = message;
    } else {
      setStageStatus(mergeProgressMsg, message);
    }
  }
});

listen("job-log", (event) => {
  appendMergeLog(event.payload.message || "");
});

listen("youtube-login-progress", (event) => {
  if (!mergeRunning) return;
  const message = event.payload || "";
  if (message) setStageStatus(probeStatus, message);
  if (btnYoutubeLogin) btnYoutubeLogin.title = message;
});

refreshMergeLogPath();
loadMergeLogTail();

clips = [createClip(0), createClip(1)];
loadOutputDir();
refreshMergeAuth();
renderClipsTable();

loadOAuthSettings()
  .then(refreshUploadAuth)
  .then(refreshLastMerged)
  .catch((e) => {
    uploadError.textContent = String(e);
  });

invoke("check_sidecars")
  .then((s) => {
    if (!s.ytdlp || !s.ffmpeg) {
      mergeError.textContent = "Sidecars не найдены. Запусти: npm run setup";
    }
  })
  .catch(() => {});
