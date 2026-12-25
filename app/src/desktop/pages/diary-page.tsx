import { convertFileSrc } from "@tauri-apps/api/core";
import { Download, FolderOpen, Loader2, NotebookPen, Plus } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { toast } from "sonner";
import {
  type DesktopCalendarViewMode,
  DiaryCalendarPanel,
} from "@/desktop/features/diary/diary-calendar-panel";
import { useDesktopMemoStore } from "@/desktop/features/memo/memo-store";
import { DiaryEditor } from "@/desktop/features/today/components/diary-editor";
import { useTodayStore } from "@/desktop/features/today/today-store";
import { ListEmpty, ListGroup, ListRow } from "@/desktop/shell/list";
import { PageHeader } from "@/desktop/shell/page-header";
import { PageBody, PageShell } from "@/desktop/shell/page-shell";
import type { DiaryExportReport } from "@/protocol/diary";
import { type MemoSummary, memoStatusLabel, memoTypeLabel } from "@/protocol/memo";
import { dayKey, formatDayTitle, groupByDay } from "@/shared/lib/calendar";
import { copyText } from "@/shared/lib/clipboard";
import { formatDuration, formatRelativeTime } from "@/shared/lib/format";
import {
  diaryExportDay,
  diaryExportMemo,
  diaryExportOpenFolder,
  normalizeError,
  subscribeMemoChanged,
} from "@/shared/lib/tauri";
import { Button } from "@/shared/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/shared/ui/dialog";

const CALENDAR_KEY = "sidekick:desktop:diary:calendar";

/** 浏览器 QA 用：?diaryView=week 直接打开周视角（仅 dev，兼容旧 ?memoView）。 */
function initialCalendarView(): DesktopCalendarViewMode {
  if (import.meta.env.DEV && typeof window !== "undefined") {
    const params = new URLSearchParams(window.location.search);
    const requested = params.get("diaryView") ?? params.get("memoView");
    if (requested === "week" || requested === "month") return requested;
  }
  return readCalendarView();
}

function readCalendarView(): DesktopCalendarViewMode {
  if (typeof localStorage === "undefined") return "month";
  try {
    return localStorage.getItem(CALENDAR_KEY) === "week" ? "week" : "month";
  } catch {
    return "month";
  }
}

function writeCalendarView(view: DesktopCalendarViewMode): void {
  if (typeof localStorage === "undefined") return;
  try {
    localStorage.setItem(CALENDAR_KEY, view);
  } catch {
    // localStorage 不可用只影响记忆，不影响日历。
  }
}

/** 字节 → 0 B / 12.3 MB。桌面端只显示数量级。 */
function bytesLabel(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB"];
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return `${value >= 10 || unit === 0 ? Math.round(value) : value.toFixed(1)} ${units[unit]}`;
}

function metaLine(item: MemoSummary): string {
  const parts = [memoTypeLabel(item.memoType), formatDuration(item.durationMs)];
  if (item.status !== "done") parts.push(memoStatusLabel(item.status));
  else if (!item.synced) parts.push("待同步");
  return parts.join(" · ");
}

