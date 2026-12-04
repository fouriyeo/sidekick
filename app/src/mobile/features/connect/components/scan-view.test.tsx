import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const scan = vi.hoisted(() => ({
  startScan: vi.fn(),
  stop: vi.fn(),
}));

vi.mock("../scan-camera", () => ({
  startScan: scan.startScan,
}));

const connection = vi.hoisted(() => ({
  connect: vi.fn(),
}));

vi.mock("../connection-store", () => ({
  useConnectionStore: (selector: (state: { connect: typeof connection.connect }) => unknown) =>
    selector({ connect: connection.connect }),
}));

const { ScanView } = await import("./scan-view");

function renderScan(onClose = vi.fn()) {
  return render(<ScanView open onClose={onClose} />);
}

describe("ScanView", () => {
  beforeEach(() => {
    scan.startScan.mockReset();
    scan.stop.mockReset();
    connection.connect.mockReset();
    connection.connect.mockResolvedValue(null);
    scan.startScan.mockResolvedValue({ stop: scan.stop });
  });

  afterEach(() => {
    cleanup();
  });

  it("打开时启动相机", async () => {
    renderScan();
    await waitFor(() => expect(scan.startScan).toHaveBeenCalledTimes(1));
    expect(scan.startScan.mock.calls[0][0].video).toBeInstanceOf(HTMLVideoElement);
  });

  it("扫到电脑二维码时按 ip:端口 发起连接并关闭", async () => {
    const onClose = vi.fn();
    renderScan(onClose);
    await waitFor(() => expect(scan.startScan).toHaveBeenCalled());

    const { onResult } = scan.startScan.mock.calls[0][0];
    act(() => onResult("http://192.168.1.5:47810"));

    await waitFor(() =>
      expect(connection.connect).toHaveBeenCalledWith("192.168.1.5:47810", {
        pairCode: undefined,
      }),
    );
    expect(scan.stop).toHaveBeenCalled();
    expect(onClose).toHaveBeenCalled();
  });

  it("扫到带配对码的二维码时把 pairCode 一起交给连接层", async () => {
    renderScan();
    await waitFor(() => expect(scan.startScan).toHaveBeenCalled());

    const { onResult } = scan.startScan.mock.calls[0][0];
    act(() => onResult("http://192.168.1.5:47810/?pair=654321"));

    await waitFor(() =>
      expect(connection.connect).toHaveBeenCalledWith("192.168.1.5:47810", {
        pairCode: "654321",
      }),
    );
  });

  it("扫到非 Sidekick 二维码时提示并继续扫，不发起连接", async () => {
    renderScan();
    await waitFor(() => expect(scan.startScan).toHaveBeenCalled());

    const { onResult } = scan.startScan.mock.calls[0][0];
    act(() => onResult("https://example.com/abc"));

    expect(await screen.findByText(/这不是 Sidekick 的电脑二维码/)).toBeTruthy();
    expect(connection.connect).not.toHaveBeenCalled();
    expect(scan.stop).not.toHaveBeenCalled();
  });

  it("拒绝相机权限时给出提示", async () => {
    renderScan();
    await waitFor(() => expect(scan.startScan).toHaveBeenCalled());

    const { onError } = scan.startScan.mock.calls[0][0];
    act(() => onError("permission_denied"));

    expect(await screen.findByText(/需要相机权限才能扫码/)).toBeTruthy();
  });

  it("关闭按钮会释放相机", async () => {
    const onClose = vi.fn();
    renderScan(onClose);
    await waitFor(() => expect(scan.startScan).toHaveBeenCalled());

    fireEvent.click(screen.getByRole("button", { name: "关闭" }));

    expect(onClose).toHaveBeenCalled();
  });

  it("启动还没完成就关闭：晚到的相机会话必须立刻释放", async () => {
    let resolvePending: (session: { stop: () => void }) => void = () => {};
    scan.startScan.mockReturnValueOnce(
      new Promise<{ stop: () => void }>((resolve) => {
        resolvePending = resolve;
      }),
    );

    const { rerender } = render(<ScanView open onClose={vi.fn()} />);
    await waitFor(() => expect(scan.startScan).toHaveBeenCalledTimes(1));

    rerender(<ScanView open={false} onClose={vi.fn()} />);
    await act(async () => {
      resolvePending({ stop: scan.stop });
    });

    await waitFor(() => expect(scan.stop).toHaveBeenCalled());
  });

  it("重复启动时，旧任务晚到的会话要被释放，不能顶掉当前会话", async () => {
    const sessions: Array<{ stop: ReturnType<typeof vi.fn>; resolve: () => void }> = [];
    scan.startScan.mockImplementation(
      () =>
        new Promise<{ stop: () => void }>((resolve) => {
          const stop = vi.fn();
          sessions.push({ stop, resolve: () => resolve({ stop }) });
        }),
    );

    const { rerender } = render(<ScanView open onClose={vi.fn()} />);
    await waitFor(() => expect(scan.startScan).toHaveBeenCalledTimes(1));

    // 父级重渲染换了 onClose 身份 → effect 重跑 → 第二个启动任务
    rerender(<ScanView open onClose={vi.fn()} />);
    await waitFor(() => expect(scan.startScan).toHaveBeenCalledTimes(2));

    await act(async () => {
      for (const session of sessions) session.resolve();
    });

    // 旧会话立刻释放；当前会话继续持有相机，关闭时才释放。
    expect(sessions[0]?.stop).toHaveBeenCalledTimes(1);
    expect(sessions[1]?.stop).not.toHaveBeenCalled();

    rerender(<ScanView open={false} onClose={vi.fn()} />);
    await waitFor(() => expect(sessions[1]?.stop).toHaveBeenCalledTimes(1));
  });
});
