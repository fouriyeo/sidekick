import { Check, Plus } from "lucide-react";
import { useRef, useState } from "react";
import { toast } from "sonner";
import { Button } from "@/shared/ui/button";
import { useTodayStore } from "../today-store";
import { TodayCard, TodayCardHead } from "./today-card";
import { Redacted, TodayTile } from "./today-tile";

export function TodoCard({ privacy }: { privacy: boolean }) {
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
    if (!ok) {
      toast.error(useTodayStore.getState().error ?? "更新待办失败");
      return;
    }
    if (next) {
      toast("已完成", {
        action: {
          label: "撤销",
          onClick: () => void toggleTodo(id, false),
        },
      });
    }
  };

  return (
    <TodayCard className="today-card-todo">
      <TodayCardHead
        icon={
          <TodayTile tone="todo">
            <Check aria-hidden="true" />
          </TodayTile>
        }
        title="待办"
        action={
          <div className="today-todo-head-actions">
            {todos.length > 0 && (
              <span className="today-count">
                完成 {done} / {todos.length}
              </span>
            )}
            <Button
              variant="ghost"
              size="icon-xs"
              aria-label="添加待办"
              onClick={() => inputRef.current?.focus()}
            >
              <Plus aria-hidden="true" />
            </Button>
          </div>
        }
      />

      {error && todos.length === 0 && (
        <p className="today-error" role="alert">
          {error}
        </p>
      )}

      {todos.length > 0 ? (
        <div className="today-todo-list">
          {todos.map((todo) => (
            <label
              key={todo.id}
              className={todo.done ? "today-todo-item is-done" : "today-todo-item"}
            >
              <input
                type="checkbox"
                checked={todo.done}
                onChange={(event) => void toggle(todo.id, event.target.checked)}
              />
              <span className="today-todo-box" aria-hidden="true">
                <Check />
              </span>
              <span className="today-todo-text">
                {privacy ? <Redacted width={todo.text.length > 12 ? "78%" : "52%"} /> : todo.text}
              </span>
            </label>
          ))}
        </div>
      ) : (
        <div className="today-todo-empty">
          <b>今天想做什么？</b>
          <span>加一件想做的事，不用多。</span>
        </div>
      )}

      <div className="today-todo-add">
        <Plus aria-hidden="true" />
        <input
          ref={inputRef}
          value={text}
          maxLength={200}
          placeholder="添加一件事"
          aria-label="添加待办"
          onChange={(event) => setText(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === "Enter") {
              event.preventDefault();
              void add();
            }
          }}
        />
      </div>
    </TodayCard>
  );
}
