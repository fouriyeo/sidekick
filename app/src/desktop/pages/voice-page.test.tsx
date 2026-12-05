import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { CloudAsrStatus, UsageStats } from "@/shared/lib/tauri";

/**
 * 语音一级页（D104）：PageShell fade + 34/600 大标题「语音」 + 页内三段内容组件。
 * 页内没有 push 二级页、没有「‹ 设置」返回；三段内容的交互细节见
 * features/models/voice-settings.test.tsx。
 */

const tauri = vi.hoisted(() => ({
  getCloudAsrStatus: vi.fn(),
  saveCloudAsr: vi.fn(),
  testCloudAsr: vi.fn(),
  saveCloudKeywords: vi.fn(),
  getUsageStats: vi.fn(),
  clearUsageStats: vi.fn(),
  hotkeyStatus: vi.fn(async () => ({
    enabled: false,
    mode: "toggle",
    label: "双击 右 Control",
    binding: { kind: "bare", key: "rightControl" },
    trusted: true,
    listening: true,
    platform: "macos",
    hint: null,
  })),
  hotkeySave: vi.fn(),
  subscribeHotkeyChanged: () => () => {},
  subscribeHotkeyTested: () => () => {},
  hotkeyTestArm: vi.fn(async () => undefined),
  hotkeyTestDisarm: vi.fn(async () => undefined),
  requestAccessibility: vi.fn(async () => ({ trusted: true })),
  openAccessibilitySettings: vi.fn(async () => undefined),
  getMicRoutingStatus: vi.fn(),
  saveMicRouting: vi.fn(),
  requestMicPermission: vi.fn(async () => undefined),
  openMicPermissionSettings: vi.fn(async () => undefined),
  subscribeMicRoutingChanged: () => () => {},
  getVoiceprintStatus: vi.fn(async () => ({
    supported: true,
    modelPresent: true,
    enrolled: false,
    enabled: false,
    threshold: 0.75,
    samples: 0,
    required: 3,
    enrolling: false,
    enrollRemaining: 0,
    modelPath: "/tmp/campplus.onnx",
    updatedAt: null,
  })),
  armVoiceprintEnroll: vi.fn(),
  cancelVoiceprintEnroll: vi.fn(),
  setVoiceprintEnabled: vi.fn(),
  setVoiceprintThreshold: vi.fn(),
  deleteVoiceprint: vi.fn(),
  subscribeVoiceprintChanged: () => () => {},
  normalizeError: (error: unknown) => (error instanceof Error ? error.message : String(error)),
}));

vi.mock("@/shared/lib/tauri", () => tauri);

import { useCloudAsrStore } from "@/desktop/features/models/cloud-asr-store";
import { useMicRoutingStore } from "@/desktop/features/models/mic-routing-store";
import { useUsageStore } from "@/desktop/features/models/usage-store";
import { VoicePage } from "./voice-page";

const CONFIG = {
  endpoint: "wss://dashscope.aliyuncs.com/api-ws/v1/inference",
  model: "qwen-audio-3.1-asr-flash-streaming",
  languageHints: ["zh"],
  keepDialect: false,
  vadModel: "near_meeting_16k" as const,
  maxSentenceSilenceMs: 800,
  heartbeat: true,
  vocabulary: ["异步", "剪贴板"],
  context: "",
};

function makeStatus(overrides: Partial<CloudAsrStatus> = {}): CloudAsrStatus {
  return {
    configured: true,
    consent: true,
    hasKey: true,
    keyMasked: "sk-••••cdef",
    config: { ...CONFIG, vocabulary: [...CONFIG.vocabulary] },
    ...overrides,
  };
}

const EMPTY_SUMMARY = {
  sessions: 0,
  inputTokens: 0,
  outputTokens: 0,
  totalTokens: 0,
  audioDurationMs: 0,
  costCnyMicros: 0,
};

