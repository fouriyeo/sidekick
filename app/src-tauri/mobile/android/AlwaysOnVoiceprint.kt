package dev.sidekick.app

import android.content.Context
import android.util.Log
import com.k2fsa.sherpa.onnx.SpeakerEmbeddingExtractor
import com.k2fsa.sherpa.onnx.SpeakerEmbeddingExtractorConfig
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.io.FileOutputStream
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sqrt

/**
 * 全天录音·端侧声纹试点（全部在本机，不把声纹向量或原始音频发到服务器）。
 *
 * 模型：sherpa-onnx 2.0.4 + CAM++ 中文 16k（3dspeaker_speech_campplus_sv_zh-cn_16k-common.onnx）。
 * 注册：读取 App 私有目录 always_on/voiceprint/enroll 下的 WAV 文件（16k mono PCM16）作为「我」的模板。
 * 识别：对已封口分片按 5 秒非重叠窗口切分，能量活跃 ≥3 秒才做嵌入，其余标待确认；
 *      与我的模板余弦 ≥ ME_THRESHOLD 才标「疑似我」，其余一律「待确认」。
 *      阈值未经他人样本校准，且没有他人的长期模板，所以先导版不自动判「他人」，
 *      避免把轻声/远场/回放导致偏低的本人相似度误标成他人；也不能算 Gate 0 通过。
 */
object AlwaysOnVoiceprint {
  private const val TAG = "AlwaysOnVoiceprint"
  private const val MODEL_ASSET = "3dspeaker_speech_campplus_sv_zh-cn_16k-common.onnx"
  private const val MODEL_FILE = "campplus_zh_16k_common.onnx"
  private const val MODEL_LABEL = "campplus_zh_16k_common"
  private const val SAMPLE_RATE = 16000
  private const val WINDOW_MS = 5000
  private const val ACTIVE_FRAME_MS = 20
  private const val MIN_ACTIVE_MS = 3000
  // 窗口活跃门限比录音 VAD 更低（-58 dBFS）：远场/回放的轻声也尽量进入声纹判断；
  // 只是决定窗口是否拿去做嵌入，不是录音是否保存的门槛。
  private const val ACTIVE_DB = -58.0
  // 占位阈值：没有他人样本时无法算 FAR/EER；只用于先导版展示，后续须用他人样本校准。
  private const val ME_THRESHOLD = 0.62
  // 预留给后续「已注册他人模板 + 校准」后使用；当前逻辑不会用低分自动判「他人」。
  private const val OTHER_THRESHOLD = 0.45
  private const val MIN_TEMPLATE_ACTIVE_MS = 2000
  private const val MAX_TEMPLATE_ACTIVE_MS = 30000

  private var extractor: SpeakerEmbeddingExtractor? = null
  private var extractorModelPath: String? = null

  private fun root(context: Context): File = AlwaysOnStorage.root(context)
  private fun voiceprintDir(context: Context): File =
    File(root(context), "voiceprint").apply { mkdirs() }
  private fun enrollDir(context: Context): File =
    File(voiceprintDir(context), "enroll").apply { mkdirs() }
  private fun modelsDir(context: Context): File =
    File(voiceprintDir(context), "models").apply { mkdirs() }
  private fun analysisDir(context: Context): File =
    File(voiceprintDir(context), "analysis").apply { mkdirs() }
  private fun templatesFile(context: Context): File =
    File(voiceprintDir(context), "templates.json")

  private fun enrollSamples(context: Context): List<File> =
    enrollDir(context)
      .listFiles { file -> file.isFile && file.name.lowercase().endsWith(".wav") }
      ?.sortedBy { it.name }
      ?: emptyList()

