import { create } from "zustand";

const STORAGE_KEY = "sidekick:today:privacy";

type PrivacyState = {
  on: boolean;
  init: () => void;
  toggle: () => void;
  set: (on: boolean) => void;
};

function read(): boolean {
  try {
    return window.localStorage.getItem(STORAGE_KEY) === "1";
  } catch {
    return false;
  }
}

function write(on: boolean): void {
  try {
    window.localStorage.setItem(STORAGE_KEY, on ? "1" : "0");
  } catch {
    /* localStorage 不可用时只影响记忆，不影响本次遮罩 */
  }
}

/** 「今天」页的隐私遮罩：开启时不渲染正文，只给占位块。 */
export const useTodayPrivacyStore = create<PrivacyState>((set) => ({
  on: false,
  init: () => set({ on: read() }),
  toggle: () =>
    set((state) => {
      const on = !state.on;
      write(on);
      return { on };
    }),
  set: (on) => {
    write(on);
    set({ on });
  },
}));
