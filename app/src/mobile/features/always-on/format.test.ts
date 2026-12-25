import { describe, expect, it } from "vitest";
import type { AlwaysOnChunk, AlwaysOnSession } from "@/protocol/always-on";
import { formatBytes, formatDuration, formatElapsed, groupChunksByDay, percent } from "./format";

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
});
