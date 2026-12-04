import { cn } from "cn";
import {
  Check,
  ChevronDown,
  Copy,
  Eye,
  EyeOff,
  Pin,
  Search,
  SlidersHorizontal,
  Trash2,
} from "lucide-react";
import { motion, useReducedMotion } from "motion/react";
import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { SPRING_POP, SPRING_SLIDE } from "@/desktop/lib/motion";
import { ListEmpty, ListGroup, ListRow } from "@/desktop/shell/list";
import { PageHeader } from "@/desktop/shell/page-header";
import { PageBody, PageShell } from "@/desktop/shell/page-shell";
import { SegmentedControl } from "@/desktop/shell/segmented-control";
import { formatRelativeTime } from "@/shared/lib/format";
import { type ClipboardItem, subscribeClipboardChanged } from "@/shared/lib/tauri";
import { Button } from "@/shared/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/shared/ui/dialog";
import { Switch } from "@/shared/ui/switch";
import {
  CLIPBOARD_MAX_ITEM_OPTIONS,
  filterClipboardItems,
  formatClipboardCount,
  formatClipboardKind,
  useClipboardStore,
} from "../clipboard-store";

/**
 * 剪贴板页（一级页 ⌘1，D119；剪贴板唯一归属；默认页，D155）。
 *
 * 正文顺序：结论条（最新一条升格，列表从第二条起）→ 搜索 → 历史 → 记录设置（折叠沉底）。
 * 结论条直接回答「现在有什么值得我取」，对应 D143 否掉剪贴板当首页的理由：
 * 它当时是一个「要用户自己判断有没有要取的」列表，现在第一眼就是一条可复制的结论。
 *
 * 隐私模式（D155）：手动开关、按会话记忆；开启后正文模糊，来源与时间仍可读，
 * 用于共享屏幕/录屏时不露剪贴板内容。不做屏幕捕获自动检测（macOS 上不可靠）。
 */
const PRIVACY_KEY = "sidekick.clipboard.privacy";

function readPrivacyMode(): boolean {
  if (typeof localStorage === "undefined") return false;
  try {
    return localStorage.getItem(PRIVACY_KEY) === "1";
  } catch {
    return false;
  }
}

function writePrivacyMode(enabled: boolean): void {
  if (typeof localStorage === "undefined") return;
  try {
    localStorage.setItem(PRIVACY_KEY, enabled ? "1" : "0");
  } catch {
    // localStorage 不可用只影响记忆，不影响遮罩。
  }
}

/** 今天 0 点的时间戳，用于「今天 N 条」的组标题。 */
function startOfToday(now = Date.now()): number {
  const start = new Date(now);
  start.setHours(0, 0, 0, 0);
  return start.getTime();
}

