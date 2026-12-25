package dev.sidekick.app

import android.content.Context
import android.util.Log
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.io.RandomAccessFile
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.charset.StandardCharsets

/**
 * 全天录音先导版的本地账本与 WAV 恢复工具（Kotlin 原生侧）。
 *
 * 目录与 Rust 侧 `app_data_dir()/always_on` 一致：`<dataDir>/always_on/`。
 * 只做低层文件/JSON 工作，不持有录音线程状态。
 */
object AlwaysOnStorage {
  private const val TAG = "AlwaysOnStorage"
  const val ROOT_DIR = "always_on"
  const val SAMPLE_RATE = 16_000
  const val DATA_OFFSET = 44

  fun root(context: Context): File = File(context.applicationInfo.dataDir, ROOT_DIR)

  fun sessionsDir(context: Context): File = File(root(context), "sessions").also { it.mkdirs() }

  fun audioDir(context: Context): File = File(root(context), "audio").also { it.mkdirs() }

  fun transcriptsDir(context: Context): File = File(root(context), "transcripts").also { it.mkdirs() }

  fun newSessionId(nowMs: Long): String {
    val fmt = java.text.SimpleDateFormat("yyyyMMdd-HHmmss", java.util.Locale.US)
    return fmt.format(java.util.Date(nowMs)) + "-" + "%03d".format((nowMs % 1000).toInt().let { if (it < 0) it + 1000 else it })
  }

  fun wavHeader(dataBytes: Int): ByteArray {
    val fileSize = dataBytes + 36
    val b = ByteBuffer.allocate(DATA_OFFSET).order(ByteOrder.LITTLE_ENDIAN)
    b.put("RIFF".toByteArray(StandardCharsets.US_ASCII))
    b.putInt(fileSize)
    b.put("WAVE".toByteArray(StandardCharsets.US_ASCII))
    b.put("fmt ".toByteArray(StandardCharsets.US_ASCII))
    b.putInt(16)
    b.putShort(1)
    b.putShort(1)
    b.putInt(SAMPLE_RATE)
    b.putInt(SAMPLE_RATE * 2)
    b.putShort(2)
    b.putShort(16)
    b.put("data".toByteArray(StandardCharsets.US_ASCII))
    b.putInt(dataBytes)
    return b.array()
  }

  /** 把已写入但未封口的 `.part` WAV 头按实际长度补齐并 fsync；返回 PCM 数据字节数。 */
  fun repairPart(part: File): Long {
    val data = (part.length() - DATA_OFFSET).coerceAtLeast(0L)
    RandomAccessFile(part, "rw").use { raf ->
      raf.seek(0)
      raf.write(wavHeader(data.toInt()))
      raf.fd.sync()
    }
    return data
  }

  fun writeJsonAtomic(file: File, json: JSONObject) {
    file.parentFile?.mkdirs()
    val tmp = File(file.parentFile, "${file.name}.tmp")
    tmp.writeText(json.toString(2), Charsets.UTF_8)
    if (file.exists()) file.delete()
    if (!tmp.renameTo(file)) {
      file.writeText(json.toString(2), Charsets.UTF_8)
      tmp.delete()
    }
  }

  fun readSession(sessionsDir: File, sessionId: String): JSONObject? {
    val file = File(sessionsDir, "$sessionId.json")
    if (!file.isFile) return null
    return try {
      JSONObject(file.readText(Charsets.UTF_8))
    } catch (e: Exception) {
      Log.w(TAG, "读取 session 失败 ${file.name}: ${e.message}")
      null
    }
  }

  private fun chunkArray(session: JSONObject): JSONArray {
    var chunks = session.optJSONArray("chunks")
    if (chunks == null) {
      chunks = JSONArray()
      session.put("chunks", chunks)
    }
    return chunks
  }

  private fun findChunk(chunks: JSONArray, chunkId: String): JSONObject? {
    for (i in 0 until chunks.length()) {
      val c = chunks.optJSONObject(i) ?: continue
      if (c.optString("id") == chunkId) return c
    }
    return null
  }

