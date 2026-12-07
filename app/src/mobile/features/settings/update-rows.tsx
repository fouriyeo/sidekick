import { useState } from "react";
import type { UpdateInfo } from "@/protocol/update";
import { checkUpdate, openExternalUrl } from "@/shared/lib/tauri";
import { summarizeNotes } from "@/shared/lib/update-notes";
import { Hairline, SettingsRow } from "./settings-ui";

type Phase = "idle" | "checking" | "latest" | "found" | "error";

/**
 * 「数据与关于」页的检查更新行：查 GitHub 最新 Release，有新版给 APK 下载跳转。
 * 下载交给系统浏览器（原生层 ACTION_VIEW），不做应用内安装。
 */
export function UpdateRows() {
  const [phase, setPhase] = useState<Phase>("idle");
  const [info, setInfo] = useState<UpdateInfo | null>(null);
  const [error, setError] = useState("");

  const check = async () => {
    if (phase === "checking") return;
    setPhase("checking");
    try {
      const result = await checkUpdate();
      setInfo(result);
      setPhase(result.hasUpdate ? "found" : "latest");
    } catch (cause) {
      setError(String(cause));
      setPhase("error");
    }
  };

  const download = async () => {
    if (!info) return;
    try {
      await openExternalUrl(info.apkUrl ?? info.pageUrl);
    } catch (cause) {
      setError(String(cause));
      setPhase("error");
    }
  };

  const value = {
    idle: undefined,
    checking: "检查中…",
    latest: "已是最新",
    found: "有新版",
    error: "检查失败",
  }[phase];

  return (
    <>
      <Hairline />
      <SettingsRow
        title="检查更新"
        value={value}
        attention={phase === "error"}
        description={phase === "error" ? summarizeNotes(error, 80) : undefined}
        onClick={check}
      />
      {phase === "found" && info && (
        <>
          <Hairline />
          <SettingsRow title={`新版本 ${info.latest}`} description={summarizeNotes(info.notes)} />
          <Hairline />
          <SettingsRow title="下载 APK" onClick={download} />
        </>
      )}
    </>
  );
}
