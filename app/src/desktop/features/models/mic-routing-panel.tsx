import {
  ArrowDown,
  ArrowUp,
  Check,
  ChevronDown,
  Headphones,
  Laptop,
  SlidersHorizontal,
  Smartphone,
} from "lucide-react";
import { type ReactNode, useState } from "react";
import { useMicRoutingStore } from "@/desktop/features/models/mic-routing-store";
import { ListActionRow, ListGroup, type ListIconTone, ListRow } from "@/desktop/shell/list";
import { SegmentedControl } from "@/desktop/shell/segmented-control";
import type {
  LocalMicDevice,
  MicCategory,
  MicPinnedTarget,
  MicRoutingConfig,
  MicRoutingStatus,
} from "@/shared/lib/tauri";
import { Switch } from "@/shared/ui/switch";

const CATEGORY_META: Record<
  MicCategory,
  { title: string; icon: ReactNode; iconTone: ListIconTone }
> = {
  phone: {
    title: "手机",
    icon: <Smartphone aria-hidden="true" className="size-[16px]" strokeWidth={2.2} />,
    iconTone: "blue",
  },
  external: {
    title: "外接耳机与麦",
    icon: <Headphones aria-hidden="true" className="size-[16px]" strokeWidth={2.2} />,
    iconTone: "purple",
  },
  builtin: {
    title: "电脑内置",
    icon: <Laptop aria-hidden="true" className="size-[16px]" strokeWidth={2.2} />,
    iconTone: "gray",
  },
};

function pickExternalPreview(devices: LocalMicDevice[]): LocalMicDevice | undefined {
  const externals = devices.filter((dev) => dev.kind === "external");
  return (
    externals.find((dev) => dev.isDefault) ??
    externals.reduce<LocalMicDevice | undefined>(
      (best, dev) => (!best || dev.seenOrder > best.seenOrder ? dev : best),
      undefined,
    )
  );
}

function pickBuiltinPreview(devices: LocalMicDevice[]): LocalMicDevice | undefined {
  const builtins = devices.filter((dev) => dev.kind === "builtin");
  return builtins.find((dev) => dev.isDefault) ?? builtins[0];
}

function phoneDetail(status: MicRoutingStatus): string {
  if (status.phone.ready) return "已就绪";
  if (status.phone.connected) return "连着但未待命";
  return "未连接";
}

function categoryDetail(category: MicCategory, status: MicRoutingStatus): string {
  if (category === "phone") return phoneDetail(status);
  if (category === "external") {
    return pickExternalPreview(status.devices)?.name ?? "未接入";
  }
  return pickBuiltinPreview(status.devices)?.name ?? "未检测到";
}

function defaultPinnedTarget(status: MicRoutingStatus): MicPinnedTarget {
  if (status.config.pinned) return status.config.pinned;
  if (status.phone.ready) return { kind: "phone" };
  const ext = pickExternalPreview(status.devices);
  if (ext) return { kind: "local", deviceUid: ext.uid, lastKnownName: ext.name };
  const builtin = pickBuiltinPreview(status.devices);
  if (builtin) return { kind: "local", deviceUid: builtin.uid, lastKnownName: builtin.name };
  return { kind: "phone" };
}

function movePriority(priority: MicCategory[], index: number, delta: -1 | 1): MicCategory[] | null {
  const target = index + delta;
  if (target < 0 || target >= priority.length) return null;
  const next = [...priority];
  const [item] = next.splice(index, 1);
  if (!item) return null;
  next.splice(target, 0, item);
  return next;
}

function isPinnedSelected(pinned: MicPinnedTarget | null, uid: string | "phone"): boolean {
  if (!pinned) return false;
  if (uid === "phone") return pinned.kind === "phone";
  return pinned.kind === "local" && pinned.deviceUid === uid;
}

/**
 * 语音页 › 麦克风输入。
 *
 * 支持「自动优先」（3 类桶顺序 + 单类开关）与「固定设备」（单麦锁定 + 折叠虚拟声卡）。
 */