/** 当天待办：勾选 + 添加；历史日只读/可勾，不触发迁移（carry 由 today-store 控制）。 */
function DayTodoSection() {
  const todos = useTodayStore((state) => state.todos);
  const addTodo = useTodayStore((state) => state.addTodo);
  const toggleTodo = useTodayStore((state) => state.toggleTodo);
  const error = useTodayStore((state) => state.error);
  const [text, setText] = useState("");
  const inputRef = useRef<HTMLInputElement>(null);
  const done = todos.filter((todo) => todo.done).length;

  const add = async () => {
    const value = text.trim();
    if (!value) return;
    const ok = await addTodo(value);
    if (ok) {
      setText("");
      inputRef.current?.focus();
    } else {
      toast.error(useTodayStore.getState().error ?? "添加待办失败");
    }
  };

  const toggle = async (id: string, next: boolean) => {
    const ok = await toggleTodo(id, next);
    if (!ok) toast.error(useTodayStore.getState().error ?? "更新待办失败");
  };

  return (
    <section aria-label="这一天的待办" className="dsl-card flex flex-col gap-2 p-4">
      <div className="flex items-center justify-between">
        <h2 className="m-0 text-[14px] leading-none font-semibold text-foreground">待办</h2>
        {todos.length > 0 && (
          <span className="text-[11px] text-muted-foreground">
            完成 {done} / {todos.length}
          </span>
        )}
      </div>

      {error && todos.length === 0 && (
        <p className="m-0 text-[12px] text-destructive" role="alert">
          {error}
        </p>
      )}

      {todos.length > 0 ? (
        <div className="flex flex-col gap-0.5">
          {todos.map((todo) => (
            <label
              key={todo.id}
              className="flex min-h-8 cursor-pointer items-center gap-2 rounded-lg px-1 text-[13px] text-foreground hover:bg-wash"
            >
              <input
                type="checkbox"
                checked={todo.done}
                onChange={(event) => void toggle(todo.id, event.target.checked)}
                className="size-3.5 accent-[var(--signal)]"
              />
              <span className={todo.done ? "text-muted-foreground line-through" : undefined}>
                {todo.text}
              </span>
            </label>
          ))}
        </div>
      ) : (
        <p className="m-0 text-[12px] leading-[1.5] text-muted-foreground">
          这一天还没有待办。加一件想做的事，不用多。
        </p>
      )}

      <div className="mt-1 flex items-center gap-2 border-t border-border/70 pt-2">
        <Plus aria-hidden="true" className="size-3.5 shrink-0 text-muted-foreground" />
        <input
          ref={inputRef}
          value={text}
          maxLength={200}
          placeholder="添加一件事，回车保存"
          aria-label="添加待办"
          onChange={(event) => setText(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Enter") {
              event.preventDefault();
              void add();
            }
          }}
          className="min-w-0 flex-1 border-0 bg-transparent text-[13px] text-foreground outline-none placeholder:text-muted-foreground"
        />
      </div>
    </section>
  );
}

/**
 * 桌面「日记」一级页（D167，取代原「备忘录」页；路由 id 仍为 memo 以保快捷键/旧链接）。
 *
 * 左日历 + 右按天：日记正文（可编辑，today.db）+ 待办（today.db）+ 记录（手机镜像的 voice 记录）。
 * 连续记录（ambient）本轮仍在手机本机，尚未同步到电脑。
 */
