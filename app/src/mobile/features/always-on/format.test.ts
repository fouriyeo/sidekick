import { describe, expect, it } from "vitest";
import type { AlwaysOnChunk, AlwaysOnSession } from "@/protocol/always-on";
import {
  formatBytes,
  formatDuration,
  formatElapsed,
  groupChunksByDay,
  percent,
  shadowDiaryEntries,
} from "./format";

function chunk(partial: Partial<AlwaysOnChunk>): AlwaysOnChunk {
  return {
    id: "c1",
    sessionId: "s1",
    seq: 1,
    sealed: true,
    startedAt: new Date(2026, 11, 25, 9, 5).getTime(),
    endedAt: 0,
    durationMs: 30_000,
    bytes: 960_000,
    speechMs: 20_000,
    fileName: "audio/c1.wav",
    filePath: "/tmp/c1.wav",
    segments: [],
    transcript: null,
    voiceprint: null,
    ...partial,
  };
}

function session(chunks: AlwaysOnChunk[]): AlwaysOnSession {
  return {
    sessionId: "s1",
    startedAt: 0,
    endedAt: null,
    state: "ended",
    stopReason: "user_stop",
    inputDevice: "内置麦克风",
    audioSource: "VOICE_RECOGNITION",
    recordingMs: 0,
    processedMs: 0,
    speechMs: 0,
    savedMs: 0,
    discardedMs: 0,
    fileCount: chunks.length,
    totalBytes: 0,
    gaps: [],
    events: [],
    chunks,
  };
}

describe("always-on format", () => {
  it("formats durations and bytes", () => {
    expect(formatDuration(0)).toBe("0:00");
    expect(formatDuration(61_600)).toBe("1:02");
    expect(formatDuration(3_723_000)).toBe("1:02:03");
    expect(formatElapsed(3_723_000)).toBe("01:02:03");
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(960_000)).toBe("938 KB");
    expect(formatBytes(1.2 * 1024 * 1024)).toBe("1.2 MB");
    expect(percent(30_000, 60_000)).toBe(50);
    expect(percent(1, 0)).toBe(0);
  });

  it("groups chunks across sessions by local day, newest first", () => {
    const ed = chunk({
      id: "a",
      startedAt: new Date(2026, 11, 24, 23, 50).getTime(),
      transcript: {
        chunkId: "a",
        status: "done",
        text: "昨天的话",
        error: null,
        updatedAt: 0,
        model: "",
        audioMs: 0,
        doneMs: 0,
        segments: [],
      },
    });
    const morning = new Date(2026, 11, 25, 9, 5).getTime();
    const evening = new Date(2026, 11, 25, 21, 0).getTime();
    const c1 = chunk({ id: "b", startedAt: morning });
    const c2 = chunk({
      id: "c",
      startedAt: evening,
      transcript: {
        chunkId: "c",
        status: "done",
        text: "晚上的话",
        error: null,
        updatedAt: 0,
        model: "",
        audioMs: 0,
        doneMs: 0,
        segments: [],
      },
    });
    const groups = groupChunksByDay([session([c2, c1]), session([ed])]);
    expect(groups.map((g) => g.key)).toEqual(["2026-12-25", "2026-12-24"]);
    expect(groups[0]?.entries.map((e) => e.chunk.id)).toEqual(["c", "b"]);
  });

  it("builds shadow diary only from done non-empty transcripts in chronological order", () => {
    const early = chunk({
      id: "early",
      startedAt: new Date(2026, 11, 25, 9, 0).getTime(),
      transcript: {
        chunkId: "early",
        status: "done",
        text: " 早上好。 ",
        error: null,
        updatedAt: 0,
        model: "",
        audioMs: 0,
        doneMs: 0,
        segments: [],
      },
    });
    const late = chunk({
      id: "late",
      startedAt: new Date(2026, 11, 25, 10, 0).getTime(),
      transcript: {
        chunkId: "late",
        status: "done",
        text: "开始工作。",
        error: null,
        updatedAt: 0,
        model: "",
        audioMs: 0,
        doneMs: 0,
        segments: [],
      },
    });
    const failed = chunk({
      id: "failed",
      startedAt: new Date(2026, 11, 25, 11, 0).getTime(),
      transcript: {
        chunkId: "failed",
        status: "offline",
        text: "不该出现",
        error: "offline",
        updatedAt: 0,
        model: "",
        audioMs: 0,
        doneMs: 0,
        segments: [],
      },
    });
    const s = session([late, failed, early]);
    const entries = groupChunksByDay([s]).flatMap((g) => g.entries);
    const diary = shadowDiaryEntries(entries);
    expect(diary.map((d) => d.chunkId)).toEqual(["early", "late"]);
    expect(diary[0]?.text).toBe("早上好。");
    expect(diary[0]?.time).toBe("09:00");
  });
});
