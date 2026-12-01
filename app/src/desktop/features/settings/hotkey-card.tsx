import { Activity, Command, Keyboard, KeyRound, Radio, TriangleAlert } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { ListActionRow, ListGroup, ListRow } from "@/desktop/shell/list";
import {
  type HotkeyBareKey,
  type HotkeyBinding,
  type HotkeyConfig,
  type HotkeyStatus,
  hotkeyTestArm,
  hotkeyTestDisarm,
  openAccessibilitySettings,
  requestAccessibility,
  subscribeHotkeyChanged,
  subscribeHotkeyTested,
} from "@/shared/lib/tauri";
import { Button } from "@/shared/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/shared/ui/dialog";
import { Switch } from "@/shared/ui/switch";
import { useHotkeyStore } from "./hotkey-store";

/** 单键：按一下就切换。左/右分开，避免「按左 Command 却影响右 Command 绑定」。 */
const SINGLE_KEYS: ReadonlyArray<{ key: HotkeyBareKey; label: string; note: string }> = [
  { key: "rightCommand", label: "右 Command", note: "默认；单独按不会触发别的快捷键" },
  { key: "rightControl", label: "右 Control", note: "PC 键盘上更常见" },
  { key: "rightOption", label: "右 Option", note: "误触最少" },
  { key: "rightShift", label: "右 Shift", note: "打字时略容易误触" },
  { key: "leftCommand", label: "左 Command", note: "⌘C / ⌘V 不会触发（按住再按别的键不算点按）" },
  { key: "leftControl", label: "左 Control", note: "⌃ 开头的系统快捷键可能冲突" },
  { key: "leftOption", label: "左 Option", note: "输入特殊字符时常用，慎选" },
  { key: "leftShift", label: "左 Shift", note: "几乎每句话都会按到，慎选" },
];

/** macOS 修饰键 keyCode → 绑定值（录制单键时用）。 */
const MODIFIER_KEY_CODES: Record<number, { key: HotkeyBareKey; label: string }> = {
  54: { key: "rightCommand", label: "右 Command" },
  55: { key: "leftCommand", label: "左 Command" },
  59: { key: "leftControl", label: "左 Control" },
  62: { key: "rightControl", label: "右 Control" },
  56: { key: "leftShift", label: "左 Shift" },
  60: { key: "rightShift", label: "右 Shift" },
  58: { key: "leftOption", label: "左 Option" },
  61: { key: "rightOption", label: "右 Option" },
};

const MODIFIER_KEYS = new Set(["Shift", "Control", "Alt", "Meta", "CapsLock", "Fn"]);

/** 「测试键位」的本地状态；只是检测全局监听，不会触发手机录音。 */
type TestState = "idle" | "waiting" | "detected" | "timeout";
const TEST_TIMEOUT_MS = 10_000;

/**
 * 「全局监听」这一行的结论。
 *
 * `listening` 是 App 启动时注册全局键盘监听的结果（`hotkey_status.listening`），
 * 不是实时心跳：注册失败时按键会被系统全线吞掉，界面上必须看得见，
 * 否则用户只能遇到「按了没反应」却毫无线索。
 */
function listenerSummary(status: HotkeyStatus): {
  tone: "green" | "orange" | "gray";
  meta: string;
  detail: string;
} {
  if (status.platform !== "macos") {
    return { tone: "gray", meta: "仅 macOS", detail: "快捷键只在 macOS 桌面端可用" };
  }
  if (status.listening) {
    return {
      tone: "green",
      meta: "已就绪",
      detail: "任意应用里都能收到按键（启动时注册成功）",
    };
  }
  if (!status.trusted) {
    return {
      tone: "orange",
      meta: "未就绪",
      detail: "缺少「辅助功能」授权，见下方「去开启」",
    };
  }
  return {
    tone: "orange",
    meta: "未就绪",
    detail: "启动时没注册成功；重启 Sidekick 后再试",
  };
}

