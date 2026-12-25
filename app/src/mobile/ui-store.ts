import { create } from "zustand";
import { memoBusyNow } from "@/mobile/features/memo/memo-store";
import { micBusyNow } from "@/mobile/features/mic/mic-store";
import { parseSettingsRoute, type SettingsRoute } from "@/mobile/features/settings/settings-nav";

/**
 * 手机端视图（v16 干净版）。
 *
 * - 只有 `pet` 是根页面；没有底部三档；
 * - `settings` 从左上 gear 进入（D151 起分三级：首页 → 功能页 → 小页，层级在 `settingsRoute`）；
 *   `chat`（消息通道）只从「设置 › 数据与关于」进入，返回回到设置；
 * - `usage` 从宠物页顶栏的今日数字进入（v17，D92），返回回宠物；
 * - `words`（英语角）从宠物页顶栏的 BookOpen 进入，返回回宠物；
 * - `diary`（日记）从宠物页顶栏进入，返回回宠物；内含说一段与连续记录（连续记录由原生服务继续）；
 * - `asking` / `offline` 也是二级页，返回时按层级回 pet / 上一页；
 * - `offline` 记录打开它的视图，返回时回到原页面（「连接」是多入口的排障页）。
 */
export type MobileView =
  | "pet"
  | "settings"
  | "chat"
  | "usage"
  | "asking"
  | "offline"
  | "diary"
  | "words";

/** 浏览器开发时可用 ?view=usage 直接打开二级页；生产恒为宠物根页。 */
function initialView(): MobileView {
  if (!import.meta.env.DEV || typeof window === "undefined") return "pet";
  const requested = new URLSearchParams(window.location.search).get("view");
  if (requested === "diary" || requested === "memo" || requested === "always-on") {
    // 旧入口（备忘录 / 全天录音）都已并入「日记」，旧 DEV 链接统一落到日记。
    return "diary";
  }
  if (
    requested === "usage" ||
    requested === "settings" ||
    requested === "chat" ||
    requested === "words"
  ) {
    return requested;
  }
  return "pet";
}

/** 浏览器开发时可用 ?view=settings&settings=bailian-key 直接打开设置的某一层；生产恒为 root。 */
function initialSettingsRoute(): SettingsRoute {
  if (!import.meta.env.DEV || typeof window === "undefined") return "root";
  return parseSettingsRoute(new URLSearchParams(window.location.search).get("settings"));
}

/** 可以打开连接页、且需要被记住的上一级视图。 */
type OfflineReturnView = Exclude<MobileView, "offline">;

type UiState = {
  view: MobileView;
  /** 设置页所在层级；只在 `view === "settings"` 时有意义，离开设置页后保留，回来时还在原处。 */
  settingsRoute: SettingsRoute;
  /** 全屏扫码页；叠在当前视图上，关闭后回到原页面。 */
  scanOpen: boolean;
  /** 打开连接页之前所在的视图，用于「offline → 上一页」。 */
  offlineReturnView: OfflineReturnView;
  setView: (view: MobileView) => void;
  /**
   * 从任意页进入设置。默认落在设置首页（gear）；传入层级时直接打开对应小页
   * （例如英语角「去设置」→ 百炼 Key），返回键会按层级逐级回到首页。
   */
  openSettings: (route?: SettingsRoute) => void;
  /** 设置页内换层级：进入子页，或返回上一级。 */
  setSettingsRoute: (route: SettingsRoute) => void;
  /** 打开连接页：只记录一次来源，避免在连接页里再点状态把自己记成来源。 */
  openOffline: () => void;
  /** 关闭连接页，回到打开它的页面。 */
  closeOffline: () => void;
  setScanOpen: (open: boolean) => void;
};

export const useUiStore = create<UiState>((set, get) => ({
  view: initialView(),
  settingsRoute: initialSettingsRoute(),
  scanOpen: false,
  offlineReturnView: "pet",

  // 录音中禁切页：所有换页入口统一在这里拦截（语音输入 + 说一段录音）。
  setView: (view) => {
    if (micBusyNow() || memoBusyNow()) return;
    set({ view });
  },

  openSettings: (route = "root") => {
    if (micBusyNow() || memoBusyNow()) return;
    set({ view: "settings", settingsRoute: route });
  },

  setSettingsRoute: (settingsRoute) => {
    set({ settingsRoute });
  },

  openOffline: () => {
    if (micBusyNow() || memoBusyNow()) return;
    const current = get().view;
    set({
      view: "offline",
      ...(current === "offline" ? {} : { offlineReturnView: current }),
    });
  },

  closeOffline: () => {
    if (micBusyNow() || memoBusyNow()) return;
    set({ view: get().offlineReturnView });
  },

  // 扫码页是覆盖层：只记开关，不改当前视图，关闭后自然回到打开它的页面。
  setScanOpen: (scanOpen) => {
    if (scanOpen && micBusyNow()) return;
    set({ scanOpen });
  },
}));
