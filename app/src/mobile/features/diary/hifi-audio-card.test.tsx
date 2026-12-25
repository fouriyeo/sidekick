import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const api = vi.hoisted(() => ({
  hifiPrepare: vi.fn(async () => ({ ok: true, mic: true, notifications: true })),
  hifiRecordStart: vi.fn(async () => ({
    session: "s",
    sampleRate: 48000,
    channels: 1,
    source: "UNPROCESSED",
    startedAt: Date.now(),
    maxMs: 600000,
  })),
  hifiRecordStop: vi.fn(async () => ({
    id: "m1",
    createdAt: Date.now(),
    updatedAt: Date.now(),
    memoType: "memo",
    title: "原声 · 20:45",
    summary: "48 kHz 高保真原声",
    todos: [],
    tags: [],
    durationMs: 1000,
    status: "done",
    aiStatus: "hifi",
    hasAudio: true,
    audioBytes: 96044,
    synced: false,
    failedSegment: null,
    lastError: null,
  })),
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
  hifiPhoneLiveStart: vi.fn(),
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
}));

vi.mock("@/shared/lib/tauri", () => ({
  ...api,
  normalizeError: (error: unknown) => String(error),
}));
vi.mock("sonner", () => ({
  toast: Object.assign(vi.fn(), { success: vi.fn(), error: vi.fn() }),
}));

import { HifiAudioCard } from "./hifi-audio-card";

beforeEach(() => {
  vi.clearAllMocks();
  api.hifiRecordStart.mockResolvedValue({
    session: "s",
    sampleRate: 48000,
    channels: 1,
    source: "UNPROCESSED",
    startedAt: Date.now(),
    maxMs: 600000,
  });
  api.hifiPhoneLiveStatus.mockResolvedValue({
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
  });
});

afterEach(() => cleanup());

describe("高保真原声卡（D169）", () => {
  it("录一段原声：开始→结束保存并回传日记条目", async () => {
    const onSaved = vi.fn();
    render(<HifiAudioCard onSaved={onSaved} />);
    await waitFor(() => expect(api.hifiRecordStatus).toHaveBeenCalled());

    fireEvent.click(screen.getByRole("button", { name: /录一段原声/ }));
    const stop = await screen.findByRole("button", { name: /结束并保存/ });
    expect(api.hifiPrepare).toHaveBeenCalled();
    expect(api.hifiRecordStart).toHaveBeenCalled();

    fireEvent.click(stop);
    await waitFor(() => expect(onSaved).toHaveBeenCalled());
    expect(api.hifiRecordStop).toHaveBeenCalled();
    expect(onSaved.mock.calls[0]?.[0]).toMatchObject({ id: "m1", aiStatus: "hifi" });
    expect(await screen.findByRole("button", { name: /录一段原声/ })).toBeInTheDocument();
  });

  it("给电脑当麦克风：显示虚拟设备并可停止", async () => {
    api.hifiPhoneLiveStart.mockResolvedValue({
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
      source: "UNPROCESSED",
      error: null,
    });
    render(<HifiAudioCard onSaved={vi.fn()} />);
    fireEvent.click(screen.getByRole("button", { name: /给电脑当麦克风/ }));
    const stop = await screen.findByRole("button", { name: /停止当麦克风/ });
    expect(api.hifiPhoneLiveStart).toHaveBeenCalled();
    expect(await screen.findByText(/正在当电脑麦克风 → BlackHole 2ch/)).toBeInTheDocument();

    fireEvent.click(stop);
    await waitFor(() => expect(api.hifiPhoneLiveStop).toHaveBeenCalled());
  });
});
