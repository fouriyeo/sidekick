import { describe, expect, it } from "vitest";
import { summarizeNotes } from "./update-notes";

describe("summarizeNotes Release 说明摘要", () => {
  it("跳过标题取第一条正文行，去掉列表前缀", () => {
    expect(summarizeNotes("## Sidekick v2026.12.06\n\n- 新增今天页\n- 修复连接")).toBe(
      "新增今天页",
    );
  });

  it("超长截断加省略号", () => {
    const long = "修复".repeat(50);
    expect(summarizeNotes(long, 10)).toBe(`${"修复".repeat(5)}…`);
  });

  it("空说明与纯标题返回空串", () => {
    expect(summarizeNotes("")).toBe("");
    expect(summarizeNotes("## 只有标题\n# 另一行标题")).toBe("");
  });
});
