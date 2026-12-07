/**
 * Release 说明 → 一行摘要。
 *
 * 取第一条正文行（跳过 markdown 标题与空行），去掉列表前缀，超长截断。
 * 关于页只给一行预览，完整说明去 Release 页面看。
 */
export function summarizeNotes(notes: string, maxLength = 60): string {
  const line = notes
    .split("\n")
    .map((raw) => raw.trim())
    .find((text) => text.length > 0 && !text.startsWith("#"));
  if (!line) return "";
  const plain = line.replace(/^[-*]\s+/, "");
  return plain.length > maxLength ? `${plain.slice(0, maxLength)}…` : plain;
}
