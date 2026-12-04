import { cn } from "cn";
import { AlignLeft, ChevronDown, Loader2, Plus, Sparkles, Tags, X } from "lucide-react";
import { useEffect, useState } from "react";
import { useCloudAsrStore } from "@/desktop/features/models/cloud-asr-store";
import {
  contextError,
  MAX_CONTEXT_CHARS,
  MAX_KEYWORDS,
  validateKeywords,
} from "@/desktop/features/models/keywords";
import { ListEmpty, ListGroup } from "@/desktop/shell/list";
import { normalizeError } from "@/shared/lib/tauri";
import { Button } from "@/shared/ui/button";
import { Input } from "@/shared/ui/input";
import { Textarea } from "@/shared/ui/textarea";

/**
 * 空态可一键填入的场景模板（D156）。刻意不预填：input.context 是识别偏置通道，
 * 不是指令通道；预填会让「可选」失真，也会在用户不知情时每次都发出去。
 */
export const CONTEXT_TEMPLATE =
  "我在做中文语音输入，会夹少量英文词汇，主要用来给 AI 编程助手写 prompt、写文档和代码注释。转写结果请保持简洁的书面表达，去掉「嗯、那个、就是说」这类无意义的停顿和口头禅。";

/**
 * 语音 › 专有名词（设计稿 D153）：热词 chips 直接增删 + 「补充说明·可选」折叠块。
 * 热词 = run-task parameters.vocabulary；补充说明 = input.context（空不传）。
 * 一个「保存」同时提交两者；配置读取由所在页面负责。
 */
