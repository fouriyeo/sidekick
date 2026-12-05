import { Power } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { toast } from "sonner";
import { ListRow } from "@/desktop/shell/list";
import {
  type AutostartState,
  autostartSet,
  autostartStatus,
  normalizeError,
} from "@/shared/lib/tauri";
import { Switch } from "@/shared/ui/switch";

/**
 * 设置 ›「开机自动启动」（D160）。
 *
 * 状态以登录项文件为准（后端返回的 `enabled`），不是本地乐观值：
 * 没写权限时开关要弹回去，不能假装打开了。默认开、打包版才可用。
 */
export function AutostartRow() {
  const [state, setState] = useState<AutostartState | null>(null);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    let alive = true;
    autostartStatus()
      .then((next) => {
        if (alive) setState(next);
      })
      .catch((cause) => {
        if (alive) toast.error(`读不到开机启动状态：${normalizeError(cause)}`);
      });
    return () => {
      alive = false;
    };
  }, []);

  const enabled = state?.enabled ?? false;
  const disabled = saving || !state || !state.supported || !state.bundled;

  const toggle = useCallback(async (next: boolean) => {
    setSaving(true);
    try {
      const applied = await autostartSet(next);
      setState(applied);
      toast.success(
        applied.enabled ? "已开启：下次登录 Sidekick 在菜单栏待命" : "已关闭开机自动启动",
      );
    } catch (cause) {
      // 失败不动开关：重新拉一次真实状态，避免显示和登录项不一致。
      toast.error(normalizeError(cause));
      try {
        setState(await autostartStatus());
      } catch {
        /* 状态也读不到就维持原样，错误已经提示过 */
      }
    } finally {
      setSaving(false);
    }
  }, []);

  return (
    <ListRow
      icon={<Power aria-hidden="true" className="size-[16px]" strokeWidth={2.2} />}
      iconTone={enabled ? "green" : "gray"}
      title="开机自动启动"
      detail={describe(state, enabled)}
      control={
        <Switch
          checked={enabled}
          disabled={disabled}
          onCheckedChange={toggle}
          aria-label="开机自动启动"
        />
      }
    />
  );
}

/** 一句话说清现在的状态和为什么点不了；空态只说「读取中」。 */
function describe(state: AutostartState | null, enabled: boolean): string {
  if (!state) return "读取中…";
  if (!state.supported) return "目前只支持 macOS 桌面端";
  if (!state.bundled) return "开发模式（未打包）不注册登录项";
  return enabled ? "登录后在菜单栏待命，不弹主窗口" : "登录系统后不会自动启动";
}
