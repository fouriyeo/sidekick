import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const api = vi.hoisted(() => ({
  checkUpdate: vi.fn(),
  openExternalUrl: vi.fn(async () => undefined),
}));

vi.mock("@/shared/lib/tauri", () => api);

import { UpdateRows } from "./update-rows";

const FOUND = {
  current: "0.1.0",
  latest: "2026.12.6",
  hasUpdate: true,
  notes: "## Sidekick v2026.12.06\n- 新增今天页",
  pageUrl: "https://github.com/fouriyeo/sidekick/releases/tag/v2026.12.06",
  apkUrl: "https://github.com/fouriyeo/sidekick/releases/download/v2026.12.06/Sidekick-Android.apk",
  dmgUrl: "https://github.com/fouriyeo/sidekick/releases/download/v2026.12.06/Sidekick-macOS.dmg",
  publishedAt: "2026-12-06T08:00:00Z",
};

beforeEach(() => {
  vi.clearAllMocks();
  api.openExternalUrl.mockResolvedValue(undefined);
});

afterEach(cleanup);

describe("UpdateRows 手机检查更新", () => {
  it("发现新版：显示版本号与说明摘要，下载打开 APK 直链", async () => {
    api.checkUpdate.mockResolvedValue(FOUND);
    render(<UpdateRows />);

    fireEvent.click(screen.getByRole("button", { name: /检查更新/ }));

    expect(await screen.findByText("新版本 2026.12.6")).toBeInTheDocument();
    expect(screen.getByText("新增今天页")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /下载 APK/ }));
    await waitFor(() => expect(api.openExternalUrl).toHaveBeenCalledWith(FOUND.apkUrl));
  });

  it("已是最新：不出现下载入口", async () => {
    api.checkUpdate.mockResolvedValue({ ...FOUND, hasUpdate: false });
    render(<UpdateRows />);

    fireEvent.click(screen.getByRole("button", { name: /检查更新/ }));

    expect(await screen.findByText("已是最新")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /下载 APK/ })).not.toBeInTheDocument();
  });

  it("检查失败：显示原因并可重试", async () => {
    api.checkUpdate.mockRejectedValueOnce("连接 GitHub 超时").mockResolvedValue(FOUND);
    render(<UpdateRows />);

    fireEvent.click(screen.getByRole("button", { name: /检查更新/ }));
    expect(await screen.findByText("检查失败")).toBeInTheDocument();
    expect(screen.getByText("连接 GitHub 超时")).toBeInTheDocument();

    fireEvent.click(screen.getByRole("button", { name: /检查更新/ }));
    expect(await screen.findByText("新版本 2026.12.6")).toBeInTheDocument();
  });

  it("APK 直链缺失时兜底打开 Release 页面", async () => {
    api.checkUpdate.mockResolvedValue({ ...FOUND, apkUrl: null });
    render(<UpdateRows />);

    fireEvent.click(screen.getByRole("button", { name: /检查更新/ }));
    fireEvent.click(await screen.findByRole("button", { name: /下载 APK/ }));

    await waitFor(() => expect(api.openExternalUrl).toHaveBeenCalledWith(FOUND.pageUrl));
  });
});
