import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useConnectionStore } from "@/mobile/features/connect/connection-store";
import { useFirstUseStore } from "@/mobile/features/first-use/store";
import { useMemoStore } from "@/mobile/features/memo/memo-store";
import { defaultPetState } from "@/mobile/features/pet/persistence";
import { usePetStore } from "@/mobile/features/pet/pet-store";
import { clearBackHandlers, handleBack } from "@/mobile/system-back";
import { useUiStore } from "@/mobile/ui-store";
import type { MemoKeyStatus } from "@/protocol/memo";
import { FIRST_USE_KEY, THEME_STORAGE_KEY } from "@/shared/lib/local-storage";
import { memoKeyStatus, remoteMicPrepare } from "@/shared/lib/tauri";
import { SETTINGS_ROUTES, type SettingsRoute } from "./settings-nav";
import { SettingsPage } from "./settings-page";

vi.mock("sonner", () => ({
  toast: { success: vi.fn(), error: vi.fn() },
}));

vi.mock("@/mobile/features/pet/tauri-pet-storage", () => ({
  createTauriPetStorage: () => ({
    load: async () => ({ raw: null }),
    save: async () => undefined,
    clear: async () => undefined,
  }),
}));

vi.mock("./mic-probe-card", () => ({
  MicProbeCard: () => <section aria-label="麦克风选择（实验）" />,
}));

vi.mock("@/shared/lib/tauri", async (importOriginal) => {
  const actual = await importOriginal<typeof import("@/shared/lib/tauri")>();
  return {
    ...actual,
    sendStatusRequest: vi.fn(async () => undefined),
    memoKeyStatus: vi.fn(async () => ({
      hasKey: false,
      keyMasked: null,
      paired: false,
      deviceId: "",
    })),
    memoPairRequest: vi.fn(async () => undefined),
    remoteMicPrepare: vi.fn(async () => ({ ok: true, mic: true, notifications: true })),
    remoteMicStandbyStart: vi.fn(async () => ({ ok: true })),
    remoteMicStandbyStop: vi.fn(async () => ({ ok: true })),
  };
});

const KEY_MISSING: MemoKeyStatus = { hasKey: false, keyMasked: null, paired: false, deviceId: "" };

beforeEach(() => {
  clearBackHandlers();
  localStorage.clear();
  vi.mocked(toast.error).mockClear();
  vi.mocked(memoKeyStatus).mockResolvedValue(KEY_MISSING);
  vi.mocked(remoteMicPrepare).mockResolvedValue({ ok: true, mic: true, notifications: true });

  useUiStore.setState({
    view: "settings",
    settingsRoute: "root",
    scanOpen: false,
    offlineReturnView: "pet",
  });
  useConnectionStore.setState({ status: "connected", addr: "192.168.1.5:47810" });
  usePetStore.setState({
    pet: defaultPetState(Date.now()),
    hydrated: true,
    saveStatus: "idle",
    bubble: null,
  });
  useFirstUseStore.setState({
    hydrated: false,
    micReady: false,
    dismissed: false,
    desktop: null,
  });
  useMemoStore.setState({ key: null, storage: null, keepAudio: true });
  document.documentElement.dataset.theme = "dark";
});

afterEach(() => {
  cleanup();
  clearBackHandlers();
});

function renderSettings(route: SettingsRoute = "root") {
  useUiStore.setState({ view: "settings", settingsRoute: route });
  return render(<SettingsPage />);
}

function pressBack(): boolean {
  let handled = false;
  act(() => {
    handled = handleBack();
  });
  return handled;
}

