import { Languages } from "lucide-react";
import { useEffect, useMemo } from "react";
import { useWordsStore } from "@/desktop/features/words/words-store";
import type { DesktopNav } from "@/desktop/lib/desktop-nav";
import { subscribeWordChanged } from "@/shared/lib/tauri";
import { Button } from "@/shared/ui/button";
import { TodayCard, TodayCardHead } from "./today-card";
import { Redacted, TodayTile } from "./today-tile";

export function EnglishCard({ nav, privacy }: { nav: DesktopNav; privacy: boolean }) {
  const items = useWordsStore((state) => state.items);
  const loading = useWordsStore((state) => state.loading);
  const load = useWordsStore((state) => state.load);

  useEffect(() => {
    void load();
    return subscribeWordChanged(() => void load());
  }, [load]);

  const ready = useMemo(
    () =>
      [...items]
        .filter((item) => item.status === "ready" && !item.deletedAt)
        .sort((left, right) => right.updatedAt - left.updatedAt),
    [items],
  );
  const latest = ready[0] ?? null;
  const recent = ready.slice(1, 4);

  return (
    <TodayCard className="today-card-english">
      <TodayCardHead
        icon={
          <TodayTile tone="english">
            <Languages aria-hidden="true" />
          </TodayTile>
        }
        title="英语学习"
      />

      {latest ? (
        <>
          <button
            type="button"
            className="today-word"
            disabled={privacy}
            onClick={() => {
              useWordsStore.getState().open(latest.word);
              nav.go("words");
            }}
          >
            {privacy ? <Redacted width={140} /> : latest.word}
          </button>
          <div className="today-phonetic">
            {privacy ? <Redacted width={96} /> : latest.phonetic || " "}
          </div>
          <p className="today-definition">
            {privacy ? (
              <>
                <Redacted width="88%" />
                <Redacted width="52%" />
              </>
            ) : (
              latest.firstDefinition || latest.pos || "还没有释义，去英语角看详情。"
            )}
          </p>

          {recent.length > 0 && (
            <div className="today-word-chips">
              <span className="today-word-chips-label">最近查过</span>
              {recent.map((word) => (
                <button
                  key={word.id}
                  type="button"
                  className="today-word-chip"
                  disabled={privacy}
                  onClick={() => {
                    useWordsStore.getState().open(word.word);
                    nav.go("words");
                  }}
                >
                  {privacy ? <Redacted width={42} /> : word.word}
                </button>
              ))}
            </div>
          )}

          <div className="today-english-actions">
            <Button size="sm" onClick={() => nav.go("words")}>
              复习一组
            </Button>
          </div>
        </>
      ) : (
        <div className="today-english-empty">
          <b>{loading ? "正在读取词库…" : "还没有查过词。"}</b>
          <span>去英语角查一个，解释只留本机。</span>
          <Button size="sm" onClick={() => nav.go("words")} className="self-start">
            去英语角
          </Button>
        </div>
      )}
    </TodayCard>
  );
}
