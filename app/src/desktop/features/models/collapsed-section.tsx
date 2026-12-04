import { cn } from "cn";
import { ChevronDown } from "lucide-react";
import { type ReactNode, useState } from "react";

const TONE_BG = {
  blue: "bg-[var(--ios-blue)]",
  green: "bg-[var(--ios-green)]",
  orange: "bg-[var(--ios-orange)]",
  purple: "bg-[var(--ios-purple)]",
  gray: "bg-[var(--ios-gray)]",
} as const;

/**
 * 可折叠分组：单行标题 + 状态值，展开才渲染内容（页内不 push，D104）。
 * 用于"接好一次就不用管"的连接配置与次要能力，避免配置墙。
 */
export function CollapsedSection({
  title,
  meta,
  icon,
  iconTone = "gray",
  defaultOpen = false,
  children,
}: {
  title: string;
  meta?: ReactNode;
  icon?: ReactNode;
  iconTone?: keyof typeof TONE_BG;
  defaultOpen?: boolean;
  children: ReactNode;
}) {
  const [open, setOpen] = useState(defaultOpen);
  return (
    <section className="flex min-w-0 flex-col gap-2">
      <div className="dsl-card">
        <button
          type="button"
          className="dsl-row w-full"
          onClick={() => setOpen((value) => !value)}
          aria-expanded={open}
        >
          {icon && (
            <span aria-hidden="true" className={cn("dsl-tile", TONE_BG[iconTone])}>
              {icon}
            </span>
          )}
          <span className="min-w-0 flex-1 truncate text-left text-[15px]">{title}</span>
          {meta !== undefined && meta !== null && (
            <span className="shrink-0 text-[13px] text-muted-foreground">{meta}</span>
          )}
          <ChevronDown
            aria-hidden="true"
            className={cn(
              "size-[17px] shrink-0 text-tertiary transition-transform",
              open && "rotate-180",
            )}
            strokeWidth={2.5}
          />
        </button>
      </div>
      {open && children}
    </section>
  );
}