export function ClipboardSection() {
  const snapshot = useClipboardStore((state) => state.snapshot);
  const error = useClipboardStore((state) => state.error);
  const refresh = useClipboardStore((state) => state.refresh);
  const applySnapshot = useClipboardStore((state) => state.applySnapshot);
  const copy = useClipboardStore((state) => state.copy);
  const togglePin = useClipboardStore((state) => state.togglePin);
  const remove = useClipboardStore((state) => state.remove);
  const clear = useClipboardStore((state) => state.clear);
  const setEnabled = useClipboardStore((state) => state.setEnabled);
  const setMaxItems = useClipboardStore((state) => state.setMaxItems);

  const [query, setQuery] = useState("");
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const [confirmOpen, setConfirmOpen] = useState(false);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [privacy, setPrivacy] = useState(readPrivacyMode);
  const copyTimerRef = useRef<number | null>(null);

  useEffect(() => {
    void refresh();
    return subscribeClipboardChanged(applySnapshot);
  }, [applySnapshot, refresh]);

  useEffect(() => {
    return () => {
      if (copyTimerRef.current !== null) window.clearTimeout(copyTimerRef.current);
    };
  }, []);

  const items = snapshot?.items ?? [];
  const enabled = snapshot?.enabled ?? true;
  const maxItems = snapshot?.maxItems ?? 100;
  const searching = query.trim().length > 0;
  /**
   * 结论条取「上一次接住的那条」：按 lastUsedAt 取最大，与置顶无关
   * （Rust 侧把 pinned 排在最前，直接取 items[0] 会拿到一条很早的置顶项）。
   */
  const latest = items.reduce<ClipboardItem | null>(
    (best, item) => (best && best.lastUsedAt >= item.lastUsedAt ? best : item),
    null,
  );
  const restItems = latest ? items.filter((item) => item.id !== latest.id) : items;
  const visibleItems = searching ? filterClipboardItems(items, query) : restItems;
  const todayCount = items.filter((item) => item.lastUsedAt >= startOfToday()).length;

  function togglePrivacy() {
    const next = !privacy;
    setPrivacy(next);
    writePrivacyMode(next);
  }

  async function handleCopy(id: string) {
    await copy(id);
    // copy 会把结果写回 store：失败时 error 非空，这时不报「已复制」。
    if (useClipboardStore.getState().error) return;
    setCopiedId(id);
    toast.success("已复制到剪贴板");
    if (copyTimerRef.current !== null) window.clearTimeout(copyTimerRef.current);
    copyTimerRef.current = window.setTimeout(() => {
      copyTimerRef.current = null;
      setCopiedId(null);
    }, 1400);
  }

  return (
    <PageShell>
      <PageHeader
        title="剪贴板"
        actions={
          <div className="dsl-action-group">
            <Button
              type="button"
              variant="ghost"
              size="icon-xs"
              aria-label={privacy ? "关闭隐私模式" : "隐私模式"}
              aria-pressed={privacy}
              title="隐私模式：遮住正文，共享屏幕时用"
              onClick={togglePrivacy}
            >
              {privacy ? (
                <EyeOff aria-hidden="true" className="size-3.5" />
              ) : (
                <Eye aria-hidden="true" className="size-3.5" />
              )}
            </Button>
            <span className="px-2.5 text-[12.5px] leading-none text-muted-foreground tabular-nums">
              {formatClipboardCount(items.length, snapshot?.maxItems)}
            </span>
            <Button
              type="button"
              variant="destructive"
              size="sm"
              disabled={items.length === 0}
              onClick={() => setConfirmOpen(true)}
            >
              清空
            </Button>
          </div>
        }
      />

      {privacy && (
        <p className="mt-2 flex items-center gap-1.5 text-[12px] leading-none text-signal">
          <EyeOff aria-hidden="true" className="size-3.5" />
          隐私模式 · 正文已隐藏，点右上角眼睛恢复
        </p>
      )}

      <PageBody>
        {!searching && !enabled && (
          <section className="dsl-hero">
            <div className="flex min-w-0 flex-1 flex-col gap-1">
              <p className="text-[15px] leading-tight font-medium text-foreground">记录已暂停</p>
              <p className="text-[13px] leading-[1.45] text-muted-foreground">
                暂停后不再接住新内容，已有记录保留。
              </p>
            </div>
            <Button
              type="button"
              size="sm"
              className="shrink-0"
              onClick={() => void setEnabled(true)}
            >
              恢复记录
            </Button>
          </section>
        )}

        {!searching && enabled && latest && (
          <ClipboardHero
            item={latest}
            copied={copiedId === latest.id}
            privacy={privacy}
            onCopy={() => void handleCopy(latest.id)}
          />
        )}

        {!searching && enabled && !latest && (
          <section className="dsl-hero">
            <div className="flex min-w-0 flex-1 flex-col gap-1">
              <p className="text-[15px] leading-tight font-medium text-foreground">
                还没有接住任何内容
              </p>
              <p className="text-[13px] leading-[1.45] text-muted-foreground">
                复制一段文字，或在手机上按住说话，都会出现在这里。
              </p>
            </div>
          </section>
        )}

        <div className="dsl-search">
          <Search aria-hidden="true" className="size-4 shrink-0" />
          <input
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            placeholder="搜索"
            aria-label="搜索剪贴板"
            autoComplete="off"
            spellCheck={false}
          />
        </div>

        {(searching || items.length > 0) && (
          <ListGroup
            title="历史"
            action={
              <span className="text-[12px] text-tertiary tabular-nums">
                {todayCount === items.length
                  ? `今天 ${todayCount} 条`
                  : `今天 ${todayCount} 条 · 共 ${items.length} 条`}
              </span>
            }
          >
            {visibleItems.length === 0 ? (
              <ListEmpty>没有匹配的内容</ListEmpty>
            ) : (
              visibleItems.map((item) => (
                <ClipboardRow
                  key={item.id}
                  item={item}
                  copied={copiedId === item.id}
                  privacy={privacy}
                  onCopy={() => void handleCopy(item.id)}
                  onTogglePin={() => void togglePin(item.id)}
                  onRemove={() => void remove(item.id)}
                />
              ))
            )}
          </ListGroup>
        )}

        {error && (
          <p role="alert" className="px-1 text-[12px] leading-[1.4] text-destructive">
            {error}
          </p>
        )}

        <ListGroup>
          <button
            type="button"
            className="dsl-row w-full text-left"
            aria-expanded={settingsOpen}
            aria-controls="clipboard-record-settings"
            onClick={() => setSettingsOpen((open) => !open)}
          >
            <span
              aria-hidden="true"
              className="grid size-[22px] shrink-0 place-items-center text-signal"
            >
              <SlidersHorizontal className="size-[18px]" />
            </span>
            <span className="flex min-w-0 flex-1 flex-col justify-center">
              <span className="truncate text-[15px] leading-tight">记录设置</span>
            </span>
            <span className="shrink-0 truncate text-[13px] text-muted-foreground tabular-nums">
              {enabled ? "记录中" : "已暂停"} · 最多 {maxItems} 条
            </span>
            <ChevronDown
              aria-hidden="true"
              className={cn(
                "size-[17px] shrink-0 text-tertiary transition-transform",
                settingsOpen && "rotate-180",
              )}
            />
          </button>
          {settingsOpen && (
            <div id="clipboard-record-settings">
              <ListRow
                title="记录剪贴板"
                control={
                  <Switch
                    aria-label="记录剪贴板"
                    checked={enabled}
                    onCheckedChange={(value) => void setEnabled(value)}
                  />
                }
              />
              <ListRow
                title="最多保留"
                control={
                  <SegmentedControl<string>
                    label="最多保留条数"
                    className="w-[232px]"
                    value={String(maxItems)}
                    options={CLIPBOARD_MAX_ITEM_OPTIONS.map((count) => ({
                      value: String(count),
                      label: String(count),
                    }))}
                    onChange={(value) => void setMaxItems(Number(value))}
                  />
                }
              />
              <ListRow title="密码框与隐藏内容" meta="不记录" />
            </div>
          )}
        </ListGroup>
      </PageBody>

      <Dialog open={confirmOpen} onOpenChange={setConfirmOpen}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>清空剪贴板历史？</DialogTitle>
            <DialogDescription>所有记录（包括置顶）都会被删除，不能恢复。</DialogDescription>
          </DialogHeader>
          <DialogFooter>
            <Button type="button" variant="outline" onClick={() => setConfirmOpen(false)}>
              取消
            </Button>
            <Button
              type="button"
              variant="destructive"
              onClick={() => {
                void clear().then(() => setConfirmOpen(false));
              }}
            >
              清空
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </PageShell>
  );
}

