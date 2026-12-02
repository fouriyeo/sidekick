import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { usePetStore } from "@/mobile/features/pet/pet-store";
import { pushBackHandler } from "@/mobile/system-back";
import { useUiStore } from "@/mobile/ui-store";
import { CARD_CLASS, PageIntro, SettingsSubPage } from "../settings-ui";

/**
 * 重置宠物（三级）：二次确认后清空宠物的心情、精力与见面记录。
 *
 * 只清宠物数据（`resetPet` 保留设置与显示状态），连接、语音与百炼 Key 不受影响。
 * 返回键先收起确认，再回到上一级。
 */
export function ResetPetSettingsPage() {
  const resetPet = usePetStore((state) => state.resetPet);
  const setSettingsRoute = useUiStore((state) => state.setSettingsRoute);
  const [confirm, setConfirm] = useState(false);
  const confirmRef = useRef(confirm);
  confirmRef.current = confirm;

  useEffect(() => {
    return pushBackHandler(() => {
      if (!confirmRef.current) return false;
      setConfirm(false);
      return true;
    });
  }, []);

  async function reset() {
    await resetPet();
    setConfirm(false);
    toast.success("宠物已重置");
    setSettingsRoute("about");
  }

  return (
    <SettingsSubPage
      title="重置宠物"
      backLabel="返回数据与关于"
      onBack={() => setSettingsRoute("about")}
    >
      <PageIntro>
        宠物的心情、精力和见面记录会回到初始，下次打开会重新见面。声音、震动和屏幕设置会保留；连接、语音和百炼
        Key 不受影响。
      </PageIntro>

      <section aria-label="重置" className={CARD_CLASS}>
        {confirm ? (
          <div className="px-4 py-4">
            <p className="m-0 text-[15px] leading-[21px] text-foreground">要重置宠物吗？</p>
            <p className="mt-1.5 text-[13px] leading-[19px] text-muted-foreground">
              清空后不能恢复。
            </p>
            <div className="mt-3 flex justify-end gap-1">
              <button
                type="button"
                className="flex min-h-11 items-center px-3 text-[14px] leading-5 text-muted-foreground"
                onClick={() => setConfirm(false)}
              >
                取消
              </button>
              <button
                type="button"
                className="flex min-h-11 items-center px-3 text-[14px] leading-5 text-destructive"
                onClick={() => void reset()}
              >
                重置
              </button>
            </div>
          </div>
        ) : (
          <button
            type="button"
            className="flex min-h-[56px] w-full items-center px-4 text-left text-[15px] leading-[21px] text-destructive"
            onClick={() => setConfirm(true)}
          >
            重置宠物
          </button>
        )}
      </section>
    </SettingsSubPage>
  );
}
