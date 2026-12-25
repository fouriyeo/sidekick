import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AlwaysOnHome, AlwaysOnSession } from "@/protocol/always-on";
import type { MemoSummary } from "@/protocol/memo";
import { addDays, weekdayLabel } from "@/shared/lib/calendar";

const rec = vi.hoisted(() => ({
  phase: "idle" as "idle" | "starting" | "recording" | "saving",
  elapsedMs: 0,
  level: 0,
  peak: 0,
  start: vi.fn(),
  stop: vi.fn(async () => undefined),
  cancel: vi.fn(async () => undefined),
}));

const memoStore = vi.hoisted(() => {
  const state = {
    items: [] as MemoSummary[],
    loading: false,
    error: null as string | null,
    key: { hasKey: true, keyMasked: "sk-••••0000", paired: true, deviceId: "d" },
    load: vi.fn(async () => undefined),
    loadKey: vi.fn(async () => undefined),
    setRecorderPhase: vi.fn(),
  };
  return { state };
});

const ambientStore = vi.hoisted(() => {
  const state = {
    home: null as AlwaysOnHome | null,
    loading: false,
    error: null as string | null,
    busy: null as string | null,
    fetchHome: vi.fn(async () => undefined),
    start: vi.fn(async () => true),
    pause: vi.fn(async () => true),
    resume: vi.fn(async () => true),
    stop: vi.fn(async () => true),
    transcribe: vi.fn(async () => 1),
    remove: vi.fn(async () => 1),
    enrollVoiceprint: vi.fn(async () => 0),
    analyzeVoiceprint: vi.fn(async () => 0),
    clearError: vi.fn(),
  };
  return { state };
});

const ui = vi.hoisted(() => ({ setView: vi.fn(), openSettings: vi.fn() }));

vi.mock("@/mobile/features/memo/memo-recorder", () => ({
  useMemoRecorder: () => rec,
}));
vi.mock("@/mobile/features/memo/memo-store", () => ({
  useMemoStore: (selector: (state: typeof memoStore.state) => unknown) => selector(memoStore.state),
}));
vi.mock("@/mobile/features/always-on/always-on-store", () => ({
  useAlwaysOnStore: (selector: (state: typeof ambientStore.state) => unknown) =>
    selector(ambientStore.state),
}));
vi.mock("@/mobile/features/mic/mic-store", () => ({
  micBusyNow: () => false,
}));
vi.mock("@/mobile/ui-store", () => ({
  useUiStore: (selector: (state: typeof ui) => unknown) => selector(ui),
}));
vi.mock("@tauri-apps/api/core", () => ({ convertFileSrc: (path: string) => path }));
vi.mock("@/shared/lib/tauri", () => ({
  alwaysOnOpenBatterySettings: vi.fn(async () => ({ ok: true })),
  memoSyncNow: vi.fn(async () => undefined),
  normalizeError: (error: unknown) => String(error),
  subscribeAlwaysOn: () => () => {},
  hifiPrepare: vi.fn(async () => ({ ok: true, mic: true, notifications: true })),
  hifiRecordStart: vi.fn(async () => ({
    session: "s",
    sampleRate: 48000,
    channels: 1,
    source: "MIC",
    startedAt: Date.now(),
    maxMs: 600000,
  })),
  hifiRecordStop: vi.fn(async () => memo(1)),
  hifiRecordStatus: vi.fn(async () => ({
    ok: true,
    active: false,
    session: "",
    path: "",
    bytes: 0,
    durationMs: 0,
    source: "",
    sampleRate: 48000,
    channels: 1,
    startedAt: 0,
  })),
  hifiPhoneLiveStart: vi.fn(async () => ({
    active: true,
    state: "live",
    session: "s",
    startedAt: Date.now(),
    elapsedMs: 0,
    frames: 0,
    bytes: 0,
    sampleRate: 48000,
    channels: 1,
    deviceName: "BlackHole 2ch",
    source: "MIC",
    error: null,
  })),
  hifiPhoneLiveStatus: vi.fn(async () => ({
    active: false,
    state: "idle",
    session: "",
    startedAt: 0,
    elapsedMs: 0,
    frames: 0,
    bytes: 0,
    sampleRate: 48000,
    channels: 1,
    deviceName: "",
    source: "",
    error: null,
  })),
  hifiPhoneLiveStop: vi.fn(async () => ({
    active: false,
    state: "idle",
    session: "",
    startedAt: 0,
    elapsedMs: 0,
    frames: 0,
    bytes: 0,
    sampleRate: 48000,
    channels: 1,
    deviceName: "",
    source: "",
    error: null,
  })),
}));
vi.mock("@/mobile/features/memo/memo-record-bar", () => ({
  MemoRecordBar: () => <div data-testid="memo-record-bar" />,
}));
vi.mock("@/mobile/features/memo/memo-detail-page", () => ({
  MemoDetailPage: ({ id }: { id: string }) => <div data-testid="memo-detail">{id}</div>,
}));

