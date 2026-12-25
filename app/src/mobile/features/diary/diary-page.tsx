import { cn } from "cn";
import {
  AlertCircle,
  BatteryCharging,
  ChevronRight,
  Fingerprint,
  KeyRound,
  Loader2,
  Mic,
  Pause,
  Play,
  RefreshCw,
  Square,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";
import { toast } from "sonner";
import { useAlwaysOnStore } from "@/mobile/features/always-on/always-on-store";
import {
  formatBytes,
  formatClock,
  formatDuration,
  formatElapsed,
  percent,
} from "@/mobile/features/always-on/format";
import { AmbientRecordCard } from "@/mobile/features/diary/diary-ambient-record";
import {
  DiaryCalendarView,
  type DiaryCalendarViewMode,
} from "@/mobile/features/diary/diary-calendar-view";
import { HifiAudioCard } from "@/mobile/features/diary/hifi-audio-card";
import { MemoDetailPage } from "@/mobile/features/memo/memo-detail-page";
import { MemoRecordBar } from "@/mobile/features/memo/memo-record-bar";
import { useMemoRecorder } from "@/mobile/features/memo/memo-recorder";
import { useMemoStore } from "@/mobile/features/memo/memo-store";
import { micBusyNow } from "@/mobile/features/mic/mic-store";
import { MobilePage } from "@/mobile/shell/page";
import { PageHeader } from "@/mobile/shell/page-header";
import { pushBackHandler } from "@/mobile/system-back";
import { useUiStore } from "@/mobile/ui-store";
import {
  ALWAYS_ON_STOP_REASON_LABEL,
  type AlwaysOnState,
  type AlwaysOnVoiceprintOverview,
} from "@/protocol/always-on";
import type { DiaryRecord } from "@/protocol/diary";
import { type MemoStatus, memoStatusLabel, memoTypeLabel } from "@/protocol/memo";
import { dayKey, formatDayTitle } from "@/shared/lib/calendar";
import {
  countRecordsByDay,
  flattenAmbientEntries,
  mergeDiaryRecords,
  recordsForDay,
} from "@/shared/lib/diary";
import {
  alwaysOnOpenBatterySettings,
  memoSyncNow,
  normalizeError,
  subscribeAlwaysOn,
} from "@/shared/lib/tauri";

const CARD = "overflow-hidden rounded-2xl border-[0.5px] border-border bg-card";
const CALENDAR_KEY = "sidekick:diary:calendar";

/** 浏览器 QA 用：?diaryView=month（兼容旧 ?memoView）直接打开月视角。 */
function initialCalendarView(): DiaryCalendarViewMode {
  if (import.meta.env.DEV && typeof window !== "undefined") {
    const params = new URLSearchParams(window.location.search);
    const requested = params.get("diaryView") ?? params.get("memoView");
    if (requested === "month" || requested === "week") return requested;
  }
  return readCalendarView();
}

function readCalendarView(): DiaryCalendarViewMode {
  if (typeof localStorage === "undefined") return "week";
  try {
    return localStorage.getItem(CALENDAR_KEY) === "month" ? "month" : "week";
  } catch {
    return "week";
  }
}

function writeCalendarView(view: DiaryCalendarViewMode): void {
  if (typeof localStorage === "undefined") return;
  try {
    localStorage.setItem(CALENDAR_KEY, view);
  } catch {
    // localStorage 不可用只影响记忆，不影响日历。
  }
}

/** 状态色：失败珊瑚、等网络琥珀、处理中薄荷、其余中性。 */
function statusClass(status: MemoStatus): string {
  switch (status) {
    case "failed":
      return "text-destructive";
    case "offline":
      return "text-decide";
    case "transcribing":
    case "structuring":
    case "pending":
      return "text-signal";
    case "done":
      return "text-muted-foreground";
  }
}

function stateLabel(state: AlwaysOnState): string {
  switch (state) {
    case "recording":
      return "正在连续记录";
    case "paused":
      return "已暂停";
    default:
      return "未在连续记录";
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

function VoiceprintPilotCard({
  overview,
  busy,
  sealedCount,
  onEnroll,
  onAnalyze,
}: {
  overview: AlwaysOnVoiceprintOverview;
  busy: boolean;
  sealedCount: number;
  onEnroll: () => void;
  onAnalyze: () => void;
}) {
  return (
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
          {overview.enrolled === 0 ? (
            <p className="mt-1 text-[12px] leading-[18px] text-muted-foreground">
              {overview.samples > 0
                ? `已找到 ${overview.samples} 段注册样本。在本机算出我的声纹模板；不上传音频或向量。`
                : "还没有注册样本。先录几段清晰的话；有 ≥2 秒/段的本地样本后可在手机注册我的声纹。"}
            </p>
          ) : (
            <p className="mt-1 text-[12px] leading-[18px] text-muted-foreground">
              已在本机注册 {overview.enrolled} 段我的声纹模板（CAM++ 中文 16k）。5 秒窗口人声 ≥3
              秒才判断：相似度 ≥{overview.thresholds.me.toFixed(2)}{" "}
              才标「疑似我」，其余「待确认」；不自动判他人。阈值只是占位，未经他人样本校准。
            </p>
          )}
        </div>
      </div>
      <div className="mt-2.5 flex flex-wrap items-center gap-2 pl-11">
        {overview.enrolled === 0 ? (
          overview.samples > 0 && (
            <button
              type="button"
              disabled={busy}
              className="flex min-h-9 items-center gap-1.5 rounded-full bg-primary px-4 text-[12px] text-primary-foreground disabled:opacity-40"
              onClick={onEnroll}
            >
              {busy && (
                <Loader2
                  aria-hidden="true"
                  className="size-3.5 animate-spin motion-reduce:animate-none"
                />
              )}
              注册我的声纹（{overview.samples} 段样本）
            </button>
          )
        ) : (
          <>
            <button
              type="button"
              disabled={busy || sealedCount === 0}
              className="flex min-h-9 items-center gap-1.5 rounded-full bg-wash px-4 text-[12px] text-primary disabled:opacity-40"
              onClick={onAnalyze}
            >
              {busy && (
                <Loader2
                  aria-hidden="true"
                  className="size-3.5 animate-spin motion-reduce:animate-none"
                />
              )}
              分析已封口录音（{sealedCount} 段）
            </button>
            <span className="text-[11px] text-muted-foreground">已分析 {overview.analyzed} 段</span>
            {overview.samples > 0 && (
              <button
                type="button"
                disabled={busy}
                className="min-h-9 rounded-full px-2 text-[11px] text-muted-foreground disabled:opacity-40"
                onClick={onEnroll}
              >
                重新注册
              </button>
            )}
          </>
        )}
      </div>
    </section>
  );
}

function MemoRecordRow({
  record,
  disabled,
  onOpen,
}: {
  record: DiaryRecord;
  disabled: boolean;
  onOpen: () => void;
}) {
  const item = record.memo;
  if (!item) return null;
  const hifi = item.aiStatus === "hifi";
  const processing =
    item.status !== "done" && item.status !== "failed" && item.status !== "offline";
  return (
    <button
      type="button"
      aria-label={`${hifi ? "原声" : "说一段"} ${record.title}`}
      className={cn(
        "flex min-h-[64px] w-full items-center gap-3 px-4 py-3 text-left active:bg-wash",
        disabled && "opacity-60",
      )}
      disabled={disabled}
      onClick={onOpen}
    >
      <span
        aria-hidden="true"
        className="flex size-9 shrink-0 items-center justify-center rounded-[10px] bg-muted text-[13px] font-medium text-muted-foreground"
      >
        {memoTypeLabel(item.memoType).slice(0, 1)}
      </span>
      <span className="min-w-0 flex-1">
        <span className="block truncate text-[15px] leading-[21px] text-foreground">
          {record.title}
        </span>
        <span className="mt-0.5 flex items-center gap-1.5 text-[12px] leading-[17px] text-muted-foreground">
          <span>{formatClock(record.at)}</span>
          <span aria-hidden="true">·</span>
          <span>{formatDuration(record.durationMs)}</span>
          <span aria-hidden="true">·</span>
          <span>{hifi ? "原声" : "说一段"}</span>
          {item.status !== "done" && (
            <>
              <span aria-hidden="true">·</span>
              <span className={statusClass(item.status)}>
                {processing ? "处理中" : memoStatusLabel(item.status)}
              </span>
            </>
          )}
        </span>
      </span>
      {item.status === "done" && !item.synced && (
        <span
          role="img"
          aria-label="还没同步到电脑"
          className="size-1.5 shrink-0 rounded-full bg-decide"
        />
      )}
      <ChevronRight aria-hidden="true" className="size-4 shrink-0 text-muted-foreground/70" />
    </button>
  );
}

/**
 * 手机「日记」全屏页（D167）：一个入口、一套日历、一天的时间线。
 *
 * 记录来自两条已验证的采集管道：说一段（原语音备忘录）与连续记录（原全天录音）。
 * 录音仅取开始时间归日，同一天按时间正序展示；连续记录仍在后台由原生服务维持。
 */
export function DiaryPage() {
  const items = useMemoStore((state) => state.items);
  const memoLoading = useMemoStore((state) => state.loading);
  const memoError = useMemoStore((state) => state.error);
  const key = useMemoStore((state) => state.key);
  const loadMemos = useMemoStore((state) => state.load);
  const loadKey = useMemoStore((state) => state.loadKey);
  const setRecorderPhase = useMemoStore((state) => state.setRecorderPhase);
  const setView = useUiStore((state) => state.setView);
  const openSettings = useUiStore((state) => state.openSettings);

  const home = useAlwaysOnStore((state) => state.home);
  const ambientLoading = useAlwaysOnStore((state) => state.loading);
  const busy = useAlwaysOnStore((state) => state.busy);
  const ambientError = useAlwaysOnStore((state) => state.error);
  const fetchHome = useAlwaysOnStore((state) => state.fetchHome);
  const startAmbient = useAlwaysOnStore((state) => state.start);
  const pauseAmbient = useAlwaysOnStore((state) => state.pause);
  const resumeAmbient = useAlwaysOnStore((state) => state.resume);
  const stopAmbient = useAlwaysOnStore((state) => state.stop);
  const transcribeAmbient = useAlwaysOnStore((state) => state.transcribe);
  const removeAmbient = useAlwaysOnStore((state) => state.remove);
  const enrollVoiceprint = useAlwaysOnStore((state) => state.enrollVoiceprint);
  const analyzeVoiceprint = useAlwaysOnStore((state) => state.analyzeVoiceprint);
  const clearAmbientError = useAlwaysOnStore((state) => state.clearError);

  const [selectedKey, setSelectedKey] = useState(() => dayKey(Date.now()));
  const [calendarView, setCalendarView] = useState<DiaryCalendarViewMode>(initialCalendarView);
  const [todayNonce, setTodayNonce] = useState(0);
  const [selectedMemoId, setSelectedMemoId] = useState<string | null>(null);
  const [confirmKey, setConfirmKey] = useState<string | null>(null);
  const [expanded, setExpanded] = useState<Record<string, boolean>>({});

  const recorder = useMemoRecorder({
    onSaved: (memo) => {
      toast.success("已存到这一天，正在整理");
      setSelectedKey(dayKey(memo.createdAt));
      void loadMemos();
    },
    onError: (message) => toast.error(message),
  });

  const load = useCallback(() => {
    void loadMemos();
    void loadKey();
    void memoSyncNow().catch(() => undefined);
    void fetchHome(true);
  }, [fetchHome, loadKey, loadMemos]);

  useEffect(() => {
    load();
  }, [load]);

  // 连续记录状态每 1.5 秒刷新；转写队列事件与回前台也刷新。
  useEffect(() => {
    const unsubscribe = subscribeAlwaysOn(() => void fetchHome(true));
    const timer = window.setInterval(() => {
      if (!document.hidden) void fetchHome(true);
    }, 1500);
    const onVisible = () => {
      if (!document.hidden) void fetchHome(true);
    };
    document.addEventListener("visibilitychange", onVisible);
    return () => {
      unsubscribe();
      window.clearInterval(timer);
      document.removeEventListener("visibilitychange", onVisible);
    };
  }, [fetchHome]);

  // 让 ui-store / 返回键知道说一段正在录音。
  useEffect(() => {
    setRecorderPhase(recorder.phase);
  }, [recorder.phase, setRecorderPhase]);
  useEffect(() => () => setRecorderPhase("idle"), [setRecorderPhase]);

  // 删除确认 3 秒后自动复位，避免误触后长期停留在“再点一次”。
  useEffect(() => {
    if (confirmKey === null) return;
    const timer = window.setTimeout(() => setConfirmKey(null), 3000);
    return () => window.clearTimeout(timer);
  }, [confirmKey]);

  const goBack = useCallback(() => {
    if (recorder.phase === "starting") {
      toast("正在打开麦克风…");
      return;
    }
    if (recorder.phase === "saving") {
      toast("正在保存…");
      return;
    }
    if (recorder.phase === "recording") {
      void recorder.stop();
      toast("录音已停止并保存");
      return;
    }
    if (selectedMemoId) {
      setSelectedMemoId(null);
      return;
    }
    if (calendarView === "month") {
      setCalendarView("week");
      return;
    }
    setView("pet");
  }, [calendarView, recorder, selectedMemoId, setView]);

  useEffect(
    () =>
      pushBackHandler(() => {
        if (recorder.phase === "starting") {
          toast("正在打开麦克风…");
          return true;
        }
        if (recorder.phase === "saving") {
          toast("正在保存…");
          return true;
        }
        if (recorder.phase === "recording") {
          void recorder.stop();
          toast("录音已停止并保存");
          return true;
        }
        if (calendarView === "month") {
          setCalendarView("week");
          return true;
        }
        return false;
      }),
    [calendarView, recorder],
  );

  const sessions = useMemo(() => home?.sessions ?? [], [home]);
  const ambientEntries = useMemo(() => flattenAmbientEntries(sessions), [sessions]);
  const records = useMemo(() => mergeDiaryRecords(items, ambientEntries), [items, ambientEntries]);
  const counts = useMemo(() => countRecordsByDay(records), [records]);
  const dayRecords = useMemo(() => recordsForDay(records, selectedKey), [records, selectedKey]);
  const dayAmbient = useMemo(
    () => dayRecords.flatMap((record) => (record.ambient ? [record.ambient] : [])),
    [dayRecords],
  );
  const daySealedIds = useMemo(
    () =>
      dayAmbient
        .filter(
          (entry) =>
            entry.chunk.sealed &&
            entry.session.state !== "recording" &&
            entry.session.state !== "paused",
        )
        .map((entry) => entry.chunk.id),
    [dayAmbient],
  );
  const allSealedChunkIds = useMemo(
    () =>
      ambientEntries
        .filter(
          (entry) =>
            entry.chunk.sealed &&
            entry.session.state !== "recording" &&
            entry.session.state !== "paused",
        )
        .map((entry) => entry.chunk.id),
    [ambientEntries],
  );
  const allChunkIds = useMemo(
    () =>
      ambientEntries
        .filter((entry) => entry.session.state !== "recording" && entry.session.state !== "paused")
        .map((entry) => entry.chunk.id),
    [ambientEntries],
  );

  const live = home?.live;
  const state: AlwaysOnState = live?.state ?? "idle";
  const today = dayKey(Date.now());
  const todayLanded = selectedKey === today;
  const recording = recorder.phase !== "idle";
  const busyNow = busy !== null;
  const keyMissing = key ? !key.hasKey : home ? !home.keyConfigured : false;

  const changeView = (next: DiaryCalendarViewMode) => {
    setCalendarView(next);
    writeCalendarView(next);
  };

  const onStartAmbient = async () => {
    if (micBusyNow()) {
      toast.error("语音输入正在使用麦克风，请先结束");
      return;
    }
    if (recording) {
      toast.error("正在说一段，请先结束");
      return;
    }
    if (state !== "idle") return;
    const ok = await startAmbient();
    if (ok) toast.success("已开始连续记录，可以锁屏或切到别的 App");
    else toast.error(useAlwaysOnStore.getState().error ?? "开始录音失败");
  };

  const onPauseAmbient = async () => {
    if (await pauseAmbient()) toast.success("已暂停并封口保存");
    else toast.error(useAlwaysOnStore.getState().error ?? "暂停失败");
  };

  const onResumeAmbient = async () => {
    if (await resumeAmbient()) toast.success("已继续连续记录，将新开一个分片");
    else toast.error(useAlwaysOnStore.getState().error ?? "继续录音失败");
  };

  const onStopAmbient = async () => {
    if (await stopAmbient()) toast.success("连续记录已结束并保存");
    else toast.error(useAlwaysOnStore.getState().error ?? "结束录音失败");
  };

  const transcribe = async (ids: string[], force: boolean) => {
    if (!home?.keyConfigured) {
      toast.error("尚未配置百炼 Key，录音不受影响；转写需要先配置");
      return;
    }
    const count = await transcribeAmbient(ids, force);
    if (count > 0) toast.success(`已加入转写队列（${count} 段）`);
    else if (!useAlwaysOnStore.getState().error) toast("没有需要转写的已封口分片");
    else toast.error(useAlwaysOnStore.getState().error ?? "转写失败");
  };

  const requestDelete = async (target: string, ids: string[]) => {
    if (busyNow) return;
    if (confirmKey !== target) {
      setConfirmKey(target);
      return;
    }
    setConfirmKey(null);
    if (ids.length === 0) return;
    const count = await removeAmbient(ids);
    if (count > 0) toast.success(`已删除 ${count} 段录音`);
    else toast.error(useAlwaysOnStore.getState().error ?? "没有删除任何录音");
  };

  const onEnrollVoiceprint = async () => {
    const count = await enrollVoiceprint();
    if (count > 0) toast.success(`已在本机注册 ${count} 段我的声纹模板`);
    else toast.error(useAlwaysOnStore.getState().error ?? "声纹注册失败");
  };

  const onAnalyzeVoiceprint = async () => {
    if (allSealedChunkIds.length === 0) {
      toast("还没有已封口的录音分片");
      return;
    }
    const count = await analyzeVoiceprint(allSealedChunkIds);
    if (count > 0) toast.success(`本机声纹分析完成（${count} 段）`);
    else toast.error(useAlwaysOnStore.getState().error ?? "声纹分析失败");
  };

  const openMemo = (id: string) => {
    if (recording) {
      toast("录音中，先结束后再打开");
      return;
    }
    setSelectedMemoId(id);
  };

  if (selectedMemoId) {
    return <MemoDetailPage id={selectedMemoId} onBack={() => setSelectedMemoId(null)} />;
  }

  return (
    <MobilePage aria-label="日记">
      <PageHeader
        title="日记"
        onBack={goBack}
        backLabel="返回"
        right={
          <button
            type="button"
            aria-label="回到今天"
            aria-disabled={recording || undefined}
            disabled={recording}
            className={cn(
              "flex size-11 items-center justify-center text-[13px] active:bg-wash disabled:opacity-50",
              todayLanded ? "text-muted-foreground" : "text-primary",
            )}
            onClick={() => {
              setSelectedKey(dayKey(Date.now()));
              setTodayNonce((value) => value + 1);
            }}
          >
            今天
          </button>
        }
      />

      <div className="flex-none px-4 pt-1">
        <DiaryCalendarView
          counts={counts}
          selectedKey={selectedKey}
          view={calendarView}
          disabled={recording}
          resetToken={todayNonce}
          onSelect={setSelectedKey}
          onViewChange={changeView}
        />
      </div>

      <div className="min-h-0 flex-1 overflow-y-auto overscroll-contain px-4 pt-2 pb-4">
        {memoError && (
          <p
            role="alert"
            className="mb-2 rounded-2xl border-[0.5px] border-destructive bg-card px-4 py-3 text-[13px] text-destructive"
          >
            {memoError}
          </p>
        )}
        {ambientError && (
          <div className="mb-2 flex items-start gap-2 rounded-2xl border-[0.5px] border-destructive/30 bg-destructive/10 px-3.5 py-3 text-destructive">
            <AlertCircle aria-hidden="true" className="mt-0.5 size-4 shrink-0" />
            <div className="min-w-0 flex-1 text-[13px] leading-[19px]">{ambientError}</div>
            <button
              type="button"
              className="shrink-0 text-[12px] underline-offset-2 active:underline"
              onClick={clearAmbientError}
            >
              知道了
            </button>
          </div>
        )}

        <HifiAudioCard
          onSaved={(memo) => {
            toast.success("原声已保存到日记，可同步/导出到电脑");
            setSelectedKey(dayKey(memo.createdAt));
            void loadMemos();
          }}
        />

        {/* 连续记录（原全天录音）：日记页内的一个捕获方式 */}
        <section className={cn(CARD, "px-4 py-3.5")} aria-label="连续记录">
          <div className="flex items-center gap-2">
            <span
              aria-hidden="true"
              className={cn(
                "inline-block size-2 shrink-0 rounded-full",
                stateDotClass(state),
                state === "recording" && "motion-safe:animate-pulse",
              )}
            />
            <span className="shrink-0 text-[14px] leading-[20px] font-medium whitespace-nowrap text-foreground">
              连续记录
            </span>
            <span className="text-[12px] leading-[17px] whitespace-nowrap text-muted-foreground">
              {stateLabel(state)}
            </span>
            <span className="ml-auto shrink-0 text-[11px] whitespace-nowrap text-muted-foreground">
              只存人声 · 锁屏继续
            </span>
          </div>

          {state === "idle" ? (
            <>
              <p className="mt-2 text-[12px] leading-[18px] text-muted-foreground">
                原「全天录音」。点开始后在通知栏或锁屏也可暂停/继续/结束；安静时自动丢弃，不上传。
              </p>
              {live?.stopReason && (
                <p className="mt-1 text-[11px] leading-[16px] text-muted-foreground">
                  上次：{ALWAYS_ON_STOP_REASON_LABEL[live.stopReason] ?? live.stopReason}
                </p>
              )}
              <button
                type="button"
                disabled={busyNow || recording}
                className="mt-3 flex min-h-11 w-full items-center justify-center gap-2 rounded-full bg-primary px-5 text-[14px] text-primary-foreground transition-opacity active:opacity-85 disabled:opacity-50"
                onClick={() => void onStartAmbient()}
              >
                {busy === "start" ? (
                  <Loader2
                    aria-hidden="true"
                    className="size-4 animate-spin motion-reduce:animate-none"
                  />
                ) : (
                  <Mic aria-hidden="true" className="size-4" />
                )}
                开始连续记录
              </button>
            </>
          ) : (
            <>
              <div className="mt-2 flex items-baseline gap-2">
                <span
                  role="timer"
                  className="text-[38px] leading-[46px] tracking-tight text-foreground tabular-nums"
                  aria-label={`有效录音时长 ${formatDuration(live?.recordingMs ?? 0)}`}
                >
                  {formatElapsed(live?.recordingMs ?? 0)}
                </span>
              </div>
              <p className="mt-1 text-[12px] leading-[18px] text-muted-foreground">
                {state === "recording"
                  ? "正在锁屏后台录制；只说人声，安静时自动丢弃。"
                  : "已暂停并封口保存；继续会新开分片，期间不会录音。"}
              </p>
              {live?.error && (
                <p className="mt-2 text-[12px] leading-[18px] text-destructive">{live.error}</p>
              )}

              <div className="mt-3 flex gap-2.5">
                {state === "recording" && (
                  <>
                    <button
                      type="button"
                      disabled={busyNow}
                      className="flex min-h-11 flex-1 items-center justify-center gap-2 rounded-full bg-secondary px-4 text-[14px] text-secondary-foreground active:opacity-80 disabled:opacity-50"
                      onClick={() => void onPauseAmbient()}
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
                      className="flex min-h-11 flex-1 items-center justify-center gap-2 rounded-full bg-destructive px-4 text-[14px] text-destructive-foreground active:opacity-85 disabled:opacity-50"
                      onClick={() => void onStopAmbient()}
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
                      className="flex min-h-11 flex-1 items-center justify-center gap-2 rounded-full bg-primary px-4 text-[14px] text-primary-foreground active:opacity-85 disabled:opacity-50"
                      onClick={() => void onResumeAmbient()}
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
                      className="flex min-h-11 flex-1 items-center justify-center gap-2 rounded-full bg-destructive px-4 text-[14px] text-destructive-foreground active:opacity-85 disabled:opacity-50"
                      onClick={() => void onStopAmbient()}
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

              <p className="mt-2.5 text-center text-[11px] leading-[16px] text-muted-foreground">
                通知栏可暂停/继续/停止；离开本页不影响录音
              </p>
              <button
                type="button"
                className="mt-2 flex min-h-10 w-full items-center justify-center gap-1.5 rounded-full text-[12px] text-primary active:bg-wash"
                onClick={() => {
                  void alwaysOnOpenBatterySettings().catch((e: unknown) => {
                    toast.error(normalizeError(e));
                  });
                }}
              >
                <BatteryCharging aria-hidden="true" className="size-3.5" />
                锁屏后台保活：打开系统电池优化设置
              </button>
            </>
          )}
        </section>

        {!home && (
          <div
            className={cn(CARD, "mt-2 px-4 py-3 text-[12px] leading-[18px] text-muted-foreground")}
          >
            {ambientLoading ? (
              "正在读取连续记录状态…"
            ) : (
              <span className="flex items-center justify-between gap-2">
                暂时读不到连续记录状态；说一段和日记不受影响。
                <button
                  type="button"
                  className="min-h-9 shrink-0 rounded-full px-2 text-[12px] text-primary active:bg-wash"
                  onClick={() => void fetchHome(false)}
                >
                  重试
                </button>
              </span>
            )}
          </div>
        )}

        {keyMissing && (
          <button
            type="button"
            className={cn(
              "mt-2 flex w-full items-center gap-2 rounded-2xl border-[0.5px] border-decide bg-card px-4 py-3 text-left",
              recording && "opacity-60",
            )}
            disabled={recording}
            onClick={() => openSettings("bailian-key")}
          >
            <KeyRound aria-hidden="true" className="size-4 shrink-0 text-decide" />
            <span className="min-w-0 flex-1 text-[13px] leading-[19px] text-foreground">
              还没有百炼 Key。说一段的整理和连续记录转写都需要它；可电脑配对或粘贴。
            </span>
            <ChevronRight aria-hidden="true" className="size-4 shrink-0 text-decide" />
          </button>
        )}

        <div className="flex items-baseline justify-between px-1 pt-3 pb-2">
          <h2 className="m-0 text-[13px] leading-[18px] font-semibold text-foreground">
            {formatDayTitle(selectedKey)}
          </h2>
          <div className="flex items-center gap-1.5">
            <span className="text-[11.5px] text-muted-foreground">{dayRecords.length} 条</span>
            {dayAmbient.length > 0 && (
              <button
                type="button"
                disabled={busyNow || daySealedIds.length === 0}
                className="min-h-9 rounded-full bg-wash px-3 text-[12px] text-primary disabled:opacity-40"
                onClick={() => void transcribe(daySealedIds, false)}
              >
                {busy === "transcribe" ? "提交中…" : "转写"}
              </button>
            )}
            <button
              type="button"
              aria-label="刷新日记"
              disabled={recording}
              className="flex min-h-9 min-w-9 items-center justify-center rounded-full text-muted-foreground active:bg-wash disabled:opacity-40"
              onClick={load}
            >
              <RefreshCw
                aria-hidden="true"
                className={cn("size-3.5", (memoLoading || ambientLoading) && "animate-spin")}
              />
            </button>
          </div>
        </div>

        {dayRecords.length === 0 ? (
          <div className="mt-8 px-6 text-center">
            <p className="m-0 text-[15px] leading-[21px] text-foreground">
              {records.length === 0 ? "还没有记录" : "这一天还没有记录"}
            </p>
            <p className="mt-1 text-[13px] leading-[19px] text-muted-foreground">
              {records.length === 0
                ? "在下面说一段，或点上面「开始连续记录」。"
                : "换一天看看，或在下面说一段。"}
            </p>
          </div>
        ) : (
          <div className="flex flex-col gap-2">
            {dayRecords.map((record) =>
              record.source === "voice" ? (
                <div key={`voice-${record.id}`} className={CARD}>
                  <MemoRecordRow
                    record={record}
                    disabled={recording}
                    onOpen={() => openMemo(record.id)}
                  />
                </div>
              ) : record.ambient ? (
                <AmbientRecordCard
                  key={`ambient-${record.id}`}
                  entry={record.ambient}
                  busy={busyNow}
                  confirmingDelete={confirmKey === `chunk:${record.id}`}
                  onDeleteRequest={() => {
                    const active =
                      record.ambient?.session.state === "recording" ||
                      record.ambient?.session.state === "paused";
                    if (active) {
                      toast("正在录音的会话不能删除，请先结束录音");
                      return;
                    }
                    void requestDelete(`chunk:${record.id}`, [record.id]);
                  }}
                  onRetry={() => void transcribe([record.id], true)}
                  expanded={Boolean(expanded[record.id])}
                  onToggleExpand={() =>
                    setExpanded((prev) => ({ ...prev, [record.id]: !prev[record.id] }))
                  }
                />
              ) : null,
            )}
          </div>
        )}

        {home?.voiceprint && (
          <div className="mt-3">
            <VoiceprintPilotCard
              overview={home.voiceprint}
              busy={busyNow}
              sealedCount={allSealedChunkIds.length}
              onEnroll={() => void onEnrollVoiceprint()}
              onAnalyze={() => void onAnalyzeVoiceprint()}
            />
          </div>
        )}

        {allChunkIds.length > 0 && (
          <div className="mt-3 flex justify-center">
            <button
              type="button"
              disabled={busyNow}
              className={cn(
                "min-h-10 rounded-full px-4 text-[12px] disabled:opacity-40",
                confirmKey === "all" ? "text-destructive" : "text-muted-foreground",
              )}
              onClick={() => void requestDelete("all", allChunkIds)}
            >
              {confirmKey === "all" ? "再点一次：删除全部连续录音" : "删除全部连续录音"}
            </button>
          </div>
        )}
      </div>

      <MemoRecordBar recorder={recorder} disabled={false} />
    </MobilePage>
  );
}
