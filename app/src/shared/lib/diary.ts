/**
 * 统一「日记」读模型适配（D167）。
 *
 * 纯函数：把 voice（语音备忘录）与 ambient（连续记录）转成同一种 DiaryRecord，
 * 再按天分组/计数/排序。不碰平台 UI、Tauri 或存储；手机与桌面各自复用。
 */
import type { AlwaysOnChunkEntry, AlwaysOnSession } from "@/protocol/always-on";
import type { DiaryRecord, DiaryRecordStatus } from "@/protocol/diary";
import type { MemoStatus, MemoSummary } from "@/protocol/memo";
import { dayKey } from "./calendar";

const MEMO_STATUS: Record<MemoStatus, DiaryRecordStatus> = {
  pending: "waiting",
  transcribing: "working",
  structuring: "working",
  done: "ready",
  failed: "failed",
  offline: "waiting",
};

function ambientStatus(entry: AlwaysOnChunkEntry): DiaryRecordStatus {
  const status = entry.chunk.transcript?.status;
  switch (status) {
    case "done":
      return "ready";
    case "running":
    case "pending":
      return "working";
    case "offline":
      return "waiting";
    case "failed":
      return "failed";
    default:
      return "untranscribed";
  }
}

/** 语音备忘录 → 统一记录。 */
export function memoToDiaryRecord(memo: MemoSummary): DiaryRecord {
  return {
    id: memo.id,
    day: dayKey(memo.createdAt),
    at: memo.createdAt,
    source: "voice",
    title: memo.title.trim() || (memo.status === "done" ? "未命名记录" : "正在整理…"),
    summary: memo.summary ?? "",
    transcript: "",
    durationMs: memo.durationMs,
    status: MEMO_STATUS[memo.status],
    hasAudio: memo.hasAudio,
    synced: memo.synced,
    memo,
  };
}

/** 连续记录分片 → 统一记录；一条分片即当天的一条 ambient 记录。 */
export function ambientToDiaryRecord(entry: AlwaysOnChunkEntry): DiaryRecord {
  const transcript = (entry.chunk.transcript?.text ?? "").trim();
  return {
    id: entry.chunk.id,
    day: dayKey(entry.chunk.startedAt),
    at: entry.chunk.startedAt,
    source: "ambient",
    title: "连续记录",
    summary: transcript,
    transcript,
    durationMs: entry.chunk.durationMs,
    status: ambientStatus(entry),
    hasAudio: entry.chunk.sealed,
    synced: null,
    ambient: entry,
  };
}

/** 把连续记录的所有会话展开成按开始时间倒序的分片条目。 */
export function flattenAmbientEntries(sessions: AlwaysOnSession[]): AlwaysOnChunkEntry[] {
  const entries: AlwaysOnChunkEntry[] = [];
  for (const session of sessions) {
    for (const chunk of session.chunks) entries.push({ chunk, session });
  }
  entries.sort((left, right) => right.chunk.startedAt - left.chunk.startedAt);
  return entries;
}

/** 合并两种来源，默认按开始时间倒序（最新在前）。不复制、不改写原对象。 */
export function mergeDiaryRecords(
  voice: MemoSummary[],
  ambient: AlwaysOnChunkEntry[],
): DiaryRecord[] {
  return [...voice.map(memoToDiaryRecord), ...ambient.map(ambientToDiaryRecord)].sort(
    (left, right) => right.at - left.at || left.id.localeCompare(right.id),
  );
}

/** 某一自然日的记录，按时间正序（早上 → 晚上）——日记页的阅读顺序。 */
export function recordsForDay(records: DiaryRecord[], day: string): DiaryRecord[] {
  return records
    .filter((record) => record.day === day)
    .sort((left, right) => left.at - right.at || left.id.localeCompare(right.id));
}

/** 每天有多少条记录（日历圆点用）。 */
export function countRecordsByDay(records: DiaryRecord[]): Map<string, number> {
  const counts = new Map<string, number>();
  for (const record of records) {
    counts.set(record.day, (counts.get(record.day) ?? 0) + 1);
  }
  return counts;
}