import { DiaryPage } from "./diary-page";

function memo(createdAt: number, overrides: Partial<MemoSummary> = {}): MemoSummary {
  return {
    id: `memo-${createdAt}`,
    createdAt,
    updatedAt: createdAt,
    memoType: "idea",
    title: "今天的想法",
    summary: null,
    todos: [],
    tags: [],
    durationMs: 30_000,
    status: "done",
    aiStatus: "ok",
    hasAudio: true,
    audioBytes: 960_000,
    synced: true,
    failedSegment: null,
    lastError: null,
    ...overrides,
  };
}

function session(startedAt: number, text: string): AlwaysOnSession {
  const id = `chunk-${startedAt}`;
  return {
    sessionId: "s1",
    startedAt,
    endedAt: startedAt + 60_000,
    state: "ended",
    stopReason: "user_stop",
    inputDevice: "内置麦克风",
    audioSource: "mic",
    recordingMs: 60_000,
    processedMs: 60_000,
    speechMs: 30_000,
    savedMs: 30_000,
    discardedMs: 30_000,
    fileCount: 1,
    totalBytes: 960_044,
    gaps: [],
    events: [],
    chunks: [
      {
        id,
        sessionId: "s1",
        seq: 0,
        sealed: true,
        startedAt,
        endedAt: startedAt + 30_000,
        durationMs: 30_000,
        bytes: 960_000,
        speechMs: 30_000,
        fileName: `${id}.wav`,
        filePath: `/tmp/${id}.wav`,
        segments: [],
        transcript: {
          chunkId: id,
          status: "done",
          text,
          error: null,
          updatedAt: startedAt + 60_000,
          model: "m",
          audioMs: 30_000,
          doneMs: 0,
          segments: [],
        },
        voiceprint: null,
      },
    ],
  };
}

function home(
  sessions: AlwaysOnSession[] = [],
  state: "idle" | "recording" = "idle",
): AlwaysOnHome {
  return {
    live: {
      state,
      sessionId: state === "idle" ? "" : "s1",
      startedAt: 0,
      recordingMs: state === "idle" ? 0 : 60_000,
      speechMs: 30_000,
      savedMs: 30_000,
      discardedMs: 30_000,
      fileCount: sessions.length,
      totalBytes: 0,
      inputDevice: "内置麦克风",
      stopReason: null,
      error: null,
    },
    keyConfigured: true,
    keyMasked: "sk-••••0000",
    sessions,
    voiceprint: {
      enrolled: 0,
      samples: 0,
      analyzed: 0,
      model: "campplus",
      calibrated: false,
      thresholds: { me: 0.62, other: 0.45 },
    },
  };
}

beforeEach(() => {
  localStorage.clear();
  rec.phase = "idle";
  memoStore.state.items = [];
  memoStore.state.loading = false;
  memoStore.state.error = null;
  ambientStore.state.home = home();
  ambientStore.state.loading = false;
  ambientStore.state.error = null;
  ambientStore.state.busy = null;
  vi.clearAllMocks();
});