  /** 模型在 assets 里；首次使用时复制到私有目录，再从普通文件路径加载（避免压缩 asset 的随机读问题）。 */
  private fun ensureModelFile(context: Context): File {
    val target = File(modelsDir(context), MODEL_FILE)
    if (target.isFile && target.length() > 1_000_000L) return target
    val temp = File(modelsDir(context), "$MODEL_FILE.tmp")
    context.assets.open(MODEL_ASSET).use { input ->
      FileOutputStream(temp).use { output ->
        val buffer = ByteArray(256 * 1024)
        while (true) {
          val read = input.read(buffer)
          if (read <= 0) break
          output.write(buffer, 0, read)
        }
        output.fd.sync()
      }
    }
    if (temp.length() <= 1_000_000L) {
      temp.delete()
      throw IllegalStateException("声纹模型安装失败（文件过小）")
    }
    if (target.exists()) target.delete()
    if (!temp.renameTo(target)) {
      temp.delete()
      throw IllegalStateException("声纹模型安装失败（无法落盘）")
    }
    return target
  }

  @Synchronized
  private fun ensureExtractor(context: Context): SpeakerEmbeddingExtractor {
    val model = ensureModelFile(context)
    val existing = extractor
    if (existing != null && extractorModelPath == model.absolutePath) return existing
    try {
      existing?.release()
    } catch (_: Throwable) {
      // 忽略旧实例释放错误
    }
    extractor = null
    extractorModelPath = null
    val config =
      SpeakerEmbeddingExtractorConfig(
        model = model.absolutePath,
        numThreads = 2,
        debug = false,
        provider = "cpu",
      )
    val created = SpeakerEmbeddingExtractor(config = config)
    extractor = created
    extractorModelPath = model.absolutePath
    Log.i(TAG, "CAM++ extractor ready dim=${created.dim()}")
    return created
  }

  private class WavData(val samples: FloatArray, val sampleRate: Int) {
    val durationMs: Long get() = samples.size * 1000L / sampleRate
  }

  private fun readU16(data: ByteArray, offset: Int): Int =
    (data[offset].toInt() and 0xFF) or ((data[offset + 1].toInt() and 0xFF) shl 8)

  private fun readU32(data: ByteArray, offset: Int): Int =
    (data[offset].toInt() and 0xFF) or
      ((data[offset + 1].toInt() and 0xFF) shl 8) or
      ((data[offset + 2].toInt() and 0xFF) shl 16) or
      ((data[offset + 3].toInt() and 0xFF) shl 24)

  private fun readWav(file: File): WavData {
    val data = file.readBytes()
    if (data.size < 44 || String(data, 0, 4, Charsets.US_ASCII) != "RIFF") {
      throw IllegalArgumentException("不是有效 WAV：${file.name}")
    }
    var sampleRate = 0
    var channels = 0
    var bits = 0
    var dataOffset = -1
    var dataSize = 0
    var offset = 12
    while (offset + 8 <= data.size) {
      val id = String(data, offset, 4, Charsets.US_ASCII)
      val size = readU32(data, offset + 4)
      val body = offset + 8
      if (id == "fmt " && body + 16 <= data.size) {
        channels = readU16(data, body + 2)
        sampleRate = readU32(data, body + 4)
        bits = readU16(data, body + 14)
      } else if (id == "data") {
        dataOffset = body
        dataSize = min(size, data.size - body).coerceAtLeast(0)
        break
      }
      if (size < 0) break
      offset = body + size + (size and 1)
    }
    if (dataOffset < 0 || channels != 1 || bits != 16 || sampleRate != SAMPLE_RATE) {
      throw IllegalArgumentException(
        "只支持 16kHz 单声道 PCM16 WAV（实际 ${sampleRate}Hz/${channels}ch/${bits}bit）",
      )
    }
    val count = dataSize / 2
    val samples = FloatArray(count)
    for (i in 0 until count) {
      val p = dataOffset + i * 2
      val value = ((data[p].toInt() and 0xFF) or (data[p + 1].toInt() shl 8)).toShort()
      samples[i] = value / 32768f
    }
    return WavData(samples, sampleRate)
  }

  private fun frameCount(samples: Int): Int = samples / (SAMPLE_RATE * ACTIVE_FRAME_MS / 1000)

