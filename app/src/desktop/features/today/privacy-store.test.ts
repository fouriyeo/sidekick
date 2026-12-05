import { beforeEach, describe, expect, it } from "vitest";
import { useTodayPrivacyStore } from "./privacy-store";

describe("今天页隐私 store", () => {
  beforeEach(() => {
    window.localStorage.clear();
    useTodayPrivacyStore.setState({ on: false });
  });

  it("init 读取 localStorage；toggle 写入", () => {
    window.localStorage.setItem("sidekick:today:privacy", "1");
    useTodayPrivacyStore.getState().init();
    expect(useTodayPrivacyStore.getState().on).toBe(true);

    useTodayPrivacyStore.getState().toggle();
    expect(useTodayPrivacyStore.getState().on).toBe(false);
    expect(window.localStorage.getItem("sidekick:today:privacy")).toBe("0");
  });
});
