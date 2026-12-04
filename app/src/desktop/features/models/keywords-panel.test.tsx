import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { CloudAsrStatus } from "@/shared/lib/tauri";

const tauri = vi.hoisted(() => ({
  getCloudAsrStatus: vi.fn(),
  saveCloudAsr: vi.fn(),
  testCloudAsr: vi.fn(),
  clearCloudAsr: vi.fn(),
  saveCloudKeywords: vi.fn(),
  normalizeError: (error: unknown) => (error instanceof Error ? error.message : String(error)),
}));

vi.mock("@/shared/lib/tauri", () => tauri);

import { useCloudAsrStore } from "@/desktop/features/models/cloud-asr-store";
import { CONTEXT_TEMPLATE, KeywordsPanel } from "./keywords-panel";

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
    vocabulary: ["异步", "剪贴板"],
    context: "",
  },
};

async function renderPanel() {
  render(<KeywordsPanel />);
  await screen.findByText("异步");
}

beforeEach(async () => {
  useCloudAsrStore.getState().reset();
  vi.resetAllMocks();
  tauri.getCloudAsrStatus.mockResolvedValue(STATUS);
  tauri.saveCloudKeywords.mockResolvedValue(STATUS);
  tauri.saveCloudAsr.mockResolvedValue(STATUS);
  await useCloudAsrStore.getState().load();
});

afterEach(() => {
  cleanup();
  useCloudAsrStore.getState().reset();
});

describe("KeywordsPanel 专有名词", () => {
  it("chips 展示已有热词与数量", async () => {
    await renderPanel();
    expect(screen.getByRole("heading", { name: "专有名词", level: 2 })).toBeInTheDocument();
    expect(screen.getByText("剪贴板")).toBeInTheDocument();
    expect(screen.getByText("2 / 2000")).toBeInTheDocument();
    expect(screen.getByLabelText("删除 异步")).toBeInTheDocument();
  });

  it("回车加词后保存整份列表与补充说明", async () => {
    await renderPanel();
    const input = screen.getByLabelText("添加专有名词");
    fireEvent.change(input, { target: { value: "新词" } });
    fireEvent.keyDown(input, { key: "Enter" });
    expect(screen.getByText("新词")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "保存" }));
    await waitFor(() => expect(tauri.saveCloudKeywords).toHaveBeenCalledTimes(1));
    expect(tauri.saveCloudKeywords).toHaveBeenCalledWith(["异步", "剪贴板", "新词"]);
    expect(tauri.saveCloudAsr).toHaveBeenCalledWith(
      expect.objectContaining({ config: expect.objectContaining({ context: "" }) }),
    );
  });

  it("删除 chip 后保存剩余热词", async () => {
    await renderPanel();
    fireEvent.click(screen.getByLabelText("删除 异步"));
    expect(screen.queryByText("异步")).toBeNull();

    fireEvent.click(screen.getByRole("button", { name: "保存" }));
    await waitFor(() => expect(tauri.saveCloudKeywords).toHaveBeenCalledWith(["剪贴板"]));
  });

  it("超长热词保存被拒", async () => {
    await renderPanel();
    const input = screen.getByLabelText("添加专有名词");
    fireEvent.change(input, { target: { value: "一二三四五六七八九十一二三四五六" } });
    fireEvent.keyDown(input, { key: "Enter" });
    fireEvent.click(screen.getByRole("button", { name: "保存" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("太长");
    expect(tauri.saveCloudKeywords).not.toHaveBeenCalled();
  });

  it("补充说明默认收起，展开后可编辑且超长拒绝", async () => {
    await renderPanel();
    expect(screen.queryByLabelText("补充说明")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: /补充说明/ }));
    const box = await screen.findByLabelText("补充说明");
    fireEvent.change(box, { target: { value: "a".repeat(401) } });
    fireEvent.click(screen.getByRole("button", { name: "保存" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("400");
    expect(tauri.saveCloudKeywords).not.toHaveBeenCalled();
  });

  it("补充说明空态可一键填入模板，填入后可改可清空", async () => {
    await renderPanel();
    fireEvent.click(screen.getByRole("button", { name: /补充说明/ }));
    const box = (await screen.findByLabelText("补充说明")) as HTMLTextAreaElement;
    expect(box.value).toBe("");

    fireEvent.click(screen.getByRole("button", { name: /填入常用模板/ }));
    expect(box.value).toBe(CONTEXT_TEMPLATE);
    expect(screen.queryByRole("button", { name: /填入常用模板/ })).toBeNull();

    fireEvent.change(box, { target: { value: "" } });
    expect(screen.getByRole("button", { name: /填入常用模板/ })).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /填入常用模板/ }));
    fireEvent.click(screen.getByRole("button", { name: "保存" }));
    await waitFor(() => expect(tauri.saveCloudAsr).toHaveBeenCalledTimes(1));
    expect(tauri.saveCloudAsr).toHaveBeenCalledWith(
      expect.objectContaining({ config: expect.objectContaining({ context: CONTEXT_TEMPLATE }) }),
    );
  });
});
