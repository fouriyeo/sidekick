import { useState } from "react";
import { ListActionRow, ListRow } from "@/desktop/shell/list";
import type { UpdateInfo } from "@/protocol/update";
import { checkUpdate, openExternalUrl } from "@/shared/lib/tauri";
import { summarizeNotes } from "@/shared/lib/update-notes";

type Phase = "idle" | "checking" | "latest" | "found" | "error";

/**
 * 关于页的「检查更新」行：查 GitHub 最新 Release，有新版给下载跳转。
 * 不做应用内安装（决策见 docs/decisions.md）；下载打开系统浏览器。
 */
export function UpdateRows() {
  const [phase, setPhase] = useState<Phase>("idle");
  const [info, setInfo] = useState<UpdateInfo | null>(null);
  const [error, setError] = useState("");

  const check = async () => {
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
      await openExternalUrl(info.dmgUrl ?? info.pageUrl);
    } catch (cause) {
      setError(String(cause));
      setPhase("error");
    }
  };

  const meta = {
    idle: undefined,
    checking: "检查中…",
    latest: "已是最新",
    found: "有新版",
    error: "检查失败",
  }[phase];

  return (
    <>
      <ListRow
        title="检查更新"
        meta={meta}
        detail={phase === "error" ? summarizeNotes(error, 80) : undefined}
        chevron={phase === "idle"}
        disabled={phase === "checking"}
        onClick={check}
      />
      {phase === "found" && info && (
        <>
          <ListRow title={`新版本 ${info.latest}`} detail={summarizeNotes(info.notes)} />
          <ListActionRow onClick={download}>下载新版</ListActionRow>
        </>
      )}
    </>
  );
}
