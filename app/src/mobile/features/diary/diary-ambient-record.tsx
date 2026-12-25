import { convertFileSrc } from "@tauri-apps/api/core";
import { cn } from "cn";
import {
  AlertCircle,
  ChevronDown,
  ChevronUp,
  FileAudio,
  FileText,
  Fingerprint,
  Loader2,
  Trash2,
} from "lucide-react";
import {
  formatBytes,
  formatClock,
  formatDuration,
  transcriptStatusLabel,
} from "@/mobile/features/always-on/format";
import type { AlwaysOnChunkEntry, AlwaysOnVoiceprintAnalysis } from "@/protocol/always-on";

function TranscriptBlock({
  entry,
  expanded,
  onToggle,
  busy,
  onRetry,
}: {
  entry: AlwaysOnChunkEntry;
  expanded: boolean;
  onToggle: () => void;
  busy: boolean;
  onRetry: () => void;
}) {
  const { chunk } = entry;
  const transcript = chunk.transcript;
  const status = transcript?.status;
  const text = (transcript?.text ?? "").trim();
  const long = text.length > 180;
  const shown = long && !expanded ? `${text.slice(0, 180)}…` : text;
  if (status === "done" && text) {
    return (
      <div className="mt-3 rounded-xl bg-secondary/60 px-3 py-2.5">
        <div className="flex items-center gap-1.5 text-[11px] leading-[15px] text-muted-foreground">
          <FileText aria-hidden="true" className="size-3.5" />
          <span>转写文本 · 未核验</span>
        </div>
        <p className="mt-1.5 text-[13px] leading-[20px] whitespace-pre-wrap text-foreground">
          {shown}
        </p>
        {long && (
          <button
            type="button"
            className="mt-1 inline-flex min-h-8 items-center gap-0.5 text-[12px] text-primary"
            onClick={onToggle}
          >
            {expanded ? "收起" : "展开全部"}
            {expanded ? (
              <ChevronUp aria-hidden="true" className="size-3.5" />
            ) : (
              <ChevronDown aria-hidden="true" className="size-3.5" />
            )}
          </button>
        )}
      </div>
    );
  }
  if (status === "running" || status === "pending") {
    return (
      <div className="mt-3 flex items-center gap-2 rounded-xl bg-secondary/60 px-3 py-2.5 text-[12px] text-muted-foreground">
        <Loader2 aria-hidden="true" className="size-3.5 animate-spin motion-reduce:animate-none" />
        {status === "running" ? "正在转写…" : "等待转写"}
      </div>
    );
  }
  if (status === "failed" || status === "offline") {
    return (
      <div className="mt-3 rounded-xl bg-secondary/60 px-3 py-2.5">
        <div className="flex items-start gap-2">
          <AlertCircle
            aria-hidden="true"
            className={cn(
              "mt-0.5 size-3.5 shrink-0",
              status === "offline" ? "text-decide" : "text-destructive",
            )}
          />
          <div className="min-w-0 flex-1">
            <div className="text-[12px] leading-[17px] text-foreground">
              {status === "offline" ? "等待联网后重试" : "转写失败"}
            </div>
            {transcript?.error && (
              <div className="mt-0.5 text-[12px] leading-[17px] break-words text-muted-foreground">
                {transcript.error}
              </div>
            )}
          </div>
          <button
            type="button"
            disabled={busy}
            className="min-h-8 shrink-0 rounded-full px-3 text-[12px] text-primary active:bg-wash disabled:opacity-40"
            onClick={onRetry}
          >
            重试
          </button>
        </div>
      </div>
    );
  }
  return (
    <div className="mt-3 flex items-center justify-between rounded-xl bg-secondary/60 px-3 py-2.5">
      <span className="text-[12px] text-muted-foreground">{transcriptStatusLabel(status)}</span>
      {chunk.sealed && (
        <span className="text-[11px] text-muted-foreground">点上方「转写」生成</span>
      )}
    </div>
  );
}

