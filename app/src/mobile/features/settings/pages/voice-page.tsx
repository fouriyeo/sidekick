import { useCallback, useState } from "react";
import { toast } from "sonner";
import { useConnectionStore } from "@/mobile/features/connect/connection-store";
import { micDeviceLabel, readPreferredMic } from "@/mobile/features/mic/mic-probe";
import { usePetStore } from "@/mobile/features/pet/pet-store";
import { useUiStore } from "@/mobile/ui-store";
import { remoteMicPrepare, remoteMicStandbyStart, remoteMicStandbyStop } from "@/shared/lib/tauri";
import {
  CARD_CLASS,
  GroupCaption,
  Hairline,
  PageIntro,
  SaveErrorNote,
  SettingsRow,
  SettingsSubPage,
  ToggleRow,
  usePetSettingsPatch,
} from "../settings-ui";

/**
 * 语音与麦克风（二级）：电脑遥控录音（+ 后台待命）与麦克风选择入口。
 *
 * 「按住说话」本身没有设置项，它就是宠物页的麦克风；这里只管「由电脑触发」的那一种。
 */
export function VoiceSettingsPage() {
  const settings = usePetStore((state) => state.pet.settings);
  const setSettingsRoute = useUiStore((state) => state.setSettingsRoute);
  const { update, error } = usePetSettingsPatch();
  const [standbyBusy, setStandbyBusy] = useState(false);

  const toggleRemoteMicStandby = useCallback(
    async (checked: boolean) => {
      if (standbyBusy) return;
      setStandbyBusy(true);
      try {
        if (!checked) {
          await update({ remoteMicStandby: false });
          await remoteMicStandbyStop().catch(() => undefined);
          return;
        }
        const prepared = await remoteMicPrepare();
        if (!prepared.ok) {
          toast.error(
            prepared.mic
              ? "需要通知权限：没有常驻通知，系统不允许后台开麦"
              : "需要麦克风权限：先在宠物页按一次麦克风授权",
          );
          return;
        }
        await update({ remoteMicStandby: true });
        if (useConnectionStore.getState().status === "connected") {
          const result = await remoteMicStandbyStart();
          if (!result.ok) {
            toast.error("后台待命启动失败，重开一次或检查系统权限");
            await update({ remoteMicStandby: false });
            return;
          }
        }
        toast.success(
          useConnectionStore.getState().status === "connected"
            ? "已开启后台待命"
            : "已开启，连上电脑后自动生效",
        );
      } catch (caught) {
        toast.error(caught instanceof Error ? caught.message : "后台待命设置失败");
      } finally {
        setStandbyBusy(false);
      }
    },
    [standbyBusy, update],
  );

  return (
    <SettingsSubPage
      title="语音与麦克风"
      backLabel="返回设置"
      onBack={() => setSettingsRoute("root")}
    >
      <PageIntro>
        除了按住宠物页的麦克风说话，也可以在电脑上按快捷键，让这台手机开始录音。
      </PageIntro>
      {error && <SaveErrorNote text={error} />}

      <div className="flex flex-col gap-5">
        <div>
          <GroupCaption>电脑遥控</GroupCaption>
          <section aria-label="电脑遥控" className={CARD_CLASS}>
            <ToggleRow
              id="pet-remote-mic"
              title="电脑遥控录音"
              description="电脑上按快捷键，这台手机就开始录音"
              checked={settings.remoteMic}
              onCheckedChange={(checked) =>
                void update(
                  checked ? { remoteMic: true } : { remoteMic: false, remoteMicStandby: false },
                )
              }
            />
            {settings.remoteMic && (
              <>
                <Hairline />
                <ToggleRow
                  id="pet-remote-mic-standby"
                  title="后台待命"
                  description="切到别的 App 或锁屏也能用快捷键；通知栏会常驻一条"
                  checked={settings.remoteMicStandby}
                  onCheckedChange={(checked) => {
                    if (!standbyBusy) void toggleRemoteMicStandby(checked);
                  }}
                />
                <p className="px-4 pb-3 text-[12px] leading-[18px] text-muted-foreground">
                  待命时不碰麦克风，录音时才亮系统绿点；国产系统可能还要把 Sidekick 加进电池白名单。
                </p>
              </>
            )}
          </section>
        </div>

        <div>
          <GroupCaption>麦克风</GroupCaption>
          <section aria-label="麦克风" className={CARD_CLASS}>
            <SettingsRow
              title="麦克风选择（实验）"
              description="默认走系统链路；可以试听对比顶部、底部麦克风"
              value={micDeviceLabel(readPreferredMic())}
              onClick={() => setSettingsRoute("mic-probe")}
            />
          </section>
        </div>
      </div>
    </SettingsSubPage>
  );
}
