import {
  addDays,
  dayKey,
  parseDayKey,
  startOfWeek,
  weekDays,
  weekdayLabel,
} from "@/shared/lib/calendar";

export type WeekCell = {
  key: string;
  date: Date;
  label: string;
  number: number;
  isToday: boolean;
};

/** 本机今天（YYYY-MM-DD，不用 toISOString，避免 UTC 偏移）。 */
export function todayKey(now = Date.now()): string {
  return dayKey(now);
}

/** 本周（周一 → 周日）的 7 个格子；给日记卡的点阵用。 */
export function currentWeek(now = Date.now()): { start: string; end: string; cells: WeekCell[] } {
  const days = weekDays(new Date(now));
  const today = todayKey(now);
  const cells = days.map((date) => {
    const key = dayKey(date);
    return {
      key,
      date,
      label: "一二三四五六日"[(date.getDay() + 6) % 7] ?? "",
      number: date.getDate(),
      isToday: key === today,
    };
  });
  const first = days[0] ?? new Date(now);
  const last = days[6] ?? new Date(now);
  return { start: dayKey(first), end: dayKey(last), cells };
}

/** “12 月 4 日 · 周五” */
export function dateLabel(key: string): string {
  const date = parseDayKey(key);
  return `${date.getMonth() + 1} 月 ${date.getDate()} 日 · ${weekdayLabel(date)}`;
}

/** 大日期数字 */
export function dayNumber(key: string): number {
  return parseDayKey(key).getDate();
}

/** “周五” */
export function weekdayShort(key: string): string {
  return weekdayLabel(parseDayKey(key));
}

/** 时间戳 → “14:32” / “昨天 22:10” / “11 月 30 日 21:40” */
export function clockLabel(timestamp: number, now = Date.now()): string {
  const date = new Date(timestamp);
  const time = `${String(date.getHours()).padStart(2, "0")}:${String(date.getMinutes()).padStart(2, "0")}`;
  const key = dayKey(date);
  const today = todayKey(now);
  if (key === today) return time;
  const yesterday = dayKey(addDays(new Date(now), -1));
  if (key === yesterday) return `昨天 ${time}`;
  return `${date.getMonth() + 1} 月 ${date.getDate()} 日 ${time}`;
}

/** 让一周格子从当前日所在周开始；导出给测试。 */
export { startOfWeek };
