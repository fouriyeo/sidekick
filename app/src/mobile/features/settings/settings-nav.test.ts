import { describe, expect, it } from "vitest";
import {
  parseSettingsRoute,
  SETTINGS_ROUTES,
  type SettingsRoute,
  settingsParentOf,
} from "./settings-nav";

describe("设置层级表", () => {
  it("只有 root 没有上一级，其余每一页都挂在一个已登记的父页下", () => {
    expect(settingsParentOf("root")).toBeNull();
    for (const route of SETTINGS_ROUTES.filter((item) => item !== "root")) {
      const parent = settingsParentOf(route);
      expect(parent, `${route} 缺少上一级`).not.toBeNull();
      expect(SETTINGS_ROUTES).toContain(parent);
    }
  });

  it("任何一页沿上一级走都能回到 root，且不会成环", () => {
    for (const start of SETTINGS_ROUTES) {
      let current: SettingsRoute | null = start;
      let steps = 0;
      while (current !== null && current !== "root") {
        current = settingsParentOf(current);
        steps += 1;
        expect(steps, `${start} 回退超过层数`).toBeLessThanOrEqual(SETTINGS_ROUTES.length);
      }
      expect(current).toBe("root");
    }
  });

  it("三级页的父页是对应的二级页：麦克风选择 → 语音与麦克风，百炼 Key → 备忘录与英语角，重置 → 数据与关于", () => {
    expect(settingsParentOf("mic-probe")).toBe("voice");
    expect(settingsParentOf("bailian-key")).toBe("memo-words");
    expect(settingsParentOf("reset-pet")).toBe("about");
  });

  it("非法的调试路由参数回落到 root", () => {
    expect(parseSettingsRoute("bailian-key")).toBe("bailian-key");
    expect(parseSettingsRoute("nope")).toBe("root");
    expect(parseSettingsRoute(null)).toBe("root");
    expect(parseSettingsRoute("")).toBe("root");
  });
});
