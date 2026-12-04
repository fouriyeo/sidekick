import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { MicRoutingStatus } from "@/shared/lib/tauri";

const tauri = vi.hoisted(() => ({
  getMicRoutingStatus: vi.fn(),
  saveMicRouting: vi.fn(),
  requestMicPermission: vi.fn(async () => undefined),
  openMicPermissionSettings: vi.fn(async () => undefined),
  subscribeMicRoutingChanged: () => () => {},
  normalizeError: (error: unknown) => (error instanceof Error ? error.message : String(error)),
}));

vi.mock("@/shared/lib/tauri", () => tauri);

import { useMicRoutingStore } from "@/desktop/features/models/mic-routing-store";
import { MicRoutingPanel } from "./mic-routing-panel";

function makeStatus(overrides: Partial<MicRoutingStatus> = {}): MicRoutingStatus {
  return {
    config: {
      mode: "auto",
      priority: ["phone", "external", "builtin"],
      disabled: [],
      pinned: null,
    },
    permission: "authorized",
    platform: "macos",
    phone: {
      connected: true,
      ready: false,
      standby: false,
      count: 1,
    },
    devices: [
      {
        uid: "bt-airpods",
        name: "AirPods Pro",
        kind: "external",
        isDefault: false,
        seenOrder: 3,
      },
      {
        uid: "builtin-mac",
        name: "MacBook Pro 麦克风",
        kind: "builtin",
        isDefault: true,
        seenOrder: 1,
      },
      {
        uid: "virt-blackhole",
        name: "BlackHole 2ch",
        kind: "virtual",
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
    ...overrides,
  };
}

beforeEach(async () => {
  useMicRoutingStore.getState().reset();
  vi.resetAllMocks();
  const initial = makeStatus();
  tauri.getMicRoutingStatus.mockResolvedValue(initial);
  tauri.saveMicRouting.mockImplementation(async (config) => ({
    ...initial,
    config,
  }));
  await useMicRoutingStore.getState().load();
});

afterEach(() => {
  cleanup();
  useMicRoutingStore.getState().reset();
});

describe("MicRoutingPanel 麦克风输入", () => {
  it("自动模式下展示 3 类桶与当前命中来源，并支持调整顺序与禁用", async () => {
    render(<MicRoutingPanel />);

    expect(screen.getByText("手机")).toBeInTheDocument();
    expect(screen.getByText("连着但未待命")).toBeInTheDocument();
    expect(screen.getByText("外接耳机与麦")).toBeInTheDocument();
    expect(screen.getAllByText("AirPods Pro").length).toBeGreaterThanOrEqual(1);
    expect(screen.getByText("电脑内置")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: "上移外接耳机与麦" }));
    await waitFor(() =>
      expect(tauri.saveMicRouting).toHaveBeenCalledWith(
        expect.objectContaining({
          mode: "auto",
          priority: ["external", "phone", "builtin"],
        }),
      ),
    );

    fireEvent.click(screen.getByRole("switch", { name: "启用电脑内置" }));
    await waitFor(() =>
      expect(tauri.saveMicRouting).toHaveBeenLastCalledWith(
        expect.objectContaining({
          disabled: ["builtin"],
        }),
      ),
    );
  });

  it("固定模式下隐藏虚拟设备到折叠行，展开后可单选锁定", async () => {
    render(<MicRoutingPanel />);

    fireEvent.click(screen.getByRole("button", { name: "固定设备" }));
    await waitFor(() =>
      expect(tauri.saveMicRouting).toHaveBeenCalledWith(
        expect.objectContaining({
          mode: "pinned",
          pinned: {
            kind: "local",
            deviceUid: "bt-airpods",
            lastKnownName: "AirPods Pro",
          },
        }),
      ),
    );

    expect(screen.queryByText("BlackHole 2ch")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: /虚拟设备（1）/ }));
    expect(screen.getByText("BlackHole 2ch")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /BlackHole 2ch/ }));
    await waitFor(() =>
      expect(tauri.saveMicRouting).toHaveBeenLastCalledWith(
        expect.objectContaining({
          mode: "pinned",
          pinned: {
            kind: "local",
            deviceUid: "virt-blackhole",
            lastKnownName: "BlackHole 2ch",
          },
        }),
      ),
    );
  });

  it("缺少 macOS 麦克风权限时展示对应授权入口", async () => {
    tauri.getMicRoutingStatus.mockResolvedValue(makeStatus({ permission: "notDetermined" }));
    await useMicRoutingStore.getState().load();
    render(<MicRoutingPanel />);

    fireEvent.click(screen.getByRole("button", { name: "授权麦克风权限" }));
    await waitFor(() => expect(tauri.requestMicPermission).toHaveBeenCalledTimes(1));

    cleanup();
    tauri.getMicRoutingStatus.mockResolvedValue(makeStatus({ permission: "denied" }));
    await useMicRoutingStore.getState().load();
    render(<MicRoutingPanel />);

    fireEvent.click(screen.getByRole("button", { name: "麦克风未授权 · 去系统设置开启" }));
    await waitFor(() => expect(tauri.openMicPermissionSettings).toHaveBeenCalledTimes(1));
  });
});