export function MicRoutingPanel() {
  const status = useMicRoutingStore((state) => state.status);
  const error = useMicRoutingStore((state) => state.error);
  const saving = useMicRoutingStore((state) => state.saving);
  const save = useMicRoutingStore((state) => state.save);
  const requestPermission = useMicRoutingStore((state) => state.requestPermission);
  const openPermissionSettings = useMicRoutingStore((state) => state.openPermissionSettings);

  const pinnedLocal = status?.config.pinned?.kind === "local" ? status.config.pinned : null;
  const pinnedVirtual =
    pinnedLocal !== null &&
    status?.devices.some((dev) => dev.kind === "virtual" && dev.uid === pinnedLocal.deviceUid);
  const [virtualOpen, setVirtualOpen] = useState(false);

  if (!status) {
    return (
      <ListGroup>
        <ListRow title="正在读取麦克风状态…" />
      </ListGroup>
    );
  }

  const { config } = status;
  const physicalDevices = status.devices.filter((dev) => dev.kind !== "virtual");
  const virtualDevices = status.devices.filter((dev) => dev.kind === "virtual");
  const missingPinned =
    pinnedLocal && !status.devices.some((dev) => dev.uid === pinnedLocal.deviceUid)
      ? pinnedLocal
      : null;

  const needsPermission = status.platform === "macos" && status.permission !== "authorized";
  const showVirtual = virtualOpen || pinnedVirtual;

  function updateConfig(patch: Partial<MicRoutingConfig>) {
    if (!status) return;
    void save({
      mode: patch.mode ?? status.config.mode,
      priority: patch.priority ?? status.config.priority,
      disabled: patch.disabled ?? status.config.disabled,
      pinned: patch.pinned === undefined ? status.config.pinned : patch.pinned,
    });
  }

  function toggleCategory(category: MicCategory, enabled: boolean) {
    const next = enabled
      ? config.disabled.filter((item) => item !== category)
      : config.disabled.includes(category)
        ? config.disabled
        : [...config.disabled, category];
    updateConfig({ disabled: next });
  }

  const permissionAction = needsPermission ? (
    status.permission === "notDetermined" ? (
      <ListActionRow onClick={() => void requestPermission()}>授权麦克风权限</ListActionRow>
    ) : (
      <ListActionRow onClick={() => void openPermissionSettings()}>
        麦克风未授权 · 去系统设置开启
      </ListActionRow>
    )
  ) : null;

  return (
    <div className="flex flex-col gap-3">
      <div className="flex items-center justify-between gap-3 px-0.5">
        <SegmentedControl
          label="选麦模式"
          value={config.mode}
          options={[
            { value: "auto", label: "自动优先" },
            { value: "pinned", label: "固定设备" },
          ]}
          onChange={(mode) =>
            updateConfig({
              mode,
              pinned: mode === "pinned" ? defaultPinnedTarget(status) : config.pinned,
            })
          }
        />
        <span className="truncate text-[13px] text-muted-foreground">
          {status.activeSummary.label}
        </span>
      </div>

      {config.mode === "auto" ? (
        <ListGroup>
          {config.priority.map((category, index) => {
            const meta = CATEGORY_META[category];
            const enabled = !config.disabled.includes(category);
            return (
              <ListRow
                key={category}
                icon={meta.icon}
                iconTone={enabled ? meta.iconTone : "gray"}
                title={meta.title}
                detail={enabled ? categoryDetail(category, status) : "已停用"}
                control={
                  <div className="flex items-center gap-1.5">
                    <button
                      type="button"
                      disabled={saving || index === 0}
                      onClick={() => {
                        const next = movePriority(config.priority, index, -1);
                        if (next) updateConfig({ priority: next });
                      }}
                      aria-label={`上移${meta.title}`}
                      className="grid size-7 place-items-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-foreground disabled:pointer-events-none disabled:opacity-30"
                    >
                      <ArrowUp aria-hidden="true" className="size-3.5" />
                    </button>
                    <button
                      type="button"
                      disabled={saving || index === config.priority.length - 1}
                      onClick={() => {
                        const next = movePriority(config.priority, index, 1);
                        if (next) updateConfig({ priority: next });
                      }}
                      aria-label={`下移${meta.title}`}
                      className="grid size-7 place-items-center rounded-md text-muted-foreground transition-colors hover:bg-accent hover:text-foreground disabled:pointer-events-none disabled:opacity-30"
                    >
                      <ArrowDown aria-hidden="true" className="size-3.5" />
                    </button>
                    <Switch
                      checked={enabled}
                      disabled={saving}
                      onCheckedChange={(checked) => toggleCategory(category, checked)}
                      aria-label={`启用${meta.title}`}
                    />
                  </div>
                }
              />
            );
          })}
          {permissionAction}
        </ListGroup>
      ) : (
        <ListGroup>
          <ListRow
            icon={CATEGORY_META.phone.icon}
            iconTone="blue"
            title="手机"
            detail={phoneDetail(status)}
            control={
              isPinnedSelected(config.pinned, "phone") ? (
                <Check aria-hidden="true" className="size-4 text-signal" />
              ) : undefined
            }
            onClick={() => updateConfig({ pinned: { kind: "phone" } })}
          />

          {physicalDevices.map((dev) => {
            const selected = isPinnedSelected(config.pinned, dev.uid);
            const isBuiltin = dev.kind === "builtin";
            return (
              <ListRow
                key={dev.uid}
                icon={isBuiltin ? CATEGORY_META.builtin.icon : CATEGORY_META.external.icon}
                iconTone={isBuiltin ? "gray" : "purple"}
                title={dev.name}
                detail={isBuiltin ? "电脑内置" : "外接设备"}
                control={
                  selected ? <Check aria-hidden="true" className="size-4 text-signal" /> : undefined
                }
                onClick={() =>
                  updateConfig({
                    pinned: { kind: "local", deviceUid: dev.uid, lastKnownName: dev.name },
                  })
                }
              />
            );
          })}

          {missingPinned && missingPinned.kind === "local" && (
            <ListRow
              icon={CATEGORY_META.external.icon}
              iconTone="gray"
              title={missingPinned.lastKnownName || "已锁定设备"}
              detail="未连接"
              control={<Check aria-hidden="true" className="size-4 text-signal" />}
            />
          )}

          {virtualDevices.length > 0 && (
            <ListRow
              icon={
                <SlidersHorizontal aria-hidden="true" className="size-[16px]" strokeWidth={2.2} />
              }
              iconTone="gray"
              title={`虚拟设备（${virtualDevices.length}）`}
              control={
                <ChevronDown
                  aria-hidden="true"
                  className={`size-[17px] text-tertiary transition-transform ${showVirtual ? "rotate-180" : ""}`}
                  strokeWidth={2.5}
                />
              }
              onClick={() => setVirtualOpen((open) => !open)}
            />
          )}

          {showVirtual &&
            virtualDevices.map((dev) => {
              const selected = isPinnedSelected(config.pinned, dev.uid);
              return (
                <ListRow
                  key={dev.uid}
                  title={dev.name}
                  detail="虚拟或连续互通设备"
                  control={
                    selected ? (
                      <Check aria-hidden="true" className="size-4 text-signal" />
                    ) : undefined
                  }
                  onClick={() =>
                    updateConfig({
                      pinned: { kind: "local", deviceUid: dev.uid, lastKnownName: dev.name },
                    })
                  }
                />
              );
            })}

          {permissionAction}
        </ListGroup>
      )}

      {error && (
        <p className="px-1 text-[11px] text-destructive" role="alert">
          {error}
        </p>
      )}
    </div>
  );
}
