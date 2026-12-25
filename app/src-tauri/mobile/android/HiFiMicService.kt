package dev.sidekick.app

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.media.AudioFormat
import android.media.AudioRecord
import android.media.MediaRecorder
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import android.os.SystemClock
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat
import java.io.File
import java.io.FileOutputStream

/**
 * 高保真原声捕获共用入口（D169）：48 kHz 单声道 PCM16。
 *
 * 采集源按「尽量少处理」优先：UNPROCESSED → CAMCORDER → MIC → VOICE_RECOGNITION。
 * 不支持的机型/音源自动换下一个；实际使用的源随结果返回，便于 UI 与验证。
 * 本对象只负责打开一个已开始录音的 AudioRecord，读写循环由插件（录一段）
 * 或前台服务（给电脑当麦克风）各自持有。
 */
object HiFiAudio {
  const val SAMPLE_RATE = 48_000
  const val CHANNEL_COUNT = 1
  /** 20 ms @ 48 kHz mono PCM16 = 960 samples = 1920 bytes。 */
  const val FRAME_SAMPLES = 960
  const val FRAME_BYTES = 1_920
  const val BYTES_PER_SECOND = SAMPLE_RATE * 2

  private val sources =
    listOf(
      "UNPROCESSED" to MediaRecorder.AudioSource.UNPROCESSED,
      "CAMCORDER" to MediaRecorder.AudioSource.CAMCORDER,
      "MIC" to MediaRecorder.AudioSource.MIC,
      "VOICE_RECOGNITION" to MediaRecorder.AudioSource.VOICE_RECOGNITION,
    )

  fun openRecord(): Pair<AudioRecord, String> {
    var lastError: Exception? = null
    for ((name, source) in sources) {
      var candidate: AudioRecord? = null
      try {
        val format =
          AudioFormat.Builder()
            .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
            .setSampleRate(SAMPLE_RATE)
            .setChannelMask(AudioFormat.CHANNEL_IN_MONO)
            .build()
        val min =
          AudioRecord.getMinBufferSize(
            SAMPLE_RATE,
            AudioFormat.CHANNEL_IN_MONO,
            AudioFormat.ENCODING_PCM_16BIT,
          )
        val buffer = if (min > 0) maxOf(min * 4, FRAME_BYTES * 4) else FRAME_BYTES * 4
        candidate =
          AudioRecord.Builder()
            .setAudioSource(source)
            .setAudioFormat(format)
            .setBufferSizeInBytes(buffer)
            .build()
        if (candidate.state != AudioRecord.STATE_INITIALIZED) {
          candidate.release()
          candidate = null
          continue
        }
        candidate.startRecording()
        if (candidate.recordingState != AudioRecord.RECORDSTATE_RECORDING) {
          closeRecord(candidate)
          candidate = null
          continue
        }
        return Pair(candidate, name)
      } catch (error: Exception) {
        lastError = error
        closeRecord(candidate)
      }
    }
    throw IllegalStateException("无法初始化 48 kHz 麦克风：${lastError?.message ?: "未知错误"}")
  }

  fun closeRecord(record: AudioRecord?) {
    try {
      record?.stop()
    } catch (_: Exception) {
    }
    try {
      record?.release()
    } catch (_: Exception) {
    }
  }
}

/**
 * 手机 → 电脑高保真实时麦克风（D169）：前台服务 + 48 kHz PCM16 原样写入文件。
 *
 * Rust 侧 tail 这个文件，按 20 ms 组 [SK03] 帧发给电脑，由电脑端输出到虚拟声卡
 * （如 BlackHole 2ch）。停止时写 `<path>.stop`（原因）；Rust 读到后发 `hifi.live.end`。
 * 通知栏的「停止」也走同一套停止标记，因此不依赖 WebView 存活。
 */
class HiFiMicService : Service() {
  enum class State {
    IDLE,
    STARTING,
    LIVE,
  }

  data class Snapshot(
    val state: State,
    val session: String?,
    val startedAt: Long,
    val bytes: Long,
    val source: String,
    val error: String?,
  )

