import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const api = vi.hoisted(() => ({
  autostartStatus: vi.fn(),
  autostartSet: vi.fn(),
  normalizeError: (error: unknown): string =>
    error instanceof Error ? error.message : String(error),
}));

vi.mock("@/shared/lib/tauri", () => api);
vi.mock("sonner", () => ({ toast: { error: vi.fn(), success: vi.fn() } }));

import { AutostartRow } from "./autostart-row";

const BUNDLED = {
  supported: true,
  bundled: true,
  enabled: true,
  path: "~/Library/LaunchAgents/dev.sidekick.app.plist",
};

async function renderRow() {
  render(<AutostartRow />);
  return waitFor(() => expect(screen.getByRole("switch")).toBeInTheDocument());
}

beforeEach(() => {
  vi.clearAllMocks();
  api.autostartStatus.mockResolvedValue(BUNDLED);
  api.autostartSet.mockImplementation(async (enabled: boolean) => ({ ...BUNDLED, enabled }));
});

afterEach(cleanup);

describe("AutostartRow 开机自动启动", () => {
  it("默认开启：开关是打开的，并说明登录后在菜单栏待命", async () => {
    await renderRow();

    expect(screen.getByRole("switch")).toBeChecked();
    expect(screen.getByText("开机自动启动")).toBeInTheDocument();
    expect(screen.getByText("登录后在菜单栏待命，不弹主窗口")).toBeInTheDocument();
  });

  it("关掉开关会落盘，并以返回值刷新状态", async () => {
    await renderRow();

    fireEvent.click(screen.getByRole("switch"));

    await waitFor(() => expect(api.autostartSet).toHaveBeenCalledWith(false));
    await waitFor(() => expect(screen.getByRole("switch")).not.toBeChecked());
    expect(screen.getByText("登录系统后不会自动启动")).toBeInTheDocument();
  });

  it("后端拒绝时开关回到真实状态，不假装已关闭", async () => {
    api.autostartSet.mockRejectedValueOnce("登录项没写成功");
    api.autostartStatus
      .mockResolvedValueOnce(BUNDLED)
      .mockResolvedValue({ ...BUNDLED, enabled: true });
    await renderRow();

    fireEvent.click(screen.getByRole("switch"));

    await waitFor(() => expect(api.autostartSet).toHaveBeenCalled());
    await waitFor(() => expect(screen.getByRole("switch")).toBeChecked());
  });

  it("dev（未打包）模式开关禁用，并说明原因", async () => {
    api.autostartStatus.mockResolvedValue({ ...BUNDLED, bundled: false, enabled: false });
    await renderRow();

    // Base UI 的 Switch 禁用走 aria-disabled（span 上没有原生 disabled）。
    expect(screen.getByRole("switch")).toHaveAttribute("aria-disabled", "true");
    expect(screen.getByText("开发模式（未打包）不注册登录项")).toBeInTheDocument();
  });

  it("非 macOS 平台开关禁用", async () => {
    api.autostartStatus.mockResolvedValue({ ...BUNDLED, supported: false, bundled: false });
    await renderRow();

    expect(screen.getByRole("switch")).toHaveAttribute("aria-disabled", "true");
    expect(screen.getByText("目前只支持 macOS 桌面端")).toBeInTheDocument();
  });
});
