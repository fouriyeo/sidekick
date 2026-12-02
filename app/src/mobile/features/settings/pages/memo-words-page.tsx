import { useEffect } from "react";
import { formatBytes } from "@/mobile/features/memo/format";
import { useMemoStore } from "@/mobile/features/memo/memo-store";
import { useUiStore } from "@/mobile/ui-store";
import {
  CARD_CLASS,
  GroupCaption,
  Hairline,
  PageIntro,
  SettingsRow,
  SettingsSubPage,
  ToggleRow,
} from "../settings-ui";

/**
 * 备忘录与英语角（二级）：百炼 Key 入口 + 录音保留与占用空间。
 * Key 本身的配对与粘贴放在三级页，这里只显示状态。
 */
export function MemoWordsSettingsPage() {
  const setSettingsRoute = useUiStore((state) => state.setSettingsRoute);
  const key = useMemoStore((state) => state.key);
  const storage = useMemoStore((state) => state.storage);
  const keepAudio = useMemoStore((state) => state.keepAudio);
  const load = useMemoStore((state) => state.load);
  const loadStorage = useMemoStore((state) => state.loadStorage);
  const setKeepAudio = useMemoStore((state) => state.setKeepAudio);

  useEffect(() => {
    void loadStorage();
  }, [loadStorage]);

  // 读不到 Key 状态按「未配置」处理（与 memo store 的约定一致）。
  const keyConfigured = key?.hasKey === true;

  return (
    <SettingsSubPage
      title="备忘录与英语角"
      backLabel="返回设置"
      onBack={() => setSettingsRoute("root")}
    >
      <PageIntro>备忘录整理和英语角解释，都要用同一把百炼 Key。</PageIntro>

      <div className="flex flex-col gap-5">
        <div>
          <GroupCaption>百炼</GroupCaption>
          <section aria-label="百炼" className={CARD_CLASS}>
            <SettingsRow
              title="百炼 Key"
              description={
                keyConfigured
                  ? `已配置 · ${key?.keyMasked ?? ""}`
                  : "还没有配置，备忘录和英语角用不了"
              }
              attention={!keyConfigured}
              onClick={() => setSettingsRoute("bailian-key")}
            />
          </section>
        </div>

        <div>
          <GroupCaption>录音</GroupCaption>
          <section aria-label="录音" className={CARD_CLASS}>
            <ToggleRow
              id="memo-keep-audio"
              title="保留录音"
              description="16k WAV，约 115MB/小时；关掉只留文字"
              checked={keepAudio}
              onCheckedChange={(checked) => {
                setKeepAudio(checked);
                void load();
                void loadStorage();
              }}
            />
            <Hairline />
            <SettingsRow
              title="占用空间"
              value={storage ? `${storage.count} 条 · ${formatBytes(storage.audioBytes)}` : "—"}
            />
          </section>
        </div>
      </div>
    </SettingsSubPage>
  );
}
