import { StrictMode } from "react";
import type { Root } from "react-dom/client";
import { MobileApp } from "@/mobile/app";
import "@/mobile/styles/clean.css";
import "@/mobile/styles/usage.css";

export function mountMobile(root: Root): void {
  // 首屏脚本已按 UA / role 打过标记；这里再补一次，保证挂载后 body 底色一定跟手机令牌走。
  document.documentElement.dataset.platform = "mobile";
  root.render(
    <StrictMode>
      {/* `.mobile-clean` 只给手机端挂干净版令牌；contents 不产生布局盒子。 */}
      <div className="mobile-clean contents">
        <MobileApp />
      </div>
    </StrictMode>,
  );
}
