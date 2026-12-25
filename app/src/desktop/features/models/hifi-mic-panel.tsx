import { Mic, Square } from "lucide-react";
import { useEffect, useState } from "react";
import { toast } from "sonner";
import type { DesktopHifiLiveStatus } from "@/protocol/hifi";
import {
  hifiDesktopLiveStatus,
  hifiDesktopLiveStop,
  normalizeError,
  subscribeHifiLive,
} from "@/shared/lib/tauri";

function clock(ms: number): string {
  const total = Math.max(0, Math.floor(ms / 1000));
  const minutes = Math.floor(total / 60);
  const seconds = total % 60;
  return `${minutes}:${String(seconds).padStart(2, "0")}`;
}

/**
 * 语音页「手机当电脑麦克风」面板（D169）：
 * 手机采集 48 kHz 原声 → 电脑虚拟输入（优先 BlackHole 2ch）；本面板只显示与停止。
 */
export function HiFiMicPanel() {
  const [status, setStatus] = useState<DesktopHifiLiveStatus | null>(null);
  const [busy, setBusy] = useState(false);
  const [now, setNow] = useState(() => Date.now());

  useEffect(() => {
    const load = () => {
      void hifiDesktopLiveStatus()
        .then(setStatus)
        .catch(() => undefined);
    };
    load();
    const unsubscribe = subscribeHifiLive((next) => {
      setStatus(next);
      setNow(Date.now());
    });
    const onFocus = () => load();
    window.addEventListener("focus", onFocus);
    return () => {
      unsubscribe();
      window.removeEventListener("focus", onFocus);
    };
  }, []);

  useEffect(() => {
    if (!status?.active) return;
    const timer = window.setInterval(() => setNow(Date.now()), 500);
    return () => window.clearInterval(timer);
  }, [status?.active]);

  const active = Boolean(status?.active);
  const elapsed = status?.startedAt ? Math.max(status.elapsedMs, now - status.startedAt) : 0;

  const stop = async () => {
    if (busy) return;
    setBusy(true);
    try {
      const next = await hifiDesktopLiveStop();
      setStatus(next);
      toast("已停止接收手机麦克风");
    } catch (error) {
      toast.error(normalizeError(error));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="flex flex-col gap-3">
      <p className="m-0 text-[13px] leading-[20px] text-muted-foreground">
        在手机日记页点「给电脑当麦克风」，48 kHz 原声会实时输出到电脑的虚拟输入设备。
        然后在会议或录音软件里把这个设备选为麦克风即可；手机通知栏、手机页面或这里都能停止。
        需要电脑已安装虚拟声卡（优先使用 BlackHole 2ch）。
      </p>

      {active ? (
        <div className="dsl-card flex items-center gap-3 p-4">
          <span
            aria-hidden="true"
            className="flex size-9 shrink-0 items-center justify-center rounded-full bg-[var(--ios-green)]/15 text-[var(--ios-green)]"
          >
            <Mic className="size-4" />
          </span>
          <div className="min-w-0 flex-1">
            <div className="text-[14px] leading-[20px] font-medium text-foreground">
              正在接收手机原声 · 48 kHz
            </div>
            <div className="mt-0.5 text-[12px] leading-[18px] text-muted-foreground">
              输出到 {status?.deviceName || "虚拟输入设备"} · {clock(elapsed)}
              {status ? ` · ${status.frames} 帧` : ""}
            </div>
          </div>
          <button
            type="button"
            disabled={busy}
            onClick={() => void stop()}
            className="flex h-9 shrink-0 items-center gap-1.5 rounded-full bg-destructive/10 px-3 text-[12px] font-medium text-destructive transition-opacity disabled:opacity-40"
          >
            <Square aria-hidden="true" className="size-3 fill-current" />
            停止
          </button>
        </div>
      ) : (
        <div className="dsl-card px-4 py-3">
          <p className="m-0 text-[13px] leading-[20px] text-muted-foreground">
            未开启。请拿起手机，在日记页点「给电脑当麦克风」，连接成功后这里会自动显示。
          </p>
        </div>
      )}

      {status?.error && !active && (
        <p role="alert" className="m-0 text-[12px] leading-[18px] text-destructive">
          {status.error}
        </p>
      )}
    </div>
  );
}
