import { Fragment } from "react";
import { usePetStore } from "@/mobile/features/pet/pet-store";
import { PET_SOUND_LABEL, type PetSoundKind, previewPetSound } from "@/mobile/features/pet/sound";
import type { ReduceMotionSetting } from "@/mobile/features/pet/types";
import { useUiStore } from "@/mobile/ui-store";
import {
  CARD_CLASS,
  ChoiceBlock,
  GroupCaption,
  Hairline,
  PageIntro,
  SaveErrorNote,
  SettingsSubPage,
  ToggleRow,
  usePetSettingsPatch,
} from "../settings-ui";

const REDUCE_OPTIONS: ReadonlyArray<{ value: ReduceMotionSetting; label: string }> = [
  { value: "system", label: "跟随系统" },
  { value: "on", label: "开启" },
  { value: "off", label: "关闭" },
];

/** 无操作自动变暗的分钟数选项。 */
const DIM_OPTIONS = [1, 2, 5, 10, 15, 30] as const;

/** 屏幕常亮最长小时数选项；0 表示不限。 */
const KEEP_AWAKE_HOUR_OPTIONS = [1, 2, 4, 8, 0] as const;

const SOUND_PREVIEWS: PetSoundKind[] = ["work-start", "ask", "complete"];

/**
 * 宠物页设置（二级）：声音与震动、动效、屏幕三组。
 * 三组都只作用于宠物页，所以页首第一句就说清楚这一点。
 */
export function PetSettingsPage() {
  const settings = usePetStore((state) => state.pet.settings);
  const setSettingsRoute = useUiStore((state) => state.setSettingsRoute);
  const { update, error } = usePetSettingsPatch();

  return (
    <SettingsSubPage title="宠物页" backLabel="返回设置" onBack={() => setSettingsRoute("root")}>
      <PageIntro>提示音、震动、动效和屏幕设置，只影响宠物页。</PageIntro>
      {error && <SaveErrorNote text={error} />}

      <div className="flex flex-col gap-5">
        <div>
          <GroupCaption>声音与震动</GroupCaption>
          <section aria-label="声音与震动" className={CARD_CLASS}>
            <ToggleRow
              id="pet-sound"
              title="AI 音效"
              description="开工、提问、完成时响一声；录音时不响"
              checked={settings.sound}
              onCheckedChange={(checked) => void update({ sound: checked })}
            />
            <Hairline />
            <div className="flex min-h-[56px] items-center gap-4 px-4">
              <span className="min-w-0 flex-1 text-[15px] leading-[21px] text-foreground">
                试听
              </span>
              <span className="flex shrink-0 items-center gap-1">
                {SOUND_PREVIEWS.map((kind, index) => (
                  <Fragment key={kind}>
                    {index > 0 && (
                      <span
                        aria-hidden="true"
                        className="text-[13px] leading-[15px] text-muted-foreground"
                      >
                        ·
                      </span>
                    )}
                    <button
                      type="button"
                      className="flex min-h-11 items-center px-0.5 text-[14px] leading-5 text-primary"
                      onClick={() => previewPetSound(kind)}
                    >
                      {PET_SOUND_LABEL[kind]}
                    </button>
                  </Fragment>
                ))}
              </span>
            </div>
            <Hairline />
            <ToggleRow
              id="pet-haptics"
              title="震动"
              description="按麦克风、收到会话时轻震一下"
              checked={settings.haptics}
              onCheckedChange={(checked) => void update({ haptics: checked })}
            />
          </section>
          <p className="mx-1 mt-2 text-[12px] leading-[18px] text-muted-foreground">
            结束录音后 3 秒补一声；系统静音或勿扰时可能不响。
          </p>
        </div>

        <div>
          <GroupCaption>动效</GroupCaption>
          <section aria-label="动效" className={CARD_CLASS}>
            <ChoiceBlock
              title="减少动效"
              description="开启后宠物少做动画，跟随系统则看系统设置"
              value={settings.reduceMotion}
              options={REDUCE_OPTIONS}
              onChange={(value) => void update({ reduceMotion: value })}
            />
          </section>
        </div>

        <div>
          <GroupCaption>屏幕</GroupCaption>
          <section aria-label="屏幕" className={CARD_CLASS}>
            <ToggleRow
              id="pet-keep-awake"
              title="屏幕常亮"
              description="放在桌边时不自动熄屏，会更耗电"
              checked={settings.keepAwake}
              onCheckedChange={(checked) => void update({ keepAwake: checked })}
            />
            {settings.keepAwake && (
              <>
                <Hairline />
                <ChoiceBlock
                  title="最长常亮"
                  description="到点交给系统自动熄屏；回到宠物页重新计时"
                  columns={5}
                  value={settings.keepAwakeHours}
                  options={KEEP_AWAKE_HOUR_OPTIONS.map((hours) => ({
                    value: hours,
                    label: hours === 0 ? "不限" : `${hours} 小时`,
                  }))}
                  onChange={(hours) => void update({ keepAwakeHours: hours })}
                />
              </>
            )}
            <Hairline />
            <ChoiceBlock
              title="无操作自动变暗"
              description="只在宠物页生效，录音时不触发"
              value={settings.dimMinutes}
              options={DIM_OPTIONS.map((minutes) => ({
                value: minutes,
                label: `${minutes} 分钟`,
              }))}
              onChange={(minutes) => void update({ dimMinutes: minutes })}
            />
          </section>
        </div>
      </div>
    </SettingsSubPage>
  );
}
