import { beforeEach, describe, expect, it, vi } from "vitest";

const tauri = vi.hoisted(() => ({
  todayDiaryGet: vi.fn(),
  todayDiarySave: vi.fn(),
  todayDiaryWeek: vi.fn(),
  todayTodoAdd: vi.fn(),
  todayTodoList: vi.fn(),
  todayTodoRemove: vi.fn(),
  todayTodoToggle: vi.fn(),
}));

vi.mock("@/shared/lib/tauri", () => ({
  ...tauri,
  normalizeError: (error: unknown) => String(error),
}));

import { todayKey } from "./day";
import { useTodayStore } from "./today-store";

// 用真实今天：周点阵按 Date.now() 所在周构建，写死日期跨周就挂（2026-12-07 踩过）。
const DAY = todayKey();

describe("今天 store", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    tauri.todayDiaryGet.mockResolvedValue({ day: DAY, text: "今天很好", updatedAt: 1 });
    tauri.todayDiaryWeek.mockResolvedValue([{ day: DAY, hasEntry: true, updatedAt: 1 }]);
    tauri.todayTodoList.mockResolvedValue([
      {
        id: "a",
        text: "写周报",
        done: false,
        day: DAY,
        createdAt: 1,
        doneAt: null,
        carriedFrom: null,
      },
    ]);
    useTodayStore.setState({
      day: DAY,
      diary: null,
      week: [],
      todos: [],
      loading: false,
      error: null,
      editorDay: null,
    });
  });

  it("load 同时取日记、周点阵和待办", async () => {
    await useTodayStore.getState().load(DAY);
    const state = useTodayStore.getState();
    expect(tauri.todayDiaryGet).toHaveBeenCalledWith(DAY);
    expect(tauri.todayTodoList).toHaveBeenCalledWith(DAY, true);
    expect(state.diary?.text).toBe("今天很好");
    expect(state.todos).toHaveLength(1);
    expect(state.week.filter((cell) => cell.hasEntry)).toHaveLength(1);
    expect(state.loading).toBe(false);
  });

  it("看历史日期只读待办，不触发 carry", async () => {
    await useTodayStore.getState().load("2020-01-01");
    expect(tauri.todayTodoList).toHaveBeenCalledWith("2020-01-01", false);
    expect(useTodayStore.getState().day).toBe("2020-01-01");
  });

  it("saveDiary 更新当天和周点阵；清空时熄灭", async () => {
    tauri.todayDiarySave.mockResolvedValueOnce({ day: DAY, text: "新的一句", updatedAt: 2 });
    await useTodayStore.getState().load(DAY);
    const ok = await useTodayStore.getState().saveDiary(DAY, "新的一句");
    expect(ok).toBe(true);
    expect(useTodayStore.getState().diary?.text).toBe("新的一句");
    expect(useTodayStore.getState().week.find((cell) => cell.day === DAY)?.hasEntry).toBe(true);

    tauri.todayDiarySave.mockResolvedValueOnce(null);
    await useTodayStore.getState().saveDiary(DAY, "");
    expect(useTodayStore.getState().diary).toBeNull();
    expect(useTodayStore.getState().week.find((cell) => cell.day === DAY)?.hasEntry).toBe(false);
  });

  it("addTodo / toggleTodo 把未完成排在前，失败时不写入", async () => {
    await useTodayStore.getState().load(DAY);
    tauri.todayTodoAdd.mockResolvedValueOnce({
      id: "b",
      text: "预约牙医",
      done: false,
      day: DAY,
      createdAt: 2,
      doneAt: null,
      carriedFrom: null,
    });
    await useTodayStore.getState().addTodo("预约牙医");
    expect(useTodayStore.getState().todos.map((todo) => todo.id)).toEqual(["a", "b"]);

    tauri.todayTodoToggle.mockResolvedValueOnce({
      id: "a",
      text: "写周报",
      done: true,
      day: DAY,
      createdAt: 1,
      doneAt: 3,
      carriedFrom: null,
    });
    await useTodayStore.getState().toggleTodo("a", true);
    expect(useTodayStore.getState().todos.map((todo) => todo.id)).toEqual(["b", "a"]);
    expect(useTodayStore.getState().todos[1]?.done).toBe(true);

    tauri.todayTodoAdd.mockRejectedValueOnce(new Error("写失败"));
    await useTodayStore.getState().addTodo("x");
    expect(useTodayStore.getState().todos).toHaveLength(2);
    expect(useTodayStore.getState().error).toContain("写失败");
  });
});