function makeUsage(): UsageStats {
  return {
    today: {
      sessions: 2,
      inputTokens: 1_000,
      outputTokens: 200,
      totalTokens: 1_200,
      audioDurationMs: 6_500,
      costCnyMicros: 120_000,
    },
    last7Days: EMPTY_SUMMARY,
    last30Days: EMPTY_SUMMARY,
    last365Days: EMPTY_SUMMARY,
    days: [],
    priceNote: "按百炼价格估算，实际以百炼账单为准。",
  };
}

async function renderVoicePage() {
  render(<VoicePage />);
  await screen.findByText("你说话");
}

beforeEach(() => {
  useCloudAsrStore.getState().reset();
  useMicRoutingStore.getState().reset();
  useUsageStore.getState().reset();
  vi.resetAllMocks();
  tauri.getMicRoutingStatus.mockResolvedValue({
    config: {
      mode: "auto",
      priority: ["phone", "external", "builtin"],
      disabled: [],
      pinned: null,
    },
    permission: "authorized",
    platform: "macos",
    phone: { connected: false, ready: false, standby: false, count: 0 },
    devices: [
      {
        uid: "builtin",
        name: "MacBook Pro 麦克风",
        kind: "builtin",
        isDefault: true,
        seenOrder: 1,
      },
    ],
    activeSummary: {
      label: "MacBook Pro 麦克风",
      shortLabel: "Mac 麦",
      category: "builtin",
      ready: true,
      reason: null,
    },
  });
  tauri.getCloudAsrStatus.mockResolvedValue(makeStatus());
  tauri.saveCloudAsr.mockResolvedValue(makeStatus());
  tauri.saveCloudKeywords.mockResolvedValue(makeStatus());
  tauri.getUsageStats.mockResolvedValue(makeUsage());
  tauri.clearUsageStats.mockResolvedValue(makeUsage());
});

afterEach(() => {
  cleanup();
  useCloudAsrStore.getState().reset();
  useMicRoutingStore.getState().reset();
  useUsageStore.getState().reset();
});

describe("VoicePage 语音一级页", () => {
  it("PageShell 大标题「语音」，没有设置返回按钮", async () => {
    await renderVoicePage();

    expect(screen.getByRole("heading", { name: "语音", level: 1 })).toBeInTheDocument();
    expect(screen.getAllByRole("heading", { level: 1 })).toHaveLength(1);
    // 一级页没有「‹ 设置」返回（那是设置二级页才有的）。
    expect(screen.queryByRole("button", { name: "设置" })).toBeNull();
    expect(screen.queryByRole("button", { name: /返回/ })).toBeNull();
  });

  it("页内结构：因果主卡 + 专有名词 + 折叠的连接/次要能力，页内不 push", async () => {
    await renderVoicePage();

    // 主卡因果叙事常驻。
    expect(screen.getByText("你说话")).toBeInTheDocument();
    expect(screen.getByText("转写文字")).toBeInTheDocument();
    // 唯一日常调节杆：关键词热词。
    const keywords = await screen.findByRole("heading", { name: "专有名词", level: 2 });
    expect(await screen.findByText("异步")).toBeInTheDocument();

    // 连接与次要能力默认折叠成单行。
    const routing = screen.getByRole("button", { name: /麦克风输入/ });
    const conn = screen.getByRole("button", { name: /连接与模型/ });
    expect(screen.getByRole("button", { name: /快捷键/ })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /手机备忘录/ })).toBeInTheDocument();
    const usage = screen.getByRole("button", { name: /语音用量/ });
    expect(screen.queryByLabelText("API Key")).toBeNull();
    expect(screen.queryByRole("heading", { name: "百炼", level: 2 })).toBeNull();

    // 顺序：关键词 → 麦克风输入 → 连接 → 用量。
    expect(
      keywords.compareDocumentPosition(routing) & Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy();
    expect(routing.compareDocumentPosition(conn) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(conn.compareDocumentPosition(usage) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();

    // 展开才渲染内容（不是 push 二级页）。
    fireEvent.click(conn);
    expect(await screen.findByLabelText("API Key")).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "百炼", level: 2 })).toBeInTheDocument();
    fireEvent.click(usage);
    expect(await screen.findByRole("button", { name: "清空统计" })).toBeInTheDocument();
  });
});