describe("设置首页（一级）", () => {
  it("首页只列入口与外观，具体开关全部收进二级页", () => {
    renderSettings("root");

    expect(screen.getByRole("heading", { level: 1, name: "设置" })).toBeInTheDocument();
    expect(screen.getByText("只影响这台手机")).toBeInTheDocument();
    for (const name of ["连接电脑", "宠物页", "语音与麦克风", "备忘录与英语角", "数据与关于"]) {
      expect(screen.getByRole("button", { name: new RegExp(name) })).toBeInTheDocument();
    }
    expect(screen.getByRole("group", { name: "外观" })).toBeInTheDocument();
    expect(screen.queryByRole("switch")).toBeNull();
  });

  it("首用清单没完成时首页写出还差几步，点进去是四步清单", () => {
    renderSettings("root");

    expect(screen.getByText("还差 3 步")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: /首用清单/ }));
    expect(useUiStore.getState().settingsRoute).toBe("checklist");
    expect(screen.getByRole("heading", { level: 1, name: "首用清单" })).toBeInTheDocument();
    expect(screen.getByText("已完成 1/4")).toBeInTheDocument();
  });

  it("收起首用清单后，首页不再出现这一行", () => {
    localStorage.setItem(FIRST_USE_KEY, JSON.stringify({ micReady: true, dismissed: true }));
    renderSettings("root");

    expect(screen.queryByRole("button", { name: /首用清单/ })).toBeNull();
  });

  it("首页状态词：已连接、遥控关、Key 未配置（需要处理的用琥珀字）", () => {
    usePetStore.setState((state) => ({
      pet: { ...state.pet, settings: { ...state.pet.settings, remoteMic: false } },
    }));
    renderSettings("root");

    expect(screen.getByText("已连接").className).toContain("text-muted-foreground");
    expect(screen.getByText("遥控关")).toBeInTheDocument();
    expect(screen.getByText("Key 未配置").className).toContain("text-decide");
  });

  it("遥控默认开着，首页写「遥控开」", () => {
    renderSettings("root");

    expect(screen.getByText("遥控开")).toBeInTheDocument();
  });

  it("外观三选一即时生效并只写本机", () => {
    renderSettings("root");

    const themeGroup = screen.getByRole("group", { name: "外观" });
    fireEvent.click(within(themeGroup).getByRole("button", { name: "深色" }));
    expect(localStorage.getItem(THEME_STORAGE_KEY)).toBe("dark");
    expect(document.documentElement.dataset.theme).toBe("dark");
  });

  it("进入二级页再返回，回到首页而不是宠物", () => {
    renderSettings("root");

    fireEvent.click(screen.getByRole("button", { name: /宠物页/ }));
    expect(screen.getByRole("heading", { level: 1, name: "宠物页" })).toBeInTheDocument();

    expect(pressBack()).toBe(true);
    expect(useUiStore.getState().settingsRoute).toBe("root");
    expect(screen.getByRole("heading", { level: 1, name: "设置" })).toBeInTheDocument();
  });
});

describe("宠物页（二级）", () => {
  it("声音与震动：AI 音效、震动开关写入宠物设置", async () => {
    renderSettings("pet");

    fireEvent.click(screen.getByRole("switch", { name: "震动" }));
    await waitFor(() => expect(usePetStore.getState().pet.settings.haptics).toBe(false));

    fireEvent.click(screen.getByRole("switch", { name: "AI 音效" }));
    // 默认音效关闭，点一次变 true。
    await waitFor(() => expect(usePetStore.getState().pet.settings.sound).toBe(true));
  });

  it("试听三个按钮可点且不抛错", () => {
    renderSettings("pet");

    for (const name of ["开工", "提问", "完成"]) {
      expect(() => fireEvent.click(screen.getByRole("button", { name }))).not.toThrow();
    }
  });

  it("减少动效三选一写入宠物设置", async () => {
    renderSettings("pet");

    const group = screen.getByRole("group", { name: "减少动效" });
    fireEvent.click(within(group).getByRole("button", { name: "开启" }));
    await waitFor(() => expect(usePetStore.getState().pet.settings.reduceMotion).toBe("on"));

    fireEvent.click(within(group).getByRole("button", { name: "关闭" }));
    await waitFor(() => expect(usePetStore.getState().pet.settings.reduceMotion).toBe("off"));
  });

  it("屏幕常亮关闭后隐藏最长常亮；最长时长与变暗等待可调", async () => {
    renderSettings("pet");

    expect(screen.getByRole("group", { name: "最长常亮" })).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "4 小时" }));
    await waitFor(() => expect(usePetStore.getState().pet.settings.keepAwakeHours).toBe(4));

    const dimGroup = screen.getByRole("group", { name: "无操作自动变暗" });
    fireEvent.click(within(dimGroup).getByRole("button", { name: "10 分钟" }));
    await waitFor(() => expect(usePetStore.getState().pet.settings.dimMinutes).toBe(10));

    fireEvent.click(screen.getByRole("switch", { name: "屏幕常亮" }));
    await waitFor(() => expect(usePetStore.getState().pet.settings.keepAwake).toBe(false));
    expect(screen.queryByRole("group", { name: "最长常亮" })).toBeNull();
  });
});

