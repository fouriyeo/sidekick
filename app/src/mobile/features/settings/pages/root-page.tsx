import { Info, ListChecks, Mic, NotebookPen, PawPrint, RadioTower, SunMoon } from "lucide-react";
import { useConnectionStore } from "@/mobile/features/connect/connection-store";
import { useConnectionView } from "@/mobile/features/connect/connection-view";
import { useFirstUseStore } from "@/mobile/features/first-use/store";
import { useMemoStore } from "@/mobile/features/memo/memo-store";
import { usePetStore } from "@/mobile/features/pet/pet-store";
import { useUiStore } from "@/mobile/ui-store";
import { useAppVersion } from "@/shared/lib/app-version";
import { setThemePreference, type ThemePreference, useTheme } from "@/shared/lib/theme";
import { useFirstUseSteps } from "../first-use-steps";
import { CARD_CLASS, ChoiceBlock, Hairline, SettingsRow, SettingsSubPage } from "../settings-ui";

const THEME_OPTIONS: ReadonlyArray<{ value: ThemePreference; label: string }> = [
  { value: "system", label: "跟随系统" },
  { value: "light", label: "浅色" },
  { value: "dark", label: "深色" },
];

/**
 * 设置首页（一级）：只放 6 行入口与外观。
 *
 * 每行 = 图标 + 「这一页里有什么」一句话 + 右侧一个状态词。需要你去处理的状态用琥珀字
 * （未完成的清单、没配置的 Key），连接状态保持中性。进去的页面第一句话再说明管什么。
 */
export function SettingsRootPage() {
  const setView = useUiStore((state) => state.setView);
  const setSettingsRoute = useUiStore((state) => state.setSettingsRoute);
  const openOffline = useUiStore((state) => state.openOffline);
  const connection = useConnectionView();
  const connected = useConnectionStore((state) => state.status === "connected");
  const remoteMic = usePetStore((state) => state.pet.settings.remoteMic);
  const keyStatus = useMemoStore((state) => state.key);
  const firstUseHydrated = useFirstUseStore((state) => state.hydrated);
  const firstUseDismissed = useFirstUseStore((state) => state.dismissed);
  const { remaining } = useFirstUseSteps();
  const { preference } = useTheme();
  const version = useAppVersion();

  const showChecklist = firstUseHydrated && !firstUseDismissed;
  // 读不到 Key 状态（还没读完或失败）按「未配置」处理，与备忘录页的口径一致。
  const keyConfigured = keyStatus?.hasKey === true;

  return (
    <SettingsSubPage
      title="设置"
      sub="只影响这台手机"
      backLabel="返回宠物"
      onBack={() => setView("pet")}
    >
      <div className="flex flex-col gap-3">
        {showChecklist && (
          <section aria-label="首用清单" className={CARD_CLASS}>
            <SettingsRow
              icon={ListChecks}
              title="首用清单"
              description="连接、麦克风，以及电脑上的语音和辅助功能"
              value={remaining > 0 ? `还差 ${remaining} 步` : "已完成"}
              attention={remaining > 0}
              onClick={() => setSettingsRoute("checklist")}
            />
          </section>
        )}

        <section aria-label="主要设置" className={CARD_CLASS}>
          <SettingsRow
            icon={RadioTower}
            title="连接电脑"
            description="局域网直连，断线后自动重连"
            value={connected ? "已连接" : (connection.shortLabel ?? "未连接")}
            onClick={openOffline}
          />
          <Hairline />
          <SettingsRow
            icon={PawPrint}
            title="宠物页"
            description="提示音、震动、动效和屏幕常亮"
            onClick={() => setSettingsRoute("pet")}
          />
          <Hairline />
          <SettingsRow
            icon={Mic}
            title="语音与麦克风"
            description="电脑遥控录音、麦克风选择"
            value={remoteMic ? "遥控开" : "遥控关"}
            onClick={() => setSettingsRoute("voice")}
          />
          <Hairline />
          <SettingsRow
            icon={NotebookPen}
            title="备忘录与英语角"
            description="百炼 Key、录音是否保留"
            value={keyConfigured ? "Key 已配置" : "Key 未配置"}
            attention={!keyConfigured}
            onClick={() => setSettingsRoute("memo-words")}
          />
        </section>

        <section aria-label="外观" className={CARD_CLASS}>
          <ChoiceBlock
            icon={SunMoon}
            title="外观"
            description="跟随系统，或固定浅色 / 深色"
            value={preference}
            options={THEME_OPTIONS}
            onChange={setThemePreference}
          />
        </section>

        <section aria-label="数据与关于" className={CARD_CLASS}>
          <SettingsRow
            icon={Info}
            title="数据与关于"
            description="本机数据、消息通道、重置宠物"
            value={version}
            onClick={() => setSettingsRoute("about")}
          />
        </section>
      </div>
    </SettingsSubPage>
  );
}
