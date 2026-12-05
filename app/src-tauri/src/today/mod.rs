//! 「今天」页的桌面本地数据：日记 + 今日待办。
//!
//! 只属于桌面；手机写日记/待办的同步另立。数据落在 `~/.sidekick/today.db`。

pub mod db;
pub mod types;

#[cfg(desktop)]
pub mod desktop;

use std::path::PathBuf;
use std::sync::Arc;

use db::TodayDb;

pub struct TodayHub {
    pub db: Arc<TodayDb>,
    #[allow(dead_code)]
    pub path: PathBuf,
}

impl TodayHub {
    #[cfg(desktop)]
    pub fn new() -> Result<Self, String> {
        let path = crate::app_paths::data_dir().join("today.db");
        let db = Arc::new(TodayDb::open(&path)?);
        Ok(Self { db, path })
    }
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}
