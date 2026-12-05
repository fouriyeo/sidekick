import { Fingerprint, Loader2 } from "lucide-react";
import { useEffect, useState } from "react";
import { CollapsedSection } from "@/desktop/features/models/collapsed-section";
import { useVoiceprintStore } from "@/desktop/features/models/voiceprint-store";
import { ListActionRow, ListEmpty, ListGroup, ListRow } from "@/desktop/shell/list";
import { subscribeVoiceprintChanged } from "@/shared/lib/tauri";
import { Switch } from "@/shared/ui/switch";

/**
 * 机主声纹：只做“是不是我”，不做多人分离。
 *
 * 注册不另开录音页：点一次「录 3 段」，之后 3 次正常语音输入会被桌面截留，
 * 只算 embedding、不落字；这样注册和使用的麦克风天然一致。
 */
export function VoiceprintSection() {
  const status = useVoiceprintStore((state) => state.status);
  const loading = useVoiceprintStore((state) => state.loading);
  const busy = useVoiceprintStore((state) => state.busy);
  const error = useVoiceprintStore((state) => state.error);
  const load = useVoiceprintStore((state) => state.load);
  const arm = useVoiceprintStore((state) => state.arm);
  const cancel = useVoiceprintStore((state) => state.cancel);
  const setEnabled = useVoiceprintStore((state) => state.setEnabled);
  const setThreshold = useVoiceprintStore((state) => state.setThreshold);
  const remove = useVoiceprintStore((state) => state.remove);
  const applyStatus = useVoiceprintStore((state) => state.applyStatus);

  const [threshold, setThresholdDraft] = useState(0.75);
  const [confirmingDelete, setConfirmingDelete] = useState(false);

  useEffect(() => {
    void load();
    return subscribeVoiceprintChanged(applyStatus);
  }, [applyStatus, load]);

  useEffect(() => {
    if (status) setThresholdDraft(status.threshold);
  }, [status]);

  const meta = !status
    ? "读取中"
    : !status.supported
      ? "不支持"
      : !status.modelPresent
        ? "模型未安装"
        : status.enrolled
          ? status.enabled
            ? "已开启"
            : "已关闭"
          : "未注册";

  return (
    <CollapsedSection
      title="机主声纹"
      meta={meta}
      icon={<Fingerprint aria-hidden="true" className="size-[14px]" />}
      iconTone="purple"
    >
      <div className="flex flex-col gap-2">
        {loading && !status ? (
          <ListGroup title="机主声纹">
            <ListEmpty>
              <span className="inline-flex items-center gap-2">
                <Loader2 aria-hidden="true" className="size-4 animate-spin" />
                正在读取…
              </span>
            </ListEmpty>
          </ListGroup>
        ) : !status ? (
          <ListGroup title="机主声纹">
            <ListEmpty>读取失败</ListEmpty>
          </ListGroup>
        ) : !status.supported ? (
          <ListGroup title="机主声纹">
            <ListEmpty>这台电脑暂不支持本地声纹。</ListEmpty>
          </ListGroup>
        ) : !status.modelPresent ? (
          <ListGroup title="本地模型">
            <ListRow title="模型未安装" detail={status.modelPath} />
            <ListRow title="安装方式" detail="把 campplus.onnx 放到上面的路径，再点重新检测。" />
            <ListActionRow onClick={() => void load()} disabled={busy}>
              重新检测
            </ListActionRow>
          </ListGroup>
        ) : status.enrolling ? (
          <ListGroup title="录入中">
            <ListRow
              title={`还差 ${status.enrollRemaining} 段`}
              detail="用你平时那只麦克风，说 2–4 秒；说完自动保存，不落字。"
              tone="signal"
            />
            <ListActionRow onClick={() => void cancel()} disabled={busy} tone="danger">
              取消录入
            </ListActionRow>
          </ListGroup>
        ) : status.enrolled ? (
          <>
            <ListGroup title="识别">
              <ListRow
                title="只识别机主"
                detail="分数低时只复制、不自动粘贴"
                control={
                  <Switch
                    aria-label="只识别机主"
                    checked={status.enabled}
                    disabled={busy}
                    onCheckedChange={(checked) => void setEnabled(checked)}
                  />
                }
              />
              <ListRow
                title="严格程度"
                detail={threshold.toFixed(2)}
                control={
                  <input
                    type="range"
                    aria-label="声纹严格程度"
                    min={0.5}
                    max={0.95}
                    step={0.01}
                    value={threshold}
                    disabled={busy || !status.enabled}
                    className="w-[150px] accent-[var(--ios-blue)]"
                    onChange={(event) => setThresholdDraft(Number(event.target.value))}
                    onPointerUp={() => void setThreshold(threshold)}
                    onKeyUp={() => void setThreshold(threshold)}
                  />
                }
              />
            </ListGroup>
            <ListGroup title="模板">
              <ListRow
                title="已注册"
                meta={`${status.samples} 段`}
                detail={status.updatedAt ? "模板只在本机" : undefined}
              />
              <ListActionRow onClick={() => void arm()} disabled={busy}>
                重新录 3 段
              </ListActionRow>
              <ListActionRow
                onClick={() => {
                  if (!confirmingDelete) {
                    setConfirmingDelete(true);
                    return;
                  }
                  setConfirmingDelete(false);
                  void remove();
                }}
                disabled={busy}
                tone="danger"
              >
                {confirmingDelete ? "再点一次删除" : "删除声纹"}
              </ListActionRow>
            </ListGroup>
          </>
        ) : (
          <ListGroup title="机主声纹">
            <ListEmpty>还没录声纹。点下面开始，然后照常说话 3 次。</ListEmpty>
            <ListActionRow onClick={() => void arm()} disabled={busy}>
              录 3 段
            </ListActionRow>
          </ListGroup>
        )}

        {error && (
          <p role="alert" className="px-1 text-[13px] leading-[1.4] text-destructive">
            {error}
          </p>
        )}
      </div>
    </CollapsedSection>
  );
}
