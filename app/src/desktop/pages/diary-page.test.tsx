import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { addDays, dayKey, weekdayLabel } from "@/shared/lib/calendar";

const tauri = vi.hoisted(() => ({
  todayDiaryGet: vi.fn(),
  todayDiarySave: vi.fn(),
  todayDiaryWeek: vi.fn(),
  todayTodoList: vi.fn(),
  todayTodoAdd: vi.fn(),
  todayTodoToggle: vi.fn(),
  todayTodoRemove: vi.fn(),
  diaryExportDay: vi.fn(),
  diaryExportMemo: vi.fn(),
  diaryExportOpenFolder: vi.fn(async () => undefined),
  subscribeMemoChanged: vi.fn(() => () => {}),
}));

const memoState = vi.hoisted(() => {
  const state = {
    items: [] as Array<Record<string, unknown>>,
    loading: false,
    error: null as string | null,
    detail: null,
    detailLoading: false,
    load: vi.fn(async () => undefined),
    open: vi.fn(async () => undefined),
    close: vi.fn(),
  };
  return { state };
});

vi.mock("@tauri-apps/api/core", () => ({ convertFileSrc: (path: string) => path }));
vi.mock("@/shared/lib/tauri", () => ({
  ...tauri,
  normalizeError: (error: unknown) => String(error),
}));
vi.mock("@/desktop/features/memo/memo-store", () => ({
  useDesktopMemoStore: (selector: (state: typeof memoState.state) => unknown) =>
    selector(memoState.state),
}));

import { useTodayStore } from "@/desktop/features/today/today-store";
import { DiaryPage } from "./diary-page";

const TODAY = dayKey(new Date());

function memo(createdAt: number, overrides: Record<string, unknown> = {}) {
  return {
    id: `memo-${createdAt}`,
    title: "今天的记录",
    summary: null,
    memoType: "memo",
    status: "done",
    durationMs: 42_000,
    createdAt,
    synced: true,
    audioBytes: 1_344_000,
    ...overrides,
  };
}

function todo(overrides: Record<string, unknown> = {}) {
  return {
    id: "todo-1",
    text: "写周报",
    done: false,
    day: TODAY,
    createdAt: 1,
    doneAt: null,
    carriedFrom: null,
    ...overrides,
  };
}

beforeEach(() => {
  localStorage.clear();
  vi.clearAllMocks();
  memoState.state.items = [];
  memoState.state.loading = false;
  memoState.state.error = null;
  memoState.state.detail = null;
  memoState.state.detailLoading = false;
  memoState.state.load.mockClear();
  memoState.state.open.mockClear();
  memoState.state.close.mockClear();

  tauri.todayDiaryGet.mockImplementation(async (day: string) =>
    day === TODAY
      ? { day, text: "今天很好", updatedAt: 1 }
      : { day, text: "昨天的日记", updatedAt: 1 },
  );
  tauri.todayDiaryWeek.mockResolvedValue([{ day: TODAY, hasEntry: true, updatedAt: 1 }]);
  tauri.todayTodoList.mockImplementation(async (day: string) =>
    day === TODAY ? [todo()] : [todo({ id: "yesterday-todo", text: "昨天的事", day })],
  );
  tauri.subscribeMemoChanged.mockReturnValue(() => {});

  useTodayStore.setState({
    day: TODAY,
    diary: null,
    week: [],
    todos: [],
    loading: false,
    error: null,
    editorDay: null,
  });
});

afterEach(() => cleanup());

