/** 全天录音先导版（手机端）共享类型：Rust serde camelCase ↔ 前端 TS。 */

export type AlwaysOnState = "idle" | "recording" | "paused";

export type AlwaysOnLive = {
  state: AlwaysOnState;
  sessionId: string;
  startedAt: number;
  recordingMs: number;
  speechMs: number;
  savedMs: number;
  discardedMs: number;
  fileCount: number;
  totalBytes: number;
  inputDevice: string;
  stopReason: string | null;
  error: string | null;
};

export type AlwaysOnGap = {
  startedAt: number;
  endedAt: number | null;
  reason: string;
};

export type AlwaysOnEvent = {
  at: number;
  type: string;
  detail: string;
};

export type AlwaysOnSegment = {
  startedAt: number;
  endedAt: number;
  fileOffsetMs: number;
  durationMs: number;
};

export type AlwaysOnTranscriptStatus = "pending" | "running" | "done" | "offline" | "failed";

export type AlwaysOnTranscriptSegment = {
  idx: number;
  text: string;
};

export type AlwaysOnTranscript = {
  chunkId: string;
  status: AlwaysOnTranscriptStatus | string;
  text: string;
  error: string | null;
  updatedAt: number;
  model: string;
  audioMs: number;
  doneMs: number;
  segments: AlwaysOnTranscriptSegment[];
};

export type AlwaysOnVoiceprintThresholds = {
  me: number;
  other: number;
};

export type AlwaysOnVoiceprintSpan = {
  startMs: number;
  endMs: number;
  /** me | other | pending */
  label: string;
  score: number | null;
  nearestTemplate: string | null;
  reason: string | null;
};

export type AlwaysOnVoiceprintSummaryMs = {
  meMs: number;
  otherMs: number;
  pendingMs: number;
  windowMs: number | null;
};

export type AlwaysOnVoiceprintAnalysis = {
  chunkId: string;
  analyzedAt: number;
  model: string;
  provisional: boolean;
  calibrated: boolean;
  thresholds: AlwaysOnVoiceprintThresholds;
  durationMs: number;
  spans: AlwaysOnVoiceprintSpan[];
  summary: AlwaysOnVoiceprintSummaryMs;
};

/** 首页声纹试点状态（不含任何向量/模板内容）。 */
export type AlwaysOnVoiceprintOverview = {
  enrolled: number;
  samples: number;
  analyzed: number;
  model: string;
  calibrated: boolean;
  thresholds: AlwaysOnVoiceprintThresholds;
};

export type AlwaysOnChunk = {
  id: string;
  sessionId: string;
  seq: number;
  sealed: boolean;
  startedAt: number;
  endedAt: number;
  durationMs: number;
  bytes: number;
  speechMs: number;
  fileName: string;
  filePath: string;
  segments: AlwaysOnSegment[];
  transcript: AlwaysOnTranscript | null;
  voiceprint: AlwaysOnVoiceprintAnalysis | null;
};

export type AlwaysOnSession = {
  sessionId: string;
  startedAt: number;
  endedAt: number | null;
  state: "recording" | "paused" | "ended" | "interrupted" | string;
  stopReason: string | null;
  inputDevice: string;
  audioSource: string;
  recordingMs: number;
  processedMs: number;
  speechMs: number;
  savedMs: number;
  discardedMs: number;
  fileCount: number;
  totalBytes: number;
  gaps: AlwaysOnGap[];
  events: AlwaysOnEvent[];
  chunks: AlwaysOnChunk[];
};

export type AlwaysOnHome = {
  live: AlwaysOnLive;
  keyConfigured: boolean;
  keyMasked: string | null;
  sessions: AlwaysOnSession[];
  voiceprint: AlwaysOnVoiceprintOverview;
};

export type AlwaysOnPermissionResult = {
  ok: boolean;
  mic: boolean;
  notifications: boolean;
};

export type AlwaysOnEventPayload = {
  kind: "transcript";
  chunkId: string;
  status: string;
  error?: string | null;
};

export function isAlwaysOnEvent(value: unknown): value is AlwaysOnEventPayload {
  if (typeof value !== "object" || value === null) return false;
  const event = value as Record<string, unknown>;
  return (
    event.kind === "transcript" &&
    typeof event.chunkId === "string" &&
    typeof event.status === "string"
  );
}

export const ALWAYS_ON_STOP_REASON_LABEL: Record<string, string> = {
  user_stop: "手动结束",
  low_battery: "电量低",
  low_storage: "存储空间不足",
  call: "检测到通话",
  preempted: "麦克风被占用",
  error: "出现异常",
  crash: "意外中断后恢复",
};

/** 一条连续记录分片 + 它所属的会话（展示/操作时需要两者的上下文）。 */
export type AlwaysOnChunkEntry = {
  chunk: AlwaysOnChunk;
  session: AlwaysOnSession;
};
