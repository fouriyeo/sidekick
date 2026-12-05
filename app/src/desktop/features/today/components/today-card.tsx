import { cn } from "cn";
import type { ReactNode } from "react";

/** 今天页的 16 白卡；头部是「图标块 + 标题 + 右上动作」。 */
export function TodayCard({ children, className }: { children: ReactNode; className?: string }) {
  return <section className={cn("dsl-card today-card", className)}>{children}</section>;
}

export function TodayCardHead({
  icon,
  title,
  action,
  className,
}: {
  icon: ReactNode;
  title: string;
  action?: ReactNode;
  className?: string;
}) {
  return (
    <header className={cn("today-card-head", className)}>
      {icon}
      <h2 className="today-card-title">{title}</h2>
      {action && <div className="today-card-action">{action}</div>}
    </header>
  );
}
