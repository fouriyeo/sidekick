import { convertFileSrc } from "@tauri-apps/api/core";
import { Mic, Play } from "lucide-react";
import { useEffect, useMemo } from "react";
import { toast } from "sonner";
import { useDesktopMemoStore } from "@/desktop/features/memo/memo-store";
import type { DesktopNav } from "@/desktop/lib/desktop-nav";
import type { MemoSummary } from "@/protocol/memo";
import { dayKey } from "@/shared/lib/calendar";
import { formatDuration } from "@/shared/lib/format";
import { memoGet, subscribeMemoChanged } from "@/shared/lib/tauri";
import { Button } from "@/shared/ui/button";
import { clockLabel, todayKey } from "../day";
import { TodayCard, TodayCardHead } from "./today-card";
import { Redacted, TodayTile } from "./today-tile";

const TYPE_LABEL: Record<MemoSummary["memoType"], string> = {
  memo: "记录",
  todo: "待办",
  idea: "灵感",
};

function metaLine(memo: MemoSummary): string {
  const duration = memo.durationMs > 0 ? ` · ${formatDuration(memo.durationMs)}` : "";
  return `${TYPE_LABEL[memo.memoType]}${duration} · ${clockLabel(memo.createdAt)} · ${
    memo.synced ? "已同步" : "待同步"
  }`;
}

export function MemoCard({
  nav,
  onCapture,
  privacy,
}: {
  nav: DesktopNav;
  onCapture: () => void;
  privacy: boolean;
}) {
  const items = useDesktopMemoStore((state) => state.items);
  const loading = useDesktopMemoStore((state) => state.loading);
  const error = useDesktopMemoStore((state) => state.error);
  const load = useDesktopMemoStore((state) => state.load);

  useEffect(() => {
    void load();
    return subscribeMemoChanged(() => void load());
  }, [load]);

  // D167：今日记录只列今天同步来的语音记录；历史去「日记」页回看。
  const today = todayKey();
  const latest = useMemo(
    () =>
      items
        .filter((item) => dayKey(item.createdAt) === today)
        .sort((left, right) => right.createdAt - left.createdAt)
        .slice(0, 2),
    [items, today],
  );

  const openMemo = (id: string) => {
    void useDesktopMemoStore.getState().open(id);
    nav.go("memo");
  };

  const play = async (id: string) => {
    try {
      const detail = await memoGet(id);
      if (!detail.audioPath) {
        toast("这条备忘没有录音");
        return;
      }
      const audio = new Audio(convertFileSrc(detail.audioPath));
      await audio.play();
    } catch (cause) {
      toast.error(cause instanceof Error ? cause.message : "播放失败");
    }
  };

  return (
    <TodayCard className="today-card-memo">
      <TodayCardHead
        icon={
          <TodayTile tone="memo">
            <Mic aria-hidden="true" />
          </TodayTile>
        }
        title="今日记录"
        action={
          <Button variant="ghost" size="xs" onClick={() => nav.go("memo")}>
            查看日记
          </Button>
        }
      />

      {loading && latest.length === 0 && <p className="today-muted">正在读取今天的记录…</p>}
      {error && !loading && latest.length === 0 && (
        <p className="today-error" role="alert">
          {error}
        </p>
      )}

      {latest.length > 0 ? (
        <div className="today-memo-list">
          {latest.map((memo, index) => (
            // biome-ignore lint/a11y/useSemanticElements: 行内有播放子按钮，不能用 <button> 嵌套。
            <div
              key={memo.id}
              role="button"
              tabIndex={0}
              className={index === 0 ? "today-memo-row is-hero" : "today-memo-row"}
              onClick={() => openMemo(memo.id)}
              onKeyDown={(event) => {
                if (event.key === "Enter" || event.key === " ") {
                  event.preventDefault();
                  openMemo(memo.id);
                }
              }}
            >
              <span className="today-memo-copy">
                <b className="today-memo-title">
                  {privacy ? (
                    <Redacted width={index === 0 ? 180 : 140} />
                  ) : (
                    memo.title.trim() || "未命名记录"
                  )}
                </b>
                <span className="today-memo-summary">
                  {privacy ? (
                    <Redacted width={index === 0 ? "82%" : "66%"} />
                  ) : (
                    memo.summary?.trim() || "没有摘要，点开看转写。"
                  )}
                </span>
                <span className="today-memo-meta">{metaLine(memo)}</span>
              </span>
              {memo.hasAudio && (
                <button
                  type="button"
                  className="today-memo-play"
                  aria-label={privacy ? "播放录音" : `播放 ${memo.title || "备忘"}`}
                  title="播放录音"
                  onClick={(event) => {
                    event.stopPropagation();
                    void play(memo.id);
                  }}
                >
                  <Play aria-hidden="true" />
                </button>
              )}
            </div>
          ))}
        </div>
      ) : (
        !loading && (
          <div className="today-memo-empty">
            <b>今天还没有记录</b>
            <span>按住右 ⌘ 说一句，或在手机日记里说一段。</span>
          </div>
        )
      )}

      <button type="button" className="today-capture" onClick={onCapture}>
        <Mic aria-hidden="true" />
        <span>记一条…</span>
        <kbd>右 ⌘</kbd>
      </button>
    </TodayCard>
  );
}
