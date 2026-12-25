import type { AlwaysOnChunk, AlwaysOnSession } from "@/protocol/always-on";
import { dayKey } from "@/shared/lib/calendar";

export type ChunkEntry = {
  chunk: AlwaysOnChunk;
  session: AlwaysOnSession;
};

/** 毫秒 → 0:07 / 3:42 / 1:02:03。 */
export function formatDuration(ms: number): string {
  const total = Math.max(0, Math.round(ms / 1000));
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  const seconds = total % 60;
  if (hours > 0) {
    return `${hours}:${String(minutes).padStart(2, "0")}:${String(seconds).padStart(2, "0")}`;
  }
  return `${minutes}:${String(seconds).padStart(2, "0")}`;
}

/** 大计时器用固定 hh:mm:ss（超过 99h 不截断）。 */
export function formatElapsed(ms: number): string {
  const total = Math.max(0, Math.floor(ms / 1000));
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  const seconds = total % 60;
  return `${String(hours).padStart(2, "0")}:${String(minutes).padStart(2, "0")}:${String(seconds).padStart(2, "0")}`;
}

/** 时间戳 → 14:05（本机时区）。 */
export function formatClock(timestamp: number): string {
  const date = new Date(timestamp);
  return `${String(date.getHours()).padStart(2, "0")}:${String(date.getMinutes()).padStart(2, "0")}`;
}

/** 字节 → 0 B / 12.3 MB / 1.1 GB。 */
export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB"];
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return `${value >= 10 || unit === 0 ? Math.round(value) : value.toFixed(1)} ${units[unit]}`;
}

/** 0–1 占比 → 整数百分比；下限截断不四舍五入到 100 以外。 */
export function percent(part: number, whole: number): number {
  if (!Number.isFinite(part) || !Number.isFinite(whole) || whole <= 0) return 0;
  return Math.max(0, Math.min(100, Math.round((part / whole) * 100)));
}

/** 所有分片（跨会话）按开始时间倒序，按本机自然日分组。 */
export function groupChunksByDay(
  sessions: AlwaysOnSession[],
): Array<{ key: string; entries: ChunkEntry[] }> {
  const entries: ChunkEntry[] = [];
  for (const session of sessions) {
    for (const chunk of session.chunks) {
      entries.push({ chunk, session });
    }
  }
  entries.sort((a, b) => b.chunk.startedAt - a.chunk.startedAt);
  const groups: Array<{ key: string; entries: ChunkEntry[] }> = [];
  for (const entry of entries) {
    const key = dayKey(entry.chunk.startedAt);
    const last = groups[groups.length - 1];
    if (last && last.key === key) last.entries.push(entry);
    else groups.push({ key, entries: [entry] });
  }
  return groups;
}

/** 影子日记草稿：按时间顺序取已完成的转写，不做改写/说话人声称。 */
export function shadowDiaryEntries(entries: ChunkEntry[]): Array<{
  chunkId: string;
  time: string;
  text: string;
}> {
  return [...entries]
    .sort((a, b) => a.chunk.startedAt - b.chunk.startedAt)
    .filter((e) => e.chunk.transcript?.status === "done" && (e.chunk.transcript.text ?? "").trim())
    .map((e) => ({
      chunkId: e.chunk.id,
      time: formatClock(e.chunk.startedAt),
      text: (e.chunk.transcript?.text ?? "").trim(),
    }));
}

/** 转写状态的中文标签（不用于未完成/空文本）。 */
export function transcriptStatusLabel(status: string | undefined): string {
  switch (status) {
    case "pending":
      return "等待转写";
    case "running":
      return "转写中…";
    case "done":
      return "已转写";
    case "offline":
      return "等待联网";
    case "failed":
      return "转写失败";
    default:
      return "未转写";
  }
}
