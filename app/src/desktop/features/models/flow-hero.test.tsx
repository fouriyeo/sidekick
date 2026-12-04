import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { CloudAsrStatus } from "@/shared/lib/tauri";

const tauri = vi.hoisted(() => ({
  getCloudAsrStatus: vi.fn(),
  saveCloudAsr: vi.fn(),
  testCloudAsr: vi.fn(),
  clearCloudAsr: vi.fn(),
  saveCloudKeywords: vi.fn(),
  getMicRoutingStatus: vi.fn(),
  saveMicRouting: vi.fn(),
  requestMicPermission: vi.fn(),
  openMicPermissionSettings: vi.fn(),
  subscribeMicRoutingChanged: () => () => {},
  normalizeError: (error: unknown) => (error instanceof Error ? error.message : String(error)),
}));

vi.mock("@/shared/lib/tauri", () => tauri);

import { useCloudAsrStore } from "@/desktop/features/models/cloud-asr-store";
import { useMicRoutingStore } from "@/desktop/features/models/mic-routing-store";
import { FlowHero } from "./flow-hero";

const STATUS: CloudAsrStatus = {
  configured: true,
  consent: true,
  hasKey: true,
  keyMasked: "sk-••••cdef",
  config: {
    endpoint: "wss://dashscope.aliyuncs.com/api-ws/v1/inference",
    model: "qwen-audio-3.1-asr-flash-streaming",
    languageHints: ["zh"],
    keepDialect: false,
    vadModel: "near_meeting_16k",
    maxSentenceSilenceMs: 800,
    heartbeat: true,
    vocabulary: ["异步"],
    context: "",
  },
};

beforeEach(async () => {
  useCloudAsrStore.getState().reset();
  useMicRoutingStore.getState().reset();
  vi.resetAllMocks();
  tauri.getCloudAsrStatus.mockResolvedValue(STATUS);
  await useCloudAsrStore.getState().load();
});

afterEach(() => {
  cleanup();
  useCloudAsrStore.getState().reset();
  useMicRoutingStore.getState().reset();
});

describe("FlowHero 一次语音输入", () => {
  it("默认不展示原始请求，点击披露口展示 run-task 载荷", async () => {
    render(<FlowHero />);
    expect(await screen.findByText("你说话")).toBeInTheDocument();
    expect(screen.getByText("专有名词 1 个")).toBeInTheDocument();
    expect(screen.queryByText(/"action": "run-task"/)).toBeNull();

    fireEvent.click(screen.getByRole("button", { name: /查看原始请求/ }));
    expect(await screen.findByText(/"action": "run-task"/)).toBeInTheDocument();
    expect(screen.getByText(/"vocabulary"/)).toBeInTheDocument();
    expect(screen.getByText(/"input": \{\}/)).toBeInTheDocument();
  });

  it("收起后隐藏原始请求", async () => {
    render(<FlowHero />);
    await screen.findByText("你说话");
    fireEvent.click(screen.getByRole("button", { name: /查看原始请求/ }));
    await screen.findByText(/"action": "run-task"/);
    fireEvent.click(screen.getByRole("button", { name: /收起原始请求/ }));
    expect(screen.queryByText(/"action": "run-task"/)).toBeNull();
  });

  it("已加载麦克风路由状态时，第一节点显示当前生效来源", async () => {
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
          uid: "bt-airpods",
          name: "AirPods Pro",
          kind: "external",
          isDefault: false,
          seenOrder: 2,
        },
      ],
      activeSummary: {
        label: "AirPods Pro",
        shortLabel: "AirPods Pro",
        category: "external",
        ready: true,
        reason: null,
      },
    });
    await useMicRoutingStore.getState().load();

    render(<FlowHero />);
    expect(await screen.findByText("AirPods Pro")).toBeInTheDocument();
  });
});
