import { useCallback, useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { AlwaysOnPage } from "@/mobile/features/always-on/always-on-page";
import { AskingPage } from "@/mobile/features/asking/asking-page";
import { ChatPage } from "@/mobile/features/chat/chat-page";
import { useChatStore } from "@/mobile/features/chat/chat-store";
import { ScanView } from "@/mobile/features/connect/components/scan-view";
import { useConnectionStore } from "@/mobile/features/connect/connection-store";
import { OfflinePage } from "@/mobile/features/connect/offline-page";
import { useFirstUseStore } from "@/mobile/features/first-use/store";
import { MemoPage } from "@/mobile/features/memo/memo-page";
import { useMemoStore } from "@/mobile/features/memo/memo-store";
import { micBusyNow, useMicStore } from "@/mobile/features/mic/mic-store";
import { handleRemoteMicCommand } from "@/mobile/features/mic/remote-mic";
import { PetPage } from "@/mobile/features/pet/pet-page";
import { usePetStore } from "@/mobile/features/pet/pet-store";
import { useKeepAwake } from "@/mobile/features/pet/use-keep-awake";
import { useSessionStore } from "@/mobile/features/sessions/session-store";
import { SettingsPage } from "@/mobile/features/settings/settings-page";
import { UsagePage } from "@/mobile/features/usage/usage-page";
import { useMobileUsageStore } from "@/mobile/features/usage/usage-store";
import { WordsPage } from "@/mobile/features/words/words-page";
import { handleBack } from "@/mobile/system-back";
import { useUiStore } from "@/mobile/ui-store";
import {
  parseDesktopStatus,
  parseFocusResult,
  parseKeyResult,
  parseMessage,
  parseMicMessage,
  parseStatusMessage,
  parseUsageMessage,
} from "@/protocol/messages";
import { parseRemoteMicMessage } from "@/protocol/remote-mic";
import { useMotionPause } from "@/shared/hooks/use-motion-pause";
import {
  disableWebviewHaptics,
  exitApp,
  memoSyncNow,
  remoteMicSetForeground,
  remoteMicStandbyStart,
  remoteMicStandbyStatus,
  remoteMicStandbyStop,
  sendRemoteMicStatus,
  sendStatusRequest,
  subscribeBackButton,
  subscribeChat,
  subscribeConn,
  subscribeMemo,
} from "@/shared/lib/tauri";

/** 根页面「再按一次退出」的确认窗口。 */
const EXIT_HINT_MS = 2000;

/** 录音链路是否占用麦克风（录音中 AI 提示音/触感静音）。 */
function micListeningNow(): boolean {
  const phase = useMicStore.getState().phase;
  return phase === "arming" || phase === "listening" || phase === "processing";
}

/** 连接中/重连成功、回前台时向电脑要一次当前 AI 状态快照。 */
function requestStatusIfConnected(): void {
  if (useConnectionStore.getState().status === "connected") {
    console.info("[pet-hook] request status snapshot");
    void sendStatusRequest().catch(() => undefined);
  }
}

/** 手机根：宠物页 + 设置/聊天/等你决定/连接二级页；没有底部 tab。 */
export function MobileApp() {
  const append = useChatStore((state) => state.append);
  const bootstrap = useConnectionStore((state) => state.bootstrap);
  const setOnline = useConnectionStore((state) => state.setOnline);
  const view = useUiStore((state) => state.view);
  const scanOpen = useUiStore((state) => state.scanOpen);
  /** 稳定引用：内联箭头会让扫码页每次根组件重渲染都重启相机（见 scan-view 的注释）。 */
  const closeScan = useCallback(() => useUiStore.getState().setScanOpen(false), []);
  const keepAwake = usePetStore((state) => state.pet.settings.keepAwake);
  const keepAwakeHours = usePetStore((state) => state.pet.settings.keepAwakeHours);
  const keepAwakeMs = keepAwakeHours > 0 ? keepAwakeHours * 60 * 60 * 1000 : null;

  useMotionPause();

  // 屏幕常亮只在宠物页（含变暗层）生效；聊天/设置与后台释放。
  // 常亮默认最多 2 小时，到点释放，避免放桌边整夜耗电（设置页可调，0 = 不限）。
  useKeepAwake(keepAwake && view === "pet", keepAwakeMs);

  // 触感统一由 App 管：先关掉 WebView 自带的长按震动（文本选择/上下文菜单），
  // 再按需用原生 `haptic` 命令触发；失败静默降级，不影响界面。
  useEffect(() => {
    void disableWebviewHaptics().catch(() => undefined);
  }, []);

  // 电脑遥控开关：连上电脑时上报一次，开关/待命/所在页面/前后台变化时同步给桌面路由器。
  const remoteMicEnabled = usePetStore((state) => state.pet.settings.remoteMic);
  const remoteMicStandby = usePetStore((state) => state.pet.settings.remoteMicStandby);
  const connectionStatus = useConnectionStore((state) => state.status);
  const standbyActiveRef = useRef(false);

  // 后台待命：连上电脑 + 两个开关都开时启动 FGS；关开关/断开时停。
  // 启动后再查一次真实状态上报给电脑，避免「设置开了但权限没给」被误判成可遥控。
  useEffect(() => {
    if (connectionStatus !== "connected") return;
    let cancelled = false;
    void (async () => {
      const wanted = remoteMicEnabled && remoteMicStandby;
      if (wanted) {
        const result = await remoteMicStandbyStart().catch(() => null);
        standbyActiveRef.current = Boolean(result?.ok);
      } else if (standbyActiveRef.current) {
        await remoteMicStandbyStop().catch(() => undefined);
        standbyActiveRef.current = false;
      }
      const status = await remoteMicStandbyStatus().catch(() => null);
      if (cancelled) return;
      const standby = Boolean(status?.standby);
      standbyActiveRef.current = standby;
      const onPetPage = useUiStore.getState().view === "pet";
      const ready = remoteMicEnabled && (standby || (!document.hidden && onPetPage));
      await sendRemoteMicStatus(remoteMicEnabled, standby, ready).catch(() => undefined);
    })();
    return () => {
      cancelled = true;
    };
  }, [connectionStatus, remoteMicEnabled, remoteMicStandby]);

  // 页面切换（离开或回到宠物页）：未开后台待命时实时刷新 ready，桌面 0ms 切换本机麦。
  useEffect(() => {
    if (connectionStatus !== "connected") return;
    const standby = standbyActiveRef.current;
    const ready = remoteMicEnabled && (standby || (!document.hidden && view === "pet"));
    void sendRemoteMicStatus(remoteMicEnabled, standby, ready).catch(() => undefined);
  }, [connectionStatus, remoteMicEnabled, view]);

  // 告诉原生层前台/后台：后台且未待命时直接回 standby_off，并同步 ready=false。
  useEffect(() => {
    void remoteMicSetForeground(!document.hidden).catch(() => undefined);
    const onVisibility = () => {
      const visible = !document.hidden;
      void remoteMicSetForeground(visible).catch(() => undefined);
      const settings = usePetStore.getState().pet.settings;
      const connected = useConnectionStore.getState().status === "connected";
      if (!connected) return;
      if (!visible) {
        const standby = standbyActiveRef.current;
        void sendRemoteMicStatus(settings.remoteMic, standby, settings.remoteMic && standby).catch(
          () => undefined,
        );
        return;
      }
      if (settings.remoteMic && settings.remoteMicStandby) {
        // 服务可能被系统回收；回前台补一次启动，再上报真实 standby。
        void (async () => {
          await remoteMicStandbyStart().catch(() => undefined);
          const status = await remoteMicStandbyStatus().catch(() => null);
          const standby = Boolean(status?.standby);
          standbyActiveRef.current = standby;
          const onPetPage = useUiStore.getState().view === "pet";
          const ready = standby || onPetPage;
          await sendRemoteMicStatus(true, standby, ready).catch(() => undefined);
        })();
      } else {
        const onPetPage = useUiStore.getState().view === "pet";
        void sendRemoteMicStatus(settings.remoteMic, false, settings.remoteMic && onPetPage).catch(
          () => undefined,
        );
      }
    };
    document.addEventListener("visibilitychange", onVisibility);
    return () => document.removeEventListener("visibilitychange", onVisibility);
  }, []);

  // 宠物页之外的页面把 overlayOpen 置 true：AI 音效/触感只在宠物页前台响。
  useEffect(() => {
    usePetStore.getState().dispatch({ type: "OVERLAY", now: Date.now(), open: view !== "pet" });
  }, [view]);

  // 根页面返回键：第一次提示「再按一次退出」，2 秒内第二次才真正退出。
  const [exitHintVisible, setExitHintVisible] = useState(false);
  const exitArmedRef = useRef(false);
  const exitHintTimerRef = useRef<number | null>(null);

  const clearExitHint = useCallback(() => {
    exitArmedRef.current = false;
    setExitHintVisible(false);
    if (exitHintTimerRef.current !== null) {
      window.clearTimeout(exitHintTimerRef.current);
      exitHintTimerRef.current = null;
    }
  }, []);

  const armExitHint = useCallback(() => {
    exitArmedRef.current = true;
    setExitHintVisible(true);
    if (exitHintTimerRef.current !== null) window.clearTimeout(exitHintTimerRef.current);
    exitHintTimerRef.current = window.setTimeout(() => {
      exitHintTimerRef.current = null;
      exitArmedRef.current = false;
      setExitHintVisible(false);
    }, EXIT_HINT_MS);
  }, []);

  // App 启动时注册唯一的返回键监听；页面内弹层/确认态先由返回栈消费。
  // 返回层级：scan → 上一页；设置内逐级回退（由返回栈先消费，见 SettingsPage）；
  // chat（消息通道）→ 设置；usage/asking/memo/words → pet；offline → 上一页；
  // 根页面 pet 走「再按一次退出」。
  const onSystemBack = useCallback(() => {
    if (micBusyNow()) return;

    const ui = useUiStore.getState();
    if (ui.scanOpen) {
      ui.setScanOpen(false);
      clearExitHint();
      return;
    }

    if (handleBack()) {
      clearExitHint();
      return;
    }

    if (ui.view !== "pet") {
      switch (ui.view) {
        case "chat":
          // 消息通道只从「设置 › 数据与关于」进入：返回回到设置，层级保持不变。
          ui.setView("settings");
          break;
        case "settings":
        case "asking":
        case "usage":
        case "memo":
        case "words":
        case "always-on":
          ui.setView("pet");
          break;
        case "offline":
          ui.closeOffline();
          break;
      }
      clearExitHint();
      return;
    }

    if (exitArmedRef.current) {
      void exitApp().catch((error: unknown) => {
        console.warn("[back] 退出失败，保持在前台：", error);
      });
      return;
    }

    armExitHint();
  }, [armExitHint, clearExitHint]);

  useEffect(() => subscribeBackButton(() => onSystemBack()), [onSystemBack]);

  // 离开根页面后立刻收起退出提示，避免提示和当前界面错位。
  useEffect(() => {
    if (view !== "pet") clearExitHint();
  }, [clearExitHint, view]);

  // 卸载时只清计时器，不再 setState。
  useEffect(
    () => () => {
      if (exitHintTimerRef.current !== null) {
        window.clearTimeout(exitHintTimerRef.current);
        exitHintTimerRef.current = null;
      }
      exitArmedRef.current = false;
    },
    [],
  );

  // 启动即自动搜索电脑；搜索不到进入自动重连。企业网等广播被丢弃的网络下发现会恒为 0 台，
  // 用户可在连接页扫码或手动输入地址。
  useEffect(() => {
    void bootstrap().catch((error: unknown) => {
      console.warn("[app] 启动自动连接失败：", error);
    });
  }, [bootstrap]);

  // 会话清除标记与首用清单只存在本机；水合完成前列表不渲染，避免闪一下旧状态。
  useEffect(() => {
    void useSessionStore
      .getState()
      .hydrate()
      .catch((error: unknown) => {
        console.warn("[app] 读取本地清除标记失败：", error);
      });
    useFirstUseStore.getState().hydrate();
  }, []);

  // App 切后台时暂停自动重连排期，回前台立即重试一次（熄屏期间计时器会被系统冻结）。
  useEffect(() => {
    const onVisibilityChange = () => {
      const connection = useConnectionStore.getState();
      if (document.hidden) {
        connection.pauseRetry();
        return;
      }

      connection.resumeRetry();
      // 回前台补一次状态快照；过期的 completed 会被 ai-status 的时钟检查忽略。
      requestStatusIfConnected();
      // 备忘录：熄屏期间可能有未同步条目，回前台补一次。
      void memoSyncNow().catch(() => undefined);
      // 顶栏的「今天」数字也补一次：熄屏期间账本可能已经变了。
      if (useConnectionStore.getState().status === "connected") {
        useMobileUsageStore.getState().requestToday();
      }
      if (useUiStore.getState().view === "usage") {
        useMobileUsageStore.getState().request();
      }
    };

    document.addEventListener("visibilitychange", onVisibilityChange);
    return () => document.removeEventListener("visibilitychange", onVisibilityChange);
  }, []);

  useEffect(() => {
    const unsubscribeChat = subscribeChat((raw) => {
      // 电脑侧真实配置状态：只驱动首用清单 ③④，不进入聊天记录。
      const desktopStatus = parseDesktopStatus(raw);
      if (desktopStatus) {
        useFirstUseStore.getState().applyDesktopStatus(desktopStatus);
        return;
      }

      const focusResult = parseFocusResult(raw);
      if (focusResult) {
        useSessionStore.getState().handleFocusResult(focusResult);
        return;
      }

      // 结果卡片「回车/清空」的回包：只驱动卡片提示，不进聊天记录。
      const keyResult = parseKeyResult(raw);
      if (keyResult) {
        useMicStore.getState().handleKeyResult(keyResult);
        return;
      }

      // 用量快照只驱动「设置 › 用量」，不进入聊天记录。
      const usage = parseUsageMessage(raw);
      if (usage) {
        useMobileUsageStore.getState().apply(usage.data);
        return;
      }

      // AI 状态要先于聊天解析：它不进入聊天记录，只驱动宠物四态与会话列表。
      const status = parseStatusMessage(raw);
      if (status) {
        console.info(
          `[pet-hook] recv state=${status.state} sessions=${status.sessions} list=${status.sessionList?.length ?? 0} resume=${status.resume ?? "-"}`,
        );
        useSessionStore.getState().apply(status.sessionList ?? []);
        usePetStore.getState().applyAiStatus(status, {
          now: Date.now(),
          micListening: micListeningNow(),
        });
        return;
      }
      if (raw.includes('"type":"status"')) {
        console.warn(`[pet-hook] status parse failed len=${raw.length}`);
      }

      // 电脑快捷键遥控（命令不进聊天记录；手机侧回执/上报都由 remote-mic 统一处理）。
      const remoteMessage = parseRemoteMicMessage(raw);
      if (remoteMessage) {
        if (remoteMessage.type === "mic.remote") {
          void handleRemoteMicCommand(remoteMessage).catch(() => undefined);
        }
        return;
      }

      const micMessage = parseMicMessage(raw);
      if (micMessage) {
        const store = useMicStore.getState();
        if (micMessage.type === "mic.result") {
          store.handleResult(micMessage);
        } else if (micMessage.type === "mic.ready") {
          store.handleReady(micMessage);
          // 第一次成功录到音频：首用清单的麦克风步骤由本机状态确认。
          useFirstUseStore.getState().markMicReady();
        } else if (micMessage.type === "mic.partial") store.handlePartial(micMessage);
        else if (micMessage.type === "mic.state") store.handleState(micMessage);
        else if (micMessage.type === "mic.cancel") store.handleCancel(micMessage);
        else if (micMessage.type === "mic.error") store.handleError(micMessage);
        return;
      }

      const parsed = parseMessage(raw, "phone");
      if (parsed) append(parsed.kind, parsed.text);
    });
    const unsubscribeConn = subscribeConn((event) => {
      setOnline(event.online);
      if (event.online) {
        requestStatusIfConnected();
        // 备忘录镜像：连上电脑后补一次同步（未配对时 Rust 侧静默返回）。
        void memoSyncNow().catch(() => undefined);
        // 顶栏「今天」数字：连上后静默拉一次，断连期间不请求。
        useMobileUsageStore.getState().requestToday();
        // 用量页打开时补拉一次；其它页面不主动请求，避免无谓广播。
        if (useUiStore.getState().view === "usage") {
          useMobileUsageStore.getState().request();
        }
      }
      // 断连时保留最后一次会话快照（会话卡继续显示最后状态），不清空列表。
    });

    return () => {
      unsubscribeChat();
      unsubscribeConn();
    };
  }, [append, setOnline]);

  // 备忘录管道事件：录音完成 / 转写进度 / Key 变化都只刷新本地数据。
  useEffect(
    () =>
      subscribeMemo((event) => {
        useMemoStore.getState().applyEvent(event);
        if (event.kind === "key" && event.message === "paired") {
          toast.success("已配对，Key 已保存");
        } else if (event.kind === "error" && event.message) {
          toast.error(event.message);
        }
      }),
    [],
  );

  return (
    <>
      {view === "pet" && <PetPage />}
      {view === "settings" && <SettingsPage />}
      {view === "memo" && <MemoPage />}
      {view === "always-on" && <AlwaysOnPage />}
      {view === "words" && <WordsPage />}
      {view === "usage" && <UsagePage />}
      {view === "chat" && <ChatPage />}
      {view === "asking" && <AskingPage />}
      {view === "offline" && <OfflinePage />}
      <ScanView open={scanOpen} onClose={closeScan} />
      {exitHintVisible && (
        <div
          role="status"
          aria-live="polite"
          className="pointer-events-none fixed bottom-[calc(env(safe-area-inset-bottom)+150px)] left-0 right-0 z-50 mx-auto w-fit rounded-full bg-foreground px-4 py-2 text-sm font-medium text-background"
        >
          再按一次退出
        </div>
      )}
    </>
  );
}
