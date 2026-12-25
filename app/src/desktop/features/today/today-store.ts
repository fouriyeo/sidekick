import { create } from "zustand";
import type { DiaryDay, DiaryEntry, TodoItem } from "@/protocol/today";
import {
  normalizeError,
  todayDiaryGet,
  todayDiarySave,
  todayDiaryWeek,
  todayTodoAdd,
  todayTodoList,
  todayTodoRemove,
  todayTodoToggle,
} from "@/shared/lib/tauri";
import { currentWeek, todayKey } from "./day";

type TodayState = {
  day: string;
  diary: DiaryEntry | null;
  week: DiaryDay[];
  todos: TodoItem[];
  loading: boolean;
  error: string | null;
  /** 搜索/日记卡打开的编辑器；null 表示关闭。 */
  editorDay: string | null;
  load: (day?: string, carry?: boolean) => Promise<void>;
  saveDiary: (day: string, text: string) => Promise<boolean>;
  addTodo: (text: string) => Promise<boolean>;
  toggleTodo: (id: string, done: boolean) => Promise<boolean>;
  removeTodo: (id: string) => Promise<void>;
  openEditor: (day: string) => void;
  closeEditor: () => void;
};

function buildWeek(entries: DiaryDay[], cells: { key: string }[]): DiaryDay[] {
  const byDay = new Map(entries.map((entry) => [entry.day, entry]));
  return cells.map(({ key }) => {
    const entry = byDay.get(key);
    return { day: key, hasEntry: Boolean(entry?.hasEntry), updatedAt: entry?.updatedAt ?? null };
  });
}

export const useTodayStore = create<TodayState>((set, get) => ({
  day: todayKey(),
  diary: null,
  week: [],
  todos: [],
  loading: false,
  error: null,
  editorDay: null,

  load: async (requestedDay, carry) => {
    const day = requestedDay ?? get().day ?? todayKey();
    const { start, end, cells } = currentWeek();
    // 只有查看「今天」才把更早的未完成待办迁过来；日记页看历史日绝不能改写待办。
    const shouldCarry = carry ?? day === todayKey();
    const switching = get().day !== day;
    set({
      day,
      loading: true,
      error: null,
      // 换一天时先清掉旧日的正文/待办，避免加载中把昨天的内容画到今天标题下。
      ...(switching ? { diary: null, todos: [], week: [] } : {}),
    });
    try {
      const [diary, weekEntries, todos] = await Promise.all([
        todayDiaryGet(day),
        todayDiaryWeek(start, end),
        todayTodoList(day, shouldCarry),
      ]);
      set({ diary, week: buildWeek(weekEntries, cells), todos, loading: false });
    } catch (cause) {
      set({ loading: false, error: normalizeError(cause) });
    }
  },

  saveDiary: async (day, text) => {
    try {
      const saved = await todayDiarySave(day, text);
      const state = get();
      set({
        diary: day === state.day ? saved : state.diary,
        week: state.week.map((cell) =>
          cell.day === day
            ? { day, hasEntry: saved !== null, updatedAt: saved?.updatedAt ?? null }
            : cell,
        ),
      });
      return true;
    } catch (cause) {
      set({ error: normalizeError(cause) });
      return false;
    }
  },

  addTodo: async (text) => {
    try {
      const item = await todayTodoAdd(get().day, text);
      const todos = [...get().todos, item].sort((left, right) =>
        left.done === right.done ? left.createdAt - right.createdAt : left.done ? 1 : -1,
      );
      set({ todos });
      return true;
    } catch (cause) {
      set({ error: normalizeError(cause) });
      return false;
    }
  },

  toggleTodo: async (id, done) => {
    try {
      const item = await todayTodoToggle(id, done);
      const todos = get()
        .todos.map((todo) => (todo.id === id ? item : todo))
        .sort((left, right) =>
          left.done === right.done ? left.createdAt - right.createdAt : left.done ? 1 : -1,
        );
      set({ todos });
      return true;
    } catch (cause) {
      set({ error: normalizeError(cause) });
      return false;
    }
  },

  removeTodo: async (id) => {
    try {
      await todayTodoRemove(id);
      set({ todos: get().todos.filter((todo) => todo.id !== id) });
    } catch (cause) {
      set({ error: normalizeError(cause) });
    }
  },

  openEditor: (day) => set({ editorDay: day }),
  closeEditor: () => set({ editorDay: null }),
}));
