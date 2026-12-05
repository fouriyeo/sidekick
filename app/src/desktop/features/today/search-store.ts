import { create } from "zustand";

type SearchState = {
  open: boolean;
  openSearch: () => void;
  closeSearch: () => void;
};

/** ⌘K 面板的开关；按钮和全局快捷键共用。 */
export const useSearchStore = create<SearchState>((set) => ({
  open: false,
  openSearch: () => set({ open: true }),
  closeSearch: () => set({ open: false }),
}));