/**
 * 结论条：最新一条升格成「现在有什么」——来源、相对时间、原文两行、一键复制。
 *
 * 只有它在首屏回答「要不要取」，下面的列表从第二条开始，所以不重复。
 * 隐私模式下正文模糊、来源与时间保留。
 */
function ClipboardHero({
  item,
  copied,
  privacy,
  onCopy,
}: {
  item: ClipboardItem;
  copied: boolean;
  privacy: boolean;
  onCopy: () => void;
}) {
  const relative = formatRelativeTime(item.lastUsedAt);
  const fresh = relative === "刚刚";

  return (
    <section className="dsl-hero" data-privacy={privacy ? "true" : "false"}>
      <button
        type="button"
        className="flex min-w-0 flex-1 flex-col text-left outline-none"
        onClick={onCopy}
      >
        <span className="flex items-center gap-1.5 text-[12.5px] leading-none text-muted-foreground">
          <span className="dsl-hero-dot" aria-hidden="true" />
          <span className="font-medium text-signal">{fresh ? "刚刚接住" : "最近一条"}</span>
          <span aria-hidden="true">·</span>
          <span>{formatClipboardKind(item.kind)}</span>
          {!fresh && (
            <>
              <span aria-hidden="true">·</span>
              <span className="tabular-nums">{relative}</span>
            </>
          )}
        </span>
        <span className="mt-2 line-clamp-2 text-[16px] leading-[1.45] text-foreground">
          {item.text}
        </span>
      </button>
      <Button
        type="button"
        size="sm"
        className="mt-0.5 shrink-0"
        aria-label="复制最近一条"
        onClick={onCopy}
      >
        {copied ? (
          <>
            <Check aria-hidden="true" className="size-3.5" />
            已复制
          </>
        ) : (
          <>
            <Copy aria-hidden="true" className="size-3.5" />
            复制
          </>
        )}
      </Button>
    </section>
  );
}

