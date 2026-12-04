import { type CloudDraft, languageToHints } from "@/desktop/features/models/cloud-asr-store";
import type { CloudAsrStatus } from "@/shared/lib/tauri";

/**
 * 组装一次识别的真实 run-task 载荷（只读预览用，不发送请求）。
 * 字段与 Rust `run_task_payload` 一一对应：parameters + vocabulary + input.context。
 */
export function buildRunTaskPayload(status: CloudAsrStatus, draft: CloudDraft | null) {
  const config = status.config;
  const parameters: Record<string, unknown> = {
    format: "pcm",
    sample_rate: 16000,
    keep_dialect: draft?.keepDialect ?? config.keepDialect,
    vad_model: draft?.vadModel ?? config.vadModel,
    max_sentence_silence: draft?.maxSentenceSilenceMs ?? config.maxSentenceSilenceMs,
    heartbeat: config.heartbeat,
  };
  const hints = draft ? languageToHints(draft.language) : config.languageHints;
  if (hints.length > 0) parameters.language_hints = hints;
  if (config.vocabulary.length > 0) {
    parameters.vocabulary = Object.fromEntries(config.vocabulary.map((word) => [word, 4]));
  }
  const context = (draft?.context ?? config.context ?? "").trim();
  const input = context
    ? { context: [{ role: "user", content: [{ type: "input_text", text: context }] }] }
    : {};
  return {
    header: { action: "run-task", task_id: "<uuid>", streaming: "duplex" },
    payload: {
      task_group: "audio",
      task: "asr",
      function: "recognition",
      model: draft?.model ?? config.model,
      parameters,
      input,
    },
  };
}