  private fun frameIsActive(samples: FloatArray, frameStart: Int, frameLen: Int): Boolean {
    if (frameStart < 0 || frameStart + frameLen > samples.size || frameLen <= 0) return false
    var sum = 0.0
    for (i in frameStart until frameStart + frameLen) {
      val v = samples[i].toDouble()
      sum += v * v
    }
    val db = 20.0 * kotlin.math.log10(sqrt(sum / frameLen) + 1e-9)
    return db > ACTIVE_DB
  }

  private fun activeMsInRange(samples: FloatArray, startSample: Int, endSample: Int): Int {
    val frameLen = SAMPLE_RATE * ACTIVE_FRAME_MS / 1000
    var active = 0
    var pos = startSample
    while (pos + frameLen <= endSample && pos + frameLen <= samples.size) {
      if (frameIsActive(samples, pos, frameLen)) active++
      pos += frameLen
    }
    return active * ACTIVE_FRAME_MS
  }

  /** 去掉首尾静音，返回活跃语音跨度（首尾各留 60ms 缓冲），最长 30 秒。 */
  private fun activeSpan(samples: FloatArray): IntRange? {
    val frameLen = SAMPLE_RATE * ACTIVE_FRAME_MS / 1000
    val total = frameCount(samples.size)
    var first = -1
    var last = -1
    for (i in 0 until total) {
      if (frameIsActive(samples, i * frameLen, frameLen)) {
        if (first < 0) first = i
        last = i
      }
    }
    if (first < 0 || last < first) return null
    val margin = 3 * frameLen
    val start = max(0, first * frameLen - margin)
    val end = min(samples.size, (last + 1) * frameLen + margin)
    val maxSamples = SAMPLE_RATE * MAX_TEMPLATE_ACTIVE_MS / 1000
    return start until min(end, start + maxSamples)
  }

  private fun l2Normalize(values: FloatArray): FloatArray {
    var sum = 0.0
    for (value in values) sum += value.toDouble() * value.toDouble()
    val norm = sqrt(sum)
    val out = FloatArray(values.size)
    if (norm < 1e-12) return out
    for (i in values.indices) out[i] = (values[i] / norm).toFloat()
    return out
  }

  private fun embed(context: Context, samples: FloatArray): FloatArray {
    val ext = ensureExtractor(context)
    val stream = ext.createStream()
    try {
      stream.acceptWaveform(samples, SAMPLE_RATE)
      stream.inputFinished()
      if (!ext.isReady(stream)) throw IllegalStateException("声纹模型认为输入尚未就绪")
      return l2Normalize(ext.compute(stream))
    } finally {
      stream.release()
    }
  }

  private fun cosine(a: FloatArray, b: FloatArray): Double {
    val n = min(a.size, b.size)
    var dot = 0.0
    for (i in 0 until n) dot += a[i].toDouble() * b[i].toDouble()
    return dot
  }

  private fun atomicWrite(file: File, text: String) {
    file.parentFile?.mkdirs()
    val temp = File(file.parentFile, "${file.name}.tmp")
    FileOutputStream(temp).use { output ->
      output.write(text.toByteArray(Charsets.UTF_8))
      output.fd.sync()
    }
    if (file.exists()) file.delete()
    if (!temp.renameTo(file)) {
      temp.delete()
      throw IllegalStateException("无法写入 ${file.name}")
    }
  }

  private fun fail(code: String, error: String): JSONObject =
    JSONObject().put("ok", false).put("code", code).put("error", error)

  private fun loadTemplates(context: Context): List<Pair<String, FloatArray>> {
    val file = templatesFile(context)
    if (!file.isFile) return emptyList()
    val root = JSONObject(file.readText(Charsets.UTF_8))
    val array = root.optJSONArray("myTemplates") ?: JSONArray()
    val result = ArrayList<Pair<String, FloatArray>>()
    for (i in 0 until array.length()) {
      val item = array.optJSONObject(i) ?: continue
      val embedding = item.optJSONArray("embedding") ?: continue
      val vector = FloatArray(embedding.length()) { embedding.optDouble(it, 0.0).toFloat() }
      if (vector.isNotEmpty()) {
        result.add((item.optString("label", item.optString("id", "my-$i"))) to vector)
      }
    }
    return result
  }

