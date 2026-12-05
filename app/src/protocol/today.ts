/** 「今天」页的本地数据类型；与 Rust `today/types.rs` 一一对应。 */

export type DiaryEntry = {
  day: string;
  text: string;
  updatedAt: number;
};

export type DiaryDay = {
  day: string;
  hasEntry: boolean;
  updatedAt: number | null;
};

export type TodoItem = {
  id: string;
  text: string;
  done: boolean;
  day: string;
  createdAt: number;
  doneAt: number | null;
  carriedFrom: string | null;
};

export type SearchKind = "diary" | "memo" | "word" | "todo";

export type SearchHit = {
  kind: SearchKind;
  id: string;
  title: string;
  subtitle: string;
  at: number;
};
