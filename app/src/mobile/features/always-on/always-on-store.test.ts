import { beforeEach, describe, expect, it, vi } from "vitest";
import type { AlwaysOnHome } from "@/protocol/always-on";
import { alwaysOnBusyNow, useAlwaysOnStore } from "./always-on-store";

const tauri = vi.hoisted(() => ({
  alwaysOnHome: vi.fn(),
  alwaysOnPrepare: vi.fn(),
  alwaysOnStart: vi.fn(),
  alwaysOnPause: vi.fn(),
  alwaysOnResume: vi.fn(),
  alwaysOnStop: vi.fn(),
  alwaysOnTranscribe: vi.fn(),
  alwaysOnDelete: vi.fn(),
  alwaysOnVoiceprintEnroll: vi.fn(),
  alwaysOnVoiceprintAnalyze: vi.fn(),
}));

vi.mock("@/shared/lib/tauri", async (importOriginal) => ({
  ...(await importOriginal<typeof import("@/shared/lib/tauri")>()),
  ...tauri,
}));

function makeHome(state: "idle" | "recording" | "paused" = "idle"): AlwaysOnHome {
  return {
    live: {
      state,
      sessionId: state === "idle" ? "" : "s1",
      startedAt: state === "idle" ? 0 : 1000,
      recordingMs: state === "idle" ? 0 : 12_000,
      speechMs: state === "idle" ? 0 : 4_000,
      savedMs: state === "idle" ? 0 : 6_000,
      discardedMs: state === "idle" ? 0 : 6_000,
      fileCount: 0,
      totalBytes: 0,
      inputDevice: "内置麦克风",
      stopReason: null,
      error: null,
    },
    keyConfigured: true,
    keyMasked: "sk-••••0000",
    sessions: [],
    voiceprint: {
      enrolled: 6,
      samples: 6,
      analyzed: 2,
      model: "campplus_zh_16k_common",
      calibrated: false,
      thresholds: { me: 0.62, other: 0.45 },
    },
  };
}

describe("always-on store", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    useAlwaysOnStore.setState({
      home: null,
      loading: false,
      fetching: false,
      busy: null,
      error: null,
    });
  });

  it("fetchHome loads overview and busy reflects recording/paused", async () => {
    tauri.alwaysOnHome.mockResolvedValue(makeHome("recording"));
    await useAlwaysOnStore.getState().fetchHome();
    expect(useAlwaysOnStore.getState().home?.live.state).toBe("recording");
    expect(alwaysOnBusyNow()).toBe(true);

    const home = useAlwaysOnStore.getState().home;
    if (!home) throw new Error("home not loaded");
    home.live.state = "paused";
    expect(alwaysOnBusyNow()).toBe(true);
    home.live.state = "idle";
    expect(alwaysOnBusyNow()).toBe(false);
    expect(useAlwaysOnStore.getState().error).toBeNull();
  });

  it("start stops at missing permissions and reports why", async () => {
    tauri.alwaysOnPrepare.mockResolvedValue({ ok: false, mic: false, notifications: true });
    const ok = await useAlwaysOnStore.getState().start();
    expect(ok).toBe(false);
    expect(alwaysOnBusyNow()).toBe(false);
    expect(tauri.alwaysOnStart).not.toHaveBeenCalled();
    expect(useAlwaysOnStore.getState().error).toContain("麦克风权限");
    expect(useAlwaysOnStore.getState().busy).toBeNull();
  });

  it("start prepares, starts, refreshes and surfaces failures", async () => {
    tauri.alwaysOnPrepare.mockResolvedValue({ ok: true, mic: true, notifications: true });
    tauri.alwaysOnStart.mockResolvedValue(makeHome("recording").live);
    tauri.alwaysOnHome.mockResolvedValue(makeHome("recording"));
    const ok = await useAlwaysOnStore.getState().start();
    expect(ok).toBe(true);
    expect(tauri.alwaysOnPrepare).toHaveBeenCalledTimes(1);
    expect(tauri.alwaysOnStart).toHaveBeenCalledTimes(1);
    expect(useAlwaysOnStore.getState().home?.live.state).toBe("recording");
    expect(alwaysOnBusyNow()).toBe(true);

    useAlwaysOnStore.setState({ home: makeHome("idle"), busy: null, error: null });
    tauri.alwaysOnStart.mockRejectedValueOnce(new Error("录音服务未启动"));
    const failed = await useAlwaysOnStore.getState().start();
    expect(failed).toBe(false);
    expect(useAlwaysOnStore.getState().error).toBe("录音服务未启动");
    expect(useAlwaysOnStore.getState().busy).toBeNull();
  });

  it("transcribe/delete skip empty work and otherwise forward ids and refresh", async () => {
    useAlwaysOnStore.setState({ home: makeHome() });
    expect(await useAlwaysOnStore.getState().transcribe([], false)).toBe(0);
    expect(tauri.alwaysOnTranscribe).not.toHaveBeenCalled();

    tauri.alwaysOnTranscribe.mockResolvedValue(2);
    tauri.alwaysOnHome.mockResolvedValue(makeHome());
    expect(await useAlwaysOnStore.getState().transcribe(["c1", "c2"], true)).toBe(2);
    expect(tauri.alwaysOnTranscribe).toHaveBeenCalledWith(["c1", "c2"], true);
    expect(tauri.alwaysOnHome).toHaveBeenCalled();

    tauri.alwaysOnDelete.mockResolvedValue(1);
    expect(await useAlwaysOnStore.getState().remove(["c1"])).toBe(1);
    expect(tauri.alwaysOnDelete).toHaveBeenCalledWith(["c1"]);
  });

  it("voiceprint actions surface errors and refresh on success", async () => {
    useAlwaysOnStore.setState({ home: makeHome() });
    tauri.alwaysOnVoiceprintEnroll.mockResolvedValue({ ok: true, enrolled: 6, skipped: 0 });
    tauri.alwaysOnHome.mockResolvedValue(makeHome());
    expect(await useAlwaysOnStore.getState().enrollVoiceprint()).toBe(6);
    expect(useAlwaysOnStore.getState().error).toBeNull();

    tauri.alwaysOnVoiceprintAnalyze.mockResolvedValue(3);
    expect(await useAlwaysOnStore.getState().analyzeVoiceprint(["c1", "c2", "c3"])).toBe(3);
    expect(tauri.alwaysOnVoiceprintAnalyze).toHaveBeenCalledWith(["c1", "c2", "c3"]);

    tauri.alwaysOnVoiceprintAnalyze.mockRejectedValueOnce(new Error("尚未注册我的声纹"));
    expect(await useAlwaysOnStore.getState().analyzeVoiceprint(["c1"])).toBe(0);
    expect(useAlwaysOnStore.getState().error).toBe("尚未注册我的声纹");
    expect(useAlwaysOnStore.getState().busy).toBeNull();
  });
});