describe("语音与麦克风（二级）", () => {
  it("电脑遥控默认开着，后台待命跟着出现；关掉遥控后待命一起收起", async () => {
    renderSettings("voice");

    expect(screen.getByRole("switch", { name: "后台待命" })).toBeInTheDocument();
    fireEvent.click(screen.getByRole("switch", { name: "电脑遥控录音" }));
    await waitFor(() => expect(usePetStore.getState().pet.settings.remoteMic).toBe(false));
    expect(usePetStore.getState().pet.settings.remoteMicStandby).toBe(false);
    expect(screen.queryByRole("switch", { name: "后台待命" })).toBeNull();
  });

  it("后台待命缺麦克风权限：给出提示，开关保持关闭", async () => {
    usePetStore.setState((state) => ({
      pet: { ...state.pet, settings: { ...state.pet.settings, remoteMic: true } },
    }));
    vi.mocked(remoteMicPrepare).mockResolvedValueOnce({
      ok: false,
      mic: false,
      notifications: true,
    });
    renderSettings("voice");

    fireEvent.click(screen.getByRole("switch", { name: "后台待命" }));
    await waitFor(() =>
      expect(toast.error).toHaveBeenCalledWith("需要麦克风权限：先在宠物页按一次麦克风授权"),
    );
    expect(usePetStore.getState().pet.settings.remoteMicStandby).toBe(false);
  });

  it("麦克风选择显示当前偏好，点进三级页，返回回到语音与麦克风", () => {
    renderSettings("voice");

    expect(screen.getByText("自动（默认）")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: /麦克风选择（实验）/ }));
    expect(useUiStore.getState().settingsRoute).toBe("mic-probe");
    expect(
      screen.getByRole("heading", { level: 1, name: "麦克风选择（实验）" }),
    ).toBeInTheDocument();

    expect(pressBack()).toBe(true);
    expect(useUiStore.getState().settingsRoute).toBe("voice");
  });
});

describe("备忘录与英语角（二级）", () => {
  it("没有百炼 Key：行里写出原因，点进三级页配对或粘贴", () => {
    renderSettings("memo-words");

    expect(screen.getByText("还没有配置，备忘录和英语角用不了")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: /百炼 Key/ }));
    expect(useUiStore.getState().settingsRoute).toBe("bailian-key");
    expect(screen.getByLabelText("6 位配对码")).toBeInTheDocument();
    expect(screen.getByLabelText("粘贴百炼 API Key")).toBeInTheDocument();

    expect(pressBack()).toBe(true);
    expect(useUiStore.getState().settingsRoute).toBe("memo-words");
  });

  it("已配置时显示脱敏 Key；清除需要再点一次确认", async () => {
    vi.mocked(memoKeyStatus).mockResolvedValue({
      hasKey: true,
      keyMasked: "sk-…abcd",
      paired: true,
      deviceId: "d1",
    });
    renderSettings("bailian-key");

    expect(await screen.findByText("sk-…abcd")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "清除" }));
    expect(screen.getByRole("button", { name: "再点一次" })).toBeInTheDocument();
  });

  it("保留录音开关写入备忘录设置", () => {
    renderSettings("memo-words");

    fireEvent.click(screen.getByRole("switch", { name: "保留录音" }));
    expect(useMemoStore.getState().keepAudio).toBe(false);
  });
});

