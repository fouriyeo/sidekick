import { create } from "zustand";
import {
  armVoiceprintEnroll,
  cancelVoiceprintEnroll,
  deleteVoiceprint,
  getVoiceprintStatus,
  normalizeError,
  setVoiceprintEnabled,
  setVoiceprintThreshold,
  type VoiceprintStatus,
} from "@/shared/lib/tauri";

type VoiceprintState = {
  status: VoiceprintStatus | null;
  loading: boolean;
  busy: boolean;
  error: string | null;
  load: () => Promise<void>;
  arm: () => Promise<void>;
  cancel: () => Promise<void>;
  setEnabled: (enabled: boolean) => Promise<void>;
  setThreshold: (threshold: number) => Promise<void>;
  remove: () => Promise<void>;
  applyStatus: (status: VoiceprintStatus) => void;
};

export const useVoiceprintStore = create<VoiceprintState>((set, get) => ({
  status: null,
  loading: false,
  busy: false,
  error: null,

  load: async () => {
    set({ loading: true, error: null });
    try {
      const status = await getVoiceprintStatus();
      set({ status, loading: false });
    } catch (error) {
      set({ loading: false, error: normalizeError(error) });
    }
  },

  arm: async () => {
    set({ busy: true, error: null });
    try {
      const status = await armVoiceprintEnroll(3);
      set({ status, busy: false });
    } catch (error) {
      set({ busy: false, error: normalizeError(error) });
    }
  },

  cancel: async () => {
    set({ busy: true, error: null });
    try {
      const status = await cancelVoiceprintEnroll();
      set({ status, busy: false });
    } catch (error) {
      set({ busy: false, error: normalizeError(error) });
    }
  },

  setEnabled: async (enabled) => {
    set({ busy: true, error: null });
    try {
      const status = await setVoiceprintEnabled(enabled);
      set({ status, busy: false });
    } catch (error) {
      set({ busy: false, error: normalizeError(error) });
    }
  },

  setThreshold: async (threshold) => {
    const current = get().status;
    if (!current) return;
    set({ status: { ...current, threshold }, error: null });
    try {
      const status = await setVoiceprintThreshold(threshold);
      set({ status });
    } catch (error) {
      set({ error: normalizeError(error) });
    }
  },

  remove: async () => {
    set({ busy: true, error: null });
    try {
      const status = await deleteVoiceprint();
      set({ status, busy: false });
    } catch (error) {
      set({ busy: false, error: normalizeError(error) });
    }
  },

  applyStatus: (status) => set({ status }),
}));