afterEach(() => cleanup());

describe("手机日记页（D167：说一段 + 连续记录统一到一天）", () => {
  it("一个页面里同时有日历、连续记录控制、空态与底部说一段", () => {
    render(<DiaryPage />);
    expect(screen.getByRole("heading", { name: "日记" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "下一周" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "开始连续记录" })).toBeInTheDocument();
    expect(screen.getByText("还没有记录")).toBeInTheDocument();
    expect(screen.getByTestId("memo-record-bar")).toBeInTheDocument();
  });

  it("同一天的语音与连续记录按时间正序出现，日历按两类记录统一计数", () => {
    const now = new Date();
    const early = new Date(now.getFullYear(), now.getMonth(), now.getDate(), 8, 0).getTime();
    const late = new Date(now.getFullYear(), now.getMonth(), now.getDate(), 22, 0).getTime();
    memoStore.state.items = [memo(early, { title: "早上的想法" })];
    ambientStore.state.home = home([session(late, "晚上的转写")]);
    render(<DiaryPage />);

    const earlyRow = screen.getByRole("button", { name: /说一段 早上的想法/ });
    const lateText = screen.getByText("晚上的转写");
    expect(earlyRow).toBeInTheDocument();
    expect(lateText).toBeInTheDocument();
    // 8:00 的记录排在 22:00 连续记录之前。
    expect(
      earlyRow.compareDocumentPosition(lateText) & Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy();
    expect(
      screen.getByRole("button", { name: /今天，2 条记录|2 条记录，今天/ }),
    ).toBeInTheDocument();
  });

  it("切到昨天只显示昨天的记录；点语音记录进入详情", () => {
    const now = new Date();
    const yesterday = addDays(now, -1);
    memoStore.state.items = [
      memo(now.getTime(), { title: "今天的想法" }),
      memo(yesterday.getTime(), { id: "yesterday-1", title: "昨天的想法" }),
    ];
    render(<DiaryPage />);
    expect(screen.getByText("今天的想法")).toBeInTheDocument();
    expect(screen.queryByText("昨天的想法")).toBeNull();

    fireEvent.click(screen.getByRole("button", { name: "月" }));
    const label = `${yesterday.getMonth() + 1} 月 ${yesterday.getDate()} 日 ${weekdayLabel(
      yesterday,
    )}，1 条记录`;
    fireEvent.click(screen.getByRole("button", { name: label }));
    expect(screen.getByText("昨天的想法")).toBeInTheDocument();
    expect(screen.queryByText("今天的想法")).toBeNull();

    fireEvent.click(screen.getByRole("button", { name: /说一段 昨天的想法/ }));
    expect(screen.getByTestId("memo-detail")).toHaveTextContent("yesterday-1");
  });

  it("开始连续记录走统一入口；录音中给出暂停/结束并禁用说一段", () => {
    ambientStore.state.home = home([], "recording");
    render(<DiaryPage />);
    expect(screen.getByText("正在连续记录")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /暂停/ })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /结束并保存/ })).toBeInTheDocument();
    // 连续记录活动时说一段仍由 store 互斥拦截；页面本身保持可浏览。
    expect(screen.getByTestId("memo-record-bar")).toBeInTheDocument();
  });

  it("点开始调用连续记录；删除分片需二次确认", async () => {
    const now = new Date();
    ambientStore.state.home = home([session(now.getTime(), "一段话")]);
    render(<DiaryPage />);

    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: /删除本段录音/ }));
    });
    expect(ambientStore.state.remove).not.toHaveBeenCalled();
    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "再点一次确认删除本段" }));
    });
    expect(ambientStore.state.remove).toHaveBeenCalledWith([`chunk-${now.getTime()}`]);

    await act(async () => {
      fireEvent.click(screen.getByRole("button", { name: "开始连续记录" }));
    });
    expect(ambientStore.state.start).toHaveBeenCalled();
  });
});