describe("数据与关于（二级）", () => {
  it("版本、字体与隐私说明都在这一页", async () => {
    renderSettings("about");

    // 测试环境没有 Tauri 原生层，getVersion 失败回落「开发版」。
    expect(await screen.findByText("Sidekick 开发版 · Android")).toBeInTheDocument();
    expect(screen.getByText("HarmonyOS Sans SC（华为，免费商用）")).toBeInTheDocument();
    expect(screen.getByText(/卸载 App 会丢失/)).toBeInTheDocument();
  });

  it("消息通道打开聊天页，层级保持在数据与关于", () => {
    renderSettings("about");

    fireEvent.click(screen.getByRole("button", { name: /消息通道/ }));
    expect(useUiStore.getState().view).toBe("chat");
    expect(useUiStore.getState().settingsRoute).toBe("about");
  });

  it("重置宠物：先二次确认，返回键先收起确认，确认后保留设置并回到数据与关于", async () => {
    usePetStore.setState((state) => ({
      pet: { ...state.pet, settings: { ...state.pet.settings, haptics: false } },
    }));
    renderSettings("about");

    fireEvent.click(screen.getByRole("button", { name: /重置宠物/ }));
    expect(useUiStore.getState().settingsRoute).toBe("reset-pet");

    fireEvent.click(screen.getByRole("button", { name: "重置宠物" }));
    expect(screen.getByText("要重置宠物吗？")).toBeInTheDocument();
    expect(pressBack()).toBe(true);
    expect(screen.queryByText("要重置宠物吗？")).toBeNull();
    expect(useUiStore.getState().settingsRoute).toBe("reset-pet");

    fireEvent.click(screen.getByRole("button", { name: "重置宠物" }));
    fireEvent.click(screen.getByRole("button", { name: "重置" }));
    await waitFor(() => expect(useUiStore.getState().settingsRoute).toBe("about"));
    // 重置只清宠物的心情、精力与见面记录，设置保留。
    expect(usePetStore.getState().pet.settings.haptics).toBe(false);
  });
});

describe("首用清单（二级）", () => {
  it("电脑没报告时第三、四步写「在电脑上完成」；没连上时第一步有去连接", () => {
    useConnectionStore.setState({ status: "disconnected" });
    renderSettings("checklist");

    expect(screen.getAllByText("在电脑上完成")).toHaveLength(2);
    fireEvent.click(screen.getByRole("button", { name: "去连接" }));
    expect(useUiStore.getState().view).toBe("offline");
  });

  it("电脑全部报告完成：四步都显示已完成", () => {
    useFirstUseStore.setState({
      hydrated: true,
      micReady: true,
      dismissed: false,
      desktop: { asrConfigured: true, asrHasKey: true, accessibilityTrusted: true, at: 1 },
    });
    renderSettings("checklist");

    expect(screen.getAllByText("已完成")).toHaveLength(4);
    expect(screen.queryByText("在电脑上完成")).toBeNull();
  });
});

describe("入口与层级（ui-store）", () => {
  it("openSettings 默认回首页；传入层级直接落到三级页", () => {
    useUiStore.setState({ view: "pet", settingsRoute: "about" });

    act(() => useUiStore.getState().openSettings());
    expect(useUiStore.getState().view).toBe("settings");
    expect(useUiStore.getState().settingsRoute).toBe("root");

    act(() => useUiStore.getState().openSettings("bailian-key"));
    expect(useUiStore.getState().settingsRoute).toBe("bailian-key");
  });

  it("离开设置再回来，层级保持在原处", () => {
    useUiStore.setState({ view: "settings", settingsRoute: "voice" });

    act(() => useUiStore.getState().openOffline());
    act(() => useUiStore.getState().closeOffline());
    expect(useUiStore.getState().view).toBe("settings");
    expect(useUiStore.getState().settingsRoute).toBe("voice");
  });
});

describe("全站规则与返回层级", () => {
  it("每一层都是 400 字重，没有 semibold / bold / medium", () => {
    for (const route of SETTINGS_ROUTES) {
      const { container, unmount } = renderSettings(route);
      expect(container.innerHTML, route).not.toMatch(/font-(semibold|bold|medium)/);
      unmount();
    }
  });

  it("返回键逐层回退：三级 → 二级 → 一级；到一级后不处理，交给根页面回宠物", () => {
    renderSettings("bailian-key");

    expect(pressBack()).toBe(true);
    expect(useUiStore.getState().settingsRoute).toBe("memo-words");
    expect(pressBack()).toBe(true);
    expect(useUiStore.getState().settingsRoute).toBe("root");
    expect(pressBack()).toBe(false);
    expect(useUiStore.getState().settingsRoute).toBe("root");
  });
});
