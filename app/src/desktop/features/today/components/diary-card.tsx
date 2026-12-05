import { NotebookPen } from "lucide-react";
import { clockLabel, currentWeek, dateLabel, dayNumber } from "../day";
import { useTodayStore } from "../today-store";
import { TodayCard, TodayCardHead } from "./today-card";
import { Redacted, TodayTile } from "./today-tile";

export function DiaryCard({ privacy }: { privacy: boolean }) {
  const day = useTodayStore((state) => state.day);
  const diary = useTodayStore((state) => state.diary);
  const week = useTodayStore((state) => state.week);
  const loading = useTodayStore((state) => state.loading);
  const error = useTodayStore((state) => state.error);
  const openEditor = useTodayStore((state) => state.openEditor);
  const cells = currentWeek().cells;
  const entries = new Map(week.map((cell) => [cell.day, cell.hasEntry]));

  return (
    <TodayCard className="today-card-diary">
      <TodayCardHead
        icon={
          <TodayTile tone="diary">
            <NotebookPen aria-hidden="true" />
          </TodayTile>
        }
        title="日记"
      />

      {error && !diary && (
        <p className="today-error" role="alert">
          {error}
        </p>
      )}

      <div className="today-diary-top">
        <div className="today-diary-date">
          <b>{dayNumber(day)}</b>
          <span>{dateLabel(day).replace(` ${dayNumber(day)} 日`, "")}</span>
        </div>

        <div className="today-diary-copy">
          {diary ? (
            <>
              <p className="today-diary-text">
                {privacy ? (
                  <>
                    <Redacted width="92%" />
                    <Redacted width="64%" />
                  </>
                ) : (
                  diary.text
                )}
              </p>
              <span className="today-diary-meta">{clockLabel(diary.updatedAt)}</span>
            </>
          ) : loading ? (
            <p className="today-diary-text today-muted">正在读取今天的日记…</p>
          ) : (
            <>
              <p className="today-diary-text today-diary-placeholder">写一句今天…</p>
              <span className="today-diary-meta">一句话也可以</span>
            </>
          )}
        </div>

        <button
          type="button"
          className="today-soft-button"
          disabled={privacy}
          title={privacy ? "隐私模式开启，先关闭再写" : undefined}
          onClick={() => openEditor(day)}
        >
          {diary ? "补一句" : "写一句"}
        </button>
      </div>

      <div className="today-week">
        {cells.map((cell) => (
          <div
            key={cell.key}
            className={[
              "today-week-day",
              entries.get(cell.key) ? "has-entry" : "",
              cell.isToday ? "is-today" : "",
            ]
              .filter(Boolean)
              .join(" ")}
          >
            <span>{cell.label}</span>
            <b>{cell.number}</b>
            <i aria-hidden="true" />
          </div>
        ))}
      </div>
    </TodayCard>
  );
}
