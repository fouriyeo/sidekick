import { Fragment, useEffect, useLayoutEffect } from "react";
import { useConnectionStore } from "@/mobile/features/connect/connection-store";
import { useFirstUseStore } from "@/mobile/features/first-use/store";
import { useMemoStore } from "@/mobile/features/memo/memo-store";
import { pushBackHandler } from "@/mobile/system-back";
import { useUiStore } from "@/mobile/ui-store";
import { sendStatusRequest } from "@/shared/lib/tauri";
import { AboutSettingsPage } from "./pages/about-page";
import { BailianKeySettingsPage } from "./pages/bailian-key-page";
import { ChecklistPage } from "./pages/checklist-page";
import { MemoWordsSettingsPage } from "./pages/memo-words-page";
import { MicProbeSettingsPage } from "./pages/mic-probe-page";
import { PetSettingsPage } from "./pages/pet-page";
import { ResetPetSettingsPage } from "./pages/reset-pet-page";
import { SettingsRootPage } from "./pages/root-page";
import { VoiceSettingsPage } from "./pages/voice-page";
import { type SettingsRoute, settingsParentOf } from "./settings-nav";

function renderRoute(route: SettingsRoute) {
  switch (route) {
    case "checklist":
      return <ChecklistPage />;
    case "pet":
      return <PetSettingsPage />;
    case "voice":
      return <VoiceSettingsPage />;
    case "mic-probe":
      return <MicProbeSettingsPage />;
    case "memo-words":
      return <MemoWordsSettingsPage />;
    case "bailian-key":
      return <BailianKeySettingsPage />;
    case "about":
      return <AboutSettingsPage />;
    case "reset-pet":
      return <ResetPetSettingsPage />;
    default:
      return <SettingsRootPage />;
  }
}

/**
 * 设置（D151，三级）：一级首页 → 二级功能页 → 三级小页。
 *
 * - 当前层级在 ui-store 的 `settingsRoute`，离开设置再回来还在原处；从英语角等页「去设置」可直接落到三级页；
 * - 系统返回键与页头返回都按 `settingsParentOf` 逐级回退，回到首页后由根页面回宠物；
 * - 层级切换时用 key 重挂，页面进入动效会再播一次。
 */
export function SettingsPage() {
  const route = useUiStore((state) => state.settingsRoute);
  const connected = useConnectionStore((state) => state.status === "connected");
  const hydrateFirstUse = useFirstUseStore((state) => state.hydrate);
  const loadKey = useMemoStore((state) => state.loadKey);

  // 返回栈：父层在 useLayoutEffect 里先登记，子页的 useEffect 随后登记，所以子页排在上面，
  // 返回键先让子页收起自己的状态（例如重置确认），再由这里逐级回退。
  useLayoutEffect(() => {
    return pushBackHandler(() => {
      const current = useUiStore.getState().settingsRoute;
      const parent = settingsParentOf(current);
      if (parent === null) return false;
      useUiStore.getState().setSettingsRoute(parent);
      return true;
    });
  }, []);

  // 打开设置时取一次本机首用清单状态与百炼 Key 状态（Key 决定备忘录与英语角页的提示）。
  useEffect(() => {
    hydrateFirstUse();
  }, [hydrateFirstUse]);

  useEffect(() => {
    void loadKey();
  }, [loadKey]);

  // 首用清单 ③④ 只听电脑上报的真实状态：连上后向电脑要一次快照；旧电脑不回应则保持「在电脑上完成」。
  useEffect(() => {
    if (!connected) return;
    void sendStatusRequest().catch(() => undefined);
  }, [connected]);

  return <Fragment key={route}>{renderRoute(route)}</Fragment>;
}
