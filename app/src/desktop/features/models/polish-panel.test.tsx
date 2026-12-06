import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const tauri = vi.hoisted(() => ({
  getPolishStatus: vi.fn(),
  savePolish: vi.fn(),
  testPolish: vi.fn(),
  previewPolish: vi.fn(),
  normalizeError: (error: unknown) => (error instanceof Error ? error.message : String(error)),
}));

vi.mock("@/shared/lib/tauri", () => tauri);

import { PolishPanel } from "./polish-panel";
import { usePolishStore } from "./polish-store";

function status(overrides: Record<string, unknown> = {}) {
  return {
    settings: {
      version: 1,
      enabled: false,
      mode: "smooth",
      model: "qwen3.8-flash",
      customPrompt: "",
      extraPrompt: "",
      consent: { granted: false, at: 0 },
      ...overrides,
    },
    asrReady: true,
    hotwords: ["异步", "剪贴板"],
    hotwordTotal: 2,
    models: [
      {
        id: "qwen3.8-flash",
        label: "Qwen3.8 Flash",
        tier: "推荐",
        inputCnyPerM: 0.8,
        outputCnyPerM: 2.7,
        note: "默认",
      },
      {
        id: "qwen3.7-flash",
        label: "Qwen3.7 Flash",
        tier: "省钱",
        inputCnyPerM: 0.2,
        outputCnyPerM: 0.8,
        note: "最省",
      },
    ],
  };
}

beforeEach(async () => {
  usePolishStore.getState().reset();
  tauri.getPolishStatus.mockResolvedValue(status());
  await usePolishStore.getState().load();
});

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

describe("语音整理面板", () => {
  it("开启但没勾同意时保存会拦下", async () => {
    render(<PolishPanel />);
    fireEvent.click(screen.getByRole("switch", { name: "开启语音整理" }));
    fireEvent.click(screen.getByRole("button", { name: "保存语音整理" }));

    await waitFor(() => {
      expect(screen.getByRole("alert").textContent).toContain("同意");
    });
    expect(tauri.savePolish).not.toHaveBeenCalled();
  });

  it("保存时带上所选模型", async () => {
    tauri.savePolish.mockResolvedValue(
      status({
        enabled: true,
        model: "qwen3.7-flash",
        consent: { granted: true, at: 1 },
      }),
    );
    render(<PolishPanel />);
    fireEvent.click(screen.getByRole("switch", { name: "开启语音整理" }));
    fireEvent.click(screen.getByRole("checkbox"));
    fireEvent.change(screen.getByLabelText("整理模型"), {
      target: { value: "qwen3.7-flash" },
    });
    fireEvent.click(screen.getByRole("button", { name: "保存语音整理" }));

    await waitFor(() => expect(tauri.savePolish).toHaveBeenCalled());
    expect(tauri.savePolish.mock.calls[0]?.[0]).toMatchObject({
      enabled: true,
      consent: true,
      model: "qwen3.7-flash",
    });
  });

  it("试一句会调用当前草稿并展示结果", async () => {
    tauri.testPolish.mockResolvedValue({
      ok: true,
      applied: true,
      output: "帮我把这段代码改成异步：fetch 失败时 toast 提示。",
      reason: null,
      ms: 620,
      inputTokens: 180,
      outputTokens: 30,
      costCnyMicros: 225,
    });
    render(<PolishPanel />);
    fireEvent.click(screen.getByRole("checkbox"));
    fireEvent.click(screen.getByText("试一句（不保存，会计入整理用量）"));
    fireEvent.click(screen.getByRole("button", { name: "试一句" }));

    await waitFor(() => expect(tauri.testPolish).toHaveBeenCalledTimes(1));
    expect(tauri.testPolish.mock.calls[0]?.[0]).toMatchObject({
      mode: "smooth",
      model: "qwen3.8-flash",
      consent: true,
    });
    expect(
      await screen.findByText("帮我把这段代码改成异步：fetch 失败时 toast 提示。"),
    ).toBeTruthy();
  });

  it("额外要求会提示重复，并能在预览里看到实际请求", async () => {
    tauri.previewPolish.mockResolvedValue({
      system: "你是语音输入的后置整理助手。\n<transcript>",
      user: "<transcript>\n【本次说话的 ASR 原文】\n</transcript>",
      hotwords: ["异步"],
      hotwordTotal: 1,
    });
    render(<PolishPanel />);
    fireEvent.change(screen.getByLabelText("额外要求（可选）"), {
      target: { value: "不要改原意，补标点" },
    });
    expect(screen.getByText(/重复了基础规则/)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: /查看会发送的内容/ }));

    await waitFor(() => expect(tauri.previewPolish).toHaveBeenCalledTimes(1));
    fireEvent.click(screen.getByText("展开实际 system / user 文本"));
    expect(await screen.findByText(/你是语音输入的后置整理助手/)).toBeTruthy();
  });
});
