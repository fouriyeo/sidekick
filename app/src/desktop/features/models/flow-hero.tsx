import { cn } from "cn";
import { ArrowRight, Check, Code2, Copy, Mic, Type, Wand2 } from "lucide-react";
import { useMemo, useState } from "react";
import { useCloudAsrStore } from "@/desktop/features/models/cloud-asr-store";
import { useMicRoutingStore } from "@/desktop/features/models/mic-routing-store";
import { buildRunTaskPayload } from "@/desktop/features/models/run-task-preview";

/**
 * 语音页主卡：一次语音输入的因果叙事（你说话 → 带上专有名词 → 文字落光标）。
 * 原始 run-task 载荷收进「查看原始请求」披露口，只读、不发送。
 */
export function FlowHero() {
  const status = useCloudAsrStore((state) => state.status);
  const draft = useCloudAsrStore((state) => state.draft);
  const routing = useMicRoutingStore((state) => state.status);
  const [showJson, setShowJson] = useState(false);
  const [copied, setCopied] = useState(false);

  const json = useMemo(
    () => (status ? JSON.stringify(buildRunTaskPayload(status, draft), null, 2) : ""),
    [status, draft],
  );
  const wordCount = status?.config.vocabulary.length ?? 0;
  const sourceDetail = routing?.activeSummary.label ?? "二进制音频流";

  async function copy() {
    try {
      await navigator.clipboard.writeText(json);
      setCopied(true);
      setTimeout(() => setCopied(false), 1500);
    } catch {
      // 剪贴板不可用时静默忽略（仍可手动选择复制）
    }
  }

  return (
    <section className="flex min-w-0 flex-col gap-2">
      <h2 className="truncate px-1.5 text-[13px] leading-none font-normal text-muted-foreground">
        一次语音输入
      </h2>
      <div className="dsl-card">
        <div className="flex items-stretch gap-2 px-4 py-4">
          <FlowNode
            icon={<Mic aria-hidden="true" className="size-[14px]" />}
            tone="blue"
            title="你说话"
            detail={sourceDetail}
          />
          <ArrowRight aria-hidden="true" className="size-[16px] self-center text-tertiary" />
          <FlowNode
            icon={<Wand2 aria-hidden="true" className="size-[14px]" />}
            tone="orange"
            title="带上补充"
            detail={`专有名词 ${wordCount} 个`}
          />
          <ArrowRight aria-hidden="true" className="size-[16px] self-center text-tertiary" />
          <FlowNode
            icon={<Type aria-hidden="true" className="size-[14px]" />}
            tone="green"
            title="转写文字"
            detail="落到当前光标"
          />
        </div>

        <button
          type="button"
          className="dsl-row justify-between"
          style={{ minHeight: 44 }}
          onClick={() => setShowJson((open) => !open)}
          aria-expanded={showJson}
        >
          <span className="flex items-center gap-1.5 text-[13px] text-signal">
            <Code2 aria-hidden="true" className="size-3.5" />
            {showJson ? "收起原始请求" : "查看原始请求"}
          </span>
          <span className="font-mono text-[12px] text-muted-foreground">run-task</span>
        </button>

        {showJson && (
          <div className="flex flex-col gap-2 border-t border-[rgba(0,0,0,0.08)] px-4 py-3">
            <div className="flex justify-end">
              <button
                type="button"
                className="flex items-center gap-1.5 text-[13px] text-signal"
                onClick={() => void copy()}
                aria-label={copied ? "已复制" : "复制请求 JSON"}
              >
                {copied ? (
                  <Check aria-hidden="true" className="size-3.5" />
                ) : (
                  <Copy aria-hidden="true" className="size-3.5" />
                )}
                {copied ? "已复制" : "复制"}
              </button>
            </div>
            <pre className="max-h-[300px] overflow-auto rounded-md border border-input bg-popover px-3 py-2 font-mono text-[12px] leading-[1.6] text-foreground whitespace-pre">
              {json}
            </pre>
            <p className="text-[13px] leading-[1.45] text-muted-foreground">
              音频经 WebSocket 二进制帧发送，不在本 JSON 内。
            </p>
          </div>
        )}
      </div>
    </section>
  );
}

const TONE_BG = {
  blue: "bg-[var(--ios-blue)]",
  orange: "bg-[var(--ios-orange)]",
  green: "bg-[var(--ios-green)]",
} as const;

function FlowNode({
  icon,
  tone,
  title,
  detail,
}: {
  icon: React.ReactNode;
  tone: keyof typeof TONE_BG;
  title: string;
  detail: string;
}) {
  return (
    <div className="flex flex-1 flex-col items-center gap-1.5 text-center">
      <span aria-hidden="true" className={cn("dsl-tile", TONE_BG[tone])}>
        {icon}
      </span>
      <span className="text-[15px] leading-tight font-medium">{title}</span>
      <span className="text-[12px] leading-tight text-muted-foreground">{detail}</span>
    </div>
  );
}
