//! 「今天」的 Tauri 命令：日记 / 待办 / ⌘K 聚合搜索。

use std::sync::Arc;

use tauri::State;

use crate::memo::desktop::MemoHub;
use crate::today::types::{DiaryDay, DiaryEntry, SearchHit, SearchKind, TodoItem};
use crate::today::TodayHub;
use crate::word::desktop::WordHub;

#[tauri::command]
pub fn today_diary_get(
    hub: State<'_, Arc<TodayHub>>,
    day: String,
) -> Result<Option<DiaryEntry>, String> {
    hub.db.diary_get(&day)
}

#[tauri::command]
pub fn today_diary_save(
    hub: State<'_, Arc<TodayHub>>,
    day: String,
    text: String,
) -> Result<Option<DiaryEntry>, String> {
    hub.db.diary_save(&day, &text)
}

#[tauri::command]
pub fn today_diary_week(
    hub: State<'_, Arc<TodayHub>>,
    start: String,
    end: String,
) -> Result<Vec<DiaryDay>, String> {
    hub.db.diary_week(&start, &end)
}

#[tauri::command]
pub fn today_todo_list(
    hub: State<'_, Arc<TodayHub>>,
    day: String,
    carry: Option<bool>,
) -> Result<Vec<TodoItem>, String> {
    hub.db.todo_list(&day, carry.unwrap_or(false))
}

#[tauri::command]
pub fn today_todo_add(
    hub: State<'_, Arc<TodayHub>>,
    day: String,
    text: String,
) -> Result<TodoItem, String> {
    hub.db.todo_add(&day, &text)
}

#[tauri::command]
pub fn today_todo_toggle(
    hub: State<'_, Arc<TodayHub>>,
    id: String,
    done: bool,
) -> Result<TodoItem, String> {
    hub.db.todo_toggle(&id, done)
}

#[tauri::command]
pub fn today_todo_remove(hub: State<'_, Arc<TodayHub>>, id: String) -> Result<(), String> {
    hub.db.todo_remove(&id)
}

/// ⌘K 聚合：日记 / 待办（today.db）+ 备忘（标题/摘要/全文/分段）+ 生词。
#[tauri::command]
pub fn today_search(
    today: State<'_, Arc<TodayHub>>,
    memo: State<'_, Arc<MemoHub>>,
    word: State<'_, Arc<WordHub>>,
    query: String,
) -> Result<Vec<SearchHit>, String> {
    let query = query.trim();
    if query.is_empty() || query.chars().count() > 100 {
        return Ok(Vec::new());
    }

    let mut hits = today.db.search(query, 10)?;

    for hit in memo.db.search(query, 10)? {
        hits.push(SearchHit {
            kind: SearchKind::Memo,
            id: hit.id,
            title: hit.title,
            subtitle: hit.snippet,
            at: hit.at,
        });
    }

    for item in word.list(Some(query))? {
        if item.deleted_at.is_some() {
            continue;
        }
        let subtitle = item
            .first_definition
            .clone()
            .or_else(|| item.pos.clone())
            .unwrap_or_default();
        hits.push(SearchHit {
            kind: SearchKind::Word,
            id: item.word.clone(),
            title: item.word,
            subtitle,
            at: item.updated_at,
        });
    }

    hits.sort_by(|left, right| right.at.cmp(&left.at));
    hits.truncate(30);
    Ok(hits)
}