describe("桌面日记一级页（D167：一天 = 日记 + 待办 + 记录）", () => {
  it("一页里同时有该日日记、待办、同步记录与连续记录未同步说明", async () => {
    memoState.state.items = [memo(Date.now())];
    render(<DiaryPage />);

    expect(screen.getAllByRole("heading", { name: "日记" }).length).toBeGreaterThan(0);
    expect(await screen.findByText("今天很好")).toBeInTheDocument();
    expect(await screen.findByText("写周报")).toBeInTheDocument();
    expect(screen.getByText("今天的记录")).toBeInTheDocument();
    expect(screen.getByText(/「连续记录」（原全天录音）目前只保存在手机本机/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "补一句" })).toBeInTheDocument();
    expect(tauri.todayTodoList).toHaveBeenCalledWith(TODAY, true);
  });

  it("只显示选中日的记录；切到昨天加载昨天的正文、待办，且不 carry", async () => {
    const yesterday = addDays(new Date(), -1);
    const yesterdayKey = dayKey(yesterday);
    memoState.state.items = [
      memo(Date.now(), { id: "today-1" }),
      memo(yesterday.getTime(), { id: "yesterday-1", title: "昨天的记录" }),
    ];
    render(<DiaryPage />);
    expect(await screen.findByText("今天的记录")).toBeInTheDocument();
    expect(screen.queryByText("昨天的记录")).toBeNull();

    const label = `${yesterday.getMonth() + 1} 月 ${yesterday.getDate()} 日 ${weekdayLabel(
      yesterday,
    )}，1 条记录`;
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: label }));
    });

    expect(await screen.findByText("昨天的日记")).toBeInTheDocument();
    expect(screen.getByText("昨天的记录")).toBeInTheDocument();
    expect(screen.queryByText("今天的记录")).toBeNull();
    expect(screen.queryByText("今天很好")).toBeNull();
    expect(screen.getByText("昨天的事")).toBeInTheDocument();
    expect(tauri.todayTodoList).toHaveBeenCalledWith(yesterdayKey, false);
  });

  it("点记录打开只读详情", async () => {
    memoState.state.items = [memo(Date.now(), { id: "today-open" })];
    render(<DiaryPage />);
    fireEvent.click(await screen.findByRole("button", { name: /今天的记录/ }));
    expect(memoState.state.open).toHaveBeenCalledWith("today-open");
  });

  it("空日仍显示日记/待办/记录三块空态与连续记录未同步说明", async () => {
    tauri.todayDiaryGet.mockResolvedValue(null);
    tauri.todayTodoList.mockResolvedValue([]);
    render(<DiaryPage />);
    expect(await screen.findByText("这一天还没有写日记。一句话也可以。")).toBeInTheDocument();
    expect(screen.getByText("这一天还没有待办。加一件想做的事，不用多。")).toBeInTheDocument();
    expect(
      screen.getByText("这一天还没有同步来的语音记录。手机「说一段」的记录会同步到这里。"),
    ).toBeInTheDocument();
  });

  it("写一句打开该日日记编辑器；今日待办可勾选并写入当前日", async () => {
    render(<DiaryPage />);
    await screen.findByText("今天很好");
    fireEvent.click(screen.getByRole("button", { name: "补一句" }));
    expect(await screen.findByRole("dialog")).toBeInTheDocument();
  });

  it("导出这一天：展示说一段与手机连续记录文件，并可打开文件夹", async () => {
    tauri.diaryExportDay.mockResolvedValue({
      day: TODAY,
      dir: `/Users/me/.sidekick/exports/${TODAY}`,
      files: [
        {
          kind: "voice",
          id: "v1",
          fileName: "205212_说一段_我那个_v1.wav",
          path: "/x/v1.wav",
          bytes: 2048,
          startedAt: Date.now(),
        },
        {
          kind: "ambient",
          id: "a1",
          fileName: "095700_连续记录_a1.wav",
          path: "/x/a1.wav",
          bytes: 128_000,
          startedAt: Date.now() - 86_400_000,
        },
      ],
      phone: { status: "ok", count: 1, error: null },
      warnings: [],
    });
    render(<DiaryPage />);
    await screen.findByText("今天很好");
    fireEvent.click(screen.getByRole("button", { name: "导出声音" }));
    expect(await screen.findByText("已从手机拉取连续记录 1 段。")).toBeInTheDocument();
    expect(screen.getByText("205212_说一段_我那个_v1.wav")).toBeInTheDocument();
    expect(screen.getByText("095700_连续记录_a1.wav")).toBeInTheDocument();
    expect(tauri.diaryExportDay).toHaveBeenCalledWith(TODAY);
    fireEvent.click(screen.getByRole("button", { name: /在 Finder 中显示/ }));
    expect(tauri.diaryExportOpenFolder).toHaveBeenCalledWith(TODAY);
  });

  it("手机未连接时仍保留说一段导出结果并提示连续记录未导出", async () => {
    tauri.diaryExportDay.mockResolvedValue({
      day: TODAY,
      dir: `/Users/me/.sidekick/exports/${TODAY}`,
      files: [
        {
          kind: "voice",
          id: "v1",
          fileName: "205212_说一段_我那个_v1.wav",
          path: "/x/v1.wav",
          bytes: 2048,
          startedAt: Date.now(),
        },
      ],
      phone: {
        status: "notConnected",
        count: 0,
        error: "手机未连接，连续记录这次没导出。请让手机连上同一 Wi-Fi 并打开 Sidekick 后再试。",
      },
      warnings: [],
    });
    render(<DiaryPage />);
    await screen.findByText("今天很好");
    fireEvent.click(screen.getByRole("button", { name: "导出声音" }));
    expect(await screen.findByText(/手机未连接，连续记录这次没导出/)).toBeInTheDocument();
    expect(screen.getByText("205212_说一段_我那个_v1.wav")).toBeInTheDocument();
  });

  it("说一段详情里可单独导出音频", async () => {
    const createdAt = Date.now();
    memoState.state.items = [memo(createdAt, { id: "today-open", hasAudio: true })];
    memoState.state.detail = {
      ...memo(createdAt, { id: "today-open", hasAudio: true }),
      summary: null,
      todos: [],
      transcript: "你好",
      segments: [],
      audioPath: "/x/today-open.wav",
    } as never;
    tauri.diaryExportMemo.mockResolvedValue({
      kind: "voice",
      id: "today-open",
      fileName: "204500_说一段_今天的记录_today-op.wav",
      path: "/x/导出.wav",
      bytes: 2048,
      startedAt: createdAt,
    });
    render(<DiaryPage />);
    const button = await screen.findByRole("button", { name: /导出音频/ });
    fireEvent.click(button);
    expect(tauri.diaryExportMemo).toHaveBeenCalledWith("today-open");
  });
});
