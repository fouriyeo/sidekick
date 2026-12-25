import { ClipboardPaste, KeyRound, Smartphone } from "lucide-react";
import { useEffect, useState } from "react";
import { toast } from "sonner";
import { useMemoStore } from "@/mobile/features/memo/memo-store";
import { memoPairRequest, normalizeError } from "@/shared/lib/tauri";

const CARD = "overflow-hidden rounded-2xl border-[0.5px] border-border bg-card";
const ROW = "flex min-h-[56px] items-center gap-4 px-4";

function Hairline() {
  return <div aria-hidden="true" className="ml-4 h-[0.5px] bg-border" />;
}

/**
 * 百炼 Key 面板（设置 › 日记与英语角 › 百炼 Key 三级页的内容）。
 *
 * 日记整理（说一段）与英语角解释共用这一把 Key。来源有两条：电脑生成 6 位码后手机输入（推荐），
 * 或直接粘贴。配对结果由 `MobileApp` 统一接 `memo.pair.result`，这里只负责发请求与展示状态。
 */
export function MemoKeyPanel() {
  const key = useMemoStore((state) => state.key);
  const loadKey = useMemoStore((state) => state.loadKey);
  const saveKey = useMemoStore((state) => state.saveKey);
  const clearKey = useMemoStore((state) => state.clearKey);

  const [keyInput, setKeyInput] = useState("");
  const [code, setCode] = useState("");
  const [busy, setBusy] = useState(false);
  const [confirmClear, setConfirmClear] = useState(false);

  useEffect(() => {
    void loadKey();
  }, [loadKey]);

  const save = async () => {
    if (busy) return;
    setBusy(true);
    try {
      await saveKey(keyInput);
      setKeyInput("");
      toast.success("Key 已保存");
    } catch (error) {
      toast.error(normalizeError(error));
    } finally {
      setBusy(false);
    }
  };

  const pair = async () => {
    if (busy) return;
    setBusy(true);
    try {
      await memoPairRequest(code);
      toast.success("配对请求已发送，等电脑确认");
    } catch (error) {
      toast.error(normalizeError(error));
    } finally {
      setBusy(false);
    }
  };

  const clear = async () => {
    if (!confirmClear) {
      setConfirmClear(true);
      return;
    }
    setConfirmClear(false);
    try {
      await clearKey();
      toast.success("已清除 Key");
    } catch (error) {
      toast.error(normalizeError(error));
    }
  };

  return (
    <div className="flex flex-col gap-3">
      <section aria-label="当前 Key" className={CARD}>
        <div className={ROW}>
          <span className="flex size-8 shrink-0 items-center justify-center rounded-[9px] bg-muted text-muted-foreground">
            <KeyRound aria-hidden="true" className="size-4" />
          </span>
          <span className="min-w-0 flex-1">
            <span className="block text-[15px] leading-[21px] text-foreground">
              {key?.hasKey ? "已配置" : "未配置"}
            </span>
            <span className="mt-1 block truncate text-[13px] leading-[19px] text-muted-foreground">
              {key?.hasKey ? (key.keyMasked ?? "") : "还没有 Key，日记和英语角用不了"}
            </span>
          </span>
          {key?.hasKey && (
            <button
              type="button"
              className="shrink-0 rounded-full px-3 py-2 text-[13px] text-destructive active:bg-wash"
              onClick={() => void clear()}
            >
              {confirmClear ? "再点一次" : "清除"}
            </button>
          )}
        </div>
      </section>

      <section aria-label="从电脑配对" className={CARD}>
        <div className={ROW}>
          <span className="flex size-8 shrink-0 items-center justify-center rounded-[9px] bg-muted text-muted-foreground">
            <Smartphone aria-hidden="true" className="size-4" />
          </span>
          <span className="min-w-0 flex-1">
            <span className="block text-[15px] leading-[21px] text-foreground">
              从电脑配对（推荐）
            </span>
            <span className="mt-1 block text-[13px] leading-[19px] text-muted-foreground">
              电脑「语音」页生成 6 位码，2 分钟内有效
            </span>
          </span>
        </div>
        <Hairline />
        <div className="flex items-center gap-2 px-4 py-3">
          <input
            type="text"
            inputMode="numeric"
            maxLength={6}
            aria-label="6 位配对码"
            placeholder="6 位配对码"
            className="min-h-10 min-w-0 flex-1 rounded-[10px] bg-muted px-3 text-[15px] tracking-[0.2em] tabular-nums text-foreground outline-none placeholder:text-[13px] placeholder:tracking-normal placeholder:text-muted-foreground"
            value={code}
            onChange={(event) => setCode(event.target.value.replace(/\D/g, "").slice(0, 6))}
          />
          <button
            type="button"
            disabled={busy || code.length !== 6}
            className="min-h-10 shrink-0 rounded-full bg-primary px-4 text-[13px] text-primary-foreground disabled:opacity-40"
            onClick={() => void pair()}
          >
            配对
          </button>
        </div>
      </section>

      <section aria-label="手动粘贴" className={CARD}>
        <div className={ROW}>
          <span className="flex size-8 shrink-0 items-center justify-center rounded-[9px] bg-muted text-muted-foreground">
            <ClipboardPaste aria-hidden="true" className="size-4" />
          </span>
          <span className="min-w-0 flex-1">
            <span className="block text-[15px] leading-[21px] text-foreground">手动粘贴</span>
            <span className="mt-1 block text-[13px] leading-[19px] text-muted-foreground">
              粘贴以 sk- 开头的百炼 API Key
            </span>
          </span>
        </div>
        <Hairline />
        <div className="flex items-center gap-2 px-4 py-3">
          <input
            type="password"
            inputMode="text"
            autoComplete="off"
            aria-label="粘贴百炼 API Key"
            placeholder="粘贴 sk-…"
            className="min-h-10 min-w-0 flex-1 rounded-[10px] bg-muted px-3 text-[14px] text-foreground outline-none placeholder:text-muted-foreground"
            value={keyInput}
            onChange={(event) => setKeyInput(event.target.value)}
          />
          <button
            type="button"
            disabled={busy || keyInput.trim().length < 8}
            className="min-h-10 shrink-0 rounded-full bg-primary px-4 text-[13px] text-primary-foreground disabled:opacity-40"
            onClick={() => void save()}
          >
            保存
          </button>
        </div>
      </section>
    </div>
  );
}
