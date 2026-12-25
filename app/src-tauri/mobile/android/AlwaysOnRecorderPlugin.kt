package dev.sidekick.app

import android.Manifest
import android.app.Activity
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.Settings
import android.util.Log
import androidx.core.content.ContextCompat
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin

@InvokeArg
class VoiceprintChunkArgs {
  var chunkId: String = ""
}

/**
 * 全天录音的 Tauri 原生薄命令层：权限、服务启停、状态查询。
 * 采集/VAD/分片/恢复全在 [AlwaysOnRecorderService]；文件账本/转写/声纹在 Rust。
 */
@TauriPlugin
class AlwaysOnRecorderPlugin(private val activity: Activity) : Plugin(activity) {
  @Volatile private var recoveredOnce = false

  init {
    // App 进程启动时若没有活跃的录音服务，先收尾上次崩溃/掉电遗留的 .part 并标 interrupted；
    // 即使录音中进程被杀，用户重开 App 即恢复，不需要先点进「全天录音」页。
    try {
      if (!AlwaysOnRecorderService.isActive()) {
        val count = AlwaysOnStorage.recoverAll(activity)
        recoveredOnce = true
        if (count > 0) Log.i(TAG, "recovered on plugin init: $count")
      }
    } catch (error: Exception) {
      Log.w(TAG, "init recovery failed: ${error.message}")
    }
  }

  @Command
  fun prepare(invoke: Invoke) {
    val missing = mutableListOf<String>()
    if (!granted(Manifest.permission.RECORD_AUDIO)) {
      missing.add(Manifest.permission.RECORD_AUDIO)
    }
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
      !granted(Manifest.permission.POST_NOTIFICATIONS)
    ) {
      missing.add(Manifest.permission.POST_NOTIFICATIONS)
    }
    if (missing.isEmpty()) {
      invoke.resolve(prepareResult())
      return
    }
    val wry = activity as? WryActivity
    if (wry == null) {
      invoke.reject("当前 Activity 不支持权限申请")
      return
    }
    wry.requestPermissions(missing.toTypedArray()) {
      activity.runOnUiThread { invoke.resolve(prepareResult()) }
    }
  }

  @Command
  fun permissions(invoke: Invoke) {
    invoke.resolve(prepareResult())
  }

  @Command
  fun start(invoke: Invoke) {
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
    val current = AlwaysOnRecorderService.snapshot()
    if (current.state != "idle") {
      invoke.resolve(statusResult())
      return
    }
    if (RemoteMicService.snapshot().state != RemoteMicService.State.IDLE) {
      invoke.resolve(errorResult("other_recorder_active"))
      return
    }
    try {
      ContextCompat.startForegroundService(
        activity,
        Intent(activity, AlwaysOnRecorderService::class.java)
          .setAction(AlwaysOnRecorderService.ACTION_START),
      )
      invoke.resolve(statusResult())
    } catch (error: Exception) {
      Log.w(TAG, "start failed: ${error.message}")
      invoke.resolve(errorResult("service_failed"))
    }
  }

  @Command
  fun pause(invoke: Invoke) {
    dispatch(AlwaysOnRecorderService.ACTION_PAUSE, invoke)
  }

  @Command
  fun resume(invoke: Invoke) {
    dispatch(AlwaysOnRecorderService.ACTION_RESUME, invoke)
  }

  @Command
  fun stop(invoke: Invoke) {
    dispatch(AlwaysOnRecorderService.ACTION_STOP, invoke)
  }

  private fun dispatch(action: String, invoke: Invoke) {
    try {
      activity.startService(
        Intent(activity, AlwaysOnRecorderService::class.java).setAction(action),
      )
      invoke.resolve(statusResult())
    } catch (error: Exception) {
      Log.w(TAG, "action $action failed: ${error.message}")
      invoke.resolve(errorResult("service_failed"))
    }
  }

  @Command
  fun status(invoke: Invoke) {
    // 服务空闲时做一次启动恢复（修补崩溃遗留 .part、标 interrupted）；不在服务活跃时碰文件。
    if (AlwaysOnRecorderService.snapshot().state == "idle" && !recoveredOnce) {
      recoveredOnce = true
      try {
        val count = AlwaysOnStorage.recoverAll(activity)
        if (count > 0) Log.i(TAG, "recovered stale sessions/files: $count")
      } catch (error: Exception) {
        Log.w(TAG, "recovery failed: ${error.message}")
      }
    }
    invoke.resolve(statusResult())
  }

  @Command
  fun openBatterySettings(invoke: Invoke) {
    try {
      val intent = Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS)
      intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
      activity.startActivity(intent)
      invoke.resolve(okResult())
    } catch (_: Exception) {
      try {
        val fallback =
          Intent(
            Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
            Uri.parse("package:${activity.packageName}"),
          ).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        activity.startActivity(fallback)
        invoke.resolve(okResult())
      } catch (error: Exception) {
        invoke.resolve(errorResult("settings_failed"))
      }
    }
  }

  // ── 端侧声纹试点（全部本地；原生推理在后台线程，结果回到 UI 线程 resolve）──

  @Command
  fun voiceprintStatus(invoke: Invoke) {
    Thread {
      val result = AlwaysOnVoiceprint.status(activity)
      activity.runOnUiThread { invoke.resolve(JSObject(result.toString())) }
    }.start()
  }

  @Command
  fun voiceprintEnroll(invoke: Invoke) {
    Thread {
      val result = AlwaysOnVoiceprint.enroll(activity)
      activity.runOnUiThread { invoke.resolve(JSObject(result.toString())) }
    }.start()
  }

  @Command
  fun voiceprintAnalyze(invoke: Invoke) {
    val chunkId = try {
      invoke.parseArgs(VoiceprintChunkArgs::class.java).chunkId
    } catch (error: Exception) {
      invoke.resolve(JSObject().apply {
        put("ok", false)
        put("code", "invalid_args")
        put("error", "缺少 chunkId")
      })
      return
    }
    Thread {
      val result = AlwaysOnVoiceprint.analyzeChunk(activity, chunkId)
      activity.runOnUiThread { invoke.resolve(JSObject(result.toString())) }
    }.start()
  }

  private fun granted(permission: String): Boolean =
    ContextCompat.checkSelfPermission(activity, permission) == PackageManager.PERMISSION_GRANTED

  private fun prepareResult(): JSObject =
    JSObject().apply {
      val mic = granted(Manifest.permission.RECORD_AUDIO)
      val notifications =
        Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU ||
          granted(Manifest.permission.POST_NOTIFICATIONS)
      put("ok", mic && notifications)
      put("mic", mic)
      put("notifications", notifications)
    }

  private fun okResult(): JSObject =
    JSObject().apply { put("ok", true) }

  private fun errorResult(code: String): JSObject =
    JSObject().apply {
      put("ok", false)
      put("code", code)
      put("state", AlwaysOnRecorderService.snapshot().state)
    }

  private fun statusResult(): JSObject {
    val s = AlwaysOnRecorderService.snapshot()
    return JSObject().apply {
      put("ok", true)
      put("state", s.state)
      put("sessionId", s.sessionId)
      put("startedAt", s.startedAt)
      put("recordingMs", s.recordingMs)
      put("speechMs", s.speechMs)
      put("savedMs", s.savedMs)
      put("discardedMs", s.discardedMs)
      put("fileCount", s.fileCount)
      put("totalBytes", s.totalBytes)
      put("inputDevice", s.inputDevice)
      put("stopReason", s.stopReason ?: "")
      put("error", s.error ?: "")
    }
  }

  private companion object {
    const val TAG = "AlwaysOnPlugin"
  }
}
