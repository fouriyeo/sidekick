//! `today.db`：日记一天一条，待办按天归属；单连接 + 锁，和 memo/word 同一套路。

use std::path::Path;
use std::sync::Mutex;

use rusqlite::{params, Connection, OptionalExtension};

use crate::today::types::{DiaryDay, DiaryEntry, SearchHit, SearchKind, TodoItem};
use crate::today::now_ms;

pub struct TodayDb {
    conn: Mutex<Connection>,
}

const SCHEMA: &str = r#"
CREATE TABLE IF NOT EXISTS diary (
    day TEXT PRIMARY KEY,
    text TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS todos (
    id TEXT PRIMARY KEY,
    text TEXT NOT NULL,
    done INTEGER NOT NULL DEFAULT 0,
    day TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    done_at INTEGER,
    carried_from TEXT
);
CREATE INDEX IF NOT EXISTS todos_day ON todos(day, done, created_at);
"#;

impl TodayDb {
    pub fn open(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|error| format!("创建数据目录失败: {error}"))?;
        }
        let conn = Connection::open(path).map_err(|error| format!("打开今天库失败: {error}"))?;
        let db = Self::from_conn(conn)?;
        let _ = std::fs::set_permissions(path, std::os::unix::fs::PermissionsExt::from_mode(0o600));
        Ok(db)
    }

    #[cfg(test)]
    pub fn open_memory() -> Result<Self, String> {
        let conn = Connection::open_in_memory().map_err(|error| error.to_string())?;
        Self::from_conn(conn)
    }

    fn from_conn(conn: Connection) -> Result<Self, String> {
        conn.busy_timeout(std::time::Duration::from_secs(3))
            .map_err(|error| error.to_string())?;
        conn.pragma_update(None, "journal_mode", "WAL")
            .map_err(|error| error.to_string())?;
        conn.execute_batch(SCHEMA)
            .map_err(|error| format!("初始化今天库失败: {error}"))?;
        conn.pragma_update(None, "user_version", 1)
            .map_err(|error| error.to_string())?;
        Ok(Self { conn: Mutex::new(conn) })
    }

    fn lock(&self) -> Result<std::sync::MutexGuard<'_, Connection>, String> {
        self.conn.lock().map_err(|_| "今天库锁被污染".to_string())
    }

    // ── 日记 ────────────────────────────────────────────────────────────

    pub fn diary_get(&self, day: &str) -> Result<Option<DiaryEntry>, String> {
        let conn = self.lock()?;
        conn.query_row(
            "SELECT day, text, updated_at FROM diary WHERE day = ?1",
            params![day],
            |row| {
                Ok(DiaryEntry {
                    day: row.get(0)?,
                    text: row.get(1)?,
                    updated_at: row.get(2)?,
                })
            },
        )
        .optional()
        .map_err(|error| format!("读取日记失败: {error}"))
    }

    /// 空文本等于删除这一天的日记；返回 None。
    pub fn diary_save(&self, day: &str, text: &str) -> Result<Option<DiaryEntry>, String> {
        let day = day.trim();
        if day.is_empty() {
            return Err("缺少日期".into());
        }
        let text = text.trim();
        if text.chars().count() > 10_000 {
            return Err("日记最多 10000 字".into());
        }
        let conn = self.lock()?;
        if text.is_empty() {
            conn.execute("DELETE FROM diary WHERE day = ?1", params![day])
                .map_err(|error| format!("清空日记失败: {error}"))?;
            return Ok(None);
        }
        let updated_at = now_ms();
        conn.execute(
            "INSERT INTO diary (day, text, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(day) DO UPDATE SET text = excluded.text, updated_at = excluded.updated_at",
            params![day, text, updated_at],
        )
        .map_err(|error| format!("保存日记失败: {error}"))?;
        Ok(Some(DiaryEntry {
            day: day.to_string(),
            text: text.to_string(),
            updated_at,
        }))
    }

    pub fn diary_week(&self, start: &str, end: &str) -> Result<Vec<DiaryDay>, String> {
        let conn = self.lock()?;
        let mut stmt = conn
            .prepare(
                "SELECT day, updated_at FROM diary
                 WHERE day >= ?1 AND day <= ?2 ORDER BY day",
            )
            .map_err(|error| error.to_string())?;
        let rows = stmt
            .query_map(params![start, end], |row| {
                Ok(DiaryDay {
                    day: row.get(0)?,
                    has_entry: true,
                    updated_at: Some(row.get(1)?),
                })
            })
            .map_err(|error| error.to_string())?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| error.to_string())
    }

    // ── 待办 ────────────────────────────────────────────────────────────

    /// 把今天之前的未完成项迁到今天；已完成项留在原日期。
    fn carry_over(&self, day: &str) -> Result<(), String> {
        let conn = self.lock()?;
        conn.execute(
            "UPDATE todos SET carried_from = day, day = ?1 WHERE done = 0 AND day < ?1",
            params![day],
        )
        .map_err(|error| format!("整理昨日待办失败: {error}"))?;
        Ok(())
    }

    /// `carry` 只在查看「今天」时为 true：把更早的未完成项迁移到这一天。
    /// 浏览历史日期（日记页）必须传 false，不能改写历史待办。
    pub fn todo_list(&self, day: &str, carry: bool) -> Result<Vec<TodoItem>, String> {
        let day = day.trim();
        if day.is_empty() {
            return Err("缺少日期".into());
        }
        if carry {
            self.carry_over(day)?;
        }
        let conn = self.lock()?;
        let mut stmt = conn
            .prepare(
                "SELECT id, text, done, day, created_at, done_at, carried_from
                 FROM todos WHERE day = ?1 ORDER BY done ASC, created_at ASC",
            )
            .map_err(|error| error.to_string())?;
        let rows = stmt
            .query_map(params![day], todo_from_row)
            .map_err(|error| error.to_string())?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| error.to_string())
    }

    pub fn todo_add(&self, day: &str, text: &str) -> Result<TodoItem, String> {
        let day = day.trim();
        if day.is_empty() {
            return Err("缺少日期".into());
        }
        let text = text.trim();
        if text.is_empty() {
            return Err("待办内容不能为空".into());
        }
        if text.chars().count() > 200 {
            return Err("待办最多 200 字".into());
        }
        let id = uuid::Uuid::new_v4().to_string();
        let created_at = now_ms();
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO todos (id, text, done, day, created_at) VALUES (?1, ?2, 0, ?3, ?4)",
            params![id, text, day, created_at],
        )
        .map_err(|error| format!("添加待办失败: {error}"))?;
        Ok(TodoItem {
            id,
            text: text.to_string(),
            done: false,
            day: day.to_string(),
            created_at,
            done_at: None,
            carried_from: None,
        })
    }

    pub fn todo_toggle(&self, id: &str, done: bool) -> Result<TodoItem, String> {
        let conn = self.lock()?;
        let changed = conn
            .execute(
                "UPDATE todos SET done = ?1, done_at = ?2 WHERE id = ?3",
                params![if done { 1 } else { 0 }, if done { Some(now_ms()) } else { None }, id],
            )
            .map_err(|error| format!("更新待办失败: {error}"))?;
        if changed == 0 {
            return Err("待办不存在".into());
        }
        conn.query_row(
            "SELECT id, text, done, day, created_at, done_at, carried_from FROM todos WHERE id = ?1",
            params![id],
            todo_from_row,
        )
        .map_err(|error| format!("读取待办失败: {error}"))
    }

    pub fn todo_remove(&self, id: &str) -> Result<(), String> {
        let conn = self.lock()?;
        conn.execute("DELETE FROM todos WHERE id = ?1", params![id])
            .map_err(|error| format!("删除待办失败: {error}"))?;
        Ok(())
    }

    // ── 搜索（日记 + 待办；备忘/生词由聚合命令补上）──────────────────

    pub fn search(&self, query: &str, limit: usize) -> Result<Vec<SearchHit>, String> {
        let query = query.trim();
        if query.is_empty() {
            return Ok(Vec::new());
        }
        let pattern = format!("%{}%", escape_like(query));
        let limit = limit.max(1) as i64;
        let conn = self.lock()?;
        let mut hits = Vec::new();

        let mut stmt = conn
            .prepare(
                "SELECT day, text, updated_at FROM diary
                 WHERE text LIKE ?1 ESCAPE '\\' ORDER BY updated_at DESC LIMIT ?2",
            )
            .map_err(|error| error.to_string())?;
        let rows = stmt
            .query_map(params![pattern, limit], |row| {
                let day: String = row.get(0)?;
                let text: String = row.get(1)?;
                Ok(SearchHit {
                    kind: SearchKind::Diary,
                    id: day.clone(),
                    title: truncate_chars(&text, 56),
                    subtitle: format!("{day} · 日记"),
                    at: row.get(2)?,
                })
            })
            .map_err(|error| error.to_string())?;
        for row in rows {
            hits.push(row.map_err(|error| error.to_string())?);
        }

        let mut stmt = conn
            .prepare(
                "SELECT id, text, done, created_at FROM todos
                 WHERE text LIKE ?1 ESCAPE '\\' ORDER BY created_at DESC LIMIT ?2",
            )
            .map_err(|error| error.to_string())?;
        let rows = stmt
            .query_map(params![pattern, limit], |row| {
                let done: i64 = row.get(2)?;
                Ok(SearchHit {
                    kind: SearchKind::Todo,
                    id: row.get(0)?,
                    title: row.get(1)?,
                    subtitle: if done == 0 { "待办 · 未完成" } else { "待办 · 已完成" }.to_string(),
                    at: row.get(3)?,
                })
            })
            .map_err(|error| error.to_string())?;
        for row in rows {
            hits.push(row.map_err(|error| error.to_string())?);
        }

        hits.sort_by(|left, right| right.at.cmp(&left.at));
        Ok(hits)
    }
}

