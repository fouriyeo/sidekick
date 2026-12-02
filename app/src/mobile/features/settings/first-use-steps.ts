import { useConnectionStore } from "@/mobile/features/connect/connection-store";
import { type DesktopStatus, useFirstUseStore } from "@/mobile/features/first-use/store";

/** 首用清单共 4 步；手机本地只验证前两步。 */
export const FIRST_USE_TOTAL = 4;

export type FirstUseStep = {
  key: "connect" | "mic" | "bailian" | "accessibility";
  title: string;
  description: string;
  done: boolean;
  /** 当前应该做的那一步（还没完成的第一步）。 */
  current: boolean;
  /** 只能在电脑上完成；未收到电脑真实状态时保持「在电脑上完成」，不伪造完成态。 */
  desktop: boolean;
};

export type FirstUseInput = {
  connected: boolean;
  micReady: boolean;
  desktop: DesktopStatus | null;
};

/**
 * 首用清单的四步与完成数（D79 / v16 / D150 之后的设置页口径）。
 *
 * ①②由手机本地判定；③④只听电脑上报的 `desktop` 真实状态（旧电脑不回应时为 null）。
 */
export function firstUseSteps(input: FirstUseInput): {
  steps: FirstUseStep[];
  done: number;
  remaining: number;
} {
  const { connected, micReady, desktop } = input;
  const asrConfigured = desktop?.asrConfigured === true;
  const asrHasKey = desktop?.asrHasKey === true;
  const accessibilityTrusted = desktop?.accessibilityTrusted === true;
  const done = [connected, micReady, asrConfigured, accessibilityTrusted].filter(Boolean).length;

  const steps: FirstUseStep[] = [
    {
      key: "connect",
      title: "连接电脑",
      done: connected,
      current: !connected,
      desktop: false,
      description: connected
        ? "局域网直连；断线后会自动重连。"
        : "手机和电脑连同一个 Wi-Fi，电脑端 Sidekick 保持打开。",
    },
    {
      key: "mic",
      title: "允许麦克风权限",
      done: micReady,
      current: connected && !micReady,
      desktop: false,
      description: micReady
        ? "录音已经成功启动过一次；App 只在按住时录音。"
        : "在宠物页按住麦克风说话时会请求权限；不开启时按住说话会直接失败。",
    },
    {
      key: "bailian",
      title: "在电脑上配置百炼语音",
      done: asrConfigured,
      current: false,
      desktop: true,
      description: asrConfigured
        ? "电脑已保存百炼 Key，并已通过配置检查；录音只发往电脑配置的百炼。"
        : asrHasKey
          ? "电脑已保存 Key，但配置还不完整（同意上传 / 地址或模型）。"
          : "不配置时录音能开始，但一定转写失败；音频只发往电脑配置的百炼。",
    },
    {
      key: "accessibility",
      title: "在电脑上开启辅助功能",
      done: accessibilityTrusted,
      current: false,
      desktop: true,
      description: accessibilityTrusted
        ? "电脑已授权；转写完会自动输入，结果卡有「回车 / 清空」。"
        : desktop?.accessibilityTrusted === false
          ? "还没授权；不开只会复制到剪贴板，没有「回车 / 清空」，也不会自动输入。"
          : "不开只会复制到剪贴板，没有「回车 / 清空」，也不会自动输入。",
    },
  ];

  return { steps, done, remaining: FIRST_USE_TOTAL - done };
}

/** 组件里直接取首用清单的当前口径（连接、麦克风、电脑真实状态）。 */
export function useFirstUseSteps() {
  const connected = useConnectionStore((state) => state.status === "connected");
  const micReady = useFirstUseStore((state) => state.micReady);
  const desktop = useFirstUseStore((state) => state.desktop);
  return firstUseSteps({ connected, micReady, desktop });
}
