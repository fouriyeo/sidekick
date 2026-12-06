import { describe, expect, it } from "vitest";
import { validatePolishDraft } from "./polish-store";

const BASE = {
  enabled: false,
  mode: "smooth" as const,
  model: "qwen3.8-flash",
  extraPrompt: "",
  consent: false,
};

describe("语音整理表单校验", () => {
  it("关闭时不需要同意", () => {
    expect(validatePolishDraft(BASE)).toBeNull();
  });

  it("开启但没有同意时拦下", () => {
    expect(validatePolishDraft({ ...BASE, enabled: true })).toContain("同意");
  });

  it("模型不能为空", () => {
    expect(validatePolishDraft({ ...BASE, enabled: true, consent: true, model: "" })).toContain(
      "模型",
    );
  });

  it("额外要求不能超过 300 字", () => {
    expect(
      validatePolishDraft({ ...BASE, enabled: true, consent: true, extraPrompt: "好".repeat(301) }),
    ).toContain("300");
  });

  it("额外要求不需要 {{text}}，写了反而拦下", () => {
    expect(
      validatePolishDraft({
        ...BASE,
        enabled: true,
        consent: true,
        extraPrompt: "保留代码：{{text}}",
      }),
    ).toContain("{{text}}");
  });
});
