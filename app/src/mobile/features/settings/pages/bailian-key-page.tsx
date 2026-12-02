import { MemoKeyPanel } from "@/mobile/features/memo/memo-key-section";
import { useUiStore } from "@/mobile/ui-store";
import { PageIntro, SettingsSubPage } from "../settings-ui";

/**
 * 百炼 Key（三级）：当前状态、从电脑配对（推荐）、手动粘贴。
 * 备忘录与英语角共用这一把 Key，所以页首说明两者都依赖它。
 */
export function BailianKeySettingsPage() {
  const setSettingsRoute = useUiStore((state) => state.setSettingsRoute);

  return (
    <SettingsSubPage
      title="百炼 Key"
      backLabel="返回备忘录与英语角"
      onBack={() => setSettingsRoute("memo-words")}
    >
      <PageIntro>备忘录和英语角共用这把 Key。从电脑配对最省事，也可以直接粘贴。</PageIntro>
      <MemoKeyPanel />
    </SettingsSubPage>
  );
}
