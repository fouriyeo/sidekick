import { useUiStore } from "@/mobile/ui-store";
import { MicProbeCard } from "../mic-probe-card";
import { PageIntro, SettingsSubPage } from "../settings-ui";

/**
 * 麦克风选择（实验，三级）：自动 / 顶部 / 底部各录 3 秒试听，再决定要不要「用这个」。
 * 选择目前只记录偏好，接入「按住说话」之前不改变真实录音链路。
 */
export function MicProbeSettingsPage() {
  const setSettingsRoute = useUiStore((state) => state.setSettingsRoute);

  return (
    <SettingsSubPage
      title="麦克风选择（实验）"
      backLabel="返回语音与麦克风"
      onBack={() => setSettingsRoute("voice")}
    >
      <PageIntro>默认走系统链路；手动选顶部或底部，才走原生单麦。</PageIntro>
      <MicProbeCard />
    </SettingsSubPage>
  );
}