/**
 * 一行记录：整行点按复制；右侧常显置顶 / 已复制标记，动作在 hover 与聚焦时淡入上浮。
 *
 * 按压缩放交给 Motion（`whileTap`），✓ 用 spring 弹出；prefers-reduced-motion 下只保留结果。
 */
function ClipboardRow({
  item,
  copied,
  privacy,
  onCopy,
  onTogglePin,
  onRemove,
}: {
  item: ClipboardItem;
  copied: boolean;
  privacy: boolean;
  onCopy: () => void;
  onTogglePin: () => void;
  onRemove: () => void;
}) {
  const reduced = useReducedMotion();

  return (
    <motion.div
      className="dsl-row group gap-2.5 hover:bg-accent"
      style={{ transitionProperty: "background-color" }}
      whileTap={reduced ? undefined : { scale: 0.985 }}
      transition={reduced ? { duration: 0 } : SPRING_SLIDE}
    >
      <button
        type="button"
        className="flex min-w-0 flex-1 flex-col justify-center gap-0.5 rounded-sm text-left outline-none"
        onClick={onCopy}
        title={item.text}
      >
        <span
          className={cn(
            "truncate text-[14px] leading-tight font-normal text-foreground",
            privacy && "select-none opacity-60 blur-[5px]",
          )}
        >
          {item.text}
        </span>
        <span className="truncate text-[12px] leading-tight text-muted-foreground">
          {formatClipboardKind(item.kind)} · {formatRelativeTime(item.lastUsedAt)}
        </span>
      </button>

      {copied ? (
        <motion.span
          data-copied="true"
          className="flex shrink-0 items-center text-signal"
          initial={reduced ? false : { opacity: 0, scale: 0.55 }}
          animate={{ opacity: 1, scale: 1 }}
          transition={reduced ? { duration: 0 } : SPRING_POP}
        >
          <Check aria-hidden="true" className="size-4" />
          <span className="sr-only">已复制</span>
        </motion.span>
      ) : item.pinned ? (
        // 悬停 / 聚焦时让位给「取消置顶」按钮，避免同一行出现两个图钉。
        <span className="flex shrink-0 items-center text-signal group-focus-within:hidden group-hover:hidden">
          <Pin aria-hidden="true" className="size-3.5 fill-current" />
          <span className="sr-only">已置顶</span>
        </span>
      ) : null}

      <span className="flex shrink-0 translate-y-0.5 items-center gap-0.5 opacity-0 transition-[opacity,transform] duration-150 ease-out group-focus-within:translate-y-0 group-focus-within:opacity-100 group-hover:translate-y-0 group-hover:opacity-100 motion-reduce:translate-y-0 motion-reduce:transition-none">
        <Button
          type="button"
          variant="ghost"
          size="icon-xs"
          aria-label={item.pinned ? "取消置顶" : "置顶"}
          onClick={onTogglePin}
        >
          <Pin aria-hidden="true" className={cn("size-3.5", item.pinned && "fill-current")} />
        </Button>
        <Button
          type="button"
          variant="destructive"
          size="icon-xs"
          aria-label="删除这条"
          onClick={onRemove}
        >
          <Trash2 aria-hidden="true" className="size-3.5" />
        </Button>
      </span>
    </motion.div>
  );
}
