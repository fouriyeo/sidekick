import { create } from "zustand";
import {
  clearPolishUsageStats,
  getPolishUsageStats,
  normalizeError,
  type PolishUsageStats,
} from "@/shared/lib/tauri";

type PolishUsageState = {
  stats: PolishUsageStats | null;
  loading: boolean;
  clearing: boolean;
  error: string | null;
  load: () => Promise<void>;
  clear: () => Promise<void>;
};

const initialState = {
  stats: null,
  loading: false,
  clearing: false,
  error: null,
};

export const usePolishUsageStore = create<PolishUsageState>((set) => ({
  ...initialState,

  load: async () => {
    set({ loading: true, error: null });
    try {
      set({ stats: await getPolishUsageStats(), loading: false });
    } catch (cause) {
      set({ loading: false, error: `读取整理用量失败：${normalizeError(cause)}` });
    }
  },

  clear: async () => {
    set({ clearing: true, error: null });
    try {
      set({ stats: await clearPolishUsageStats(), clearing: false });
    } catch (cause) {
      set({ clearing: false, error: `清空整理用量失败：${normalizeError(cause)}` });
    }
  },
}));
