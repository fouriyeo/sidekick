import { Eye, EyeOff, Mic, Search } from "lucide-react";
import { useEffect } from "react";
import { toast } from "sonner";
import { DiaryCard } from "@/desktop/features/today/components/diary-card";
import { DiaryEditor } from "@/desktop/features/today/components/diary-editor";
import { EnglishCard } from "@/desktop/features/today/components/english-card";
import { MemoCard } from "@/desktop/features/today/components/memo-card";
import { TodoCard } from "@/desktop/features/today/components/todo-card";
import { dateLabel, todayKey } from "@/desktop/features/today/day";
import { useTodayPrivacyStore } from "@/desktop/features/today/privacy-store";
import { useSearchStore } from "@/desktop/features/today/search-store";
import { useTodayStore } from "@/desktop/features/today/today-store";
import type { DesktopNav } from "@/desktop/lib/desktop-nav";
import { PageHeader } from "@/desktop/shell/page-header";
import { PageBody, PageShell } from "@/desktop/shell/page-shell";
import { remoteMicTrigger } from "@/shared/lib/tauri";
import { Button } from "@/shared/ui/button";

function greeting(now = new Date()): string {
  const hour = now.getHours();
  if (hour < 5) return "夜深了";
  if (hour < 11) return "早上好";
  if (hour < 14) return "中午好";
  if (hour < 18) return "下午好";
  return "晚上好";
}

function isTyping(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  return (
    target.tagName === "INPUT" ||
    target.tagName === "TEXTAREA" ||
    target.tagName === "SELECT" ||
    target.isContentEditable
  );
}

export function TodayPage({ nav }: { nav: DesktopNav }) {
  const day = useTodayStore((state) => state.day);
  const load = useTodayStore((state) => state.load);
  const privacy = useTodayPrivacyStore((state) => state.on);
  const initPrivacy = useTodayPrivacyStore((state) => state.init);
  const togglePrivacy = useTodayPrivacyStore((state) => state.toggle);
  const openSearch = useSearchStore((state) => state.openSearch);

  useEffect(() => {
    initPrivacy();
  }, [initPrivacy]);

  useEffect(() => {
    void load(todayKey());
    const onFocus = () => {
      if (todayKey() !== useTodayStore.getState().day) void load(todayKey());
    };
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [load]);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (!(event.metaKey || event.ctrlKey) || !event.shiftKey) return;
      if (event.key.toLowerCase() !== "h") return;
      if (isTyping(event.target)) return;
      event.preventDefault();
      togglePrivacy();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [togglePrivacy]);

  const capture = async () => {
    try {
      await remoteMicTrigger();
      toast("已让手机开始录音");
    } catch (cause) {
      toast.error(cause instanceof Error ? cause.message : "没有连上手机");
    }
  };

  return (
    <PageShell size="wide">
      <PageHeader
        title={greeting()}
        description={`${dateLabel(day)} · 今天想记点什么？`}
        actions={
          <>
            <Button
              variant="ghost"
              size="icon-sm"
              aria-label="搜索"
              title="搜索 · ⌘K"
              onClick={openSearch}
            >
              <Search aria-hidden="true" />
            </Button>
            <Button
              variant="ghost"
              size="icon-sm"
              aria-label={privacy ? "关闭隐私模式" : "隐私模式"}
              aria-pressed={privacy}
              title="隐私模式 · ⌘⇧H"
              onClick={togglePrivacy}
            >
              {privacy ? <EyeOff aria-hidden="true" /> : <Eye aria-hidden="true" />}
            </Button>
            <Button size="sm" className="today-record" onClick={() => void capture()}>
              <Mic aria-hidden="true" />
              记一条
            </Button>
          </>
        }
      />

      <PageBody className="today-body">
        <div className="today-grid">
          <MemoCard nav={nav} onCapture={() => void capture()} privacy={privacy} />
          <TodoCard privacy={privacy} />
          <DiaryCard privacy={privacy} />
          <EnglishCard nav={nav} privacy={privacy} />
        </div>
      </PageBody>

      <DiaryEditor />
    </PageShell>
  );
}
