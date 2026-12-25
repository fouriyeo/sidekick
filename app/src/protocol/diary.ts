/**
 * 统一「日记」读模型（D167）：日记 = 一天。
 *
 * 记录来自两个已验证的采集管道：
 * - voice：手动说一段（原语音备忘录）
 * - ambient：连续记录（原全天录音）
 * 这里只定义统一的对外读模型；底层存储与管道各自保留。
 */
import type { AlwaysOnChunkEntry } from "./always-on";
import type { MemoSummary } from "./memo";

export type DiarySource = "voice" | "ambient";

/** 归一后的处理状态；各来源的细粒度中文状态仍由原组件按原字段展示。 */
export type DiaryRecordStatus = "ready" | "working" | "waiting" | "failed" | "untranscribed";

/** 一条按天归属的记录（供日历计数、时间线与后续统一检索使用）。 */
export type DiaryRecord = {
  id: string;
  /** 本机时区的自然日 YYYY-MM-DD，按记录的开始时间归属。 */
  day: string;
  /** 开始时间戳（毫秒）。 */
  at: number;
  source: DiarySource;
  title: string;
  summary: string;
  transcript: string;
  durationMs: number;
  status: DiaryRecordStatus;
  hasAudio: boolean;
  /** 仅 voice 有镜像同步概念；ambient 本轮只在手机本机，为 null。 */
  synced: boolean | null;
  /** 原始对象引用；保留给详情、播放、删除、重试等来源相关操作。 */
  memo?: MemoSummary;
  ambient?: AlwaysOnChunkEntry;
};

/** 桌面导出（D168）：手机连续记录经局域网拉取 + 桌面镜像音频复制到电脑文件夹。 */
export type DiaryExportFile = {
  kind: "voice" | "ambient";
  id: string;
  fileName: string;
  path: string;
  bytes: number;
  startedAt: number;
};

export type DiaryPhoneExport = {
  status: "ok" | "empty" | "notConnected" | "timeout" | "error";
  count: number;
  error: string | null;
};

export type DiaryExportReport = {
  day: string;
  dir: string;
  files: DiaryExportFile[];
  phone: DiaryPhoneExport;
  warnings: string[];
};
