use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use tauri_plugin_shell::process::CommandChild;
use uuid::Uuid;

pub struct AppState {
    pub cancel: Arc<AtomicBool>,
    pub active_job: Mutex<Option<Uuid>>,
    pub child: Mutex<Option<CommandChild>>,
    pub last_merged: Mutex<Option<PathBuf>>,
}

impl AppState {
    pub fn new() -> Self {
        Self {
            cancel: Arc::new(AtomicBool::new(false)),
            active_job: Mutex::new(None),
            child: Mutex::new(None),
            last_merged: Mutex::new(None),
        }
    }

    pub fn reset_cancel(&self) {
        self.cancel.store(false, Ordering::SeqCst);
    }

    pub fn request_cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
        if let Ok(mut guard) = self.child.lock() {
            if let Some(child) = guard.take() {
                let _ = child.kill();
            }
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }

    pub fn set_child(&self, child: Option<CommandChild>) {
        if let Ok(mut guard) = self.child.lock() {
            *guard = child;
        }
    }

    pub fn set_last_merged(&self, path: PathBuf) {
        if let Ok(mut guard) = self.last_merged.lock() {
            *guard = Some(path);
        }
    }

    pub fn get_last_merged(&self) -> Option<PathBuf> {
        self.last_merged.lock().ok().and_then(|g| g.clone())
    }
}

pub fn job_dir(job_id: Uuid) -> PathBuf {
    std::env::temp_dir().join("youtube-merger").join(job_id.to_string())
}
