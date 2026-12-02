import { cn } from "cn";
import { ChevronRight, type LucideIcon } from "lucide-react";
import { type ReactNode, useCallback, useLayoutEffect, useRef, useState } from "react";
import { usePetStore } from "@/mobile/features/pet/pet-store";
import type { PetSettings } from "@/mobile/features/pet/types";
import { MobilePage, PageScroll } from "@/mobile/shell/page";
import { PageHeader } from "@/mobile/shell/page-header";
import { Label } from "@/shared/ui/label";
import { Toggle } from "./toggle";

/** 分组卡片：白底、16 圆角、0.5 hairline、无投影、无 1px 描边。 */
export const CARD_CLASS = "overflow-hidden rounded-2xl border-[0.5px] border-border bg-card";

/** 关于页与首页展示的版本号（与 `about` 页的版本行保持同一个值）。 */
export const APP_VERSION = "0.1.0";

/** 卡内分隔线：0.5 hairline，左侧留 16 与文字对齐。 */
export function Hairline() {
  return <div aria-hidden="true" className="ml-4 h-[0.5px] bg-border" />;
}

/** 行首图标块：32 方块，与备忘录 Key 区同款。 */
export function IconTile({ icon: Icon }: { icon: LucideIcon }) {
  return (
    <span className="flex size-8 shrink-0 items-center justify-center rounded-[9px] bg-muted text-muted-foreground">
      <Icon aria-hidden="true" className="size-4" />
    </span>
  );
}

type SettingsRowProps = {
  icon?: LucideIcon;
  title: string;
  /** 一句话说明「里面有什么 / 管什么」；不截断，宁可换行也要说清楚。 */
  description?: string;
  /** 右侧一个状态词；没有可点击时也能看。 */
  value?: string;
  /** 需要你去处理（缺 Key、清单未完成）时值用琥珀字；其它状态一律中性。 */
  attention?: boolean;
  /** 破坏性入口（重置）：标题用红字。 */
  danger?: boolean;
  onClick?: () => void;
};

const ROW_BASE = "flex min-h-[60px] w-full items-center gap-3 px-4 py-3 text-left";

/** 设置行：左图标 · 标题 + 说明 · 右侧一个值 · 可点时带箭头。整行都是点击区。 */
export function SettingsRow({
  icon,
  title,
  description,
  value,
  attention = false,
  danger = false,
  onClick,
}: SettingsRowProps) {
  const body = (
    <>
      {icon && <IconTile icon={icon} />}
      <span className="min-w-0 flex-1">
        <span
          className={cn(
            "block text-[15px] leading-[21px]",
            danger ? "text-destructive" : "text-foreground",
          )}
        >
          {title}
        </span>
        {description && (
          <span className="mt-0.5 block text-[13px] leading-[19px] text-muted-foreground">
            {description}
          </span>
        )}
      </span>
      {value && (
        <span
          className={cn(
            "shrink-0 text-[13px] leading-[18px]",
            attention ? "text-decide" : "text-muted-foreground",
          )}
        >
          {value}
        </span>
      )}
      {onClick && (
        <ChevronRight aria-hidden="true" className="size-4 shrink-0 text-muted-foreground" />
      )}
    </>
  );

  if (!onClick) return <div className={ROW_BASE}>{body}</div>;
  return (
    <button
      type="button"
      className={cn(ROW_BASE, "transition-colors active:bg-muted")}
      onClick={onClick}
    >
      {body}
    </button>
  );
}

type ToggleRowProps = {
  id: string;
  title: string;
  description?: string;
  checked: boolean;
  onCheckedChange: (checked: boolean) => void;
};

/** 开关行：标题 + 说明 + 开关。标题与开关用 Label 关联，读屏可直接读到。 */
export function ToggleRow({ id, title, description, checked, onCheckedChange }: ToggleRowProps) {
  return (
    <div className="flex min-h-[60px] items-center gap-4 px-4 py-2.5">
      <span className="min-w-0 flex-1">
        <Label
          htmlFor={id}
          className="block text-[15px] leading-[21px] font-normal text-foreground"
        >
          {title}
        </Label>
        {description && (
          <span className="mt-0.5 block text-[13px] leading-[19px] text-muted-foreground">
            {description}
          </span>
        )}
      </span>
      <Toggle id={id} label={title} checked={checked} onCheckedChange={onCheckedChange} />
    </div>
  );
}

type Option<T extends string | number> = { value: T; label: string };

/** 分段列数：三列（默认）或五列（最长常亮的五个档位放在一行）。 */
const COLUMN_CLASS = { 3: "grid-cols-3", 5: "grid-cols-5" } as const;

