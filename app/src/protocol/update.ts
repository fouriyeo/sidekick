/** 关于页的版本检查结果；与 Rust `update_check.rs` 的 UpdateInfo 一一对应。 */

export type UpdateInfo = {
  /** 本机版本（semver 三段；dev 构建为 0.1.0）。 */
  current: string;
  /** 最新 Release 版本（tag 归一化后，如 2026.12.6）。 */
  latest: string;
  hasUpdate: boolean;
  /** Release 说明原文（markdown）；展示时截断。 */
  notes: string;
  /** Release 页面；asset 缺失时的兜底下载入口。 */
  pageUrl: string;
  apkUrl: string | null;
  dmgUrl: string | null;
  publishedAt: string;
};