  /** 用 always_on/voiceprint/enroll 下的 16k WAV 注册「我的声纹」模板。 */
  @Synchronized
  fun enroll(context: Context): JSONObject {
    return try {
      val files = enrollSamples(context)
      if (files.isEmpty()) {
        return fail("voiceprint_no_samples", "没有找到声纹注册样本（voiceprint/enroll/*.wav）")
      }
      val templates = JSONArray()
      var skipped = 0
      for ((index, file) in files.withIndex()) {
        try {
          val wav = readWav(file)
          val span = activeSpan(wav.samples)
          if (span == null || span.last - span.first < SAMPLE_RATE * MIN_TEMPLATE_ACTIVE_MS / 1000) {
            skipped++
            continue
          }
          val embedding = embed(context, wav.samples.copyOfRange(span.first, span.last + 1))
          val item =
            JSONObject()
              .put("id", "my-${index + 1}")
              .put("label", file.nameWithoutExtension)
              .put("source", file.name)
              .put("activeMs", (span.last - span.first + 1) * 1000L / SAMPLE_RATE)
              .put("embedding", JSONArray().also { arr -> for (v in embedding) arr.put(v.toDouble()) })
          templates.put(item)
        } catch (error: Exception) {
          Log.w(TAG, "enroll sample failed: ${file.name}: ${error.message}")
          skipped++
        }
      }
      if (templates.length() == 0) {
        return fail("voiceprint_enrollment_failed", "声纹样本都无法用于注册（需要 ≥2 秒的有效人声）")
      }
      val root =
        JSONObject()
          .put("version", 1)
          .put("model", MODEL_LABEL)
          .put("updatedAt", System.currentTimeMillis())
          .put("provenance", "user_enrolled_local_samples")
          .put("calibrated", false)
          .put("thresholds", JSONObject().put("me", ME_THRESHOLD).put("other", OTHER_THRESHOLD))
          .put("myTemplates", templates)
          .put("others", JSONArray())
      atomicWrite(templatesFile(context), root.toString(2))
      Log.i(TAG, "enrolled my voice templates=${templates.length()} skipped=$skipped")
      JSONObject()
        .put("ok", true)
        .put("enrolled", templates.length())
        .put("skipped", skipped)
        .put("thresholds", JSONObject().put("me", ME_THRESHOLD).put("other", OTHER_THRESHOLD))
        .put("calibrated", false)
    } catch (error: Throwable) {
      Log.w(TAG, "enroll failed: ${error.message}")
      fail("voiceprint_enroll_error", "声纹注册失败：${error.message ?: "未知错误"}")
    }
  }

  /** 只读状态：模板数 / 注册样本数 / 已分析分片数。 */
  @Synchronized
  fun status(context: Context): JSONObject {
    return try {
      val samples = enrollSamples(context).size
      val templates = loadTemplates(context)
      val analyses = analysisDir(context).listFiles { f -> f.isFile && f.name.endsWith(".json") }?.size ?: 0
      JSONObject()
        .put("ok", true)
        .put("enrolled", templates.size)
        .put("samples", samples)
        .put("analyzed", analyses)
        .put("model", MODEL_LABEL)
        .put("calibrated", false)
        .put("thresholds", JSONObject().put("me", ME_THRESHOLD).put("other", OTHER_THRESHOLD))
    } catch (error: Throwable) {
      fail("voiceprint_status_error", error.message ?: "读取声纹状态失败")
    }
  }

