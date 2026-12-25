package dev.sidekick.app

import android.Manifest
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.media.AudioDeviceInfo
import android.media.AudioFormat
import android.media.AudioManager
import android.media.AudioRecord
import android.media.MediaRecorder
import android.os.BatteryManager
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.PowerManager
import android.os.StatFs
import android.os.SystemClock
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat
import androidx.core.content.ContextCompat
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.io.FileOutputStream
import kotlin.math.max
import kotlin.math.min
import kotlin.math.sqrt

/**
 * 全天录音先导版：常驻 `microphone` 前台服务 + 原生 AudioRecord + 保守能量 VAD + 人声分片。
 *
 * 只在用户前台动作后启动；START_NOT_STICKY，被杀不自动续录。
 * 采集/落盘全在 Kotlin 线程，不依赖 WebView；Rust 负责账本读取、转写与页面数据。
 */
class AlwaysOnRecorderService : Service() {
  data class LiveSnapshot(
    val state: String = "idle",
    val sessionId: String = "",
    val startedAt: Long = 0L,
    val recordingMs: Long = 0L,
    val speechMs: Long = 0L,
    val savedMs: Long = 0L,
    val discardedMs: Long = 0L,
    val fileCount: Int = 0,
    val totalBytes: Long = 0L,
    val inputDevice: String = "",
    val stopReason: String? = null,
    val error: String? = null,
  )

  private data class Segment(
    val startedAt: Long,
    val endedAt: Long,
    val fileOffsetMs: Long,
    val durationMs: Long,
  )

  private data class Gap(
    val startedAt: Long,
    var endedAt: Long?,
    val reason: String,
  )

  private data class Event(val at: Long, val type: String, val detail: String = "")

  private class Chunk(
    val id: String,
    val seq: Int,
    val fileName: String,
    val startedAt: Long,
    var endedAt: Long,
    var sealed: Boolean = false,
    var bytes: Long = 0L,
    var durationMs: Long = 0L,
    var speechMs: Long = 0L,
    val segments: MutableList<Segment> = mutableListOf(),
  )

  private class Session(
    val id: String,
    val startedAt: Long,
  ) {
    var endedAt: Long? = null
    var state: String = "recording"
    var stopReason: String? = null
    var inputDevice: String = "未知"
    var audioSource: String = "UNKNOWN"
    var recordingMs: Long = 0L
    var processedMs: Long = 0L
    var speechMs: Long = 0L
    var savedMs: Long = 0L
    var discardedMs: Long = 0L
    var totalBytes: Long = 0L
    val gaps: MutableList<Gap> = mutableListOf()
    val events: MutableList<Event> = mutableListOf()
    val chunks: MutableList<Chunk> = mutableListOf()
  }

  private class OpenChunk(
    val chunk: Chunk,
    val finalFile: File,
    val partFile: File,
    val out: FileOutputStream,
  )

  private data class Frame(val data: ByteArray, val atMs: Long, val db: Double, val speech: Boolean)

