import { describe, expect, it } from "vitest";
import type { AlwaysOnChunkEntry, AlwaysOnSession } from "@/protocol/always-on";
import type { MemoSummary } from "@/protocol/memo";
import {
  ambientToDiaryRecord,
  countRecordsByDay,
  flattenAmbientEntries,
  memoToDiaryRecord,
  mergeDiaryRecords,
  recordsForDay,
} from "./diary";

function memo(createdAt: number, overrides: Partial<MemoSummary> = {}): MemoSummary {
  return {
    id: `memo-${createdAt}`,
    createdAt,
    updatedAt: createdAt,
    memoType: "memo",
    title: "买菜",
    summary: "提醒买牛奶",
    todos: [],
    tags: [],
    durationMs: 30_000,
    status: "done",
    aiStatus: "ok",
    hasAudio: true,
    audioBytes: 960_000,
    synced: true,
    failedSegment: null,
    lastError: null,
    ...overrides,
  };
}

function session(chunks: Array<Partial<AlwaysOnChunkEntry["chunk"]>>): AlwaysOnSession {
  return {
    sessionId: "s1",
    startedAt: 0,
    endedAt: 1000,
    state: "ended",
    stopReason: null,
    inputDevice: "内置麦克风",
    audioSource: "mic",
    recordingMs: 1000,
    processedMs: 1000,
    speechMs: 1000,
    savedMs: 1000,
    discardedMs: 0,
    fileCount: chunks.length,
    totalBytes: 0,
    gaps: [],
    events: [],
    chunks: chunks.map((chunk, index) => ({
      id: `chunk-${index}`,
      sessionId: "s1",
      seq: index,
      sealed: true,
      startedAt: 1_000,
      endedAt: 2_000,
      durationMs: 1_000,
      bytes: 32_000,
      speechMs: 1_000,
      fileName: `chunk-${index}.wav`,
      filePath: `/tmp/chunk-${index}.wav`,
      segments: [],
      transcript: null,
      voiceprint: null,
      ...chunk,
    })),
  };
}

describe("日记读模型适配", () => {
  it("语音记录映射状态、自然日与来源并保留原对象", () => {
    const at = new Date(2026, 11, 25, 9, 30).getTime();
    const record = memoToDiaryRecord(
      memo(at, { title: "  ", summary: null, status: "transcribing", synced: false }),
    );
    expect(record).toMatchObject({
      id: `memo-${at}`,
      day: "2026-12-25",
      at,
      source: "voice",
      title: "正在整理…",
      summary: "",
      status: "working",
      hasAudio: true,
      synced: false,
    });
    expect(record.memo?.createdAt).toBe(at);
    expect(record.ambient).toBeUndefined();
  });

  it("语音各处理状态归一为统一状态", () => {
    const at = Date.now();
    expect(memoToDiaryRecord(memo(at, { status: "pending" })).status).toBe("waiting");
    expect(memoToDiaryRecord(memo(at, { status: "structuring" })).status).toBe("working");
    expect(memoToDiaryRecord(memo(at, { status: "failed" })).status).toBe("failed");
    expect(memoToDiaryRecord(memo(at, { status: "offline" })).status).toBe("waiting");
    expect(memoToDiaryRecord(memo(at, { status: "done", title: "" })).title).toBe("未命名记录");
  });

  it("连续记录按分片开始时间归日，未转写与转写状态映射正确", () => {
    const s = session([
      {
        id: "c1",
        startedAt: new Date(2026, 11, 24, 23, 59).getTime(),
        transcript: null,
      },
      {
        id: "c2",
        startedAt: new Date(2026, 11, 25, 0, 1).getTime(),
        transcript: {
          chunkId: "c2",
          status: "done",
          text: "  今天说的一句话  ",
          error: null,
          updatedAt: 0,
          model: "m",
          audioMs: 1000,
          doneMs: 0,
          segments: [],
        },
      },
    ]);
    const records = s.chunks.map((chunk) => ambientToDiaryRecord({ chunk, session: s }));
    expect(records[0]).toMatchObject({
      day: "2026-12-24",
      source: "ambient",
      title: "连续记录",
      status: "untranscribed",
      summary: "",
      synced: null,
    });
    expect(records[1]).toMatchObject({
      day: "2026-12-25",
      status: "ready",
      summary: "今天说的一句话",
      transcript: "今天说的一句话",
      hasAudio: true,
    });
    expect(records[1]?.ambient?.chunk.id).toBe("c2");
  });

  it("连续记录的进行中/失败/离线状态", () => {
    const make = (status: string) =>
      ambientToDiaryRecord({
        chunk: { ...session([{}]).chunks[0], id: "c", transcript: { status } as never },
        session: session([{}]),
      });
    expect(make("running").status).toBe("working");
    expect(make("pending").status).toBe("working");
    expect(make("offline").status).toBe("waiting");
    expect(make("failed").status).toBe("failed");
  });

  it("合并两类记录并按天筛选；日记页按时间正序，默认合并倒序", () => {
    const early = new Date(2026, 11, 25, 8, 0).getTime();
    const late = new Date(2026, 11, 25, 22, 0).getTime();
    const prev = new Date(2026, 11, 24, 20, 0).getTime();
    const s = session([{ id: "c1", startedAt: late, transcript: null }]);
    const records = mergeDiaryRecords(
      [memo(early), memo(prev, { id: "m-prev" })],
      s.chunks.map((chunk) => ({ chunk, session: s })),
    );

    expect(records.map((record) => record.at)).toEqual([late, early, prev]);
    const today = recordsForDay(records, "2026-12-25");
    expect(today.map((record) => record.source)).toEqual(["voice", "ambient"]);
    expect(today[0]?.at).toBe(early);
    expect(countRecordsByDay(records).get("2026-12-25")).toBe(2);

    expect(flattenAmbientEntries([session([{ id: "old", startedAt: 1 }]), s])[0]?.chunk.id).toBe(
      "c1",
    );
  });
});
