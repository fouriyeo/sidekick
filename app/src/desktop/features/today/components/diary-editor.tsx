import { useEffect, useState } from "react";
import { toast } from "sonner";
import { todayDiaryGet } from "@/shared/lib/tauri";
import { Button } from "@/shared/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/shared/ui/dialog";
import { Textarea } from "@/shared/ui/textarea";
import { dateLabel } from "../day";
import { useTodayStore } from "../today-store";

/** 点开就是当天、光标就位；空文本保存 = 删除当天日记。 */
export function DiaryEditor() {
  const editorDay = useTodayStore((state) => state.editorDay);
  const closeEditor = useTodayStore((state) => state.closeEditor);
  const saveDiary = useTodayStore((state) => state.saveDiary);
  const [text, setText] = useState("");
  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const open = editorDay !== null;

  useEffect(() => {
    if (!editorDay) return;
    let cancelled = false;
    setLoading(true);
    setText("");
    todayDiaryGet(editorDay)
      .then((entry) => {
        if (!cancelled) setText(entry?.text ?? "");
      })
      .catch((cause) => {
        if (!cancelled) toast.error(cause instanceof Error ? cause.message : "读取日记失败");
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [editorDay]);

  const save = async () => {
    if (!editorDay) return;
    setSaving(true);
    const ok = await saveDiary(editorDay, text);
    setSaving(false);
    if (!ok) {
      toast.error(useTodayStore.getState().error ?? "保存日记失败");
      return;
    }
    toast(text.trim() ? "已记下今天" : "已清空这一天的日记");
    closeEditor();
  };

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!next) closeEditor();
      }}
    >
      <DialogContent className="sm:max-w-[520px]">
        <DialogHeader>
          <DialogTitle>{editorDay ? dateLabel(editorDay) : "日记"}</DialogTitle>
          <DialogDescription>一天一句就够，不用标题。</DialogDescription>
        </DialogHeader>
        <Textarea
          autoFocus
          rows={8}
          value={text}
          disabled={loading || saving}
          placeholder="今天发生了什么？"
          onChange={(event) => setText(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Enter" && (event.metaKey || event.ctrlKey)) {
              event.preventDefault();
              void save();
            }
          }}
          className="min-h-[180px] resize-none text-[14px] leading-[1.7]"
        />
        <DialogFooter>
          <Button variant="ghost" onClick={closeEditor} disabled={saving}>
            取消
          </Button>
          <Button onClick={() => void save()} disabled={loading || saving}>
            {saving ? "保存中…" : "保存"}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
