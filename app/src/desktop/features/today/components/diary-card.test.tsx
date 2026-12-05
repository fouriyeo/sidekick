import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@/shared/lib/tauri", () => ({
  normalizeError: (error: unknown) => String(error),
  todayDiaryGet: vi.fn(),
  todayDiarySave: vi.fn(),
  todayDiaryWeek: vi.fn(),
  todayTodoAdd: vi.fn(),
  todayTodoList: vi.fn(),
  todayTodoRemove: vi.fn(),
  todayTodoToggle: vi.fn(),
}));

import { useTodayStore } from "../today-store";
import { DiaryCard } from "./diary-card";

describe("日记卡隐私", () => {
  beforeEach(() => {
    useTodayStore.setState({
      day: "2026-12-05",
      diary: { day: "2026-12-05", text: "下午去看了海，风很大", updatedAt: 1 },
      week: [{ day: "2026-12-05", hasEntry: true, updatedAt: 1 }],
      todos: [],
      loading: false,
      error: null,
      editorDay: null,
    });
  });
  afterEach(cleanup);

  it("隐私态只渲染占位，DOM 不含正文", () => {
    render(<DiaryCard privacy />);
    expect(screen.queryByText("下午去看了海，风很大")).toBeNull();
    expect(screen.getByText("补一句")).toBeInTheDocument();
  });

  it("非隐私态渲染正文", () => {
    render(<DiaryCard privacy={false} />);
    expect(screen.getByText("下午去看了海，风很大")).toBeInTheDocument();
  });
});
