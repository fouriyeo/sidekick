import { useUiStore } from "@/mobile/ui-store";
import { useAppVersion } from "@/shared/lib/app-version";
import { CARD_CLASS, Hairline, PageIntro, SettingsRow, SettingsSubPage } from "../settings-ui";
import { UpdateRows } from "../update-rows";

/**
 * 数据与关于（二级）：本机数据说明、版本与字体、消息通道（调试）、重置宠物入口。
 */
export function AboutSettingsPage() {
  const setView = useUiStore((state) => state.setView);
  const setSettingsRoute = useUiStore((state) => state.setSettingsRoute);
  const version = useAppVersion();

  return (
    <SettingsSubPage
      title="数据与关于"
      backLabel="返回设置"
      onBack={() => setSettingsRoute("root")}
    >
      <PageIntro>没有账号，也不做云同步。</PageIntro>

      <div className="flex flex-col gap-5">
        <section aria-label="隐私" className={CARD_CLASS}>
          <div className="flex flex-col gap-2 px-4 py-4 text-[13px] leading-[20px] text-muted-foreground">
            <p className="m-0">宠物数据只存在这台手机，卸载 App 会丢失。</p>
            <p className="m-0">
              按住说话的录音不保存。日记里「说一段」的录音是否保留，在「日记与英语角」里设置。录音和英语角内容只发给百炼，其它数据不上传。
            </p>
          </div>
        </section>

        <section aria-label="版本" className={CARD_CLASS}>
          <SettingsRow title="版本" description={`Sidekick ${version} · Android`} />
          <Hairline />
          <SettingsRow title="字体" description="HarmonyOS Sans SC（华为，免费商用）" />
          <UpdateRows />
        </section>

        <section aria-label="调试" className={CARD_CLASS}>
          <SettingsRow
            title="消息通道"
            description="和电脑互发消息，用于调试连接"
            onClick={() => setView("chat")}
          />
        </section>

        <section aria-label="危险操作" className={CARD_CLASS}>
          <SettingsRow
            title="重置宠物"
            description="清空心情、精力和见面记录；设置会保留"
            danger
            onClick={() => setSettingsRoute("reset-pet")}
          />
        </section>
      </div>
    </SettingsSubPage>
  );
}
