use serde::{Deserialize, Serialize};

/// 一天的日记：纯文本，一天只有一条。
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DiaryEntry {
    pub day: String,
    pub text: String,
    pub updated_at: i64,
}

/// 周点阵里的一天；没有日记时 has_entry=false。
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DiaryDay {
    pub day: String,
    pub has_entry: bool,
    pub updated_at: Option<i64>,
}

/// 今日待办；未完项跨日迁移时 carried_from 记来源日。
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TodoItem {
    pub id: String,
    pub text: String,
    pub done: bool,
    pub day: String,
    pub created_at: i64,
    pub done_at: Option<i64>,
    pub carried_from: Option<String>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum SearchKind {
    Diary,
    Memo,
    Word,
    Todo,
}

/// ⌘K 统一搜索结果；id 的语义由 kind 决定。
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub kind: SearchKind,
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub at: i64,
}
