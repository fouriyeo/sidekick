package dev.sidekick.app

import android.Manifest
import android.app.Activity
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.os.SystemClock
import android.util.Log
import androidx.core.content.ContextCompat
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.File
import java.io.FileOutputStream
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicLong
import java.util.concurrent.atomic.AtomicReference

@InvokeArg
class HiFiRecordStartArgs {
  var session: String = ""
  var path: String = ""
  var maxMs: Long = 10 * 60 * 1000L
}

@InvokeArg
class HiFiLiveStartArgs {
  var session: String = ""
  var path: String = ""
  var maxMs: Long = 2 * 60 * 60 * 1000L
}

@InvokeArg
class HiFiStopArgs {
  var reason: String = "user"
}

/**
 * 高保真原声（D169）的命令层：
 * - recordStart / recordStop：48 kHz 原声录一段（只在 App 前台；写入临时 PCM，由 Rust 封装为 WAV + 日记条目）；
 * - liveStart / liveStop：启动/停止 [HiFiMicService]（给电脑当高保真麦克风，可由通知或电脑停止）；
 * - prepare / status：权限与实时状态。
 */
@TauriPlugin
class HiFiAudioPlugin(private val activity: Activity) : Plugin(activity) {
  private val recordRunning = AtomicBoolean(false)
  private val recordOpen = AtomicBoolean(false)
  private val recordBytes = AtomicLong(0)
  private val recordSession = AtomicReference<String?>(null)
  private val recordPath = AtomicReference<String?>(null)
  private val recordSource = AtomicReference("")
  private val recordStartedWall = AtomicLong(0)
  private val recordError = AtomicReference<String?>(null)
  private val recordThread = AtomicReference<Thread?>(null)

