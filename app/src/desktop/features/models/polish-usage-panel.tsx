import { useEffect } from "react";
import { ListEmpty, ListGroup, ListRow } from "@/desktop/shell/list";
import type { PolishUsageSummary } from "@/shared/lib/tauri";
import { formatCnyMicros, formatTokens } from "./format";
import { usePolishUsageStore } from "./polish-usage-store";

function summaryMeta(summary: PolishUsageSummary): string {
  return `${formatTokens(summary.sessions)} 次 · ${formatCnyMicros(summary.costCnyMicros)}`;
}

function summaryDetail(summary: PolishUsageSummary): string {
  const tokens = `输入 ${formatTokens(summary.inputTokens)} · 输出 ${formatTokens(summary.outputTokens)}`;
  if (summary.unpricedSessions > 0) {
    return `${tokens} · ${formatTokens(summary.unpricedSessions)} 次自定义模型未计价`;
  }
  return tokens;
}

/** 语音 › 语音用量 › 语音整理：只显示汇总，不重复 ASR 的按天明细。 */
export function PolishUsagePanel() {
  const stats = usePolishUsageStore((state) => state.stats);
  const loading = usePolishUsageStore((state) => state.loading);
  const error = usePolishUsageStore((state) => state.error);
  const load = usePolishUsageStore((state) => state.load);

  useEffect(() => {
    void load();
  }, [load]);

  return (
    <div className="flex flex-col gap-2">
      <ListGroup title="语音整理">
        {!stats && <ListEmpty>{loading ? "正在读取整理用量…" : "整理用量读取失败"}</ListEmpty>}
        {stats && (
          <>
            <ListRow
              title="今天"
              meta={summaryMeta(stats.today)}
              detail={summaryDetail(stats.today)}
            />
            <ListRow
              title="近 7 天"
              meta={summaryMeta(stats.last7Days)}
              detail={summaryDetail(stats.last7Days)}
            />
            <ListRow
              title="近 30 天"
              meta={summaryMeta(stats.last30Days)}
              detail={summaryDetail(stats.last30Days)}
            />
            <ListRow
              title="近 1 年"
              meta={summaryMeta(stats.last365Days)}
              detail={summaryDetail(stats.last365Days)}
            />
          </>
        )}
      </ListGroup>
      {stats && (
        <p className="px-1.5 text-[13px] leading-[1.5] text-muted-foreground">{stats.priceNote}</p>
      )}
      {error && (
        <p role="alert" className="px-1.5 text-[13px] leading-[1.4] text-destructive">
          {error}
        </p>
      )}
    </div>
  );
}