function VoiceprintBlock({ analysis }: { analysis: AlwaysOnVoiceprintAnalysis }) {
  const { spans, summary } = analysis;
  return (
    <div className="mt-3 rounded-xl border-[0.5px] border-border bg-secondary/50 px-3 py-2.5">
      <div className="flex items-center gap-1.5 text-[11px] leading-[15px] text-muted-foreground">
        <Fingerprint aria-hidden="true" className="size-3.5" />
        <span>声纹试点 · 仅本机计算</span>
        <span className="ml-auto">阈值未校准</span>
      </div>
      {spans.length === 0 ? (
        <p className="mt-1.5 text-[12px] leading-[18px] text-muted-foreground">
          未检出 ≥3 秒有效人声窗口
        </p>
      ) : (
        <>
          <div className="mt-2 flex flex-wrap gap-1.5">
            {spans.map((span) => (
              <span
                key={`${span.startMs}-${span.endMs}`}
                className={cn(
                  "rounded-full px-2 py-0.5 text-[11px] leading-[16px] tabular-nums",
                  span.label === "me"
                    ? "bg-wash text-primary"
                    : span.label === "other"
                      ? "bg-destructive/10 text-destructive"
                      : "bg-card text-muted-foreground",
                )}
                title={
                  span.score != null
                    ? `与我的模板最高余弦相似度 ${span.score.toFixed(3)}${span.nearestTemplate ? `（最近：${span.nearestTemplate}）` : ""}`
                    : span.reason === "too_short"
                      ? "有效人声不足 3 秒，不做判断"
                      : undefined
                }
              >
                {voiceprintLabel(span.label)} · {formatDuration(span.startMs)}–
                {formatDuration(span.endMs)}
              </span>
            ))}
          </div>
          <div className="mt-1.5 text-[11px] leading-[16px] text-muted-foreground">
            疑似我 {formatDuration(summary.meMs)} · 待确认 {formatDuration(summary.pendingMs)}
            {summary.otherMs > 0 ? ` · 他人 ${formatDuration(summary.otherMs)}` : ""}（5
            秒窗口，占位阈值）
          </div>
        </>
      )}
    </div>
  );
}

export function AmbientRecordCard({
  entry,
  busy,
  confirmingDelete,
  onDeleteRequest,
  onRetry,
  expanded,
  onToggleExpand,
}: {
  entry: AlwaysOnChunkEntry;
  busy: boolean;
  confirmingDelete: boolean;
  onDeleteRequest: () => void;
  onRetry: () => void;
  expanded: boolean;
  onToggleExpand: () => void;
}) {
  const { chunk, session } = entry;
  const audioSrc = chunk.sealed ? convertFileSrc(chunk.filePath) : null;
  const active = session.state === "recording" || session.state === "paused";
  return (
    <article
      aria-label={`连续记录 ${formatClock(chunk.startedAt)} 开始`}
      className="rounded-2xl border-[0.5px] border-border bg-card px-4 py-3.5"
    >
      <div className="flex items-start gap-3">
        <span className="mt-0.5 flex size-9 shrink-0 items-center justify-center rounded-[10px] bg-wash text-primary">
          <FileAudio aria-hidden="true" className="size-4" />
        </span>
        <div className="min-w-0 flex-1">
          <div className="truncate text-[15px] leading-[21px] text-foreground">
            {formatClock(chunk.startedAt)} 开始 · {formatDuration(chunk.durationMs)}
          </div>
          <div className="mt-0.5 truncate text-[12px] leading-[17px] text-muted-foreground">
            {formatBytes(chunk.bytes + 44)} · {session.inputDevice || "未知输入设备"} · 仅人声
          </div>
        </div>
        <button
          type="button"
          aria-label={confirmingDelete ? "再点一次确认删除本段" : "删除本段录音"}
          disabled={busy || active}
          className={cn(
            "flex min-h-11 min-w-11 shrink-0 items-center justify-center gap-1 rounded-full px-2 text-[12px] transition-colors active:bg-wash disabled:opacity-40",
            confirmingDelete ? "text-destructive" : "text-muted-foreground",
          )}
          onClick={onDeleteRequest}
        >
          {confirmingDelete ? (
            <span>再点一次</span>
          ) : (
            <Trash2 aria-hidden="true" className="size-4" />
          )}
        </button>
      </div>

      {audioSrc ? (
        // biome-ignore lint/a11y/useMediaCaption: 本地原始录音回放没有字幕轨道
        <audio controls preload="metadata" src={audioSrc} className="mt-2.5 h-9 w-full" />
      ) : (
        <div className="mt-2.5 rounded-xl bg-secondary/60 px-3 py-2.5 text-[12px] text-muted-foreground">
          {active ? "正在录音或暂停中；结束当前会话后可回放" : "分片尚未封口，暂不可回放"}
        </div>
      )}

      {chunk.voiceprint && <VoiceprintBlock analysis={chunk.voiceprint} />}

      <TranscriptBlock
        entry={entry}
        expanded={expanded}
        onToggle={onToggleExpand}
        busy={busy}
        onRetry={onRetry}
      />
    </article>
  );
}

function voiceprintLabel(label: string): string {
  switch (label) {
    case "me":
      return "疑似我";
    case "other":
      return "他人";
    default:
      return "待确认";
  }
}
