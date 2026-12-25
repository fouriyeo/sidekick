import { BarChart3, Cloud, Keyboard, Mic, Smartphone, Sparkles } from "lucide-react";
import { useEffect } from "react";
import { MemoPairPanel } from "@/desktop/features/memo/memo-pair-panel";
import { CloudAsrForm } from "@/desktop/features/models/cloud-asr-form";
import { useCloudAsrStore } from "@/desktop/features/models/cloud-asr-store";
import { CollapsedSection } from "@/desktop/features/models/collapsed-section";
import { FlowHero } from "@/desktop/features/models/flow-hero";
import { HiFiMicPanel } from "@/desktop/features/models/hifi-mic-panel";
import { KeywordsPanel } from "@/desktop/features/models/keywords-panel";
import { MicRoutingPanel } from "@/desktop/features/models/mic-routing-panel";
import { useMicRoutingStore } from "@/desktop/features/models/mic-routing-store";
import { PolishPanel } from "@/desktop/features/models/polish-panel";
import { usePolishStore } from "@/desktop/features/models/polish-store";
import { PolishUsagePanel } from "@/desktop/features/models/polish-usage-panel";
import { UsageStatsPanel } from "@/desktop/features/models/usage-stats";
import { useUsageStore } from "@/desktop/features/models/usage-store";
import { HotkeyCard } from "@/desktop/features/settings/hotkey-card";
import { subscribeMicRoutingChanged } from "@/shared/lib/tauri";

/**
 * 语音页（一级页，D104 / D153）：焦点唯一的产品结构。
 * 主卡讲因果（一次语音输入）+ 唯一日常调节杆（专有名词热词）；
 * 麦克风输入、连接/模型与次要能力折叠成单行，展开才渲染，页内不 push。
 * 数据在进入页面时读一次，窗口重新获得焦点时再刷新。
 */
export function VoiceSettings() {
  const loadCloud = useCloudAsrStore((state) => state.load);
  const loadUsage = useUsageStore((state) => state.load);
  const loadRouting = useMicRoutingStore((state) => state.load);
  const applyRoutingEvent = useMicRoutingStore((state) => state.applyEvent);
  const loadPolish = usePolishStore((state) => state.load);
  const polishDraft = usePolishStore((state) => state.draft);
  const configured = useCloudAsrStore((state) => state.status?.configured ?? false);
  const routingMeta = useMicRoutingStore((state) => state.status?.activeSummary.label);
  const polishMeta = polishDraft?.enabled
    ? {
        clean: "只纠错",
        smooth: "通顺",
        draft: "成稿",
        bullets: "分条",
        prompt: "Prompt",
        custom: "自定义",
      }[polishDraft.mode]
    : "未开启";

  useEffect(() => {
    void loadCloud();
    void loadUsage();
    void loadRouting();
    void loadPolish();
    return subscribeMicRoutingChanged(applyRoutingEvent);
  }, [applyRoutingEvent, loadCloud, loadPolish, loadRouting, loadUsage]);

  useEffect(() => {
    const onFocus = () => {
      void loadCloud();
      void loadUsage();
      void loadRouting();
      void loadPolish();
    };
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [loadCloud, loadPolish, loadRouting, loadUsage]);

  return (
    <>
      <FlowHero />
      <KeywordsPanel />
      <CollapsedSection
        title="语音整理"
        meta={polishMeta}
        icon={<Sparkles aria-hidden="true" className="size-[14px]" />}
        iconTone="orange"
      >
        <PolishPanel />
      </CollapsedSection>
      <CollapsedSection
        title="麦克风输入"
        meta={routingMeta}
        icon={<Mic aria-hidden="true" className="size-[14px]" />}
        iconTone="blue"
      >
        <MicRoutingPanel />
      </CollapsedSection>
      <CollapsedSection
        title="手机当电脑麦克风"
        meta="48 kHz 原声"
        icon={<Mic aria-hidden="true" className="size-[14px]" />}
        iconTone="green"
      >
        <HiFiMicPanel />
      </CollapsedSection>
      <CollapsedSection
        title="连接与模型"
        meta={configured ? "已配置" : "未配置"}
        icon={<Cloud aria-hidden="true" className="size-[14px]" />}
        iconTone="gray"
      >
        <CloudAsrForm />
      </CollapsedSection>
      <CollapsedSection
        title="快捷键"
        icon={<Keyboard aria-hidden="true" className="size-[14px]" />}
        iconTone="purple"
      >
        <HotkeyCard />
      </CollapsedSection>
      <CollapsedSection
        title="手机日记"
        icon={<Smartphone aria-hidden="true" className="size-[14px]" />}
        iconTone="blue"
      >
        <MemoPairPanel />
      </CollapsedSection>
      <CollapsedSection
        title="语音用量"
        icon={<BarChart3 aria-hidden="true" className="size-[14px]" />}
        iconTone="green"
      >
        <div className="flex flex-col gap-6">
          <UsageStatsPanel />
          <PolishUsagePanel />
        </div>
      </CollapsedSection>
    </>
  );
}
