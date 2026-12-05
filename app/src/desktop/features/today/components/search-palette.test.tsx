import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  todaySearch: vi.fn(),
  go: vi.fn(),
  openMemo: vi.fn(),
  openWord: vi.fn(),
  openEditor: vi.fn(),
}));

vi.mock("@/shared/lib/tauri", () => ({ todaySearch: mocks.todaySearch }));
vi.mock("@/desktop/features/memo/memo-store", () => ({
  useDesktopMemoStore: { getState: () => ({ open: mocks.openMemo }) },
}));
vi.mock("@/desktop/features/words/words-store", () => ({
  useWordsStore: { getState: () => ({ open: mocks.openWord }) },
}));
vi.mock("../today-store", () => ({
  useTodayStore: { getState: () => ({ openEditor: mocks.openEditor }) },
}));

import { useTodayPrivacyStore } from "../privacy-store";
import { useSearchStore } from "../search-store";
import { SearchPalette } from "./search-palette";

const nav = { go: mocks.go, goSettings: vi.fn() };

describe("⌘K 搜索面板", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    useSearchStore.setState({ open: true });
    useTodayPrivacyStore.setState({ on: false });
    mocks.todaySearch.mockResolvedValue([
      {
        kind: "todo",
        id: "todo-1",
        title: "预约牙医",
        subtitle: "待办 · 未完成",
        at: Date.now(),
      },
    ]);
  });
  afterEach(cleanup);

  it("输入后防抖调用 todaySearch，点结果跳到今天并关闭", async () => {
    render(<SearchPalette nav={nav} />);
    const input = screen.getByRole("searchbox", { name: "搜索" });
    fireEvent.change(input, { target: { value: "牙医" } });

    await waitFor(() => expect(mocks.todaySearch).toHaveBeenCalledWith("牙医"));
    const result = await screen.findByText("预约牙医");
    fireEvent.click(result);

    expect(mocks.go).toHaveBeenCalledWith("today");
    expect(useSearchStore.getState().open).toBe(false);
  });

  it("隐私模式不请求搜索，显示提示", () => {
    useTodayPrivacyStore.setState({ on: true });
    render(<SearchPalette nav={nav} />);
    expect(screen.getByPlaceholderText("隐私模式开启，先关闭再搜")).toBeInTheDocument();
    expect(mocks.todaySearch).not.toHaveBeenCalled();
  });
});