  private inner class CaptureRun(val token: Int) {
    private val preRoll = ArrayDeque<Frame>()
    private val pendingTail = ArrayDeque<Frame>()
    private var open: OpenChunk? = null
    private var inGroup = false
    private var speechRun = 0
    private var noiseFloorDb = -60.0
    private var groupStartAt = 0L
    private var groupLastSpeechAt = 0L
    private var groupFileOffsetMs = 0L
    private var framesSinceLive = 0
    private var framesSinceChecks = 0
    private var framesSinceDevice = 0
    private var lastDeviceCheck = 0L
    private var thread: Thread? = null

    fun start() {
      val t = Thread({ run() }, "AlwaysOnRecorder-$token")
      thread = t
      t.start()
    }

    fun join(timeoutMs: Long) {
      try {
        thread?.join(timeoutMs)
      } catch (_: InterruptedException) {
      }
    }

    private fun run() {
      var reason: String? = null
      var errMsg: String? = null
      var recorder: AudioRecord? = null
      var audioManager: AudioManager? = null
      try {
        audioManager = getSystemService(Context.AUDIO_SERVICE) as AudioManager
        val built = buildAudioRecord()
        recorder = built.first
        val source = built.second
        synchronized(lock) {
          val s = session ?: throw IllegalStateException("没有活动的录音会话")
          s.audioSource = source
          s.events.add(Event(System.currentTimeMillis(), "source", source))
          publishLocked("recording")
        }
        recorder.startRecording()
        if (recorder.recordingState != AudioRecord.RECORDSTATE_RECORDING) {
          throw IllegalStateException("录音未启动")
        }
        acquireWakeLock()
        var deviceName = deviceLabel(audioManager, recorder.routedDevice)
        synchronized(lock) {
          session?.let {
            if (it.inputDevice != deviceName) it.inputDevice = deviceName
            publishLocked("recording")
          }
        }
        Log.i(TAG, "capture start session=${snapshot().sessionId} source=$source device=$deviceName")

        val buffer = ByteArray(FRAME_BYTES)
        var fill = 0
        var zeroReads = 0
        while (true) {
          if (pauseRequested) {
            reason = "pause"
            break
          }
          if (stopRequested) {
            reason = stopReasonRequested ?: "user_stop"
            break
          }
          val n = recorder.read(buffer, fill, FRAME_BYTES - fill)
          if (n < 0) {
            reason = "preempted"
            break
          }
          if (n == 0) {
            zeroReads += 1
            if (zeroReads > 100) {
              reason = "preempted"
              break
            }
            Thread.sleep(5)
            continue
          }
          zeroReads = 0
          fill += n
          if (fill < FRAME_BYTES) continue

          val now = System.currentTimeMillis()
          val frameBytes = buffer.copyOf(FRAME_BYTES)
          fill = 0

          val mode = audioManager.mode
          if (mode == AudioManager.MODE_IN_CALL ||
            mode == AudioManager.MODE_IN_COMMUNICATION ||
            mode == AudioManager.MODE_RINGTONE
          ) {
            reason = "call"
            break
          }

          framesSinceChecks += 1
          if (framesSinceChecks >= CHECK_EVERY_FRAMES) {
            framesSinceChecks = 0
            val low = stopByResources(reason = null)
            if (low != null) {
              reason = low
              break
            }
            val newDevice = deviceLabel(audioManager, recorder.routedDevice)
            if (newDevice != deviceName) {
              deviceName = newDevice
              synchronized(lock) {
                session?.let {
                  it.inputDevice = newDevice
                  it.events.add(Event(now, "device", newDevice))
                  publishLocked("recording")
                }
              }
              Log.i(TAG, "input device changed -> $newDevice")
            }
          }

          synchronized(lock) {
            val s = session
            if (s == null) {
              reason = "error"
              break
            }
            processFrameLocked(s, frameBytes, now)
            framesSinceLive += 1
            if (framesSinceLive >= LIVE_EVERY_FRAMES) {
              framesSinceLive = 0
              publishLocked("recording")
              try {
                open?.out?.flush()
              } catch (_: Exception) {
              }
              persistLocked()
            }
          }
        }
      } catch (error: Throwable) {
        if (reason == null) reason = "error"
        errMsg = error.message ?: error.javaClass.simpleName
        Log.e(TAG, "capture failed: $errMsg")
      } finally {
        try {
          recorder?.stop()
        } catch (_: Exception) {
        }
        try {
          recorder?.release()
        } catch (_: Exception) {
        }
        synchronized(lock) {
          if (token == activeToken) {
            try {
              finishCaptureLocked(reason ?: "error", errMsg)
            } catch (error: Throwable) {
              Log.e(TAG, "finalize failed: ${error.message}")
            }
          }
        }
        releaseWakeLock()
      }
    }

    /** 每 20 ms PCM 一帧；调用方持有 lock。 */
    private fun processFrameLocked(s: Session, bytes: ByteArray, atMs: Long) {
      s.processedMs += FRAME_MS
      s.recordingMs = s.processedMs
      val db = rmsDb(bytes)
      val threshold = max(-50.0, min(-35.0, noiseFloorDb + 8.0))
      val speech = db >= threshold

      if (!inGroup) {
        if (speech) {
          speechRun += 1
        } else {
          speechRun = 0
          noiseFloorDb = (0.98 * noiseFloorDb + 0.02 * db).coerceIn(-75.0, -45.0)
        }
        preRoll.addLast(Frame(bytes, atMs, db, speech))
        while (preRoll.size > PRE_ROLL_FRAMES) preRoll.removeFirst()
        if (speechRun >= 2) {
          startGroupLocked(s, atMs)
        }
      } else {
        if (speech) {
          while (pendingTail.isNotEmpty()) {
            val pf = pendingTail.removeFirst()
            writeFrameLocked(s, pf, inGroup = true)
          }
          writeFrameLocked(s, Frame(bytes, atMs, db, true), inGroup = true)
          groupLastSpeechAt = atMs
        } else {
          pendingTail.addLast(Frame(bytes, atMs, db, false))
          if (pendingTail.size > GAP_MERGE_FRAMES) {
            closeGroupLocked(s, atMs)
          }
        }
      }
      s.discardedMs = max(0L, s.processedMs - s.savedMs)
    }

    private fun startGroupLocked(s: Session, nowMs: Long) {
      if (open == null) {
        open = openChunkLocked(s, nowMs)
      }
      val oc = open!!
      groupFileOffsetMs = oc.chunk.durationMs
      groupStartAt = nowMs - max(0, preRoll.size - 1) * FRAME_MS
      groupLastSpeechAt = nowMs
      inGroup = true
      speechRun = 0
      val frames = preRoll.toList()
      preRoll.clear()
      pendingTail.clear()
      for (f in frames) writeFrameLocked(s, f, inGroup = true)
    }

    private fun closeGroupLocked(s: Session, nowMs: Long) {
      val oc = open
      if (oc != null) {
        var wrote = 0
        while (pendingTail.isNotEmpty() && wrote < POST_ROLL_FRAMES) {
          val f = pendingTail.removeFirst()
          writeFrameLocked(s, f, inGroup = true)
          wrote += 1
        }
        open?.let { endSegment(it) }
        s.events.add(Event(nowMs, "segment", "saved group ended"))
        if (pendingTail.isNotEmpty()) {
          val rest = pendingTail.toList()
          preRoll.clear()
          for (f in rest.takeLast(PRE_ROLL_FRAMES)) preRoll.addLast(f)
          pendingTail.clear()
        }
      }
      inGroup = false
      speechRun = 0
      try {
        open?.out?.flush()
      } catch (_: Exception) {
      }
      publishLocked("recording")
      persistLocked()
    }

    /** 写一帧到当前分片；满 30 分钟自动封口并新开。调用方持有 lock。 */
    private fun writeFrameLocked(s: Session, f: Frame, inGroup: Boolean) {
      var oc = open ?: openChunkLocked(s, f.atMs).also { open = it }
      if (oc.chunk.bytes + f.data.size > limitMaxChunkBytes) {
        if (inGroup) endSegment(oc)
        sealChunkLocked(s, oc)
        oc = openChunkLocked(s, f.atMs)
        open = oc
        if (inGroup) {
          groupFileOffsetMs = 0L
          groupStartAt = f.atMs
          groupLastSpeechAt = f.atMs
        }
      }
      try {
        oc.out.write(f.data)
      } catch (error: Exception) {
        throw IllegalStateException("写入分片失败: ${error.message}")
      }
      oc.chunk.bytes += f.data.size
      oc.chunk.durationMs += FRAME_MS
      oc.chunk.endedAt = f.atMs + FRAME_MS
      if (f.speech) {
        oc.chunk.speechMs += FRAME_MS
        s.speechMs += FRAME_MS
      }
      s.totalBytes += f.data.size
      s.savedMs = s.totalBytes / BYTES_PER_MS
      s.discardedMs = max(0L, s.processedMs - s.savedMs)
    }

    private fun endSegment(oc: OpenChunk) {
      val duration = (oc.chunk.durationMs - groupFileOffsetMs).coerceAtLeast(0L)
      if (duration <= 0L) return
      oc.chunk.segments.add(
        Segment(
          startedAt = groupStartAt,
          endedAt = groupLastSpeechAt,
          fileOffsetMs = groupFileOffsetMs,
          durationMs = duration,
        ),
      )
    }

    private fun openChunkLocked(s: Session, nowMs: Long): OpenChunk {
      val seq = nextSeq
      nextSeq += 1
      val chunkId = "${s.id}-c" + "%04d".format(seq)
      val finalFile = File(audioDir, "$chunkId.wav")
      val partFile = File(audioDir, "$chunkId.part")
      val out = FileOutputStream(partFile, false)
      out.write(AlwaysOnStorage.wavHeader(0))
      out.flush()
      val chunk =
        Chunk(
          id = chunkId,
          seq = seq,
          fileName = "audio/$chunkId.wav",
          startedAt = nowMs,
          endedAt = nowMs,
        )
      s.chunks.add(chunk)
      return OpenChunk(chunk, finalFile, partFile, out)
    }

    private fun sealChunkLocked(s: Session, oc: OpenChunk) {
      try {
        oc.out.flush()
        oc.out.fd.sync()
      } catch (_: Exception) {
      }
      try {
        oc.out.close()
      } catch (_: Exception) {
      }
      if (oc.chunk.bytes <= 0L) {
        try {
          oc.partFile.delete()
        } catch (_: Exception) {
        }
        s.chunks.remove(oc.chunk)
        return
      }
      // 先按实际 PCM 字节数把占位头补齐并 fsync，再改名；否则普通停止/切分得到的 WAV 头里
      // RIFF/data 长度为 0，系统播放器可能能猜出时长，但严格解析（ffprobe、声纹引擎）会读到 0 帧。
      try {
        val dataBytes = AlwaysOnStorage.repairPart(oc.partFile)
        if (dataBytes != oc.chunk.bytes) {
          Log.w(TAG, "seal size mismatch chunk=${oc.chunk.id} recorded=${oc.chunk.bytes} actual=$dataBytes")
          oc.chunk.bytes = dataBytes
        }
      } catch (error: Exception) {
        Log.e(TAG, "seal header repair failed chunk=${oc.chunk.id}: ${error.message}")
      }
      try {
        if (oc.finalFile.exists()) oc.finalFile.delete()
        if (!oc.partFile.renameTo(oc.finalFile)) {
          oc.partFile.copyTo(oc.finalFile, overwrite = true)
          oc.partFile.delete()
        }
      } catch (error: Exception) {
        Log.e(TAG, "seal rename failed: ${error.message}")
      }
      oc.chunk.sealed = true
      if (open === oc) open = null
    }

    /** 把未结束的语音组团尾封口并封口当前分片。调用方持有 lock。 */
    private fun finishOpenLocked(s: Session, nowMs: Long) {
      if (inGroup) {
        val oc = open
        if (oc != null) {
          var wrote = 0
          while (pendingTail.isNotEmpty() && wrote < POST_ROLL_FRAMES) {
            val f = pendingTail.removeFirst()
            writeFrameLocked(s, f, inGroup = true)
            wrote += 1
          }
          open?.let { endSegment(it) }
        }
        pendingTail.clear()
        inGroup = false
      }
      open?.let { sealChunkLocked(s, it) }
      open = null
      preRoll.clear()
    }

    private fun finishCaptureLocked(reason: String, errMsg: String?) {
      val s = session ?: return
      finishOpenLocked(s, System.currentTimeMillis())
      s.recordingMs = s.processedMs
      val now = System.currentTimeMillis()
      if (reason == "pause") {
        s.state = "paused"
        s.gaps.add(Gap(now, null, "user_pause"))
        s.events.add(Event(now, "pause"))
        pauseRequested = false
        state = STATE_PAUSED
        publishLocked("paused")
        persistLocked()
        mainHandler.post { updateNotification(notificationPaused(s)) }
        return
      }
      if (!errMsg.isNullOrBlank()) s.events.add(Event(now, "error", errMsg))
      if (reason != "user_stop") {
        s.gaps.add(Gap(now, now, reason))
      }
      s.events.add(Event(now, "stop", reason))
      endSessionLocked(s, reason, now)
      val abnormal = reason != "user_stop"
      mainHandler.post {
        stopForegroundCompat()
        if (abnormal) notifyStopped(reason)
        stopSelf()
      }
    }
  }