/**
 * 语音页 › 键盘快捷键。
 *
 * 两种绑定：
 * - 单键（左/右 Command、Control、Shift、Option，或任意一个普通键）：按一下就切换；
 * - 组合键（⌃⌥⇧⌘ + 键）：按一下切换，或按住说话。
 */
export function HotkeyCard() {
  const status = useHotkeyStore((state) => state.status);
  const error = useHotkeyStore((state) => state.error);
  const load = useHotkeyStore((state) => state.load);
  const save = useHotkeyStore((state) => state.save);
  const [pickerOpen, setPickerOpen] = useState(false);
  const [capturing, setCapturing] = useState<"single" | "combo" | null>(null);
  const [captureHint, setCaptureHint] = useState<string | null>(null);
  const [requesting, setRequesting] = useState(false);
  const [testState, setTestState] = useState<TestState>("idle");
  const testTimer = useRef<number | null>(null);

  useEffect(() => {
    void load();
    const onFocus = () => void load();
    window.addEventListener("focus", onFocus);
    const unsubscribe = subscribeHotkeyChanged(() => void load());
    return () => {
      window.removeEventListener("focus", onFocus);
      unsubscribe();
    };
  }, [load]);

  useEffect(() => {
    const clearTimer = () => {
      if (testTimer.current !== null) {
        window.clearTimeout(testTimer.current);
        testTimer.current = null;
      }
    };
    const unsubscribe = subscribeHotkeyTested(() => {
      clearTimer();
      setTestState("detected");
    });
    return () => {
      clearTimer();
      unsubscribe();
      void hotkeyTestDisarm().catch(() => undefined);
    };
  }, []);

  const startTest = useCallback(async () => {
    if (testState === "waiting") return;
    if (testTimer.current !== null) window.clearTimeout(testTimer.current);
    setTestState("waiting");
    try {
      await hotkeyTestArm();
    } catch {
      setTestState("timeout");
      return;
    }
    testTimer.current = window.setTimeout(() => {
      testTimer.current = null;
      setTestState("timeout");
      void hotkeyTestDisarm().catch(() => undefined);
    }, TEST_TIMEOUT_MS);
  }, [testState]);

  const persist = useCallback(
    (patch: Partial<HotkeyConfig>) => {
      if (!status) return;
      const next: HotkeyConfig = {
        enabled: patch.enabled ?? status.enabled,
        binding: patch.binding ?? status.binding,
        mode: patch.mode ?? status.mode,
      };
      // 单键没有按住语义：保存前就地归一。
      if (next.binding.kind !== "combo") next.mode = "toggle";
      void save(next);
    },
    [save, status],
  );

  useEffect(() => {
    if (!capturing) return;
    const onKeyDown = (event: KeyboardEvent) => {
      event.preventDefault();
      event.stopPropagation();
      if (event.key === "Escape") {
        setCapturing(null);
        setCaptureHint(null);
        return;
      }

      if (capturing === "single") {
        // 裸修饰键（按 Command 本身）直接当单键绑定。
        const modifier = MODIFIER_KEY_CODES[event.keyCode];
        if (modifier) {
          persist({ binding: { kind: "bare", key: modifier.key }, mode: "toggle" });
          setCapturing(null);
          setCaptureHint(null);
          setPickerOpen(false);
          return;
        }
        if (MODIFIER_KEYS.has(event.key)) return;
        const binding: HotkeyBinding = {
          kind: "single",
          keyCode: event.keyCode,
          label: keyName(event),
        };
        persist({ binding, mode: "toggle" });
        setCapturing(null);
        setCaptureHint(null);
        setPickerOpen(false);
        return;
      }

      // 组合键：至少要带一个修饰键
      if (MODIFIER_KEYS.has(event.key)) return;
      if (!event.ctrlKey && !event.altKey && !event.shiftKey && !event.metaKey) {
        setCaptureHint("组合键要带 ⌃ / ⌥ / ⇧ / ⌘ 中的至少一个");
        return;
      }
      const binding: HotkeyBinding = {
        kind: "combo",
        keyCode: event.keyCode,
        label: comboLabel(event),
        control: event.ctrlKey,
        shift: event.shiftKey,
        option: event.altKey,
        command: event.metaKey,
      };
      persist({ binding });
      setCapturing(null);
      setCaptureHint(null);
      setPickerOpen(false);
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [capturing, persist]);

  const unsupported = status !== null && status.platform !== "macos";
  const enabled = status?.enabled ?? false;
  const listener = status ? listenerSummary(status) : null;

  async function requestPermission() {
    if (requesting) return;
    setRequesting(true);
    try {
      const info = await requestAccessibility();
      if (!info.trusted) await openAccessibilitySettings();
      await load();
    } finally {
      setRequesting(false);
    }
  }

  return (
    <div className="flex flex-col gap-2">
      <ListGroup title="键盘快捷键">
        <ListRow
          icon={<Keyboard aria-hidden="true" className="size-[16px]" strokeWidth={2.2} />}
          iconTone={enabled ? "green" : "gray"}
          title="启用"
          detail={unsupported ? "目前只支持 macOS 桌面端" : "在任意应用里按一下开始/结束录音"}
          control={
            <Switch
              checked={enabled}
              disabled={unsupported || !status}
              onCheckedChange={(checked) => persist({ enabled: checked })}
              aria-label="启用键盘快捷键"
            />
          }
        />
        {listener && (
          <ListRow
            icon={<Radio aria-hidden="true" className="size-[16px]" strokeWidth={2.2} />}
            iconTone={listener.tone}
            title="全局监听"
            meta={listener.meta}
            detail={listener.detail}
          />
        )}
        <ListRow
          icon={<KeyRound aria-hidden="true" className="size-[16px]" strokeWidth={2.2} />}
          iconTone="blue"
          title="键位"
          meta={status?.label ?? "—"}
          chevron
          onClick={() => {
            setPickerOpen(true);
            setCaptureHint(null);
          }}
        />
        <ListRow
          icon={<Activity aria-hidden="true" className="size-[16px]" strokeWidth={2.2} />}
          iconTone={
            testState === "detected" ? "green" : testState === "timeout" ? "orange" : "gray"
          }
          title="测试键位"
          detail={
            testState === "waiting"
              ? `现在按一下 ${shortBinding(status?.label)}（只检测，不会录音）`
              : testState === "detected"
                ? "电脑已收到按键；再按一次真实快捷键，看顶部提示"
                : testState === "timeout"
                  ? "10 秒内没收到按键：确认开关、键位和辅助功能授权"
                  : "只检测电脑是否收到按键，不会启动手机录音"
          }
          control={
            <Button
              type="button"
              variant="outline"
              size="sm"
              disabled={!enabled || testState === "waiting"}
              onClick={() => void startTest()}
            >
              {testState === "waiting"
                ? "等待按键…"
                : testState === "detected"
                  ? "再测一次"
                  : "开始测试"}
            </Button>
          }
        />
        {status?.binding.kind === "combo" && (
          <ListRow
            icon={<Radio aria-hidden="true" className="size-[16px]" strokeWidth={2.2} />}
            iconTone="gray"
            title="触发方式"
            meta={status.mode === "hold" ? "按住说话" : "按一下切换"}
            chevron
            onClick={() => persist({ mode: status.mode === "hold" ? "toggle" : "hold" })}
          />
        )}
        {status && !status.trusted && status.platform === "macos" && (
          <ListActionRow onClick={() => void requestPermission()} disabled={requesting}>
            {requesting ? "正在打开系统设置…" : "监听键盘需要「辅助功能」授权 · 去开启"}
          </ListActionRow>
        )}
      </ListGroup>

      {status?.hint && (
        <p className="flex items-start gap-1.5 px-1 text-[11px] leading-relaxed text-muted-foreground">
          <TriangleAlert aria-hidden="true" className="mt-0.5 size-3.5 shrink-0" />
          {status.hint}
        </p>
      )}
      {error && (
        <p className="px-1 text-[11px] text-destructive" role="alert">
          {error}
        </p>
      )}
      <p className="px-1 text-[11px] leading-relaxed text-muted-foreground">
        单键按一下就切换；组合键可以改成按住说话。手机连着就能用，锁屏可开「后台待命」。
        每次按键都会先在屏幕顶部给出反馈：连上了、手机没响应、手机拒了都会说明原因。
        测试键位只检测电脑是否收到按键，不会录音；录音中按 Esc 取消。
      </p>

      <Dialog open={pickerOpen} onOpenChange={setPickerOpen}>
        <DialogContent className="sm:max-w-md">
          <DialogHeader>
            <DialogTitle>设置快捷键</DialogTitle>
            <DialogDescription className="leading-relaxed">
              单键：按一下开始，再按一下结束。组合键：按一下切换，或改成按住说话。
            </DialogDescription>
          </DialogHeader>

          <div className="flex flex-col gap-1.5">
            <p className="text-[11px] font-medium tracking-[0.12em] text-muted-foreground uppercase">
              单键
            </p>
            <div className="grid grid-cols-2 gap-1.5">
              {SINGLE_KEYS.map((option) => {
                const active = status?.binding.kind === "bare" && status.binding.key === option.key;
                return (
                  <button
                    key={option.key}
                    type="button"
                    data-active={active}
                    className="flex flex-col rounded-lg border border-border px-2.5 py-2 text-left transition-colors hover:bg-accent data-[active=true]:border-ring"
                    onClick={() => {
                      persist({ binding: { kind: "bare", key: option.key }, mode: "toggle" });
                      setPickerOpen(false);
                    }}
                  >
                    <span className="text-[12px] font-medium">{option.label}</span>
                    <span className="mt-0.5 line-clamp-2 text-[10px] leading-[14px] text-muted-foreground">
                      {option.note}
                    </span>
                  </button>
                );
              })}
            </div>
            <Button
              type="button"
              variant="outline"
              size="sm"
              onClick={() => {
                setCapturing("single");
                setCaptureHint("按一个键（Command 也行，F13 也行），Esc 取消");
              }}
            >
              {capturing === "single" ? "正在等你的按键…" : "录制任意单键"}
            </Button>
          </div>

          <div className="flex flex-col gap-1.5 border-t border-border pt-3">
            <p className="text-[11px] font-medium tracking-[0.12em] text-muted-foreground uppercase">
              组合键
            </p>
            <Button
              type="button"
              variant="outline"
              size="sm"
              onClick={() => {
                setCapturing("combo");
                setCaptureHint("按 ⌃ / ⌥ / ⇧ / ⌘ + 任意键，Esc 取消");
              }}
            >
              {capturing === "combo" ? "正在听你的按键…" : "录制组合键"}
            </Button>
          </div>

          {captureHint && <p className="text-[11px] text-muted-foreground">{captureHint}</p>}

          <div className="flex items-center justify-between rounded-lg border border-border px-3 py-2">
            <span className="flex items-center gap-2 text-[12px]">
              <Command aria-hidden="true" className="size-3.5" />
              当前：{status?.label ?? "—"}
            </span>
            <Button type="button" variant="ghost" size="sm" onClick={() => setPickerOpen(false)}>
              关闭
            </Button>
          </div>
        </DialogContent>
      </Dialog>
    </div>
  );
}

/** 状态里的 label 自带「按一下 / 按住」，测试提示里不要再重复前缀。 */
function shortBinding(label?: string): string {
  return label?.replace(/^(按一下|按住|双击)\s*/, "") || "当前快捷键";
}

function comboLabel(event: KeyboardEvent): string {
  const parts: string[] = [];
  if (event.ctrlKey) parts.push("⌃");
  if (event.altKey) parts.push("⌥");
  if (event.shiftKey) parts.push("⇧");
  if (event.metaKey) parts.push("⌘");
  parts.push(keyName(event));
  return parts.join("");
}

function keyName(event: KeyboardEvent): string {
  if (event.key === " ") return "Space";
  if (event.key.length === 1) return event.key.toUpperCase();
  return event.key;
}