  private var captureThread: Thread? = null
  @Volatile private var audioRecord: AudioRecord? = null
  @Volatile private var captureRunning = false
  @Volatile private var captureReason = "user"
  private var wakeLock: PowerManager.WakeLock? = null

  override fun onCreate() {
    super.onCreate()
    createChannel()
  }

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    when (intent?.action) {
      ACTION_START -> startLive(intent)
      ACTION_STOP -> stopLive(intent.getStringExtra(EXTRA_REASON) ?: "user")
      else -> Unit
    }
    return START_NOT_STICKY
  }

  override fun onBind(intent: Intent?): IBinder? = null

  override fun onDestroy() {
    captureRunning = false
    try {
      audioRecord?.stop()
    } catch (_: Exception) {
    }
    try {
      captureThread?.join(800)
    } catch (_: InterruptedException) {
      Thread.currentThread().interrupt()
    }
    releaseWakeLock()
    state = State.IDLE
    super.onDestroy()
  }

  private fun startLive(intent: Intent) {
    if (state != State.IDLE) return
    val nextSession = intent.getStringExtra(EXTRA_SESSION) ?: return
    val path = intent.getStringExtra(EXTRA_PATH) ?: return
    val maxMs = intent.getLongExtra(EXTRA_MAX_MS, 2 * 60 * 60 * 1000L).coerceIn(5_000L, 2 * 60 * 60 * 1000L)
    state = State.STARTING
    session = nextSession
    livePath = path
    liveMaxMs = maxMs
    captureReason = "user"
    captureRunning = true
    bytes = 0L
    sourceName = ""
    lastError = null
    startedAt = System.currentTimeMillis()
    startForegroundCompat(buildNotification(true, startedAt))
    captureThread =
      Thread({ captureLoop(path, maxMs) }, "sidekick-hifi-mic").also {
        it.start()
      }
  }

  private fun stopLive(reason: String) {
    if (state == State.IDLE) {
      stopForegroundCompat()
      stopSelf()
      return
    }
    captureReason = reason
    captureRunning = false
    try {
      audioRecord?.stop()
    } catch (_: Exception) {
    }
  }

  private fun captureLoop(path: String, maxMs: Long) {
    var record: AudioRecord? = null
    var output: FileOutputStream? = null
    var reason = captureReason
    val beganAt = SystemClock.elapsedRealtime()
    try {
      val file = File(path)
      file.parentFile?.mkdirs()
      if (file.exists()) file.delete()
      File("$path$STOP_SUFFIX").delete()
      output = FileOutputStream(file, false)
      val opened = HiFiAudio.openRecord()
      record = opened.first
      audioRecord = record
      sourceName = opened.second
      startedAt = System.currentTimeMillis()
      acquireWakeLock(maxMs + 5_000)
      if (!captureRunning) {
        reason = captureReason
      } else {
        state = State.LIVE
        Log.i(TAG, "live start session=$session source=$sourceName rate=${HiFiAudio.SAMPLE_RATE}")
        val buffer = ByteArray(HiFiAudio.FRAME_BYTES)
        while (captureRunning) {
          if (SystemClock.elapsedRealtime() - beganAt >= maxMs) {
            reason = "timeout"
            break
          }
          val count = record.read(buffer, 0, buffer.size)
          if (count < 0) {
            reason = "mic_lost"
            break
          }
          if (count == 0) {
            Thread.sleep(5)
            continue
          }
          output.write(buffer, 0, count)
          // 实时链路必须让 Rust 尽快 tail 到新数据；每 20 ms 一次 flush 成本可接受。
          output.flush()
          bytes += count.toLong()
        }
        if (reason == "user" && !captureRunning) reason = captureReason
      }
    } catch (error: Exception) {
      if (reason == "user") {
        reason = "error"
        lastError = error.message ?: "高保真麦克风启动失败"
      }
      Log.w(TAG, "live failed: ${error.message}")
    } finally {
      captureRunning = false
      try {
        output?.flush()
      } catch (_: Exception) {
      }
      try {
        output?.close()
      } catch (_: Exception) {
      }
      HiFiAudio.closeRecord(record)
      audioRecord = null
      releaseWakeLock()
      writeStopMarker(path, reason)
      state = State.IDLE
      session = null
      livePath = null
      stopForegroundCompat()
      Log.i(TAG, "live stop reason=$reason bytes=$bytes source=$sourceName")
      stopSelf()
    }
  }

  private fun acquireWakeLock(timeoutMs: Long) {
    try {
      val manager = getSystemService(Context.POWER_SERVICE) as PowerManager
      wakeLock =
        manager.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "sidekick:hifi-mic").also {
          it.setReferenceCounted(false)
          it.acquire(timeoutMs)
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

  private fun writeStopMarker(path: String, reason: String) {
    try {
      File("$path$STOP_SUFFIX").writeText(reason)
    } catch (error: Exception) {
      Log.w(TAG, "stop marker failed: ${error.message}")
    }
  }

  private fun createChannel() {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
    val manager = getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
    if (manager.getNotificationChannel(CHANNEL_ID) != null) return
    val channel =
      NotificationChannel(
        CHANNEL_ID,
        "高保真麦克风",
        NotificationManager.IMPORTANCE_LOW,
      ).apply {
        description = "手机给电脑当高保真麦克风时的常驻提示"
        setShowBadge(false)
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

  private fun buildNotification(live: Boolean, startedWall: Long): Notification =
    NotificationCompat
      .Builder(this, CHANNEL_ID)
      .setSmallIcon(android.R.drawable.ic_btn_speak_now)
      .setColor(0xFF3DD6C4.toInt())
      .setCategory(NotificationCompat.CATEGORY_SERVICE)
      .setVisibility(NotificationCompat.VISIBILITY_PRIVATE)
      .setPriority(NotificationCompat.PRIORITY_LOW)
      .setForegroundServiceBehavior(NotificationCompat.FOREGROUND_SERVICE_IMMEDIATE)
      .setContentTitle(if (live) "正在给电脑当麦克风" else "正在准备高保真麦克风…")
      .setContentText(
        if (live) "48 kHz 原声 · 点按回到小跟班" else "请稍候",
      )
      .setOngoing(true)
      .setOnlyAlertOnce(true)
      .apply {
        if (live) {
          setUsesChronometer(true)
          setShowWhen(true)
          setWhen(startedWall)
        }
      }
      .addAction(0, "停止", servicePendingIntent(ACTION_STOP, 31, "user"))
      .setContentIntent(contentPendingIntent())
      .build()

  private fun contentPendingIntent(): PendingIntent {
    val intent =
      Intent(this, MainActivity::class.java).apply {
        addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP)
      }
    return PendingIntent.getActivity(
      this,
      30,
      intent,
      PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
    )
  }

  private fun servicePendingIntent(action: String, requestCode: Int, reason: String?): PendingIntent {
    val intent =
      Intent(this, HiFiMicService::class.java).apply {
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
    const val ACTION_START = "dev.sidekick.app.hifi_mic.START"
    const val ACTION_STOP = "dev.sidekick.app.hifi_mic.STOP"
    const val EXTRA_SESSION = "session"
    const val EXTRA_PATH = "path"
    const val EXTRA_MAX_MS = "maxMs"
    const val EXTRA_REASON = "reason"
    private const val TAG = "HiFiMicService"
    private const val CHANNEL_ID = "sidekick-hifi-mic"
    private const val NOTIFICATION_ID = 4784
    private const val STOP_SUFFIX = ".stop"

    @Volatile private var state = State.IDLE
    @Volatile private var session: String? = null
    @Volatile private var livePath: String? = null
    @Volatile private var liveMaxMs = 0L
    @Volatile private var startedAt = 0L
    @Volatile private var bytes = 0L
    @Volatile private var sourceName = ""
    @Volatile private var lastError: String? = null

    fun isActive(): Boolean = state != State.IDLE

    fun snapshot(): Snapshot =
      Snapshot(state, session, startedAt, bytes, sourceName, lastError)
  }
}
