import { cn } from "cn";
import type { ReactNode } from "react";

export type TodayTileTone = "memo" | "todo" | "diary" | "english";

/** 低饱和底色 + 彩色线图标；不用四块高饱和实心色。 */
export function TodayTile({ tone, children }: { tone: TodayTileTone; children: ReactNode }) {
  return <span className={cn("today-tile", `today-tile-${tone}`)}>{children}</span>;
}

/** 隐私占位：固定块，不渲染正文。 */
export function Redacted({ width, className }: { width: number | string; className?: string }) {
  return <span className={cn("today-redacted", className)} style={{ width }} aria-hidden="true" />;
}