  @Command
  fun prepare(invoke: Invoke) {
    val missing = mutableListOf<String>()
    if (!granted(Manifest.permission.RECORD_AUDIO)) missing.add(Manifest.permission.RECORD_AUDIO)
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
      !granted(Manifest.permission.POST_NOTIFICATIONS)
    ) {
      missing.add(Manifest.permission.POST_NOTIFICATIONS)
    }
    if (missing.isEmpty()) {
      invoke.resolve(prepareResult(true))
      return
    }
    val wry = activity as? WryActivity
    if (wry == null) {
      invoke.reject("当前 Activity 不支持权限申请")
      return
    }
    wry.requestPermissions(missing.toTypedArray()) {
      val result = prepareResult(false)
      activity.runOnUiThread { invoke.resolve(result) }
    }
  }

  @Command
  fun recordStart(invoke: Invoke) {
    val args =
      try {
        invoke.parseArgs(HiFiRecordStartArgs::class.java)
      } catch (error: Exception) {
        invoke.resolve(errorResult("bad_request"))
        return
      }
    val session = args.session.trim()
    val path = args.path.trim()
    if (session.isEmpty() || path.isEmpty()) {
      invoke.resolve(errorResult("bad_request"))
      return
    }
    if (!granted(Manifest.permission.RECORD_AUDIO)) {
      invoke.resolve(errorResult("permission_denied"))
      return
    }
    if (recordOpen.get() || AlwaysOnRecorderService.isActive() ||
      RemoteMicService.snapshot().state == RemoteMicService.State.RECORDING ||
      HiFiMicService.isActive()
    ) {
      invoke.resolve(errorResult("other_recorder_active"))
      return
    }
    val maxMs = args.maxMs.coerceIn(1_000L, 10 * 60 * 1000L)
    val latch = CountDownLatch(1)
    val startError = AtomicReference<String?>(null)
    recordOpen.set(true)
    recordSession.set(session)
    recordPath.set(path)
    recordBytes.set(0)
    recordSource.set("")
    recordStartedWall.set(0)
    recordError.set(null)
    val thread =
      Thread(
        {
          var record: android.media.AudioRecord? = null
          var output: FileOutputStream? = null
          try {
            val file = File(path)
            file.parentFile?.mkdirs()
            if (file.exists()) file.delete()
            output = FileOutputStream(file, false)
            val opened = HiFiAudio.openRecord()
            record = opened.first
            recordSource.set(opened.second)
            recordStartedWall.set(System.currentTimeMillis())
            recordRunning.set(true)
            latch.countDown()
            val buffer = ByteArray(HiFiAudio.FRAME_BYTES)
            val beganAt = SystemClock.elapsedRealtime()
            while (recordRunning.get()) {
              if (SystemClock.elapsedRealtime() - beganAt >= maxMs) break
              val count = record.read(buffer, 0, buffer.size)
              if (count < 0) {
                recordError.set("读取麦克风失败")
                break
              }
              if (count == 0) {
                Thread.sleep(5)
                continue
              }
              output.write(buffer, 0, count)
              recordBytes.addAndGet(count.toLong())
            }
          } catch (error: Exception) {
            startError.set(error.message ?: "麦克风启动失败")
            recordError.set(error.message ?: "麦克风启动失败")
            latch.countDown()
            Log.w(TAG, "record failed: ${error.message}")
          } finally {
            recordRunning.set(false)
            recordOpen.set(false)
            try {
              output?.flush()
            } catch (_: Exception) {
            }
            try {
              output?.close()
            } catch (_: Exception) {
            }
            HiFiAudio.closeRecord(record)
            recordThread.set(null)
          }
        },
        "sidekick-hifi-record",
      )
    recordThread.set(thread)
    thread.start()
    try {
      latch.await(1500, TimeUnit.MILLISECONDS)
    } catch (_: InterruptedException) {
      Thread.currentThread().interrupt()
    }
    val error = startError.get()
    if (error != null || recordStartedWall.get() == 0L) {
      recordRunning.set(false)
      try {
        thread.join(600)
      } catch (_: InterruptedException) {
        Thread.currentThread().interrupt()
      }
      recordOpen.set(false)
      invoke.resolve(errorResultWithMessage("mic_open_failed", error ?: "麦克风启动失败"))
      return
    }
    val result = JSObject()
    result.put("ok", true)
    result.put("session", session)
    result.put("path", path)
    result.put("source", recordSource.get())
    result.put("sampleRate", HiFiAudio.SAMPLE_RATE)
    result.put("channels", HiFiAudio.CHANNEL_COUNT)
    result.put("startedAt", recordStartedWall.get())
    result.put("maxMs", maxMs)
    invoke.resolve(result)
  }

  @Command
  fun recordStop(invoke: Invoke) {
    if (!recordOpen.get() && recordStartedWall.get() == 0L) {
      invoke.resolve(errorResult("not_recording"))
      return
    }
    recordRunning.set(false)
    try {
      recordThread.get()?.join(1800)
    } catch (_: InterruptedException) {
      Thread.currentThread().interrupt()
    }
    val result = JSObject()
    val bytes = recordBytes.get()
    val error = recordError.get()
    result.put("ok", bytes > 0)
    result.put("session", recordSession.get() ?: "")
    result.put("path", recordPath.get() ?: "")
    result.put("bytes", bytes)
    result.put("durationMs", bytes * 1000L / HiFiAudio.BYTES_PER_SECOND)
    result.put("source", recordSource.get())
    result.put("sampleRate", HiFiAudio.SAMPLE_RATE)
    result.put("channels", HiFiAudio.CHANNEL_COUNT)
    result.put("startedAt", recordStartedWall.get())
    if (error != null) result.put("error", error)
    if (bytes <= 0) result.put("code", "empty")
    // 已经取走这一条录音的状态，下一次可重新开始。
    recordOpen.set(false)
    recordStartedWall.set(0)
    recordThread.set(null)
    invoke.resolve(result)
  }

  @Command
  fun recordStatus(invoke: Invoke) {
    val result = JSObject()
    val bytes = recordBytes.get()
    result.put("ok", true)
    result.put("active", recordRunning.get())
    result.put("session", recordSession.get() ?: "")
    result.put("path", recordPath.get() ?: "")
    result.put("bytes", bytes)
    result.put("durationMs", bytes * 1000L / HiFiAudio.BYTES_PER_SECOND)
    result.put("source", recordSource.get())
    result.put("sampleRate", HiFiAudio.SAMPLE_RATE)
    result.put("channels", HiFiAudio.CHANNEL_COUNT)
    result.put("startedAt", recordStartedWall.get())
    invoke.resolve(result)
  }

  @Command
  fun liveStart(invoke: Invoke) {
    val args =
      try {
        invoke.parseArgs(HiFiLiveStartArgs::class.java)
      } catch (error: Exception) {
        invoke.resolve(errorResult("bad_request"))
        return
      }
    val session = args.session.trim()
    val path = args.path.trim()
    if (session.isEmpty() || path.isEmpty()) {
      invoke.resolve(errorResult("bad_request"))
      return
    }
    if (!granted(Manifest.permission.RECORD_AUDIO)) {
      invoke.resolve(errorResult("permission_denied"))
      return
    }
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
      !granted(Manifest.permission.POST_NOTIFICATIONS)
    ) {
      invoke.resolve(errorResult("notification_denied"))
      return
    }
    if (recordOpen.get() || AlwaysOnRecorderService.isActive() ||
      RemoteMicService.snapshot().state == RemoteMicService.State.RECORDING
    ) {
      invoke.resolve(errorResult("other_recorder_active"))
      return
    }
    if (HiFiMicService.isActive()) {
      invoke.resolve(errorResult("already_live"))
      return
    }
    try {
      ContextCompat.startForegroundService(
        activity,
        Intent(activity, HiFiMicService::class.java)
          .setAction(HiFiMicService.ACTION_START)
          .putExtra(HiFiMicService.EXTRA_SESSION, session)
          .putExtra(HiFiMicService.EXTRA_PATH, path)
          .putExtra(HiFiMicService.EXTRA_MAX_MS, args.maxMs.coerceIn(5_000L, 2 * 60 * 60 * 1000L)),
      )
      val result = JSObject()
      result.put("ok", true)
      result.put("session", session)
      invoke.resolve(result)
    } catch (error: Exception) {
      Log.w(TAG, "live start failed: ${error.message}")
      invoke.resolve(errorResultWithMessage("service_failed", error.message ?: "无法启动麦克风服务"))
    }
  }

  @Command
  fun liveStop(invoke: Invoke) {
    val reason =
      try {
        invoke.parseArgs(HiFiStopArgs::class.java).reason
      } catch (_: Exception) {
        "user"
      }
    try {
      activity.startService(
        Intent(activity, HiFiMicService::class.java)
          .setAction(HiFiMicService.ACTION_STOP)
          .putExtra(HiFiMicService.EXTRA_REASON, reason),
      )
      invoke.resolve(okResult())
    } catch (error: Exception) {
      Log.w(TAG, "live stop failed: ${error.message}")
      invoke.resolve(errorResultWithMessage("service_failed", error.message ?: "无法停止麦克风服务"))
    }
  }

  @Command
  fun liveStatus(invoke: Invoke) {
    val snapshot = HiFiMicService.snapshot()
    val result = JSObject()
    result.put("ok", true)
    result.put(
      "state",
      when (snapshot.state) {
        HiFiMicService.State.LIVE -> "live"
        HiFiMicService.State.STARTING -> "starting"
        else -> "idle"
      },
    )
    result.put("active", snapshot.state == HiFiMicService.State.LIVE)
    result.put("session", snapshot.session ?: "")
    result.put("startedAt", snapshot.startedAt)
    result.put("bytes", snapshot.bytes)
    result.put("source", snapshot.source)
    result.put("sampleRate", HiFiAudio.SAMPLE_RATE)
    result.put("channels", HiFiAudio.CHANNEL_COUNT)
    result.put("error", snapshot.error ?: "")
    invoke.resolve(result)
  }

  private fun granted(permission: String): Boolean =
    ContextCompat.checkSelfPermission(activity, permission) == PackageManager.PERMISSION_GRANTED

  private fun okResult(): JSObject =
    JSObject().apply {
      put("ok", true)
    }

  private fun errorResult(code: String): JSObject =
    JSObject().apply {
      put("ok", false)
      put("code", code)
    }

  private fun errorResultWithMessage(code: String, message: String): JSObject =
    JSObject().apply {
      put("ok", false)
      put("code", code)
      put("message", message)
    }

  private fun prepareResult(alreadyReady: Boolean): JSObject =
    JSObject().apply {
      put("ok", granted(Manifest.permission.RECORD_AUDIO) &&
        (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU ||
          granted(Manifest.permission.POST_NOTIFICATIONS)))
      put("mic", granted(Manifest.permission.RECORD_AUDIO))
      put(
        "notifications",
        Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU ||
          granted(Manifest.permission.POST_NOTIFICATIONS),
      )
      put("alreadyReady", alreadyReady)
    }

  private companion object {
    private const val TAG = "HiFiAudioPlugin"
  }
}
