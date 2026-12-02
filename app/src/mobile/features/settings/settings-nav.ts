/**
 * 手机设置页的层级表（D151）。
 *
 * - 一级 `root`：「设置」首页，只放 6 行入口（首用清单 / 连接 / 宠物页 / 语音与麦克风 /
 *   备忘录与英语角 / 数据与关于）和外观卡片；
 * - 二级：按功能分组的页面，第一句话写清「这里管什么」；
 * - 三级：需要单独说明或单独操作的小页（百炼 Key、麦克风选择、重置宠物）。
 *
 * 页头返回与系统返回键都按 `parent` 逐级回退，回到 `root` 后由根页面回宠物。
 * 这里只登记语义（不碰 React），ui-store 与测试直接使用。
 */
export const SETTINGS_ROUTES = [
  "root",
  "checklist",
  "pet",
  "voice",
  "mic-probe",
  "memo-words",
  "bailian-key",
  "about",
  "reset-pet",
] as const;

export type SettingsRoute = (typeof SETTINGS_ROUTES)[number];

const PARENT: Record<SettingsRoute, SettingsRoute | null> = {
  root: null,
  checklist: "root",
  pet: "root",
  voice: "root",
  "mic-probe": "voice",
  "memo-words": "root",
  "bailian-key": "memo-words",
  about: "root",
  "reset-pet": "about",
};

/** 上一级路由；`root` 返回 null，表示交给根页面回宠物。 */
export function settingsParentOf(route: SettingsRoute): SettingsRoute | null {
  return PARENT[route];
}

/** 把外部输入（URL 调试参数等）收成合法路由；非法值回落到 `root`。 */
export function parseSettingsRoute(value: string | null | undefined): SettingsRoute {
  return (SETTINGS_ROUTES as readonly string[]).includes(value ?? "")
    ? (value as SettingsRoute)
    : "root";
}
