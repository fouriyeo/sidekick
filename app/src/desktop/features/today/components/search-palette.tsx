import { ChevronRight, Search } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useDesktopMemoStore } from "@/desktop/features/memo/memo-store";
import { useWordsStore } from "@/desktop/features/words/words-store";
import type { DesktopNav } from "@/desktop/lib/desktop-nav";
import type { SearchHit, SearchKind } from "@/protocol/today";
import { todaySearch } from "@/shared/lib/tauri";
import { useTodayPrivacyStore } from "../privacy-store";
import { useSearchStore } from "../search-store";
import { useTodayStore } from "../today-store";

const KIND_LABEL: Record<SearchKind, string> = {
  diary: "日记",
  memo: "备忘",
  word: "生词",
  todo: "待办",
};

const KIND_CLASS: Record<SearchKind, string> = {
  diary: "is-diary",
  memo: "is-memo",
  word: "is-word",
  todo: "is-todo",
};

export function SearchPalette({ nav }: { nav: DesktopNav }) {
  const open = useSearchStore((state) => state.open);
  const closeSearch = useSearchStore((state) => state.closeSearch);
  const privacy = useTodayPrivacyStore((state) => state.on);
  const [query, setQuery] = useState("");
  const [hits, setHits] = useState<SearchHit[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [active, setActive] = useState(-1);
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (!open) return;
    setQuery("");
    setHits([]);
    setActive(-1);
    setError(null);
    const timer = window.setTimeout(() => inputRef.current?.focus(), 30);
    return () => window.clearTimeout(timer);
  }, [open]);

  useEffect(() => {
    if (!open) return;
    if (privacy) {
      setHits([]);
      setLoading(false);
      return;
    }
    const value = query.trim();
    if (!value) {
      setHits([]);
      setLoading(false);
      return;
    }
    let cancelled = false;
    setLoading(true);
    setError(null);
    const timer = window.setTimeout(() => {
      todaySearch(value)
        .then((next) => {
          if (!cancelled) {
            setHits(next);
            setActive(-1);
          }
        })
        .catch((cause) => {
          if (!cancelled) setError(cause instanceof Error ? cause.message : "搜索暂时不可用");
        })
        .finally(() => {
          if (!cancelled) setLoading(false);
        });
    }, 150);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [open, privacy, query]);

  useEffect(() => {
    if (!open) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        closeSearch();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [open, closeSearch]);

  if (!open) return null;

  const choose = (hit: SearchHit) => {
    if (hit.kind === "diary") {
      useTodayStore.getState().openEditor(hit.id);
      nav.go("today");
    } else if (hit.kind === "memo") {
      void useDesktopMemoStore.getState().open(hit.id);
      nav.go("memo");
    } else if (hit.kind === "word") {
      void useWordsStore.getState().open(hit.id);
      nav.go("words");
    } else {
      nav.go("today");
    }
    closeSearch();
  };

  const onInputKeyDown = (event: React.KeyboardEvent<HTMLInputElement>) => {
    if (event.key === "ArrowDown") {
      event.preventDefault();
      setActive((index) => (hits.length ? (index + 1) % hits.length : -1));
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      setActive((index) => (hits.length ? (index - 1 + hits.length) % hits.length : -1));
    } else if (event.key === "Enter" && active >= 0) {
      event.preventDefault();
      const hit = hits[active];
      if (hit) choose(hit);
    }
  };

  return (
    <>
      <button
        type="button"
        aria-label="关闭搜索"
        className="today-search-scrim"
        onClick={closeSearch}
      />
      <div role="dialog" aria-modal="true" aria-label="搜索" className="today-search-panel">
        <div className="today-search-field">
          <Search aria-hidden="true" />
          <input
            ref={inputRef}
            type="search"
            value={query}
            disabled={privacy}
            placeholder={privacy ? "隐私模式开启，先关闭再搜" : "搜日记、备忘、生词、待办…"}
            aria-label="搜索"
            autoComplete="off"
            spellCheck={false}
            onChange={(event) => setQuery(event.target.value)}
            onKeyDown={onInputKeyDown}
          />
          <kbd>esc</kbd>
        </div>

        {privacy ? (
          <p className="today-search-note">隐私模式开启，搜索结果不会显示。</p>
        ) : (
          <div className="today-search-list">
            {loading && <p className="today-search-note">搜索中…</p>}
            {!loading && error && (
              <p className="today-search-note is-error" role="alert">
                {error}
              </p>
            )}
            {!loading && !error && query.trim() && hits.length === 0 && (
              <p className="today-search-note">没有找到「{query.trim()}」。</p>
            )}
            {!query.trim() && (
              <p className="today-search-note">输入关键词，搜本机的日记、备忘转写、生词和待办。</p>
            )}
            {hits.map((hit, index) => (
              <button
                key={`${hit.kind}-${hit.id}`}
                type="button"
                className={`today-search-result${index === active ? " is-active" : ""}`}
                onClick={() => choose(hit)}
                onMouseEnter={() => setActive(index)}
              >
                <span className={`today-search-kind ${KIND_CLASS[hit.kind]}`}>
                  {KIND_LABEL[hit.kind]}
                </span>
                <span className="today-search-copy">
                  <b>{hit.title}</b>
                  <span>{hit.subtitle}</span>
                </span>
                <ChevronRight aria-hidden="true" className="today-search-chevron" />
              </button>
            ))}
          </div>
        )}

        <div className="today-search-foot">
          <span>
            <kbd>↑↓</kbd> 选择
          </span>
          <span>
            <kbd>↵</kbd> 打开
          </span>
          <span>
            <kbd>esc</kbd> 关闭
          </span>
        </div>
      </div>
    </>
  );
}