  /**
   * 崩溃/掉电恢复：
   * 1) 所有 audio/ 下未封口的 .part 按实际字节补 WAV 头 → 改名 `.wav`，并在 session 中登记/更新；
   * 2) 所有未结束（recording/paused）的 session 标 `interrupted` + `gap(crash)`，不自动开录。
   *
   * 只能在确认没有活跃的全天录音服务时调用。返回恢复/标记的会话数。
   */
  fun recoverAll(context: Context): Int {
    val sessionsDir = sessionsDir(context)
    val audioDir = audioDir(context)
    var recovered = 0
    val now = System.currentTimeMillis()

    // 1) 处理所有未封口文件（含 manifest 里没来得及登记的孤儿）。
    val parts = audioDir.listFiles { f -> f.isFile && f.name.endsWith(".part") } ?: emptyArray()
    for (part in parts) {
      val chunkId = part.name.removeSuffix(".part")
      val sessionId = if (chunkId.contains("-c")) chunkId.substringBeforeLast("-c") else chunkId
      try {
        val data = repairPart(part)
        val finalFile = File(audioDir, "$chunkId.wav")
        if (finalFile.exists()) finalFile.delete()
        if (!part.renameTo(finalFile)) {
          part.copyTo(finalFile, overwrite = true)
          part.delete()
        }
        val sessionFile = File(sessionsDir, "$sessionId.json")
        val session =
          readSession(sessionsDir, sessionId)
            ?: JSONObject().apply {
              put("version", 1)
              put("sessionId", sessionId)
              put("startedAt", finalFile.lastModified() - data / 32)
              put("state", "interrupted")
              put("stopReason", "crash")
              put("inputDevice", "未知")
              put("audioSource", "UNKNOWN")
              put("recordingMs", data / 32)
              put("processedMs", data / 32)
              put("speechMs", 0)
              put("savedMs", data / 32)
              put("discardedMs", 0)
              put("totalBytes", data)
              put("gaps", JSONArray())
              put("events", JSONArray())
              put("chunks", JSONArray())
            }
        val chunks = chunkArray(session)
        var chunk = findChunk(chunks, chunkId)
        if (chunk == null) {
          val seq = chunkId.substringAfterLast("-c").toIntOrNull() ?: (chunks.length() + 1)
          chunk = JSONObject().apply {
            put("id", chunkId)
            put("seq", seq)
            put("fileName", "audio/$chunkId.wav")
            put("sealed", true)
            put("startedAt", (session.optLong("startedAt", finalFile.lastModified())).coerceAtMost(finalFile.lastModified()))
            put("endedAt", finalFile.lastModified())
            put("durationMs", data / 32)
            put("bytes", data)
            put("speechMs", 0)
            put("segments", JSONArray())
          }
          chunks.put(chunk)
        } else {
          chunk.put("sealed", true)
          val startedAt = chunk.optLong("startedAt", finalFile.lastModified())
          chunk.put("startedAt", startedAt)
          chunk.put("endedAt", chunk.optLong("endedAt", startedAt + data / 32).coerceAtLeast(startedAt + data / 32))
          chunk.put("durationMs", data / 32)
          chunk.put("bytes", data)
        }
        if (session.optString("state") == "recording" || session.optString("state") == "paused") {
          markInterrupted(session, now, "recover")
        } else if (session.optString("state") == "" || session.optString("state") == "ended") {
          // 已结束会话的未封口文件只修复/补挂，不改历史状态；但若 ended 缺失则补齐。
          if (session.isNull("endedAt")) session.put("endedAt", now)
        }
        // 重算基础统计（保留 processedMs/captured 的保守值）。
        var totalBytes = 0L
        var speechMs = 0L
        for (i in 0 until chunks.length()) {
          val c = chunks.optJSONObject(i) ?: continue
          totalBytes += c.optLong("bytes", 0)
          speechMs += c.optLong("speechMs", 0)
        }
        session.put("totalBytes", totalBytes)
        session.put("savedMs", totalBytes / 32)
        session.put("fileCount", chunks.length())
        if (session.optLong("processedMs", 0) < totalBytes / 32) {
          session.put("processedMs", totalBytes / 32)
          session.put("recordingMs", totalBytes / 32)
        }
        session.put("discardedMs", (session.optLong("processedMs", 0) - totalBytes / 32).coerceAtLeast(0))
        session.put("speechMs", speechMs)
        ensureMetaArrays(session)
        writeJsonAtomic(sessionFile, session)
        recovered += 1
      } catch (e: Exception) {
        Log.w(TAG, "恢复 $chunkId 失败: ${e.message}")
      }
    }

    // 2) 没有 .part 但仍标 recording/paused 的会话：只标 interrupted。
    val files = sessionsDir.listFiles { f -> f.isFile && f.name.endsWith(".json") } ?: emptyArray()
    for (file in files) {
      val session = try { JSONObject(file.readText(Charsets.UTF_8)) } catch (_: Exception) { continue }
      val st = session.optString("state")
      if (st == "recording" || st == "paused") {
        markInterrupted(session, now, "recover")
        ensureMetaArrays(session)
        writeJsonAtomic(file, session)
        recovered += 1
      }
    }
    return recovered
  }

  private fun markInterrupted(session: JSONObject, now: Long, eventType: String) {
    session.put("state", "interrupted")
    session.put("stopReason", "crash")
    if (session.isNull("endedAt") || session.optLong("endedAt", 0) == 0L) session.put("endedAt", now)
    val gaps = session.optJSONArray("gaps") ?: JSONArray().also { session.put("gaps", it) }
    // 关闭仍打开的 pause gap
    for (i in 0 until gaps.length()) {
      val g = gaps.optJSONObject(i) ?: continue
      if (g.isNull("endedAt") || g.optLong("endedAt", 0) == 0L) g.put("endedAt", now)
    }
    val events = session.optJSONArray("events") ?: JSONArray().also { session.put("events", it) }
    events.put(JSONObject().apply {
      put("at", now)
      put("type", eventType)
      put("detail", "进程中断后恢复；已封口分片保留")
    })
    gaps.put(JSONObject().apply {
      put("startedAt", now)
      put("endedAt", now)
      put("reason", "crash")
    })
  }

  private fun ensureMetaArrays(session: JSONObject) {
    if (session.optJSONArray("gaps") == null) session.put("gaps", JSONArray())
    if (session.optJSONArray("events") == null) session.put("events", JSONArray())
    if (session.optJSONArray("chunks") == null) session.put("chunks", JSONArray())
  }
}
