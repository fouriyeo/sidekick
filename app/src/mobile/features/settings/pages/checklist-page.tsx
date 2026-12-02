import { cn } from "cn";
import { Check } from "lucide-react";
import { useUiStore } from "@/mobile/ui-store";
import { useFirstUseSteps } from "../first-use-steps";
import { CARD_CLASS, PageIntro, SettingsSubPage } from "../settings-ui";

/**
 * 首用清单（二级）：四步逐行，每步一个状态。
 *
 * ①② 手机本地判定；③④ 只显示电脑上报的真实状态，没报告前写「在电脑上完成」，不伪造完成态。
 */
export function ChecklistPage() {
  const setSettingsRoute = useUiStore((state) => state.setSettingsRoute);
  const openOffline = useUiStore((state) => state.openOffline);
  const { steps, done } = useFirstUseSteps();

  return (
    <SettingsSubPage
      title="首用清单"
      sub={`已完成 ${done}/4`}
      backLabel="返回设置"
      onBack={() => setSettingsRoute("root")}
    >
      <PageIntro>前两步在手机上完成；后两步在电脑上，手机只显示电脑报告的真实状态。</PageIntro>

      <section aria-label="四步" className={cn(CARD_CLASS, "px-4")}>
        <ol className="m-0 list-none p-0">
          {steps.map((step, index) => (
            <li
              key={step.key}
              className="flex gap-3 border-t-[0.5px] border-border py-3.5 first:border-t-0"
            >
              <span
                aria-hidden="true"
                className={cn(
                  "mt-0.5 flex size-5 shrink-0 items-center justify-center rounded-full border text-[11px] leading-none text-muted-foreground",
                  step.done && "border-success text-success",
                  step.current && !step.done && "border-decide text-decide",
                )}
              >
                {step.done ? <Check className="size-3" /> : index + 1}
              </span>
              <div className="min-w-0 flex-1">
                <div className="flex flex-wrap items-center gap-1.5">
                  <span className="text-[15px] leading-[21px] text-foreground">{step.title}</span>
                  {step.done && <span className="text-[12px] text-success">已完成</span>}
                  {step.current && <span className="text-[12px] text-decide">当前步骤</span>}
                  {!step.done && step.desktop && (
                    <span className="text-[12px] text-muted-foreground">在电脑上完成</span>
                  )}
                </div>
                <p className="mt-1 text-[13px] leading-[19px] text-muted-foreground">
                  {step.description}
                </p>
                {step.key === "connect" && !step.done && (
                  <button
                    type="button"
                    className="mt-1.5 flex min-h-11 items-center text-[14px] text-primary"
                    onClick={openOffline}
                  >
                    去连接
                  </button>
                )}
              </div>
            </li>
          ))}
        </ol>
      </section>
    </SettingsSubPage>
  );
}