  /** 对一个已封口分片按 5 秒非重叠窗口做声纹归属试点分析，结果写 voiceprint/analysis/<chunkId>.json。 */
  @Synchronized
  fun analyzeChunk(context: Context, chunkId: String): JSONObject {
    return try {
      if (!Regex("^[A-Za-z0-9_-]{1,128}$").matches(chunkId)) {
        return fail("invalid_chunk_id", "分片 ID 不合法")
      }
      val templates = loadTemplates(context)
      if (templates.isEmpty()) {
        return fail("voiceprint_no_templates", "尚未注册我的声纹，请先完成声纹注册")
      }
      val wavFile = File(AlwaysOnStorage.audioDir(context), "$chunkId.wav")
      if (!wavFile.isFile) return fail("chunk_not_found", "找不到已封口的分片音频")
      val wav = readWav(wavFile)
      val samples = wav.samples
      val windowSamples = SAMPLE_RATE * WINDOW_MS / 1000
      val spans = JSONArray()
      var meMs = 0L
      var otherMs = 0L
      var pendingMs = 0L
      var pos = 0
      while (pos < samples.size) {
        val end = min(pos + windowSamples, samples.size)
        val lengthMs = (end - pos) * 1000L / SAMPLE_RATE
        val activeMs = activeMsInRange(samples, pos, end)
        if (activeMs >= 250 && lengthMs >= 500) {
          val span = JSONObject()
          if (activeMs < MIN_ACTIVE_MS) {
            span
              .put("startMs", pos * 1000L / SAMPLE_RATE)
              .put("endMs", end * 1000L / SAMPLE_RATE)
              .put("label", "pending")
              .put("reason", "too_short")
            pendingMs += lengthMs
          } else {
            val embedding = embed(context, samples.copyOfRange(pos, end))
            var best = -1.0
            var nearest = ""
            for ((label, vector) in templates) {
              val score = cosine(embedding, vector)
              if (score > best) {
                best = score
                nearest = label
              }
            }
            // 宁可待确认：未校准时低分不自动判他人（远场/回放的本人也可能只有 0.35–0.45）。
            val label = if (best >= ME_THRESHOLD) "me" else "pending"
            if (label == "me") meMs += lengthMs
            else if (label == "other") otherMs += lengthMs
            else pendingMs += lengthMs
            span
              .put("startMs", pos * 1000L / SAMPLE_RATE)
              .put("endMs", end * 1000L / SAMPLE_RATE)
              .put("label", label)
              .put("score", (kotlin.math.round(best * 1000.0) / 1000.0))
              .put("nearestTemplate", nearest)
          }
          spans.put(span)
        }
        pos = end
      }
      val result =
        JSONObject()
          .put("chunkId", chunkId)
          .put("analyzedAt", System.currentTimeMillis())
          .put("model", MODEL_LABEL)
          .put("provisional", true)
          .put("calibrated", false)
          .put("thresholds", JSONObject().put("me", ME_THRESHOLD).put("other", OTHER_THRESHOLD))
          .put("durationMs", wav.durationMs)
          .put("spans", spans)
          .put(
            "summary",
            JSONObject()
              .put("meMs", meMs)
              .put("otherMs", otherMs)
              .put("pendingMs", pendingMs)
              .put("windowMs", WINDOW_MS),
          )
      atomicWrite(File(analysisDir(context), "$chunkId.json"), result.toString(2))
      Log.i(
        TAG,
        "analyzed chunk=$chunkId spans=${spans.length()} meMs=$meMs pendingMs=$pendingMs otherMs=$otherMs",
      )
      JSONObject()
        .put("ok", true)
        .put("chunkId", chunkId)
        .put("spans", spans)
        .put(
          "summary",
          JSONObject().put("meMs", meMs).put("otherMs", otherMs).put("pendingMs", pendingMs),
        )
    } catch (error: Throwable) {
      Log.w(TAG, "analyze failed chunk=$chunkId: ${error.message}")
      fail("voiceprint_analyze_error", "声纹分析失败：${error.message ?: "未知错误"}")
    }
  }

  /** 进程退出前可显式释放原生实例；不是必须（finalize 也会）。 */
  @Synchronized
  fun release() {
    try {
      extractor?.release()
    } catch (_: Throwable) {
      // 忽略
    }
    extractor = null
    extractorModelPath = null
  }
}
