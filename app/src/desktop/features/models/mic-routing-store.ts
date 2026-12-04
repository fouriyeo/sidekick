import { create } from "zustand";
import {
  getMicRoutingStatus,
  type MicRoutingConfig,
  type MicRoutingStatus,
  normalizeError,
  openMicPermissionSettings,
  requestMicPermission,
  saveMicRouting,
} from "@/shared/lib/tauri";

type MicRoutingState = {
  status: MicRoutingStatus | null;
  loading: boolean;
  saving: boolean;
  error: string | null;
  load: () => Promise<void>;
  applyEvent: (status: MicRoutingStatus) => void;
  save: (config: MicRoutingConfig) => Promise<void>;
  requestPermission: () => Promise<void>;
  openPermissionSettings: () => Promise<void>;
  reset: () => void;
};

/** 语音页「麦克风输入」状态；后端 ~/.sidekick/mic-routing.json 为唯一事实源。 */
export const useMicRoutingStore = create<MicRoutingState>((set) => ({
  status: null,
  loading: false,
  saving: false,
  error: null,

  load: async () => {
    set({ loading: true });
    try {
      const status = await getMicRoutingStatus();
      set({ status, error: null });
    } catch (cause) {
      set({ error: normalizeError(cause) });
    } finally {
      set({ loading: false });
    }
  },

  applyEvent: (status) => {
    set({ status, error: null });
  },

  save: async (config) => {
    set({ saving: true });
    try {
      const status = await saveMicRouting(config);
      set({ status, error: null });
    } catch (cause) {
      set({ error: normalizeError(cause) });
    } finally {
      set({ saving: false });
    }
  },

  requestPermission: async () => {
    try {
      await requestMicPermission();
    } catch (cause) {
      set({ error: normalizeError(cause) });
    }
  },

  openPermissionSettings: async () => {
    try {
      await openMicPermissionSettings();
    } catch (cause) {
      set({ error: normalizeError(cause) });
    }
  },

  reset: () => set({ status: null, loading: false, saving: false, error: null }),
}));
