import { create } from "zustand";
import {
  getPolishStatus,
  normalizeError,
  type PolishMode,
  type PolishStatus,
  type PolishTestResult,
  savePolish,
  testPolish,
} from "@/shared/lib/tauri";

export const DEFAULT_POLISH_MODEL = "qwen3.8-flash";
export const DEFAULT_POLISH_TEST_TEXT = "帮我把这段代码改成异步，fetch 失败的时候要 toast 提示。";

export type PolishDraft = {
  enabled: boolean;
  mode: PolishMode;
  model: string;
  extraPrompt: string;
  consent: boolean;
};

type PolishState = {
  status: PolishStatus | null;
  draft: PolishDraft | null;
  loading: boolean;
  saving: boolean;
  error: string | null;
  savedNotice: string | null;
  testText: string;
  testing: boolean;
  testResult: PolishTestResult | null;
  testError: string | null;
  load: () => Promise<void>;
  setDraft: (patch: Partial<PolishDraft>) => void;
  setTestText: (text: string) => void;
  runTest: () => Promise<void>;
  save: () => Promise<void>;
  reset: () => void;
};

function draftFromStatus(status: PolishStatus): PolishDraft {
  // 旧版「自定义」是替换方案；迁移成「通顺 + 额外要求」，避免两套说明重复。
  const legacyCustom = status.settings.mode === "custom";
  const legacyExtra = status.settings.customPrompt.replace(/\{\{text\}\}/g, "").trim();
  return {
    enabled: status.settings.enabled,
    mode: legacyCustom ? "smooth" : status.settings.mode,
    model: status.settings.model || DEFAULT_POLISH_MODEL,
    extraPrompt: status.settings.extraPrompt || legacyExtra,
    consent: status.settings.consent.granted,
  };
}

export function validatePolishDraft(draft: PolishDraft): string | null {
  if (draft.enabled && !draft.consent) {
    return "先勾选同意，再开启整理。";
  }
  if (!draft.model.trim()) {
    return "请选择一个模型，或填一个百炼模型 ID。";
  }
  if (Array.from(draft.model.trim()).length > 64) {
    return "模型 ID 不能超过 64 个字符。";
  }
  if (Array.from(draft.extraPrompt.trim()).length > 300) {
    return "额外要求不能超过 300 字。";
  }
  if (draft.extraPrompt.includes("{{text}}")) {
    return "额外要求不用写 {{text}}，原文会自动带入。";
  }
  return null;
}

const initialState = {
  status: null,
  draft: null,
  loading: false,
  saving: false,
  error: null,
  savedNotice: null,
  testText: DEFAULT_POLISH_TEST_TEXT,
  testing: false,
  testResult: null,
  testError: null,
};

export const usePolishStore = create<PolishState>((set, get) => ({
  ...initialState,

  load: async () => {
    set({ loading: true, error: null });
    try {
      const status = await getPolishStatus();
      set({ status, draft: draftFromStatus(status), loading: false });
    } catch (cause) {
      set({ loading: false, error: `读取整理配置失败：${normalizeError(cause)}` });
    }
  },

  setDraft: (patch) => {
    const { draft } = get();
    if (!draft) return;
    set({
      draft: { ...draft, ...patch },
      error: null,
      savedNotice: null,
    });
  },

  setTestText: (testText) => set({ testText, testResult: null, testError: null }),

  runTest: async () => {
    const { draft, testText } = get();
    if (!draft) return;
    const problem = validatePolishDraft(draft);
    if (problem) {
      set({ testError: problem, testResult: null });
      return;
    }
    if (!draft.consent) {
      set({ testError: "先勾选同意，再试一句。", testResult: null });
      return;
    }
    set({ testing: true, testError: null, testResult: null });
    try {
      const result = await testPolish({
        text: testText,
        mode: draft.mode,
        model: draft.model.trim(),
        customPrompt: "",
        extraPrompt: draft.extraPrompt,
        consent: draft.consent,
      });
      set({ testing: false, testResult: result, testError: null });
    } catch (cause) {
      set({ testing: false, testError: `测试失败：${normalizeError(cause)}` });
    }
  },

  save: async () => {
    const { draft } = get();
    if (!draft) return;
    const problem = validatePolishDraft(draft);
    if (problem) {
      set({ error: problem, savedNotice: null });
      return;
    }
    set({ saving: true, error: null, savedNotice: null });
    try {
      const saved = await savePolish({
        enabled: draft.enabled,
        mode: draft.mode,
        model: draft.model.trim(),
        customPrompt: "",
        extraPrompt: draft.extraPrompt,
        consent: draft.consent,
      });
      set({
        status: saved,
        draft: draftFromStatus(saved),
        saving: false,
        savedNotice: "已保存",
      });
    } catch (cause) {
      set({ saving: false, error: `保存失败：${normalizeError(cause)}` });
    }
  },

  reset: () => set({ ...initialState }),
}));