export function KeywordsPanel() {
  const status = useCloudAsrStore((state) => state.status);
  const loadError = useCloudAsrStore((state) => state.error);
  const saveKeywords = useCloudAsrStore((state) => state.saveKeywords);
  const saveContext = useCloudAsrStore((state) => state.saveContext);

  const [words, setWords] = useState<string[]>([]);
  const [initialized, setInitialized] = useState(false);
  const [newWord, setNewWord] = useState("");
  const [context, setContext] = useState("");
  const [ctxOpen, setCtxOpen] = useState(false);
  const [errors, setErrors] = useState<string[]>([]);
  const [saving, setSaving] = useState(false);
  const [saved, setSaved] = useState<string | null>(null);

  useEffect(() => {
    if (initialized) return;
    // 等配置读完（或读取失败）再初始化，避免把已有词/补充说明覆盖成空。
    if (!status && !loadError) return;
    setWords(status?.config.vocabulary ?? []);
    setContext(status?.config.context ?? "");
    setInitialized(true);
  }, [status, loadError, initialized]);

  const ctxChars = Array.from(context.trim()).length;

  function touch() {
    setErrors([]);
    setSaved(null);
  }

  function addWord() {
    const word = newWord.trim();
    setNewWord("");
    if (!word || words.includes(word) || words.length >= MAX_KEYWORDS) return;
    setWords((current) => [...current, word]);
    touch();
  }

  function removeWord(word: string) {
    setWords((current) => current.filter((item) => item !== word));
    touch();
  }

  async function save() {
    const problems = validateKeywords(words);
    const ctxProblem = contextError(context);
    if (!problems.ok || ctxProblem) {
      setErrors([...problems.errors, ...(ctxProblem ? [ctxProblem] : [])]);
      setSaved(null);
      return;
    }
    setSaving(true);
    setErrors([]);
    setSaved(null);
    try {
      await saveKeywords(words);
      await saveContext(context.trim());
      setSaved("已保存");
    } catch (cause) {
      setErrors([`保存失败：${normalizeError(cause)}`]);
    } finally {
      setSaving(false);
    }
  }

  return (
    <div className="flex flex-col gap-2">
      <ListGroup
        title="专有名词"
        action={
          <div className="flex items-center gap-2">
            <span className="text-[13px] text-muted-foreground tabular-nums">
              {words.length} / {MAX_KEYWORDS}
            </span>
            <Button
              type="button"
              size="sm"
              disabled={saving || !initialized}
              onClick={() => void save()}
            >
              {saving && <Loader2 aria-hidden="true" className="size-3.5 animate-spin" />}
              保存
            </Button>
          </div>
        }
      >
        {!initialized ? (
          <ListEmpty>正在读取专有名词…</ListEmpty>
        ) : (
          <>
            <div className="flex flex-col gap-2.5 px-4 py-3">
              <div className="flex items-center gap-2">
                <span aria-hidden="true" className="dsl-tile bg-[var(--ios-orange)]">
                  <Tags aria-hidden="true" className="size-[14px]" />
                </span>
                <span className="text-[15px] font-medium">热词</span>
              </div>
              <div className="flex flex-wrap gap-1.5">
                {words.map((word) => (
                  <span
                    key={word}
                    className="inline-flex items-center gap-1.5 rounded-full bg-orange-500/10 px-3 py-1 text-[13px] text-amber-700 dark:text-amber-300"
                  >
                    {word}
                    <button
                      type="button"
                      aria-label={`删除 ${word}`}
                      className="opacity-50 transition-opacity hover:opacity-100"
                      onClick={() => removeWord(word)}
                    >
                      <X aria-hidden="true" className="size-3" />
                    </button>
                  </span>
                ))}
              </div>
              <div className="flex gap-2">
                <Input
                  value={newWord}
                  placeholder="加一个词，回车"
                  aria-label="添加专有名词"
                  className="min-w-0 flex-1"
                  onChange={(event) => setNewWord(event.target.value)}
                  onKeyDown={(event) => {
                    if (event.key === "Enter") {
                      event.preventDefault();
                      addWord();
                    }
                  }}
                />
                <Button type="button" variant="ghost" size="sm" onClick={addWord}>
                  <Plus aria-hidden="true" className="size-3.5" />
                  添加
                </Button>
              </div>
            </div>

            <div className="border-t border-[rgba(0,0,0,0.08)]">
              <button
                type="button"
                className="dsl-row w-full"
                onClick={() => setCtxOpen((open) => !open)}
                aria-expanded={ctxOpen}
              >
                <span aria-hidden="true" className="dsl-tile bg-[var(--ios-teal)]">
                  <AlignLeft aria-hidden="true" className="size-[14px]" />
                </span>
                <span className="min-w-0 flex-1 text-left text-[15px]">
                  补充说明
                  <span className="ml-1.5 text-[13px] text-muted-foreground">可选</span>
                </span>
                <ChevronDown
                  aria-hidden="true"
                  className={cn(
                    "size-[17px] shrink-0 text-tertiary transition-transform",
                    ctxOpen && "rotate-180",
                  )}
                  strokeWidth={2.5}
                />
              </button>
              {ctxOpen && (
                <div className="flex flex-col gap-1 border-t border-[rgba(0,0,0,0.08)] px-4 py-3">
                  <Textarea
                    value={context}
                    rows={3}
                    placeholder="不填也可以。填一段话帮助识别专有词，例如：我在祺元项目工作，同事叫洛柯。"
                    aria-label="补充说明"
                    onChange={(event) => {
                      setContext(event.target.value);
                      touch();
                    }}
                  />
                  <div className="flex items-center gap-2">
                    {!context.trim() && (
                      <Button
                        type="button"
                        variant="ghost"
                        size="sm"
                        onClick={() => {
                          setContext(CONTEXT_TEMPLATE);
                          touch();
                        }}
                      >
                        <Sparkles aria-hidden="true" className="size-3.5" />
                        填入常用模板
                      </Button>
                    )}
                    <div className="ml-auto text-[12px] text-muted-foreground tabular-nums">
                      {ctxChars} / {MAX_CONTEXT_CHARS}
                    </div>
                  </div>
                </div>
              )}
            </div>
          </>
        )}
      </ListGroup>

      <div className="flex flex-col gap-1 px-1.5">
        <p className="text-[13px] leading-[1.45] text-muted-foreground">
          专有名词与补充说明只在本机 asr.json 与百炼识别请求中使用，不写日志、不上传其他位置。
        </p>
        {errors.slice(0, 4).map((message) => (
          <p key={message} role="alert" className="text-[13px] leading-[1.45] text-destructive">
            {message}
          </p>
        ))}
        {errors.length > 4 && (
          <p className="text-[13px] leading-[1.45] text-destructive">
            还有 {errors.length - 4} 条问题
          </p>
        )}
        {saved && (
          <p role="status" className="text-[13px] leading-[1.45] text-signal">
            {saved}
          </p>
        )}
      </div>
    </div>
  );
}
