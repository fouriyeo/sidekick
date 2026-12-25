import { convertFileSrc } from "@tauri-apps/api/core";
import { cn } from "cn";
import {
  AlertCircle,
  AudioLines,
  BatteryCharging,
  CheckCircle2,
  ChevronDown,
  ChevronUp,
  FileAudio,
  FileText,
  Fingerprint,
  KeyRound,
  Loader2,
  Mic,
  Pause,
  Play,
  RefreshCw,
  Square,
  Trash2,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";
import { toast } from "sonner";
import { alwaysOnBusyNow, useAlwaysOnStore } from "@/mobile/features/always-on/always-on-store";
import {
  type ChunkEntry,
  formatBytes,
  formatClock,
  formatDuration,
  formatElapsed,
  groupChunksByDay,
  percent,
  shadowDiaryEntries,
  transcriptStatusLabel,
} from "@/mobile/features/always-on/format";
import { memoBusyNow } from "@/mobile/features/memo/memo-store";
import { micBusyNow } from "@/mobile/features/mic/mic-store";
import { MobilePage, PageScroll } from "@/mobile/shell/page";
import { PageHeader } from "@/mobile/shell/page-header";
import { useUiStore } from "@/mobile/ui-store";
import {
  ALWAYS_ON_STOP_REASON_LABEL,
  type AlwaysOnState,
  type AlwaysOnVoiceprintAnalysis,
} from "@/protocol/always-on";
import { dayKey, formatDayTitle } from "@/shared/lib/calendar";
import { alwaysOnOpenBatterySettings, normalizeError, subscribeAlwaysOn } from "@/shared/lib/tauri";

const CARD = "overflow-hidden rounded-2xl border-[0.5px] border-border bg-card";
const SECTION_TITLE = "px-1 text-[13px] leading-[18px] text-muted-foreground";

function stateLabel(state: AlwaysOnState): string {
  switch (state) {
    case "recording":
      return "正在录音";
    case "paused":
      return "已暂停";
    default:
      return "未在录音";
  }
}

function stateDotClass(state: AlwaysOnState): string {
  switch (state) {
    case "recording":
      return "bg-destructive";
    case "paused":
      return "bg-decide";
    default:
      return "bg-muted-foreground/50";
  }
}

function Stat({ label, value, hint }: { label: string; value: string; hint?: string }) {
  return (
    <div className="min-w-0 rounded-xl bg-secondary/70 px-3 py-2.5">
      <div className="text-[11px] leading-[15px] text-muted-foreground">{label}</div>
      <div className="mt-1 truncate text-[16px] leading-[22px] text-foreground tabular-nums">
        {value}
      </div>
      {hint && (
        <div className="mt-0.5 truncate text-[11px] leading-[15px] text-muted-foreground">
          {hint}
        </div>
      )}
    </div>
  );
}

function TranscriptBlock({
  entry,
  expanded,
  onToggle,
  busy,
  onRetry,
}: {
  entry: ChunkEntry;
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
        <span className="text-[11px] text-muted-foreground">点日期右侧「转写」生成</span>
      )}
    </div>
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

function ChunkCard({
  entry,
  busy,
  confirmingDelete,
  onDeleteRequest,
  onRetry,
  expanded,
  onToggleExpand,
}: {
  entry: ChunkEntry;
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
    <div className="rounded-2xl border-[0.5px] border-border bg-card px-4 py-3.5">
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
          {active ? "正在录音或暂停中；封口后可回放" : "分片尚未封口，暂不可回放"}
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
    </div>
  );
}

/**
 * 手机「全天录音」全屏页：开始/暂停/继续/结束 + 实时指标 + 按天分片/转写/影子日记草稿。
 * 录音由原生前台服务负责；离开页面/锁屏不会停止。
 */
export function AlwaysOnPage() {
  const home = useAlwaysOnStore((state) => state.home);
  const loading = useAlwaysOnStore((state) => state.loading);
  const busy = useAlwaysOnStore((state) => state.busy);
  const error = useAlwaysOnStore((state) => state.error);
  const fetchHome = useAlwaysOnStore((state) => state.fetchHome);
  const start = useAlwaysOnStore((state) => state.start);
  const pause = useAlwaysOnStore((state) => state.pause);
  const resume = useAlwaysOnStore((state) => state.resume);
  const stop = useAlwaysOnStore((state) => state.stop);
  const transcribe = useAlwaysOnStore((state) => state.transcribe);
  const remove = useAlwaysOnStore((state) => state.remove);
  const enrollVoiceprint = useAlwaysOnStore((state) => state.enrollVoiceprint);
  const analyzeVoiceprint = useAlwaysOnStore((state) => state.analyzeVoiceprint);
  const clearError = useAlwaysOnStore((state) => state.clearError);
  const setView = useUiStore((state) => state.setView);
  const openSettings = useUiStore((state) => state.openSettings);

  const [confirmKey, setConfirmKey] = useState<string | null>(null);
  const [expanded, setExpanded] = useState<Record<string, boolean>>({});

  const load = useCallback(() => {
    void fetchHome(true);
  }, [fetchHome]);

  useEffect(() => {
    void fetchHome(false);
    const unsubscribe = subscribeAlwaysOn(() => load());
    const timer = window.setInterval(() => {
      if (!document.hidden) load();
    }, 1500);
    const onVisible = () => {
      if (!document.hidden) load();
    };
    document.addEventListener("visibilitychange", onVisible);
    return () => {
      unsubscribe();
      window.clearInterval(timer);
      document.removeEventListener("visibilitychange", onVisible);
    };
  }, [fetchHome, load]);

  // 删除确认 3 秒后自动复位，避免误触后长期停留在“再点一次”。
  useEffect(() => {
    if (confirmKey === null) return;
    const timer = window.setTimeout(() => setConfirmKey(null), 3000);
    return () => window.clearTimeout(timer);
  }, [confirmKey]);

  const live = home?.live;
  const state: AlwaysOnState = live?.state ?? "idle";
  const sessions = home?.sessions ?? [];
  const dayGroups = useMemo(() => groupChunksByDay(sessions), [sessions]);
  const today = dayKey(Date.now());
  const busyNow = busy !== null;

  const onStart = async () => {
    if (micBusyNow()) {
      toast.error("语音输入正在使用麦克风，请先结束");
      return;
    }
    if (memoBusyNow()) {
      toast.error("语音备忘录正在录音，请先结束");
      return;
    }
    if (alwaysOnBusyNow()) return;
    const ok = await start();
    if (ok) {
      toast.success("已开始录音，可以锁屏或切到别的 App");
    } else {
      toast.error(useAlwaysOnStore.getState().error ?? "开始录音失败");
    }
  };

  const onPause = async () => {
    if (await pause()) toast.success("已暂停并封口保存");
    else toast.error(useAlwaysOnStore.getState().error ?? "暂停失败");
  };
  const onResume = async () => {
    if (await resume()) toast.success("已继续录音，将新开一个分片");
    else toast.error(useAlwaysOnStore.getState().error ?? "继续录音失败");
  };
  const onStop = async () => {
    if (await stop()) toast.success("录音已结束并保存");
    else toast.error(useAlwaysOnStore.getState().error ?? "结束录音失败");
  };

  const transcribeIds = async (ids: string[], force: boolean) => {
    if (!home?.keyConfigured) {
      toast.error("尚未配置百炼 Key，录音不受影响；转写需要先配置");
      return;
    }
    const count = await transcribe(ids, force);
    if (count > 0) toast.success(`已加入转写队列（${count} 段）`);
    else if (!useAlwaysOnStore.getState().error) toast("没有需要转写的已封口分片");
    else toast.error(useAlwaysOnStore.getState().error ?? "转写失败");
  };

  const requestDelete = async (key: string, ids: string[]) => {
    if (busyNow) return;
    if (confirmKey !== key) {
      setConfirmKey(key);
      return;
    }
    setConfirmKey(null);
    if (ids.length === 0) return;
    const count = await remove(ids);
    if (count > 0) toast.success(`已删除 ${count} 段录音`);
    else toast.error(useAlwaysOnStore.getState().error ?? "没有删除任何录音");
  };

  const allChunkIds = useMemo(
    () =>
      dayGroups
        .flatMap((g) => g.entries)
        .filter((e) => e.session.state !== "recording" && e.session.state !== "paused")
        .map((e) => e.chunk.id),
    [dayGroups],
  );

  const sealedChunkIds = useMemo(
    () =>
      dayGroups
        .flatMap((g) => g.entries)
        .filter((e) => e.chunk.sealed)
        .map((e) => e.chunk.id),
    [dayGroups],
  );

  const onEnrollVoiceprint = async () => {
    const count = await enrollVoiceprint();
    if (count > 0) toast.success(`已在本机注册 ${count} 段我的声纹模板`);
    else toast.error(useAlwaysOnStore.getState().error ?? "声纹注册失败");
  };

  const onAnalyzeVoiceprint = async () => {
    if (sealedChunkIds.length === 0) {
      toast("还没有已封口的录音分片");
      return;
    }
    const count = await analyzeVoiceprint(sealedChunkIds);
    if (count > 0) toast.success(`本机声纹分析完成（${count} 段）`);
    else toast.error(useAlwaysOnStore.getState().error ?? "声纹分析失败");
  };

  const errorBanner = error ? (
    <div className="flex items-start gap-2 rounded-2xl border-[0.5px] border-destructive/30 bg-destructive/10 px-3.5 py-3 text-destructive">
      <AlertCircle aria-hidden="true" className="mt-0.5 size-4 shrink-0" />
      <div className="min-w-0 flex-1 text-[13px] leading-[19px]">{error}</div>
      <button
        type="button"
        className="shrink-0 text-[12px] underline-offset-2 active:underline"
        onClick={clearError}
      >
        知道了
      </button>
    </div>
  ) : null;

  if (!home && loading) {
    return (
      <MobilePage>
        <PageHeader title="全天录音" onBack={() => setView("pet")} />
        <div className="flex flex-1 items-center justify-center gap-2 text-[13px] text-muted-foreground">
          <Loader2 aria-hidden="true" className="size-4 animate-spin motion-reduce:animate-none" />
          正在读取本地录音…
        </div>
      </MobilePage>
    );
  }

  return (
    <MobilePage>
      <PageHeader
        title="全天录音"
        sub="只存人声 · 30 分钟一片 · 手机独立"
        onBack={() => setView("pet")}
        right={
          <button
            type="button"
            aria-label="刷新录音状态"
            className="flex size-11 items-center justify-center rounded-full text-muted-foreground active:bg-wash"
            onClick={() => {
              void fetchHome(true);
            }}
          >
            <RefreshCw aria-hidden="true" className={cn("size-4", busyNow && "opacity-40")} />
          </button>
        }
      />

      <PageScroll>
        <div className="flex flex-col gap-3">
          {errorBanner}

          {!home && (
            <div className="rounded-2xl border-[0.5px] border-border bg-card px-4 py-6 text-center">
              <p className="text-[13px] leading-[20px] text-muted-foreground">
                暂时读不到本地录音状态。录音在后台不受影响，稍后重试即可。
              </p>
              <button
                type="button"
                className="mt-3 min-h-10 rounded-full bg-primary px-5 text-[13px] text-primary-foreground"
                onClick={() => void fetchHome(false)}
              >
                重试
              </button>
            </div>
          )}

          {home && (
            <>
              {/* 状态与主控制 */}
              <section className={cn(CARD, "px-4 pt-4 pb-4")} aria-label="录音控制">
                <div className="flex items-center gap-2">
                  <span
                    aria-hidden="true"
                    className={cn(
                      "inline-block size-2 rounded-full",
                      stateDotClass(state),
                      state === "recording" && "motion-safe:animate-pulse",
                    )}
                  />
                  <span className="text-[13px] leading-[18px] text-foreground">
                    {stateLabel(state)}
                  </span>
                  {state === "idle" && live?.stopReason && (
                    <span className="truncate text-[12px] text-muted-foreground">
                      · 上次：{ALWAYS_ON_STOP_REASON_LABEL[live.stopReason] ?? live.stopReason}
                    </span>
                  )}
                  <span className="ml-auto text-[11px] text-muted-foreground">本机私密目录</span>
                </div>

                <div className="mt-2 flex items-baseline gap-2">
                  <span
                    role="timer"
                    className="text-[42px] leading-[50px] tracking-tight text-foreground tabular-nums"
                    aria-label={`有效录音时长 ${formatDuration(live?.recordingMs ?? 0)}`}
                  >
                    {formatElapsed(live?.recordingMs ?? 0)}
                  </span>
                </div>
                <p className="mt-1 text-[12px] leading-[18px] text-muted-foreground">
                  {state === "recording"
                    ? "正在锁屏后台录制；只说人声，安静时自动丢弃。"
                    : state === "paused"
                      ? "已暂停并封口保存；继续会新开分片，期间不会录音。"
                      : "点「开始录音」后在通知栏或锁屏也可随时暂停/继续/结束。"}
                </p>

                {live?.error && state !== "idle" && (
                  <p className="mt-2 text-[12px] leading-[18px] text-destructive">{live.error}</p>
                )}

                <div className="mt-4 flex gap-2.5">
                  {state === "idle" && (
                    <button
                      type="button"
                      disabled={busyNow}
                      className="flex min-h-12 flex-1 items-center justify-center gap-2 rounded-full bg-primary px-5 text-[15px] text-primary-foreground transition-opacity active:opacity-85 disabled:opacity-50"
                      onClick={() => void onStart()}
                    >
                      {busy === "start" ? (
                        <Loader2
                          aria-hidden="true"
                          className="size-4 animate-spin motion-reduce:animate-none"
                        />
                      ) : (
                        <Mic aria-hidden="true" className="size-4" />
                      )}
                      开始录音
                    </button>
                  )}
                  {state === "recording" && (
                    <>
                      <button
                        type="button"
                        disabled={busyNow}
                        className="flex min-h-12 flex-1 items-center justify-center gap-2 rounded-full bg-secondary px-4 text-[15px] text-secondary-foreground active:opacity-80 disabled:opacity-50"
                        onClick={() => void onPause()}
                      >
                        {busy === "pause" ? (
                          <Loader2
                            aria-hidden="true"
                            className="size-4 animate-spin motion-reduce:animate-none"
                          />
                        ) : (
                          <Pause aria-hidden="true" className="size-4" />
                        )}
                        暂停
                      </button>
                      <button
                        type="button"
                        disabled={busyNow}
                        className="flex min-h-12 flex-1 items-center justify-center gap-2 rounded-full bg-destructive px-4 text-[15px] text-destructive-foreground active:opacity-85 disabled:opacity-50"
                        onClick={() => void onStop()}
                      >
                        {busy === "stop" ? (
                          <Loader2
                            aria-hidden="true"
                            className="size-4 animate-spin motion-reduce:animate-none"
                          />
                        ) : (
                          <Square aria-hidden="true" className="size-3.5 fill-current" />
                        )}
                        结束并保存
                      </button>
                    </>
                  )}
                  {state === "paused" && (
                    <>
                      <button
                        type="button"
                        disabled={busyNow}
                        className="flex min-h-12 flex-1 items-center justify-center gap-2 rounded-full bg-primary px-4 text-[15px] text-primary-foreground active:opacity-85 disabled:opacity-50"
                        onClick={() => void onResume()}
                      >
                        {busy === "resume" ? (
                          <Loader2
                            aria-hidden="true"
                            className="size-4 animate-spin motion-reduce:animate-none"
                          />
                        ) : (
                          <Play aria-hidden="true" className="size-4" />
                        )}
                        继续录音
                      </button>
                      <button
                        type="button"
                        disabled={busyNow}
                        className="flex min-h-12 flex-1 items-center justify-center gap-2 rounded-full bg-destructive px-4 text-[15px] text-destructive-foreground active:opacity-85 disabled:opacity-50"
                        onClick={() => void onStop()}
                      >
                        {busy === "stop" ? (
                          <Loader2
                            aria-hidden="true"
                            className="size-4 animate-spin motion-reduce:animate-none"
                          />
                        ) : (
                          <Square aria-hidden="true" className="size-3.5 fill-current" />
                        )}
                        结束并保存
                      </button>
                    </>
                  )}
                </div>

                {state !== "idle" && (
                  <p className="mt-2.5 text-center text-[11px] leading-[16px] text-muted-foreground">
                    通知栏可暂停/继续/停止；离开本页不影响录音
                  </p>
                )}

                <div className="mt-3 grid grid-cols-2 gap-2">
                  <Stat
                    label="语音时长（VAD）"
                    value={formatDuration(live?.speechMs ?? 0)}
                    hint={
                      live && live.recordingMs > 0
                        ? `占有效时长 ${percent(live.speechMs, live.recordingMs)}%`
                        : undefined
                    }
                  />
                  <Stat
                    label="保留音频"
                    value={formatDuration(live?.savedMs ?? 0)}
                    hint="含前后缓冲"
                  />
                  <Stat
                    label="已丢弃静音"
                    value={formatDuration(live?.discardedMs ?? 0)}
                    hint="不落盘、不上传"
                  />
                  <Stat
                    label="文件 / 占用"
                    value={`${live?.fileCount ?? 0} 段 · ${formatBytes(live?.totalBytes ?? 0)}`}
                    hint={live?.inputDevice ? `输入：${live.inputDevice}` : undefined}
                  />
                </div>

                <button
                  type="button"
                  className="mt-3 flex min-h-10 w-full items-center justify-center gap-1.5 rounded-full text-[12px] text-primary active:bg-wash"
                  onClick={() => {
                    void alwaysOnOpenBatterySettings().catch((e: unknown) => {
                      toast.error(normalizeError(e));
                    });
                  }}
                >
                  <BatteryCharging aria-hidden="true" className="size-3.5" />
                  锁屏后台保活：打开系统电池优化设置
                </button>
              </section>

              {/* 百炼 Key 提示 */}
              {!home.keyConfigured && (
                <section
                  className={cn(CARD, "flex items-start gap-3 px-4 py-3.5")}
                  aria-label="百炼 Key 提示"
                >
                  <span className="mt-0.5 flex size-8 shrink-0 items-center justify-center rounded-[9px] bg-muted text-muted-foreground">
                    <KeyRound aria-hidden="true" className="size-4" />
                  </span>
                  <div className="min-w-0 flex-1">
                    <div className="text-[14px] leading-[20px] text-foreground">
                      转写还缺百炼 Key
                    </div>
                    <div className="mt-0.5 text-[12px] leading-[18px] text-muted-foreground">
                      录音、VAD 和本地回放不需要电脑，也不依赖
                      Key；转写时才会把已封口的人声片段发百炼。
                    </div>
                  </div>
                  <button
                    type="button"
                    className="min-h-11 shrink-0 rounded-full px-2 text-[13px] text-primary active:bg-wash"
                    onClick={() => openSettings("bailian-key")}
                  >
                    去设置
                  </button>
                </section>
              )}

              {/* 端侧声纹试点 */}
              {home.voiceprint && (
                <section className={cn(CARD, "px-4 py-3.5")} aria-label="声纹试点">
                  <div className="flex items-start gap-3">
                    <span className="mt-0.5 flex size-8 shrink-0 items-center justify-center rounded-[9px] bg-wash text-primary">
                      <Fingerprint aria-hidden="true" className="size-4" />
                    </span>
                    <div className="min-w-0 flex-1">
                      <div className="flex items-center gap-1.5">
                        <span className="text-[14px] leading-[20px] text-foreground">声纹试点</span>
                        <span className="rounded-full bg-secondary px-2 py-0.5 text-[10px] leading-[14px] text-muted-foreground">
                          仅本机 · 未校准
                        </span>
                      </div>
                      {home.voiceprint.enrolled === 0 ? (
                        <p className="mt-1 text-[12px] leading-[18px] text-muted-foreground">
                          {home.voiceprint.samples > 0
                            ? `已找到 ${home.voiceprint.samples} 段注册样本。在本机算出我的声纹模板；不上传音频或向量。`
                            : "还没有注册样本。先录几段清晰的话；有 ≥2 秒/段的本地样本后可在手机注册我的声纹。"}
                        </p>
                      ) : (
                        <p className="mt-1 text-[12px] leading-[18px] text-muted-foreground">
                          已在本机注册 {home.voiceprint.enrolled} 段我的声纹模板（CAM++ 中文
                          16k）。5 秒窗口人声 ≥3 秒才判断：相似度 ≥
                          {home.voiceprint.thresholds.me.toFixed(2)}{" "}
                          才标「疑似我」，其余「待确认」；不自动判他人。阈值只是占位，未经他人样本校准。
                        </p>
                      )}
                    </div>
                  </div>
                  <div className="mt-2.5 flex flex-wrap items-center gap-2 pl-11">
                    {home.voiceprint.enrolled === 0 ? (
                      home.voiceprint.samples > 0 && (
                        <button
                          type="button"
                          disabled={busyNow}
                          className="flex min-h-9 items-center gap-1.5 rounded-full bg-primary px-4 text-[12px] text-primary-foreground disabled:opacity-40"
                          onClick={() => void onEnrollVoiceprint()}
                        >
                          {busy === "voiceprint" && (
                            <Loader2
                              aria-hidden="true"
                              className="size-3.5 animate-spin motion-reduce:animate-none"
                            />
                          )}
                          注册我的声纹（{home.voiceprint.samples} 段样本）
                        </button>
                      )
                    ) : (
                      <>
                        <button
                          type="button"
                          disabled={busyNow || sealedChunkIds.length === 0}
                          className="flex min-h-9 items-center gap-1.5 rounded-full bg-wash px-4 text-[12px] text-primary disabled:opacity-40"
                          onClick={() => void onAnalyzeVoiceprint()}
                        >
                          {busy === "voiceprint" && (
                            <Loader2
                              aria-hidden="true"
                              className="size-3.5 animate-spin motion-reduce:animate-none"
                            />
                          )}
                          分析已封口录音（{sealedChunkIds.length} 段）
                        </button>
                        <span className="text-[11px] text-muted-foreground">
                          已分析 {home.voiceprint.analyzed} 段
                        </span>
                        {home.voiceprint.samples > 0 && (
                          <button
                            type="button"
                            disabled={busyNow}
                            className="min-h-9 rounded-full px-2 text-[11px] text-muted-foreground disabled:opacity-40"
                            onClick={() => void onEnrollVoiceprint()}
                          >
                            重新注册
                          </button>
                        )}
                      </>
                    )}
                  </div>
                </section>
              )}

              {/* 文件与影子日记 */}
              <div className="mt-1 flex items-center justify-between px-1">
                <h2 className="text-[15px] leading-[22px] text-foreground">录音文件</h2>
                <span className={SECTION_TITLE}>
                  {dayGroups.reduce((sum, g) => sum + g.entries.length, 0)} 段
                </span>
              </div>

              {dayGroups.length === 0 ? (
                <section className={cn(CARD, "px-4 py-6")} aria-label="空录音列表">
                  <div className="flex flex-col items-center gap-2 text-center">
                    <span className="flex size-10 items-center justify-center rounded-full bg-wash text-primary">
                      <AudioLines aria-hidden="true" className="size-5" />
                    </span>
                    <p className="text-[13px] leading-[20px] text-muted-foreground">
                      还没有保存的录音。
                      <br />
                      只保存判为人声的片段，纯静音不会产生文件。
                    </p>
                  </div>
                </section>
              ) : (
                dayGroups.map((group) => {
                  const dayEntries = group.entries;
                  const dayId = `day:${group.key}`;
                  const daySpeak = dayEntries.reduce((sum, e) => sum + e.chunk.speechMs, 0);
                  const daySaved = dayEntries.reduce((sum, e) => sum + e.chunk.durationMs, 0);
                  const dayBytes = dayEntries.reduce((sum, e) => sum + e.chunk.bytes + 44, 0);
                  const daySealedIds = dayEntries
                    .filter(
                      (e) =>
                        e.chunk.sealed &&
                        e.session.state !== "recording" &&
                        e.session.state !== "paused",
                    )
                    .map((e) => e.chunk.id);
                  const diary = shadowDiaryEntries(dayEntries);
                  return (
                    <section
                      key={group.key}
                      className="flex flex-col gap-2"
                      aria-label={`${group.key} 的录音`}
                    >
                      <div className="flex items-center gap-2 px-1 pt-1">
                        <div className="min-w-0 flex-1">
                          <div className="truncate text-[14px] leading-[20px] text-foreground">
                            {group.key === today ? "今天 · " : ""}
                            {formatDayTitle(group.key)}
                          </div>
                          <div className="mt-0.5 truncate text-[12px] leading-[17px] text-muted-foreground">
                            {dayEntries.length} 段 · 人声 {formatDuration(daySpeak)} / 保留{" "}
                            {formatDuration(daySaved)} · {formatBytes(dayBytes)}
                          </div>
                        </div>
                        <button
                          type="button"
                          disabled={busyNow || daySealedIds.length === 0}
                          className="min-h-10 shrink-0 rounded-full bg-wash px-3.5 text-[12px] text-primary disabled:opacity-40"
                          onClick={() => void transcribeIds(daySealedIds, false)}
                        >
                          {busy === "transcribe" ? "提交中…" : "转写"}
                        </button>
                        <button
                          type="button"
                          disabled={busyNow || daySealedIds.length === 0}
                          aria-label={`删除 ${group.key} 的全部非活动录音`}
                          className={cn(
                            "min-h-10 shrink-0 rounded-full px-2.5 text-[12px] disabled:opacity-40",
                            confirmKey === dayId ? "text-destructive" : "text-muted-foreground",
                          )}
                          onClick={() => void requestDelete(dayId, daySealedIds)}
                        >
                          {confirmKey === dayId ? "确认删除" : "删除当天"}
                        </button>
                      </div>

                      {dayEntries.map((entry) => {
                        const chunkId = entry.chunk.id;
                        const active =
                          entry.session.state === "recording" || entry.session.state === "paused";
                        return (
                          <ChunkCard
                            key={chunkId}
                            entry={entry}
                            busy={busyNow}
                            confirmingDelete={confirmKey === `chunk:${chunkId}`}
                            onDeleteRequest={() => {
                              if (active) {
                                toast("正在录音的会话不能删除，请先结束录音");
                                return;
                              }
                              void requestDelete(`chunk:${chunkId}`, [chunkId]);
                            }}
                            onRetry={() => void transcribeIds([chunkId], true)}
                            expanded={Boolean(expanded[chunkId])}
                            onToggleExpand={() =>
                              setExpanded((prev) => ({ ...prev, [chunkId]: !prev[chunkId] }))
                            }
                          />
                        );
                      })}

                      {diary.length > 0 && (
                        <div className="rounded-2xl border-[0.5px] border-border bg-wash px-4 py-3.5">
                          <div className="flex items-center gap-1.5">
                            <CheckCircle2 aria-hidden="true" className="size-3.5 text-primary" />
                            <span className="text-[13px] leading-[18px] text-foreground">
                              影子日记草稿
                            </span>
                            <span className="ml-auto rounded-full bg-card px-2 py-0.5 text-[11px] text-muted-foreground">
                              未核验 · 仅摘录
                            </span>
                          </div>
                          <p className="mt-1 text-[12px] leading-[18px] text-muted-foreground">
                            按时间摘录已转写文本，不做改写，也不保证转发/说话人正确；只用于验证链路。
                          </p>
                          <ol className="mt-3 flex flex-col gap-2.5">
                            {diary.map((item) => (
                              <li
                                key={item.chunkId}
                                className="border-l-2 border-primary/30 pl-2.5"
                              >
                                <div className="text-[11px] leading-[15px] text-primary tabular-nums">
                                  {item.time}
                                </div>
                                <p className="mt-0.5 text-[13px] leading-[20px] whitespace-pre-wrap text-foreground">
                                  {item.text}
                                </p>
                              </li>
                            ))}
                          </ol>
                        </div>
                      )}
                    </section>
                  );
                })
              )}

              {allChunkIds.length > 0 && (
                <div className="flex justify-center pt-1">
                  <button
                    type="button"
                    disabled={busyNow}
                    className={cn(
                      "min-h-10 rounded-full px-4 text-[12px] disabled:opacity-40",
                      confirmKey === "all" ? "text-destructive" : "text-muted-foreground",
                    )}
                    onClick={() => void requestDelete("all", allChunkIds)}
                  >
                    {confirmKey === "all" ? "再点一次：删除全部录音" : "删除全部录音"}
                  </button>
                </div>
              )}
            </>
          )}
        </div>
      </PageScroll>
    </MobilePage>
  );
}
