import { create } from "zustand";
import type { AlwaysOnHome } from "@/protocol/always-on";
import {
  alwaysOnDelete,
  alwaysOnHome,
  alwaysOnPause,
  alwaysOnPrepare,
  alwaysOnResume,
  alwaysOnStart,
  alwaysOnStop,
  alwaysOnTranscribe,
  alwaysOnVoiceprintAnalyze,
  alwaysOnVoiceprintEnroll,
  normalizeError,
} from "@/shared/lib/tauri";

type BusyAction =
  | "start"
  | "pause"
  | "resume"
  | "stop"
  | "transcribe"
  | "delete"
  | "voiceprint"
  | null;

type AlwaysOnStore = {
  home: AlwaysOnHome | null;
  loading: boolean;
  fetching: boolean;
  busy: BusyAction;
  error: string | null;
  fetchHome: (silent?: boolean) => Promise<void>;
  start: () => Promise<boolean>;
  pause: () => Promise<boolean>;
  resume: () => Promise<boolean>;
  stop: () => Promise<boolean>;
  transcribe: (chunkIds: string[], force?: boolean) => Promise<number>;
  remove: (chunkIds: string[]) => Promise<number>;
  enrollVoiceprint: () => Promise<number>;
  analyzeVoiceprint: (chunkIds: string[]) => Promise<number>;
  clearError: () => void;
};

/** 语音输入/备忘录等原生录音的互斥检查用；录音会话（含暂停）期间为 true。 */
export function alwaysOnBusyNow(): boolean {
  const state = useAlwaysOnStore.getState().home?.live.state;
  return state === "recording" || state === "paused";
}

export const useAlwaysOnStore = create<AlwaysOnStore>((set, get) => ({
  home: null,
  loading: false,
  fetching: false,
  busy: null,
  error: null,

  fetchHome: async (silent = false) => {
    if (get().fetching) return;
    set({ fetching: true, loading: !silent && get().home === null });
    try {
      const home = await alwaysOnHome();
      set({ home });
    } catch (error) {
      // 轮询失败不把已有页面清空；只在还没有任何数据时给出错误提示。
      if (get().home === null) set({ error: normalizeError(error) });
    } finally {
      set({ fetching: false, loading: false });
    }
  },

  start: async () => {
    if (get().busy) return false;
    set({ busy: "start", error: null });
    try {
      const prep = await alwaysOnPrepare();
      if (!prep.ok) {
        throw new Error(
          !prep.mic
            ? "需要麦克风权限：请在系统设置中允许 Sidekick 使用麦克风"
            : "需要通知权限：全天录音必须显示常驻通知，请在系统设置中允许",
        );
      }
      await alwaysOnStart();
      await get().fetchHome(true);
      return true;
    } catch (error) {
      set({ error: normalizeError(error), busy: null });
      return false;
    } finally {
      set({ busy: null });
    }
  },

  pause: async () => {
    if (get().busy) return false;
    set({ busy: "pause", error: null });
    try {
      await alwaysOnPause();
      await get().fetchHome(true);
      return true;
    } catch (error) {
      set({ error: normalizeError(error), busy: null });
      return false;
    } finally {
      set({ busy: null });
    }
  },

  resume: async () => {
    if (get().busy) return false;
    set({ busy: "resume", error: null });
    try {
      await alwaysOnResume();
      await get().fetchHome(true);
      return true;
    } catch (error) {
      set({ error: normalizeError(error), busy: null });
      return false;
    } finally {
      set({ busy: null });
    }
  },

  stop: async () => {
    if (get().busy) return false;
    set({ busy: "stop", error: null });
    try {
      await alwaysOnStop();
      await get().fetchHome(true);
      return true;
    } catch (error) {
      set({ error: normalizeError(error), busy: null });
      return false;
    } finally {
      set({ busy: null });
    }
  },

  transcribe: async (chunkIds, force = false) => {
    if (get().busy || chunkIds.length === 0) return 0;
    set({ busy: "transcribe", error: null });
    try {
      const count = await alwaysOnTranscribe(chunkIds, force);
      await get().fetchHome(true);
      return count;
    } catch (error) {
      set({ error: normalizeError(error), busy: null });
      return 0;
    } finally {
      set({ busy: null });
    }
  },

  remove: async (chunkIds) => {
    if (get().busy || chunkIds.length === 0) return 0;
    set({ busy: "delete", error: null });
    try {
      const count = await alwaysOnDelete(chunkIds);
      await get().fetchHome(true);
      return count;
    } catch (error) {
      set({ error: normalizeError(error), busy: null });
      return 0;
    } finally {
      set({ busy: null });
    }
  },

  enrollVoiceprint: async () => {
    if (get().busy) return 0;
    set({ busy: "voiceprint", error: null });
    try {
      const result = await alwaysOnVoiceprintEnroll();
      await get().fetchHome(true);
      return result.enrolled;
    } catch (error) {
      set({ error: normalizeError(error), busy: null });
      return 0;
    } finally {
      set({ busy: null });
    }
  },

  analyzeVoiceprint: async (chunkIds) => {
    if (get().busy) return 0;
    set({ busy: "voiceprint", error: null });
    try {
      const count = await alwaysOnVoiceprintAnalyze(chunkIds);
      await get().fetchHome(true);
      return count;
    } catch (error) {
      set({ error: normalizeError(error), busy: null });
      return 0;
    } finally {
      set({ busy: null });
    }
  },

  clearError: () => set({ error: null }),
}));
