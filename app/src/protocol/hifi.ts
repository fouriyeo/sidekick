/** 高保真原声（D169）：48 kHz 原声录制与给电脑当麦克风的状态类型。 */

export type HifiPrepareResult = {
  ok: boolean;
  mic: boolean;
  notifications: boolean;
};

export type HifiRecordStart = {
  session: string;
  sampleRate: number;
  channels: number;
  source: string;
  startedAt: number;
  maxMs: number;
};

export type HifiRecordStatus = {
  ok: boolean;
  active: boolean;
  session: string;
  path: string;
  bytes: number;
  durationMs: number;
  source: string;
  sampleRate: number;
  channels: number;
  startedAt: number;
};

/** 手机端实时麦克风状态（hifi_live_status / start / stop）。 */
export type HifiLiveStatus = {
  active: boolean;
  state: "live" | "idle";
  session: string;
  startedAt: number;
  elapsedMs: number;
  frames: number;
  bytes: number;
  sampleRate: number;
  channels: number;
  deviceName: string;
  source: string;
  error: string | null;
};

/** 桌面端接收状态（hifi_live_status / hifi-live-changed 事件）。 */
export type DesktopHifiLiveStatus = {
  active: boolean;
  session: string | null;
  deviceName: string | null;
  startedAt: number | null;
  elapsedMs: number;
  frames: number;
  bytes: number;
  sampleRate: number;
  channels: number;
  error: string | null;
};
