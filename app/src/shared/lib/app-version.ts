import { getVersion } from "@tauri-apps/api/app";
import { useEffect, useState } from "react";

/**
 * 关于页的真实版本。
 *
 * 正式包由 `package-release.sh` 把 Release tag 注入 tauri.conf.json
 * （v2026.12.06 → 2026.12.6）；dev 构建保持 0.1.0，这里把它显示为「开发版」。
 */
const DEV_SENTINEL = "0.1.0";

export function useAppVersion(): string {
  const [version, setVersion] = useState("");

  useEffect(() => {
    let alive = true;
    getVersion()
      .then((value) => {
        if (alive) setVersion(value === DEV_SENTINEL ? "开发版" : value);
      })
      .catch(() => {
        if (alive) setVersion("开发版");
      });
    return () => {
      alive = false;
    };
  }, []);

  return version;
}