export function DiaryPage() {
  const items = useDesktopMemoStore((state) => state.items);
  const loading = useDesktopMemoStore((state) => state.loading);
  const error = useDesktopMemoStore((state) => state.error);
  const detail = useDesktopMemoStore((state) => state.detail);
  const detailLoading = useDesktopMemoStore((state) => state.detailLoading);
  const loadMemos = useDesktopMemoStore((state) => state.load);
  const openDetail = useDesktopMemoStore((state) => state.open);
  const closeDetail = useDesktopMemoStore((state) => state.close);

  const todayDay = useTodayStore((state) => state.day);
  const diary = useTodayStore((state) => state.diary);
  const week = useTodayStore((state) => state.week);
  const todayLoading = useTodayStore((state) => state.loading);
  const todayError = useTodayStore((state) => state.error);
  const loadToday = useTodayStore((state) => state.load);
  const openEditor = useTodayStore((state) => state.openEditor);

  const [selectedKey, setSelectedKey] = useState(() => dayKey(new Date()));
  const [calendarView, setCalendarView] = useState<DesktopCalendarViewMode>(initialCalendarView);
  const [exporting, setExporting] = useState(false);
  const [exportingMemoId, setExportingMemoId] = useState<string | null>(null);
  const [exportReport, setExportReport] = useState<DiaryExportReport | null>(null);

  useEffect(() => {
    void loadMemos();
    return subscribeMemoChanged(() => void loadMemos());
  }, [loadMemos]);

  // 按天加载日记与待办；只有 selectedKey 是今天时 store 才会触发待办迁移。
  useEffect(() => {
    void loadToday(selectedKey);
  }, [loadToday, selectedKey]);

  const groups = useMemo(() => groupByDay(items), [items]);
  const counts = useMemo(() => {
    const map = new Map<string, number>();
    for (const [key, bucket] of groups) map.set(key, bucket.length);
    return map;
  }, [groups]);
  const notedDays = useMemo(
    () => new Set(week.filter((cell) => cell.hasEntry).map((cell) => cell.day)),
    [week],
  );
  const dayItems = groups.get(selectedKey) ?? [];
  const shownDiary = todayDay === selectedKey ? diary : null;

  const changeView = (next: DesktopCalendarViewMode) => {
    setCalendarView(next);
    writeCalendarView(next);
  };

  const exportDay = async () => {
    if (exporting) return;
    setExporting(true);
    try {
      const report = await diaryExportDay(selectedKey);
      setExportReport(report);
      if (report.files.length > 0) {
        toast.success(`已导出 ${report.files.length} 个音频文件`);
      } else if (report.phone.error) {
        toast.error(report.phone.error);
      }
    } catch (error) {
      toast.error(normalizeError(error));
    } finally {
      setExporting(false);
    }
  };

  const exportMemo = async (id: string) => {
    if (exportingMemoId) return;
    setExportingMemoId(id);
    try {
      const file = await diaryExportMemo(id);
      toast.success("音频已导出", { description: file.path });
    } catch (error) {
      toast.error(normalizeError(error));
    } finally {
      setExportingMemoId(null);
    }
  };

  return (
    <PageShell size="wide">
      <PageHeader title="日记" description="一天：日记、待办和记录都在同一页。" />
      <PageBody>
        {error && (
          <p role="alert" className="px-1 text-[12px] leading-[1.4] text-destructive">
            {error}
          </p>
        )}

        <div className="grid grid-cols-[300px_minmax(0,1fr)] items-start gap-6">
          <DiaryCalendarPanel
            counts={counts}
            notedDays={notedDays}
            selectedKey={selectedKey}
            view={calendarView}
            onSelect={setSelectedKey}
            onViewChange={changeView}
          />

          <div className="flex min-w-0 flex-col gap-4">
            <div className="flex items-baseline justify-between gap-3 px-1">
              <h2 className="m-0 text-[18px] leading-[24px] font-semibold text-foreground">
                {formatDayTitle(selectedKey)}
              </h2>
              <div className="flex items-center gap-1.5">
                <span className="text-[11.5px] text-muted-foreground">
                  记录 {dayItems.length} 条
                </span>
                <Button
                  variant="ghost"
                  size="xs"
                  disabled={exporting}
                  onClick={() => void exportDay()}
                >
                  {exporting ? (
                    <Loader2 aria-hidden="true" className="size-3.5 animate-spin" />
                  ) : (
                    <Download aria-hidden="true" className="size-3.5" />
                  )}
                  {exporting ? "正在导出…" : "导出声音"}
                </Button>
              </div>
            </div>

            <section aria-label="这一天的日记" className="dsl-card flex flex-col gap-2 p-4">
              <div className="flex items-center justify-between">
                <h2 className="m-0 text-[14px] leading-none font-semibold text-foreground">日记</h2>
                <Button
                  variant="ghost"
                  size="xs"
                  onClick={() => openEditor(selectedKey)}
                  disabled={todayLoading && !shownDiary}
                >
                  {shownDiary ? "补一句" : "写一句"}
                </Button>
              </div>
              {todayError && !shownDiary && (
                <p className="m-0 text-[12px] text-destructive" role="alert">
                  {todayError}
                </p>
              )}
              {shownDiary ? (
                <>
                  <p className="m-0 text-[14px] leading-[1.8] whitespace-pre-wrap text-foreground">
                    {shownDiary.text}
                  </p>
                  <span className="text-[11px] text-muted-foreground">
                    {formatRelativeTime(shownDiary.updatedAt)}
                  </span>
                </>
              ) : todayLoading ? (
                <p className="m-0 text-[12px] text-muted-foreground">正在读取这一天的日记…</p>
              ) : (
                <p className="m-0 text-[13px] leading-[1.7] text-muted-foreground">
                  这一天还没有写日记。一句话也可以。
                </p>
              )}
            </section>

            <DayTodoSection />

            <div className="flex flex-col gap-1">
              <ListGroup title={`记录 · ${dayItems.length} 条`}>
                {dayItems.length === 0 ? (
                  <ListEmpty>
                    {loading && items.length === 0
                      ? "正在读取…"
                      : "这一天还没有同步来的语音记录。手机「说一段」的记录会同步到这里。"}
                  </ListEmpty>
                ) : (
                  dayItems.map((item) => (
                    <ListRow
                      key={item.id}
                      icon={<NotebookPen aria-hidden="true" className="size-4" />}
                      title={item.title.trim() || "未命名记录"}
                      detail={item.summary ?? metaLine(item)}
                      meta={formatRelativeTime(item.createdAt)}
                      chevron
                      onClick={() => void openDetail(item.id)}
                    />
                  ))
                )}
              </ListGroup>
              <p className="m-0 px-1 text-[11px] leading-[1.6] text-muted-foreground">
                这里只有手机「说一段」的镜像记录；「连续记录」（原全天录音）目前只保存在手机本机，尚未同步到电脑。
              </p>
            </div>
          </div>
        </div>
      </PageBody>

      <DiaryEditor />

      <Dialog
        open={detail !== null || detailLoading}
        onOpenChange={(next) => !next && closeDetail()}
      >
        <DialogContent className="max-w-[560px]">
          <DialogHeader>
            <DialogTitle>{detail?.title.trim() || "记录详情"}</DialogTitle>
            <DialogDescription>
              {detail
                ? `${detail.aiStatus === "hifi" ? "高保真原声" : memoTypeLabel(detail.memoType)} · ${formatDuration(detail.durationMs)}`
                : "正在读取…"}
            </DialogDescription>
          </DialogHeader>

          {detailLoading && !detail && (
            <div className="flex items-center gap-2 text-[13px] text-muted-foreground">
              <Loader2 aria-hidden="true" className="size-4 animate-spin" />
              正在读取…
            </div>
          )}

          {detail && (
            <div className="flex max-h-[60vh] flex-col gap-4 overflow-y-auto pr-1">
              {detail.summary && (
                <p className="m-0 text-[14px] leading-[22px] text-foreground">{detail.summary}</p>
              )}

              {detail.todos.length > 0 && (
                <div className="flex flex-col gap-1.5">
                  <span className="text-[12px] text-muted-foreground">记录里的待办（候选）</span>
                  {detail.todos.map((todo) => (
                    <span
                      key={todo}
                      className="flex items-center gap-2 text-[14px] text-foreground"
                    >
                      <span
                        aria-hidden="true"
                        className="size-3.5 shrink-0 rounded-full border-[1.5px] border-muted-foreground/50"
                      />
                      {todo}
                    </span>
                  ))}
                </div>
              )}

              <div className="flex flex-col gap-1.5">
                <div className="flex items-center justify-between">
                  <span className="text-[12px] text-muted-foreground">全文</span>
                  {detail.transcript && (
                    <button
                      type="button"
                      className="flex h-7 items-center rounded-full px-2 text-[12px] text-signal hover:bg-wash"
                      onClick={() => {
                        void copyText(detail.transcript)
                          .then(() => toast.success("全文已复制"))
                          .catch(() => toast.error("复制失败"));
                      }}
                    >
                      复制全文
                    </button>
                  )}
                </div>
                <p className="m-0 text-[14px] leading-[23px] whitespace-pre-wrap text-foreground">
                  {detail.transcript ||
                    (detail.aiStatus === "hifi"
                      ? "这是原声母带，没有转写文字；需要文字记录请在手机用「说一段」。"
                      : "没有识别到文字。")}
                </p>
              </div>

              {detail.audioPath && (
                <div className="flex flex-col gap-1.5">
                  <span className="text-[12px] text-muted-foreground">
                    录音 · {bytesLabel(detail.audioBytes)}
                  </span>
                  {/* biome-ignore lint/a11y/useMediaCaption: 用户自己的录音，没有字幕轨。 */}
                  <audio
                    controls
                    preload="metadata"
                    src={convertFileSrc(detail.audioPath)}
                    className="w-full"
                  />
                </div>
              )}

              <div className="flex flex-wrap items-center justify-between gap-2">
                <p className="m-0 flex-1 text-[12px] leading-[1.5] text-muted-foreground">
                  电脑端只读；修改和删除请到手机日记里操作。
                </p>
                {detail.hasAudio && (
                  <Button
                    variant="ghost"
                    size="xs"
                    disabled={exportingMemoId === detail.id}
                    onClick={() => void exportMemo(detail.id)}
                  >
                    {exportingMemoId === detail.id ? (
                      <Loader2 aria-hidden="true" className="size-3.5 animate-spin" />
                    ) : (
                      <Download aria-hidden="true" className="size-3.5" />
                    )}
                    导出音频
                  </Button>
                )}
              </div>
            </div>
          )}
        </DialogContent>
      </Dialog>

      <Dialog open={exportReport !== null} onOpenChange={(next) => !next && setExportReport(null)}>
        <DialogContent className="max-w-[560px]">
          <DialogHeader>
            <DialogTitle>声音已导出</DialogTitle>
            <DialogDescription>
              {exportReport ? `${exportReport.day} · 共 ${exportReport.files.length} 个文件` : ""}
            </DialogDescription>
          </DialogHeader>
          {exportReport && (
            <div className="flex max-h-[50vh] flex-col gap-3 overflow-y-auto pr-1">
              <p className="m-0 text-[12px] leading-[1.6] text-muted-foreground">
                保存到：
                <span className="break-all text-foreground">{exportReport.dir}</span>
              </p>
              {exportReport.phone.status === "ok" && (
                <p className="m-0 text-[12px] leading-[1.6] text-foreground">
                  已从手机拉取连续记录 {exportReport.phone.count} 段。
                </p>
              )}
              {exportReport.phone.status === "empty" && (
                <p className="m-0 text-[12px] leading-[1.6] text-muted-foreground">
                  已连接手机，这一天没有连续记录。
                </p>
              )}
              {exportReport.phone.error && (
                <p role="alert" className="m-0 text-[12px] leading-[1.6] text-destructive">
                  {exportReport.phone.error}
                </p>
              )}
              {exportReport.warnings.map((warning) => (
                <p key={warning} className="m-0 text-[12px] leading-[1.6] text-destructive">
                  {warning}
                </p>
              ))}
              {exportReport.files.length > 0 ? (
                <ul className="m-0 flex list-none flex-col gap-1 p-0">
                  {exportReport.files.map((file) => (
                    <li
                      key={`${file.kind}-${file.id}`}
                      className="flex items-center justify-between gap-3 rounded-lg bg-secondary/60 px-3 py-2 text-[12px]"
                    >
                      <span className="min-w-0 break-all text-foreground">{file.fileName}</span>
                      <span className="shrink-0 text-muted-foreground">
                        {bytesLabel(file.bytes)}
                      </span>
                    </li>
                  ))}
                </ul>
              ) : (
                <p className="m-0 text-[12px] text-muted-foreground">这一天还没有可导出的音频。</p>
              )}
            </div>
          )}
          <div className="flex flex-wrap items-center justify-end gap-2">
            {exportReport && exportReport.files.length > 0 && (
              <Button
                variant="ghost"
                size="sm"
                onClick={() => {
                  const day = exportReport.day;
                  void diaryExportOpenFolder(day).catch((error) =>
                    toast.error(normalizeError(error)),
                  );
                }}
              >
                <FolderOpen aria-hidden="true" className="size-3.5" />在 Finder 中显示
              </Button>
            )}
            <Button size="sm" onClick={() => setExportReport(null)}>
              完成
            </Button>
          </div>
        </DialogContent>
      </Dialog>
    </PageShell>
  );
}