fn todo_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<TodoItem> {
    Ok(TodoItem {
        id: row.get(0)?,
        text: row.get(1)?,
        done: row.get::<_, i64>(2)? != 0,
        day: row.get(3)?,
        created_at: row.get(4)?,
        done_at: row.get(5)?,
        carried_from: row.get(6)?,
    })
}

fn escape_like(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '%' | '_' | '\\' => {
                out.push('\\');
                out.push(ch);
            }
            _ => out.push(ch),
        }
    }
    out
}

fn truncate_chars(value: &str, max: usize) -> String {
    let mut out: String = value.trim().chars().take(max).collect();
    if value.trim().chars().count() > max {
        out.push('…');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diary_roundtrip_and_week() {
        let db = TodayDb::open_memory().unwrap();
        assert!(db.diary_get("2026-12-04").unwrap().is_none());
        let saved = db.diary_save("2026-12-04", "  今天很好  ").unwrap().unwrap();
        assert_eq!(saved.text, "今天很好");
        let week = db.diary_week("2026-12-01", "2026-12-07").unwrap();
        assert_eq!(week.len(), 1);
        assert_eq!(week[0].day, "2026-12-04");
        assert!(week[0].has_entry);
        db.diary_save("2026-12-04", "").unwrap();
        assert!(db.diary_get("2026-12-04").unwrap().is_none());
    }

    #[test]
    fn todos_carry_over_only_undone() {
        let db = TodayDb::open_memory().unwrap();
        let first = db.todo_add("2026-12-03", "写周报").unwrap();
        db.todo_toggle(&first.id, true).unwrap();
        let second = db.todo_add("2026-12-03", "预约牙医").unwrap();
        // 只读历史日期：不迁移、不改写待办。
        let past = db.todo_list("2026-12-03", false).unwrap();
        assert_eq!(past.len(), 2);
        assert!(past.iter().all(|todo| todo.carried_from.is_none()));
        let today = db.todo_list("2026-12-04", true).unwrap();
        assert_eq!(today.len(), 1);
        assert_eq!(today[0].id, second.id);
        assert_eq!(today[0].carried_from.as_deref(), Some("2026-12-03"));
        assert_eq!(db.todo_list("2026-12-03", false).unwrap()[0].id, first.id);
        let toggled = db.todo_toggle(&second.id, true).unwrap();
        assert!(toggled.done);
        db.todo_remove(&second.id).unwrap();
        assert_eq!(db.todo_list("2026-12-04", true).unwrap().len(), 0);

        // 再往后看一天：未完成项只在 carry=true 时迁移；历史日只读不迁移。
        let later = db.todo_add("2026-12-04", "复查报告").unwrap();
        assert!(db.todo_list("2026-12-03", false)
            .unwrap()
            .iter()
            .all(|todo| todo.id != later.id));
        let next = db.todo_list("2026-12-05", true).unwrap();
        assert_eq!(next.len(), 1);
        assert_eq!(next[0].id, later.id);
        assert_eq!(next[0].carried_from.as_deref(), Some("2026-12-04"));
    }

    #[test]
    fn todo_list_without_carry_never_moves_undone_items() {
        let db = TodayDb::open_memory().unwrap();
        let old = db.todo_add("2026-12-01", "没做完的事").unwrap();
        assert_eq!(db.todo_list("2026-12-02", false).unwrap().len(), 0);
        assert_eq!(db.todo_list("2026-12-01", false).unwrap()[0].id, old.id);
        let moved = db.todo_list("2026-12-03", true).unwrap();
        assert_eq!(moved[0].id, old.id);
        assert_eq!(moved[0].carried_from.as_deref(), Some("2026-12-01"));
    }

    #[test]
    fn search_diary_and_todo_with_wildcards() {
        let db = TodayDb::open_memory().unwrap();
        db.diary_save("2026-12-04", "下午去看了海，风很大").unwrap();
        db.todo_add("2026-12-04", "预约牙医").unwrap();
        let hits = db.search("牙医", 10).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].kind, SearchKind::Todo);
        let hits = db.search("海", 10).unwrap();
        assert_eq!(hits[0].kind, SearchKind::Diary);
        let hits = db.search("100%", 10).unwrap();
        assert!(hits.is_empty());
    }
}
