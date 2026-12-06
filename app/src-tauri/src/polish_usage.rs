//! 语音整理的本地用量与费用估算。
//!
//! 只记每日汇总（次数、输入/输出 token、人民币微元），不记正文、提示词、模型响应。
//! 价格用 `polish::MODELS` 的北京原价；自定义模型只记 token，金额记 0 并计入未计价次数。

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use chrono::{Duration, Local, NaiveDate};
use serde::{Deserialize, Serialize};

use crate::app_paths;
use crate::polish::MODELS;

const USAGE_VERSION: u32 = 1;
const MAX_DAYS: usize = 400;

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PolishUsageSummary {
    pub sessions: u64,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub total_tokens: u64,
    pub cost_cny_micros: u64,
    /// 自定义/未知模型没有价格，只记 token 不估金额。
    pub unpriced_sessions: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PolishUsageDay {
    pub date: String,
    pub sessions: u64,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub total_tokens: u64,
    pub cost_cny_micros: u64,
    #[serde(default)]
    pub unpriced_sessions: u64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PolishUsageStats {
    pub today: PolishUsageSummary,
    pub last7_days: PolishUsageSummary,
    pub last30_days: PolishUsageSummary,
    pub last365_days: PolishUsageSummary,
    pub price_note: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UsageData {
    version: u32,
    days: BTreeMap<String, PolishUsageDay>,
}

impl Default for UsageData {
    fn default() -> Self {
        Self {
            version: USAGE_VERSION,
            days: BTreeMap::new(),
        }
    }
}

/// 价格 / 百万 token × token 数 = 人民币微元。
pub fn cost_micros(model: &str, input_tokens: u64, output_tokens: u64) -> Option<u64> {
    let info = MODELS.iter().find(|item| item.id == model)?;
    let cost = input_tokens as f64 * info.input_cny_per_m
        + output_tokens as f64 * info.output_cny_per_m;
    Some(cost.round().max(0.0) as u64)
}

fn data_path() -> PathBuf {
    app_paths::data_dir().join("polish_usage.json")
}

fn load() -> UsageData {
    let path = data_path();
    let Ok(text) = fs::read_to_string(&path) else {
        return UsageData::default();
    };
    match serde_json::from_str::<UsageData>(&text) {
        Ok(mut data) => {
            data.version = USAGE_VERSION;
            while data.days.len() > MAX_DAYS {
                let Some(oldest) = data.days.keys().next().cloned() else {
                    break;
                };
                data.days.remove(&oldest);
            }
            data
        }
        Err(error) => {
            eprintln!("[polish-usage] 读取 {path:?} 失败，使用空账本: {error}");
            UsageData::default()
        }
    }
}

fn persist(data: &UsageData) -> Result<(), String> {
    let path = data_path();
    app_paths::ensure_parent(&path).map_err(|error| format!("创建目录失败: {error}"))?;
    let bytes =
        serde_json::to_vec_pretty(data).map_err(|error| format!("序列化账本失败: {error}"))?;
    let temp = path.with_extension("json.tmp");
    fs::write(&temp, bytes).map_err(|error| format!("写入账本失败: {error}"))?;
    crate::asr_config::set_private_permissions(&temp);
    fs::rename(&temp, &path).map_err(|error| format!("保存账本失败: {error}"))
}

fn today_string() -> String {
    Local::now().format("%Y-%m-%d").to_string()
}

fn summarize(data: &UsageData, days: i64) -> PolishUsageSummary {
    let today = Local::now().date_naive();
    let start = today - Duration::days(days.saturating_sub(1).max(0));
    let mut summary = PolishUsageSummary::default();
    for (key, day) in &data.days {
        let Ok(date) = NaiveDate::parse_from_str(key, "%Y-%m-%d") else {
            continue;
        };
        if date < start || date > today {
            continue;
        }
        summary.sessions += day.sessions;
        summary.input_tokens += day.input_tokens;
        summary.output_tokens += day.output_tokens;
        summary.total_tokens += day.total_tokens;
        summary.cost_cny_micros += day.cost_cny_micros;
        summary.unpriced_sessions += day.unpriced_sessions;
    }
    summary
}

fn snapshot(data: &UsageData) -> PolishUsageStats {
    PolishUsageStats {
        today: summarize(data, 1),
        last7_days: summarize(data, 7),
        last30_days: summarize(data, 30),
        last365_days: summarize(data, 365),
        price_note: "按百炼华北2（北京）原价估算；自定义模型只记 token，不计金额。实际以百炼账单为准。"
            .to_string(),
    }
}

pub fn record(model: &str, input_tokens: u64, output_tokens: u64) {
    if input_tokens == 0 && output_tokens == 0 {
        return;
    }
    let total = input_tokens.saturating_add(output_tokens);
    let cost = cost_micros(model, input_tokens, output_tokens);
    let date = today_string();
    let mut data = store().lock().unwrap();
    let day = data.days.entry(date.clone()).or_insert_with(|| PolishUsageDay {
        date,
        ..PolishUsageDay::default()
    });
    day.sessions += 1;
    day.input_tokens += input_tokens;
    day.output_tokens += output_tokens;
    day.total_tokens += total;
    match cost {
        Some(cost) => day.cost_cny_micros += cost,
        None => day.unpriced_sessions += 1,
    }
    while data.days.len() > MAX_DAYS {
        let Some(oldest) = data.days.keys().next().cloned() else {
            break;
        };
        data.days.remove(&oldest);
    }
    if let Err(error) = persist(&data) {
        eprintln!("[polish-usage] {error}");
    }
}

fn store() -> &'static Mutex<UsageData> {
    static STORE: OnceLock<Mutex<UsageData>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(load()))
}

#[tauri::command]
pub fn polish_usage_stats() -> PolishUsageStats {
    snapshot(&store().lock().unwrap())
}

#[tauri::command]
pub fn polish_usage_clear() -> PolishUsageStats {
    let mut data = store().lock().unwrap();
    *data = UsageData::default();
    if let Err(error) = persist(&data) {
        eprintln!("[polish-usage] {error}");
    }
    snapshot(&data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cost_uses_model_price_per_million() {
        assert_eq!(cost_micros("qwen3.8-flash", 200, 200), Some(700));
        assert_eq!(cost_micros("qwen3.7-flash", 200, 200), Some(200));
        assert_eq!(cost_micros("qwen4-max", 200, 200), Some(8_000));
    }

    #[test]
    fn unknown_model_has_no_price() {
        assert_eq!(cost_micros("my-custom-model", 200, 200), None);
    }

    #[test]
    fn summary_accumulates_today() {
        let mut data = UsageData::default();
        let today = today_string();
        data.days.insert(
            today,
            PolishUsageDay {
                date: today_string(),
                sessions: 2,
                input_tokens: 300,
                output_tokens: 200,
                total_tokens: 500,
                cost_cny_micros: 900,
                unpriced_sessions: 1,
            },
        );
        let summary = summarize(&data, 1);
        assert_eq!(summary.sessions, 2);
        assert_eq!(summary.total_tokens, 500);
        assert_eq!(summary.cost_cny_micros, 900);
        assert_eq!(summary.unpriced_sessions, 1);
    }
}