  private val lock = Any()
  private val mainHandler = Handler(Looper.getMainLooper())
  private lateinit var sessionsDir: File
  private lateinit var audioDir: File

  @Volatile private var state = STATE_IDLE
  @Volatile private var pauseRequested = false
  @Volatile private var stopRequested = false
  @Volatile private var stopReasonRequested: String? = null
  @Volatile private var activeToken = 0
  private var tokenCounter = 0
  private var nextSeq = 1
  private var session: Session? = null
  private var activeRun: CaptureRun? = null
  private var wakeLock: PowerManager.WakeLock? = null
  private var limitMaxChunkBytes = MAX_CHUNK_BYTES
  private var limitLowBatteryPercent = LOW_BATTERY_PERCENT
  private var limitLowStorageBytes = LOW_STORAGE_BYTES

  override fun onCreate() {
    super.onCreate()
    sessionsDir = AlwaysOnStorage.sessionsDir(this)
    audioDir = AlwaysOnStorage.audioDir(this)
    AlwaysOnStorage.transcriptsDir(this)
    loadDebugLimits()
    createChannel()
  }

  /**
   * 仅 debug 构建：允许 QA 通过 App 私有目录 `always_on/debug_limits.json` 临时改短阈值，
   * 以真机验证 30 分钟切分、低电、低存储等低频分支。release 构建永远读不到覆盖值。
   */
  private fun loadDebugLimits() {
    if (!BuildConfig.DEBUG) return
    try {
      val file = File(AlwaysOnStorage.root(this), "debug_limits.json")
      if (!file.isFile) return
      val json = JSONObject(file.readText(Charsets.UTF_8))
      if (json.has("maxChunkMs")) {
        limitMaxChunkBytes = json.getLong("maxChunkMs").coerceAtLeast(1_000L) * BYTES_PER_MS
      }
      if (json.has("lowBatteryPercent")) {
        limitLowBatteryPercent = json.getInt("lowBatteryPercent").coerceIn(1, 100)
      }
      if (json.has("lowStorageBytes")) {
        limitLowStorageBytes = json.getLong("lowStorageBytes").coerceAtLeast(0L)
      }
      Log.i(TAG, "debug limits applied: maxChunkBytes=$limitMaxChunkBytes lowBattery=$limitLowBatteryPercent lowStorage=$limitLowStorageBytes")
    } catch (error: Exception) {
      Log.w(TAG, "read debug limits failed: ${error.message}")
    }
  }

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    when (intent?.action) {
      ACTION_START -> startSession()
      ACTION_PAUSE -> requestPause()
      ACTION_RESUME -> resumeSession()
      ACTION_STOP -> requestStop(intent.getStringExtra(EXTRA_REASON) ?: "user_stop")
      else -> {
        if (state == STATE_IDLE) stopSelf()
      }
    }
    return START_NOT_STICKY
  }

  override fun onBind(intent: Intent?): IBinder? = null

  override fun onDestroy() {
    synchronized(lock) {
      if (state == STATE_RECORDING) {
        stopReasonRequested = "error"
        stopRequested = true
      }
    }
    activeRun?.join(1500)
    synchronized(lock) {
      if (state == STATE_PAUSED) {
        closePausedGapLocked()
        val s = session
        if (s != null) endSessionLocked(s, "error", System.currentTimeMillis())
      }
    }
    releaseWakeLock()
    super.onDestroy()
  }

  private fun hasPermissions(): Boolean {
    val mic = ContextCompat.checkSelfPermission(this, Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED
    val notif =
      Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU ||
        ContextCompat.checkSelfPermission(this, Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED
    return mic && notif
  }

  private fun startSession() {
    synchronized(lock) {
      if (state != STATE_IDLE) return
      if (!hasPermissions()) {
        Log.w(TAG, "missing permission; refusing start")
        live = LiveSnapshot(state = "idle", error = "需要麦克风与通知权限")
        stopSelf()
        return
      }
      val now = System.currentTimeMillis()
      live = LiveSnapshot(state = "idle")
      val s = Session(AlwaysOnStorage.newSessionId(now), now)
      s.events.add(Event(now, "start"))
      session = s
      nextSeq = 1
      pauseRequested = false
      stopRequested = false
      stopReasonRequested = null
      state = STATE_RECORDING
      try {
        startForegroundCompat(notificationRecording(s))
      } catch (error: Exception) {
        Log.e(TAG, "startForeground failed: ${error.message}")
        state = STATE_IDLE
        session = null
        live = LiveSnapshot(state = "idle", error = "无法启动前台服务")
        stopSelf()
        return
      }
      // 在开始新会话前先收尾旧崩溃遗留的 .part；必须在服务无活动录音时做。
      try {
        AlwaysOnStorage.recoverAll(this)
      } catch (error: Exception) {
        Log.w(TAG, "recover before start failed: ${error.message}")
      }
      // recoverAll 不会碰本次新 session（尚未落盘），初始化本会话 manifest。
      acquireWakeLock()
      val token = ++tokenCounter
      activeToken = token
      val run = CaptureRun(token)
      activeRun = run
      publishLocked("recording")
      persistLocked()
      run.start()
    }
  }

  private fun requestPause() {
    synchronized(lock) {
      if (state == STATE_RECORDING) {
        pauseRequested = true
      }
    }
  }

  private fun resumeSession() {
    synchronized(lock) {
      if (state != STATE_PAUSED) return
      val s = session ?: return
      if (!hasPermissions()) {
        live = live.copy(error = "需要麦克风与通知权限")
        return
      }
      val now = System.currentTimeMillis()
      val openGap = s.gaps.lastOrNull { it.endedAt == null }
      openGap?.endedAt = now
      s.state = "recording"
      s.events.add(Event(now, "resume"))
      state = STATE_RECORDING
      pauseRequested = false
      stopRequested = false
      stopReasonRequested = null
      val token = ++tokenCounter
      activeToken = token
      val run = CaptureRun(token)
      activeRun = run
      updateNotification(notificationRecording(s))
      acquireWakeLock()
      publishLocked("recording")
      persistLocked()
      run.start()
    }
  }

  private fun requestStop(reason: String) {
    synchronized(lock) {
      if (state == STATE_RECORDING) {
        stopReasonRequested = reason
        stopRequested = true
        return
      }
      if (state == STATE_PAUSED) {
        closePausedGapLocked()
        val s = session ?: return
        val now = System.currentTimeMillis()
        if (reason != "user_stop") s.gaps.add(Gap(now, now, reason))
        s.events.add(Event(now, "stop", reason))
        endSessionLocked(s, reason, now)
        stopForegroundCompat()
        if (reason != "user_stop") notifyStopped(reason)
        stopSelf()
      }
    }
  }

  private fun closePausedGapLocked() {
    val s = session ?: return
    val now = System.currentTimeMillis()
    s.gaps.lastOrNull { it.endedAt == null }?.endedAt = now
  }

  private fun endSessionLocked(s: Session, reason: String, now: Long) {
    s.state = "ended"
    s.endedAt = now
    s.stopReason = reason
    s.recordingMs = s.processedMs
    state = STATE_IDLE
    pauseRequested = false
    stopRequested = false
    session = null
    publishLocked("idle", stopReason = reason)
    persistSession(s)
    Log.i(TAG, "ended session=${s.id} reason=$reason savedMs=${s.savedMs} files=${s.chunks.size}")
  }

  private fun persistLocked() {
    session?.let { persistSession(it) }
  }

  private fun persistSession(s: Session) {
    try {
      AlwaysOnStorage.writeJsonAtomic(File(sessionsDir, "${s.id}.json"), sessionToJson(s))
    } catch (error: Exception) {
      Log.w(TAG, "persist failed: ${error.message}")
    }
  }

  private fun publishLocked(liveState: String, stopReason: String? = null) {
    val s = session
    if (liveState == "idle" || s == null) {
      live = LiveSnapshot(state = "idle", stopReason = stopReason, error = live.error)
      return
    }
    live =
      LiveSnapshot(
        state = liveState,
        sessionId = s.id,
        startedAt = s.startedAt,
        recordingMs = s.recordingMs,
        speechMs = s.speechMs,
        savedMs = s.savedMs,
        discardedMs = s.discardedMs,
        fileCount = s.chunks.size,
        totalBytes = s.totalBytes,
        inputDevice = s.inputDevice,
        stopReason = stopReason,
        error = live.error,
      )
  }

  private fun sessionToJson(s: Session): JSONObject {
    val root = JSONObject()
    root.put("version", 1)
    root.put("sessionId", s.id)
    root.put("startedAt", s.startedAt)
    root.put("endedAt", s.endedAt ?: JSONObject.NULL)
    root.put("state", s.state)
    root.put("stopReason", s.stopReason ?: JSONObject.NULL)
    root.put("inputDevice", s.inputDevice)
    root.put("audioSource", s.audioSource)
    root.put("recordingMs", s.recordingMs)
    root.put("processedMs", s.processedMs)
    root.put("speechMs", s.speechMs)
    root.put("savedMs", s.savedMs)
    root.put("discardedMs", s.discardedMs)
    root.put("fileCount", s.chunks.size)
    root.put("totalBytes", s.totalBytes)
    root.put("gaps", JSONArray().also { arr ->
      for (g in s.gaps) {
        arr.put(JSONObject().apply {
          put("startedAt", g.startedAt)
          put("endedAt", g.endedAt ?: JSONObject.NULL)
          put("reason", g.reason)
        })
      }
    })
    root.put("events", JSONArray().also { arr ->
      for (e in s.events) {
        arr.put(JSONObject().apply {
          put("at", e.at)
          put("type", e.type)
          put("detail", e.detail)
        })
      }
    })
    root.put("chunks", JSONArray().also { arr ->
      for (c in s.chunks) {
        arr.put(JSONObject().apply {
          put("id", c.id)
          put("seq", c.seq)
          put("fileName", c.fileName)
          put("sealed", c.sealed)
          put("startedAt", c.startedAt)
          put("endedAt", c.endedAt)
          put("durationMs", c.durationMs)
          put("bytes", c.bytes)
          put("speechMs", c.speechMs)
          put("segments", JSONArray().also { segArr ->
            for (seg in c.segments) {
              segArr.put(JSONObject().apply {
                put("startedAt", seg.startedAt)
                put("endedAt", seg.endedAt)
                put("fileOffsetMs", seg.fileOffsetMs)
                put("durationMs", seg.durationMs)
              })
            }
          })
        })
      }
    })
    return root
  }

  private fun buildAudioRecord(): Pair<AudioRecord, String> {
    var lastError: Exception? = null
    for ((sourceName, source) in listOf(
      "VOICE_RECOGNITION" to MediaRecorder.AudioSource.VOICE_RECOGNITION,
      "MIC" to MediaRecorder.AudioSource.MIC,
    )) {
      try {
        val format =
          AudioFormat.Builder()
            .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
            .setSampleRate(SAMPLE_RATE)
            .setChannelMask(AudioFormat.CHANNEL_IN_MONO)
            .build()
        val minBuf =
          AudioRecord.getMinBufferSize(SAMPLE_RATE, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT)
        val bufBytes = if (minBuf > 0) max(minBuf * 2, 8192) else 8192
        val record =
          AudioRecord.Builder()
            .setAudioSource(source)
            .setAudioFormat(format)
            .setBufferSizeInBytes(bufBytes)
            .build()
        if (record.state == AudioRecord.STATE_INITIALIZED) {
          return record to sourceName
        }
        record.release()
      } catch (error: Exception) {
        lastError = error
        Log.w(TAG, "source $sourceName init failed: ${error.message}")
      }
    }
    throw IllegalStateException("无法初始化 16k 单声道录音：${lastError?.message ?: "未知错误"}")
  }

  private fun rmsDb(bytes: ByteArray): Double {
    var sum = 0.0
    var i = 0
    while (i + 1 < bytes.size) {
      val sample = ((bytes[i + 1].toInt() shl 8) or (bytes[i].toInt() and 0xff)).toShort().toInt()
      sum += sample.toDouble() * sample.toDouble()
      i += 2
    }
    val count = max(1, bytes.size / 2)
    val rms = sqrt(sum / count)
    return 20.0 * kotlin.math.log10(rms / 32768.0 + 1e-12)
  }

  private fun stopByResources(reason: String?): String? {
    val battery = registerReceiver(null, IntentFilter(Intent.ACTION_BATTERY_CHANGED))
    if (battery != null) {
      val level = battery.getIntExtra(BatteryManager.EXTRA_LEVEL, -1)
      val scale = battery.getIntExtra(BatteryManager.EXTRA_SCALE, 100)
      if (level >= 0 && scale > 0 && level * 100 / scale <= limitLowBatteryPercent) {
        return "low_battery"
      }
    }
    return try {
      val stat = StatFs(applicationInfo.dataDir)
      if (stat.availableBytes <= limitLowStorageBytes) "low_storage" else null
    } catch (_: Exception) {
      null
    }
  }

  private fun deviceLabel(manager: AudioManager, device: AudioDeviceInfo?): String {
    val candidate = device ?: run {
      try {
        val inputs = manager.getDevices(AudioManager.GET_DEVICES_INPUTS)
        inputs.firstOrNull {
          it.type == AudioDeviceInfo.TYPE_BLUETOOTH_SCO ||
            it.type == AudioDeviceInfo.TYPE_BLE_HEADSET ||
            it.type == AudioDeviceInfo.TYPE_USB_HEADSET ||
            it.type == AudioDeviceInfo.TYPE_USB_DEVICE ||
            it.type == AudioDeviceInfo.TYPE_WIRED_HEADSET
        } ?: inputs.firstOrNull { it.type == AudioDeviceInfo.TYPE_BUILTIN_MIC }
      } catch (_: Exception) {
        null
      }
    }
    val type = candidate?.type ?: return "未知输入设备"
    val base = when (type) {
      AudioDeviceInfo.TYPE_BUILTIN_MIC -> "内置麦克风"
      AudioDeviceInfo.TYPE_BLUETOOTH_SCO, AudioDeviceInfo.TYPE_BLE_HEADSET -> "蓝牙麦克风"
      AudioDeviceInfo.TYPE_USB_DEVICE, AudioDeviceInfo.TYPE_USB_HEADSET -> "USB 麦克风"
      AudioDeviceInfo.TYPE_WIRED_HEADSET -> "有线耳机麦"
      else -> "输入设备($type)"
    }
    val name = try {
      candidate?.productName?.toString()?.trim().orEmpty()
    } catch (_: Exception) {
      ""
    }
    return if (base != "内置麦克风" && name.isNotEmpty() && !name.equals("unknown", true)) "$base · $name" else base
  }

  // ---- WakeLock / 通知 -------------------------------------------------------

  private fun acquireWakeLock() {
    try {
      if (wakeLock?.isHeld == true) return
      val manager = getSystemService(Context.POWER_SERVICE) as PowerManager
      wakeLock = manager.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "sidekick:always-on").apply {
        setReferenceCounted(false)
        acquire(10 * 60 * 60 * 1000L)
      }
    } catch (error: Exception) {
      Log.w(TAG, "wake lock failed: ${error.message}")
    }
  }

  private fun releaseWakeLock() {
    try {
      wakeLock?.let { if (it.isHeld) it.release() }
    } catch (_: Exception) {
    }
    wakeLock = null
  }

  private fun createChannel() {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
    val manager = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
    if (manager.getNotificationChannel(CHANNEL_ID) != null) return
    val channel =
      NotificationChannel(CHANNEL_ID, "全天录音", NotificationManager.IMPORTANCE_LOW).apply {
        description = "全天录音的常驻状态与控制（只存人声）"
        setShowBadge(false)
        lockscreenVisibility = Notification.VISIBILITY_PRIVATE
        setSound(null, null)
        enableVibration(false)
      }
    manager.createNotificationChannel(channel)
  }

  private fun startForegroundCompat(notification: Notification) {
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
      ServiceCompat.startForeground(
        this,
        NOTIFICATION_ID,
        notification,
        ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE,
      )
    } else {
      startForeground(NOTIFICATION_ID, notification)
    }
  }

  private fun stopForegroundCompat() {
    try {
      stopForeground(STOP_FOREGROUND_REMOVE)
    } catch (_: Exception) {
    }
  }

  private fun updateNotification(notification: Notification) {
    try {
      val manager = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
      manager.notify(NOTIFICATION_ID, notification)
    } catch (error: Exception) {
      Log.w(TAG, "notify failed: ${error.message}")
    }
  }

  private fun notifyStopped(reason: String) {
    try {
      val label = when (reason) {
        "call" -> "检测到通话"
        "low_battery" -> "电量低"
        "low_storage" -> "存储空间不足"
        "preempted" -> "麦克风被占用"
        else -> "出现异常"
      }
      val notif =
        baseNotification()
          .setContentTitle("全天录音已停止")
          .setContentText("$label · 已封口保存")
          .setOngoing(false)
          .setAutoCancel(true)
          .setOnlyAlertOnce(true)
          .setShowWhen(false)
          .build()
      val manager = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
      manager.notify(NOTIFICATION_ID + 1, notif)
    } catch (error: Exception) {
      Log.w(TAG, "stopped notify failed: ${error.message}")
    }
  }

  private fun notificationRecording(s: Session): Notification {
    val elapsed = max(0L, s.processedMs)
    return baseNotification()
      .setContentTitle("正在录音 · 全天录音")
      .setContentText("只存人声 · 点击回到小跟班")
      .setOngoing(true)
      .setOnlyAlertOnce(true)
      .setShowWhen(true)
      .setUsesChronometer(true)
      .setWhen(System.currentTimeMillis() - elapsed)
      .addAction(0, "暂停", servicePendingIntent(ACTION_PAUSE, 21))
      .addAction(0, "停止", servicePendingIntent(ACTION_STOP, 22, "user_stop"))
      .build()
  }

  private fun notificationPaused(s: Session): Notification =
    baseNotification()
      .setContentTitle("已暂停 · 全天录音")
      .setContentText("已封口保存 · 点击继续或停止")
      .setOngoing(true)
      .setOnlyAlertOnce(true)
      .setShowWhen(false)
      .setUsesChronometer(false)
      .addAction(0, "继续", servicePendingIntent(ACTION_RESUME, 23))
      .addAction(0, "停止", servicePendingIntent(ACTION_STOP, 24, "user_stop"))
      .build()

  private fun baseNotification(): NotificationCompat.Builder =
    NotificationCompat.Builder(this, CHANNEL_ID)
      .setSmallIcon(android.R.drawable.ic_btn_speak_now)
      .setColor(0xFF3DD6C4.toInt())
      .setCategory(NotificationCompat.CATEGORY_SERVICE)
      .setVisibility(NotificationCompat.VISIBILITY_PRIVATE)
      .setPriority(NotificationCompat.PRIORITY_LOW)
      .setForegroundServiceBehavior(NotificationCompat.FOREGROUND_SERVICE_IMMEDIATE)
      .setContentIntent(contentPendingIntent())

  private fun contentPendingIntent(): PendingIntent {
    val intent =
      Intent(this, MainActivity::class.java).apply {
        addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP)
      }
    return PendingIntent.getActivity(
      this,
      25,
      intent,
      PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
    )
  }

  private fun servicePendingIntent(action: String, requestCode: Int, reason: String? = null): PendingIntent {
    val intent =
      Intent(this, AlwaysOnRecorderService::class.java).apply {
        this.action = action
        if (reason != null) putExtra(EXTRA_REASON, reason)
      }
    return PendingIntent.getService(
      this,
      requestCode,
      intent,
      PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
    )
  }

  companion object {
    const val ACTION_START = "dev.sidekick.app.always_on.START"
    const val ACTION_PAUSE = "dev.sidekick.app.always_on.PAUSE"
    const val ACTION_RESUME = "dev.sidekick.app.always_on.RESUME"
    const val ACTION_STOP = "dev.sidekick.app.always_on.STOP"
    const val EXTRA_REASON = "reason"
    private const val TAG = "AlwaysOnRecorder"
    private const val CHANNEL_ID = "sidekick-always-on"
    private const val NOTIFICATION_ID = 4786
    const val SAMPLE_RATE = 16_000
    const val FRAME_MS = 20L
    private const val FRAME_BYTES = 640
    private const val PRE_ROLL_FRAMES = 75
    private const val POST_ROLL_FRAMES = 75
    private const val GAP_MERGE_FRAMES = 150
    private const val MAX_CHUNK_BYTES = 30L * 60L * 32_000L
    private const val BYTES_PER_MS = 32L
    private const val LIVE_EVERY_FRAMES = 50
    private const val CHECK_EVERY_FRAMES = 50
    private const val LOW_BATTERY_PERCENT = 15
    private const val LOW_STORAGE_BYTES = 200L * 1024L * 1024L
    private const val STATE_IDLE = 0
    private const val STATE_RECORDING = 1
    private const val STATE_PAUSED = 2

    @Volatile private var live = LiveSnapshot()

    fun snapshot(): LiveSnapshot = live

    fun isActive(): Boolean = live.state == "recording" || live.state == "paused"
  }
}