/** 分段选择：13/400，选中是白卡片薄片；每段触控 ≥44。 */
export function Segmented<T extends string | number>({
  label,
  value,
  options,
  onChange,
  className,
  fit = false,
  columns = 3,
}: {
  label: string;
  value: T;
  options: ReadonlyArray<Option<T>>;
  onChange: (value: T) => void;
  /** true 时按内容宽度自适应（行内跟标签同排）；false 时铺满并按 columns 等分（区块内）。 */
  fit?: boolean;
  columns?: keyof typeof COLUMN_CLASS;
  className?: string;
}) {
  // 独立滑块：位置、宽高由选中项实测，切换时弹簧滑过去。
  // 没有它的话白底是「旧位置消失 + 新位置出现」，中间没有过程。
  // 分段换行时（选项多于一行）滑块要跟着选中项的行走，所以 top / height 也取实测值。
  const rootRef = useRef<HTMLFieldSetElement>(null);
  const [thumb, setThumb] = useState<{
    left: number;
    top: number;
    width: number;
    height: number;
  } | null>(null);
  const [settled, setSettled] = useState(false);

  // biome-ignore lint/correctness/useExhaustiveDependencies: 只在选中值变化时重测滑块位置，effect 内只读 DOM。
  useLayoutEffect(() => {
    const root = rootRef.current;
    if (!root) return;
    const el = root.querySelector<HTMLElement>('[aria-pressed="true"]');
    if (!el) return;
    setThumb({
      left: el.offsetLeft,
      top: el.offsetTop,
      width: el.offsetWidth,
      height: el.offsetHeight,
    });
    // 第二次测量起才允许过渡，避免首帧从 left:0 滑进来
    const id = requestAnimationFrame(() => setSettled(true));
    return () => cancelAnimationFrame(id);
  }, [value, options]);

  return (
    <fieldset
      ref={rootRef}
      aria-label={label}
      className={cn(
        "relative m-0 grid shrink-0 gap-1 rounded-[11px] bg-muted p-[3px]",
        fit ? "w-fit grid-flow-col auto-cols-max" : COLUMN_CLASS[columns],
        className,
      )}
    >
      <legend className="sr-only">{label}</legend>
      {thumb ? (
        <span
          aria-hidden="true"
          className={cn("seg-thumb", settled && "seg-thumb-anim")}
          style={{ left: thumb.left, top: thumb.top, width: thumb.width, height: thumb.height }}
        />
      ) : null}
      {options.map((option) => {
        const active = option.value === value;
        return (
          <button
            key={String(option.value)}
            type="button"
            aria-pressed={active}
            className={cn(
              "relative z-[1] flex min-h-9 min-w-0 items-center justify-center rounded-[9px] px-2.5 text-[13px] leading-[18px] font-normal whitespace-nowrap transition-colors duration-200",
              active ? "text-foreground" : "text-muted-foreground",
            )}
            onClick={() => onChange(option.value)}
          >
            {option.label}
          </button>
        );
      })}
    </fieldset>
  );
}

/** 多选一区块：标题 15/21 + 可选一句 13/19 + 整宽分段。可带图标块（外观卡片）。 */
export function ChoiceBlock<T extends string | number>({
  icon,
  title,
  description,
  value,
  options,
  onChange,
  columns,
}: {
  icon?: LucideIcon;
  title: string;
  description?: string;
  value: T;
  options: ReadonlyArray<Option<T>>;
  onChange: (value: T) => void;
  columns?: keyof typeof COLUMN_CLASS;
}) {
  return (
    <div className="px-4 pt-3.5 pb-4">
      <div className="flex items-center gap-3">
        {icon && <IconTile icon={icon} />}
        <div className="min-w-0 flex-1">
          <p className="m-0 text-[15px] leading-[21px] text-foreground">{title}</p>
          {description && (
            <p className="mt-0.5 text-[13px] leading-[19px] text-muted-foreground">{description}</p>
          )}
        </div>
      </div>
      <div className="mt-3">
        <Segmented
          label={title}
          value={value}
          options={options}
          onChange={onChange}
          columns={columns}
        />
      </div>
    </div>
  );
}

/** 分组小标题：13/18 中性灰，不用大写英文。 */
export function GroupCaption({ children }: { children: ReactNode }) {
  return <p className="mx-1 mb-2 text-[13px] leading-[18px] text-muted-foreground">{children}</p>;
}

/** 页首说明：一两句白话，回答「进来是干什么的」。 */
export function PageIntro({ children }: { children: ReactNode }) {
  return (
    <p className="mx-1 mt-1 mb-4 text-[13px] leading-[20px] text-muted-foreground">{children}</p>
  );
}

/** 保存失败的行内提示（沿用设置页的红字卡片）。 */
export function SaveErrorNote({ text }: { text: string }) {
  return (
    <p
      role="alert"
      className="mb-3 rounded-2xl border-[0.5px] border-destructive bg-card px-4 py-3 text-[13px] leading-[19px] text-destructive"
    >
      {text}
    </p>
  );
}

/**
 * 设置内各页共用的外壳：二级页头（返回 + 居中标题 + 可选一行说明）+ 可滚动内容。
 * 页面进入动效由 `.settings-sub-in` 提供；层级切换时 SettingsPage 用 key 重挂，动效会再播一次。
 */
export function SettingsSubPage({
  title,
  sub,
  backLabel,
  onBack,
  children,
}: {
  title: string;
  sub?: string;
  backLabel: string;
  onBack: () => void;
  children: ReactNode;
}) {
  return (
    <MobilePage aria-label={title}>
      {/* 进入动效放在内层：位移只发生在页面自身的 overflow-hidden 之内。
          若直接作用在 MobilePage 上，位移会被算进文档的滚动宽度，WebView 的布局视口随之放宽且不回缩，
          整页就能被横向拖动 16px（真机同样）。 */}
      <div className="settings-sub-in flex min-h-0 flex-1 flex-col">
        <PageHeader title={title} sub={sub} onBack={onBack} backLabel={backLabel} />
        <PageScroll className="px-4 pt-1 pb-[calc(env(safe-area-inset-bottom)+24px)]">
          {children}
        </PageScroll>
      </div>
    </MobilePage>
  );
}

/**
 * 宠物设置的写入口：统一保存并给出「没保存上」的行内错误。
 * 错误只在当前页显示，离开页面就清掉（每页各自一份）。
 */
export function usePetSettingsPatch() {
  const updateSettings = usePetStore((state) => state.updateSettings);
  const [error, setError] = useState<string | null>(null);

  const update = useCallback(
    async (patch: Partial<PetSettings>) => {
      const saved = await updateSettings(patch);
      setError(saved ? null : "没保存上，再试一次。");
    },
    [updateSettings],
  );

  return { update, error };
}
