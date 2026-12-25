import { cn } from "cn";
import { AlertCircle, Loader2, Mic, Square } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { formatDuration } from "@/mobile/features/always-on/format";
import type { HifiLiveStatus } from "@/protocol/hifi";
import type { MemoSummary } from "@/protocol/memo";
import {
  hifiPhoneLiveStart,
  hifiPhoneLiveStatus,
  hifiPhoneLiveStop,
  hifiPrepare,
  hifiRecordStart,
  hifiRecordStatus,
  hifiRecordStop,
  normalizeError,
} from "@/shared/lib/tauri";

type RecordPhase = "idle" | "starting" | "recording" | "saving";

const CARD = "rounded-2xl border-[0.5px] border-border bg-card";

/**
 * 高保真原声卡（D169）：
 * - 录一段原声：48 kHz 单声道 PCM16 WAV，不进云端 ASR；保存为日记里的「原声」记录，可镜像/导出；
 * - 给电脑当麦克风：手机采集 → 局域网 20 ms 帧 → 电脑 BlackHole 等虚拟输入设备。
 */
export function HifiAudioCard({ onSaved }: { onSaved: (memo: MemoSummary) => void }) {
  const [phase, setPhase] = useState<RecordPhase>("idle");
  const [busy, setBusy] = useState<string | null>(null);
  const [recordStartedAt, setRecordStartedAt] = useState(0);
  const [live, setLive] = useState<HifiLiveStatus | null>(null);
  const [now, setNow] = useState(() => Date.now());

  const phaseRef = useRef<RecordPhase>("idle");
  const finishRef = useRef<() => Promise<void>>(async () => undefined);
  phaseRef.current = phase;

  const refreshLive = useCallback(async () => {
    try {
      const status = await hifiPhoneLiveStatus();
      setLive(status);
    } catch {
      // 页面还没拿到状态时保持上一份；不打断正在录的原声。
    }
  }, []);

  useEffect(() => {
    // 页面重新挂载时如果原生录音线程还在跑，接回计时状态。
    let cancelled = false;
    void hifiRecordStatus()
      .then((status) => {
        if (cancelled || !status.active || phaseRef.current !== "idle") return;
        setRecordStartedAt(status.startedAt || Date.now());
        setPhase("recording");
      })
      .catch(() => undefined);
    void refreshLive();
    const timer = window.setInterval(() => {
      if (!document.hidden) void refreshLive();
    }, 800);
    const onVisible = () => {
      if (!document.hidden) void refreshLive();
    };
    document.addEventListener("visibilitychange", onVisible);
    return () => {
      cancelled = true;
      window.clearInterval(timer);
      document.removeEventListener("visibilitychange", onVisible);
    };
  }, [refreshLive]);

  useEffect(() => {
    if (phase !== "recording" && !live?.active) return;
    const timer = window.setInterval(() => setNow(Date.now()), 500);
    return () => window.clearInterval(timer);
  }, [phase, live?.active]);

  const finishRecord = useCallback(async () => {
    if (phaseRef.current !== "recording") return;
    phaseRef.current = "saving";
    setPhase("saving");
    setBusy("record-stop");
    try {
      const memo = await hifiRecordStop();
      setPhase("idle");
      setRecordStartedAt(0);
      onSaved(memo);
    } catch (error) {
      setPhase("idle");
      setRecordStartedAt(0);
      toast.error(normalizeError(error));
    } finally {
      setBusy(null);
    }
  }, [onSaved]);
  finishRef.current = finishRecord;

  useEffect(() => {
    const onHidden = () => {
      if (document.hidden && phaseRef.current === "recording") {
        void finishRef.current();
      }
    };
    document.addEventListener("visibilitychange", onHidden);
    return () => {
      document.removeEventListener("visibilitychange", onHidden);
      if (phaseRef.current === "recording") {
        // 离开页面时结束时当前原声会自动保存进日记；不让录音线程悄悄留在后台。
        void hifiRecordStop().catch(() => undefined);
      }
    };
  }, []);

  const startRecord = async () => {
    if (busy || phase !== "idle" || live?.active) return;
    setBusy("record-start");
    setPhase("starting");
    try {
      const prepared = await hifiPrepare();
      if (!prepared.ok) {
        setPhase("idle");
        toast.error("需要麦克风和通知权限，允许后再点一次");
        return;
      }
      const started = await hifiRecordStart();
      phaseRef.current = "recording";
      setRecordStartedAt(started.startedAt || Date.now());
      setPhase("recording");
    } catch (error) {
      phaseRef.current = "idle";
      setPhase("idle");
      toast.error(normalizeError(error));
    } finally {
      setBusy(null);
    }
  };

  const startLive = async () => {
    if (busy || live?.active || phase !== "idle") return;
    setBusy("live-start");
    try {
      const prepared = await hifiPrepare();
      if (!prepared.ok) {
        toast.error("需要麦克风和通知权限，允许后再点一次");
        return;
      }
      const status = await hifiPhoneLiveStart();
      setLive(status);
      setNow(Date.now());
      toast.success(`手机已接到电脑 · ${status.deviceName || "虚拟麦克风"}`);
    } catch (error) {
      toast.error(normalizeError(error));
      await refreshLive();
    } finally {
      setBusy(null);
    }
  };

  const stopLive = async () => {
    if (busy) return;
    setBusy("live-stop");
    try {
      const status = await hifiPhoneLiveStop();
      setLive(status);
      toast("已停止给电脑当麦克风");
    } catch (error) {
      toast.error(normalizeError(error));
      await refreshLive();
    } finally {
      setBusy(null);
    }
  };

  const recording = phase === "recording";
  const recordStarting = phase === "starting";
  const saving = phase === "saving";
  const liveActive = Boolean(live?.active);
  const recordLabel = recording
    ? `结束并保存 ${formatDuration(now - recordStartedAt)}`
    : recordStarting
      ? "正在打开麦克风…"
      : saving
        ? "正在保存原声…"
        : "录一段原声";
  const liveLabel = liveActive
    ? `停止当麦克风 ${formatDuration(now - (live?.startedAt || now))}`
    : busy === "live-start"
      ? "正在连接电脑…"
      : "给电脑当麦克风";

  return (
    <section className={cn(CARD, "mb-2 px-4 py-3.5")} aria-label="高保真原声">
      <div className="flex items-center gap-2">
        <span
          aria-hidden="true"
          className="flex size-7 shrink-0 items-center justify-center rounded-[9px] bg-wash text-primary"
        >
          <Mic className="size-3.5" />
        </span>
        <span className="text-[14px] leading-[20px] font-medium text-foreground">高保真原声</span>
        <span className="ml-auto text-[11px] whitespace-nowrap text-muted-foreground">
          48 kHz · 原声 WAV
        </span>
      </div>
      <p className="mt-2 text-[12px] leading-[18px] text-muted-foreground">
        比「说一段」更清楚，不经过识别降噪；原声存入日记，可同步、导出到电脑。
      </p>

      {live?.error && !liveActive && (
        <p
          role="alert"
          className="mt-2 flex items-start gap-1.5 text-[12px] leading-[18px] text-destructive"
        >
          <AlertCircle aria-hidden="true" className="mt-0.5 size-3.5 shrink-0" />
          {live.error}
        </p>
      )}

      <div className="mt-3 grid grid-cols-2 gap-2">
        <button
          type="button"
          disabled={Boolean(busy) || liveActive || saving || recordStarting}
          onClick={() => void (recording ? finishRecord() : startRecord())}
          className={cn(
            "flex min-h-10 items-center justify-center gap-1.5 rounded-full px-2 text-[12px] font-medium whitespace-nowrap transition-colors active:opacity-80 disabled:opacity-40",
            recording ? "bg-destructive/10 text-destructive" : "bg-primary text-primary-foreground",
          )}
        >
          {busy === "record-start" || saving ? (
            <Loader2 aria-hidden="true" className="size-3.5 animate-spin" />
          ) : recording ? (
            <Square aria-hidden="true" className="size-3 fill-current" />
          ) : (
            <Mic aria-hidden="true" className="size-3.5" />
          )}
          <span className="tabular-nums">{recordLabel}</span>
        </button>
        <button
          type="button"
          disabled={Boolean(busy) || recording || recordStarting || saving}
          onClick={() => void (liveActive ? stopLive() : startLive())}
          className={cn(
            "flex min-h-10 items-center justify-center rounded-full px-2 text-[12px] font-medium whitespace-nowrap transition-colors active:opacity-80 disabled:opacity-40",
            liveActive ? "bg-destructive/10 text-destructive" : "bg-secondary text-foreground",
          )}
        >
          {busy === "live-start" || busy === "live-stop" ? (
            <Loader2 aria-hidden="true" className="mr-1 size-3.5 animate-spin" />
          ) : null}
          <span className="tabular-nums">{liveLabel}</span>
        </button>
      </div>
      {liveActive && (
        <p className="mt-2 text-[11px] leading-[17px] text-muted-foreground">
          正在当电脑麦克风 → {live?.deviceName || "虚拟输入设备"}；锁屏/切后台继续，通知栏可停止。
        </p>
      )}
      {recording && (
        <p className="mt-2 text-[11px] leading-[17px] text-muted-foreground">
          正在录 48 kHz 原声，最长 10 分钟；切后台会停止并保存。
        </p>
      )}
    </section>
  );
}
