#!/usr/bin/env node
// 修补 `pnpm tauri android init` 生成的 Android 工程：manifest 权限与竖屏方向、
// MainActivity 的局域网运行时授权，并同步全天录音 Kotlin/sherpa 声纹源码、原生库与模型。
// `gen/` 不入库，每次初始化都需重新执行本脚本。
import {
  copyFileSync,
  existsSync,
  mkdirSync,
  readFileSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const repoRoot = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const androidRoot = resolve(repoRoot, "app/src-tauri/gen/android/app/src/main");
const manifestPath = resolve(androidRoot, "AndroidManifest.xml");
const mainActivityPath = resolve(
  androidRoot,
  "java/dev/sidekick/app/MainActivity.kt",
);
const micPluginSource = resolve(
  repoRoot,
  "app/src-tauri/mobile/android/MicProbePlugin.kt",
);
const micPluginTarget = resolve(
  androidRoot,
  "java/dev/sidekick/app/MicProbePlugin.kt",
);

/** `app/src-tauri/mobile/android/` 入库、`gen/` 每次 init 重建，构建前逐个同步。 */
const androidSources = [
  { name: "MicProbePlugin.kt", source: micPluginSource, target: micPluginTarget },
  {
    name: "RemoteMicPlugin.kt",
    source: resolve(repoRoot, "app/src-tauri/mobile/android/RemoteMicPlugin.kt"),
    target: resolve(androidRoot, "java/dev/sidekick/app/RemoteMicPlugin.kt"),
  },
  {
    name: "RemoteMicService.kt",
    source: resolve(repoRoot, "app/src-tauri/mobile/android/RemoteMicService.kt"),
    target: resolve(androidRoot, "java/dev/sidekick/app/RemoteMicService.kt"),
  },
  {
    name: "HiFiMicService.kt",
    source: resolve(repoRoot, "app/src-tauri/mobile/android/HiFiMicService.kt"),
    target: resolve(androidRoot, "java/dev/sidekick/app/HiFiMicService.kt"),
  },
  {
    name: "HiFiAudioPlugin.kt",
    source: resolve(repoRoot, "app/src-tauri/mobile/android/HiFiAudioPlugin.kt"),
    target: resolve(androidRoot, "java/dev/sidekick/app/HiFiAudioPlugin.kt"),
  },
  {
    name: "AlwaysOnStorage.kt",
    source: resolve(repoRoot, "app/src-tauri/mobile/android/AlwaysOnStorage.kt"),
    target: resolve(androidRoot, "java/dev/sidekick/app/AlwaysOnStorage.kt"),
  },
  {
    name: "AlwaysOnRecorderService.kt",
    source: resolve(repoRoot, "app/src-tauri/mobile/android/AlwaysOnRecorderService.kt"),
    target: resolve(androidRoot, "java/dev/sidekick/app/AlwaysOnRecorderService.kt"),
  },
  {
    name: "AlwaysOnRecorderPlugin.kt",
    source: resolve(repoRoot, "app/src-tauri/mobile/android/AlwaysOnRecorderPlugin.kt"),
    target: resolve(androidRoot, "java/dev/sidekick/app/AlwaysOnRecorderPlugin.kt"),
  },
  {
    name: "AlwaysOnVoiceprint.kt",
    source: resolve(repoRoot, "app/src-tauri/mobile/android/AlwaysOnVoiceprint.kt"),
    target: resolve(androidRoot, "java/dev/sidekick/app/AlwaysOnVoiceprint.kt"),
  },
  {
    name: "Speaker.kt (sherpa-onnx kotlin-api)",
    source: resolve(repoRoot, "app/src-tauri/mobile/sherpa/kotlin-api/Speaker.kt"),
    target: resolve(androidRoot, "java/com/k2fsa/sherpa/onnx/Speaker.kt"),
  },
  {
    name: "SpeakerEmbeddingExtractorConfig.kt (sherpa-onnx kotlin-api)",
    source: resolve(
      repoRoot,
      "app/src-tauri/mobile/sherpa/kotlin-api/SpeakerEmbeddingExtractorConfig.kt",
    ),
    target: resolve(
      androidRoot,
      "java/com/k2fsa/sherpa/onnx/SpeakerEmbeddingExtractorConfig.kt",
    ),
  },
  {
    name: "OnlineStream.kt (sherpa-onnx kotlin-api)",
    source: resolve(repoRoot, "app/src-tauri/mobile/sherpa/kotlin-api/OnlineStream.kt"),
    target: resolve(androidRoot, "java/com/k2fsa/sherpa/onnx/OnlineStream.kt"),
  },
];

if (!existsSync(manifestPath)) {
  console.log("AndroidManifest 不存在，跳过；先运行 pnpm tauri android init。");
  process.exit(0);
}

const permissions = [
  "android.permission.RECORD_AUDIO",
  "android.permission.MODIFY_AUDIO_SETTINGS",
  // Android 16（API 36）起访问局域网设备要这个 dangerous 运行时权限；
  // targetSdk >= 36 默认拒绝，缺它时 UDP 发现与 WebSocket 直连都会被系统拦掉。
  "android.permission.ACCESS_LOCAL_NETWORK",
  // 扫码连接要用后置相机；系统相机授权由 wry 在 getUserMedia 时自动弹出（见 lib.rs 的 on_permission_request）。
  "android.permission.CAMERA",
  // 后台待命：麦克风前台服务 + 通知 + 录音期间的 partial wake lock。
  "android.permission.FOREGROUND_SERVICE",
  "android.permission.FOREGROUND_SERVICE_MICROPHONE",
  "android.permission.POST_NOTIFICATIONS",
  "android.permission.WAKE_LOCK",
];

let text = readFileSync(manifestPath, "utf8");
let changed = false;

for (const permission of permissions) {
  const line = `<uses-permission android:name="${permission}" />`;
  if (text.includes(line)) continue;

  text = text.replace(/(<manifest[^>]*>\s*\n)/, `$1    ${line}\n`);
  changed = true;
}

// 手机端只做竖屏布局：锁定 Activity 方向，避免旋转后进入没有专门设计的横屏舞台。
const orientation = 'android:screenOrientation="portrait"';
if (!text.includes(orientation)) {
  text = text.replace(
    /(\n\s*)android:configChanges="orientation/,
    `$1${orientation}$1android:configChanges="orientation`,
  );
  changed = true;
}

// 后台待命：microphone 类型前台服务必须写进 manifest，否则 startForeground 直接抛异常。
const remoteMicService = `
        <service
            android:name=".RemoteMicService"
            android:exported="false"
            android:foregroundServiceType="microphone"
            android:stopWithTask="false" />`;
if (!text.includes('android:name=".RemoteMicService"')) {
  if (text.includes("</application>")) {
    text = text.replace(/(\n\s*<\/application>)/, `${remoteMicService}$1`);
    changed = true;
  } else {
    console.warn("AndroidManifest 缺少 </application>，跳过 RemoteMicService 注入。");
  }
}

// 全天录音先导版：microphone 类型前台服务；停止与任务分离，划掉任务不打断，重启不自动恢复。
const alwaysOnService = `
        <service
            android:name=".AlwaysOnRecorderService"
            android:exported="false"
            android:foregroundServiceType="microphone"
            android:stopWithTask="false" />`;
if (!text.includes('android:name=".AlwaysOnRecorderService"')) {
  if (text.includes("</application>")) {
    text = text.replace(/(\n\s*<\/application>)/, `${alwaysOnService}$1`);
    changed = true;
  } else {
    console.warn("AndroidManifest 缺少 </application>，跳过 AlwaysOnRecorderService 注入。");
  }
}

// 高保真原声实时麦克风（D169）：microphone 前台服务，停止与任务分离。
const hiFiMicService = `
        <service
            android:name=".HiFiMicService"
            android:exported="false"
            android:foregroundServiceType="microphone"
            android:stopWithTask="false" />`;
if (!text.includes('android:name=".HiFiMicService"')) {
  if (text.includes("</application>")) {
    text = text.replace(/(\n\s*<\/application>)/, `${hiFiMicService}$1`);
    changed = true;
  } else {
    console.warn("AndroidManifest 缺少 </application>，跳过 HiFiMicService 注入。");
  }
}

if (changed) {
  writeFileSync(manifestPath, text);
  console.log("已写入 Android 权限 / 竖屏方向 / 录音前台服务。");
} else {
  console.log("Android 权限、竖屏方向与录音前台服务已存在。");
}

const LOCAL_NETWORK_MARKER = "// sidekick:local-network";

/**
 * 声明权限只是一半：Android 16 起 `ACCESS_LOCAL_NETWORK` 属于 dangerous 权限，
 * 必须在运行时向用户请求。不请求时系统按「拒绝」处理，连接表现为 4 秒超时、
 * 自动发现恒为 0 台，而 shell 里的 curl 却能连通，极易误判成网络或防火墙问题。
 */
function patchMainActivity() {
  if (!existsSync(mainActivityPath)) {
    console.log("MainActivity.kt 不存在，跳过局域网授权补丁。");
    return;
  }

  let source = readFileSync(mainActivityPath, "utf8");
  if (source.includes(LOCAL_NETWORK_MARKER)) {
    console.log("MainActivity 局域网授权已存在。");
    return;
  }

  const importAnchor = "import android.os.Bundle";
  const onCreateAnchor = "    super.onCreate(savedInstanceState)";
  const classAnchor = "\n}";
  if (
    !source.includes(importAnchor) ||
    !source.includes(onCreateAnchor) ||
    !source.endsWith(`${classAnchor}\n`)
  ) {
    console.warn("MainActivity 结构与预期不符，跳过局域网授权补丁。");
    return;
  }

  source = source.replace(
    importAnchor,
    `import android.content.pm.PackageManager\nimport android.os.Build\n${importAnchor}`,
  );
  source = source.replace(
    onCreateAnchor,
    `${onCreateAnchor}\n    ${LOCAL_NETWORK_MARKER}\n    requestLocalNetworkAccess()`,
  );
  source = source.slice(0, -`${classAnchor}\n`.length);
  source += `
  ${LOCAL_NETWORK_MARKER}
  private fun requestLocalNetworkAccess() {
    if (Build.VERSION.SDK_INT < 36) return
    val granted =
      checkSelfPermission(LOCAL_NETWORK_PERMISSION) == PackageManager.PERMISSION_GRANTED
    if (granted) return
    requestPermissions(arrayOf(LOCAL_NETWORK_PERMISSION), LOCAL_NETWORK_REQUEST_CODE)
  }

  private companion object {
    private const val LOCAL_NETWORK_PERMISSION = "android.permission.ACCESS_LOCAL_NETWORK"
    private const val LOCAL_NETWORK_REQUEST_CODE = 4781
  }${classAnchor}
`;

  writeFileSync(mainActivityPath, source);
  console.log("已写入 MainActivity 局域网授权请求。");
}

/**
 * Android 原生源码在 `app/src-tauri/mobile/android/` 入库；`gen/` 不入库、每次 init
 * 都会重建，所以构建前同步过去。新增 Kotlin 文件时把它加进 `androidSources`。
 */
function syncAndroidSources() {
  for (const entry of androidSources) {
    if (!existsSync(entry.source)) {
      console.warn(`${entry.name} 源文件不存在，跳过同步。`);
      continue;
    }
    const source = readFileSync(entry.source, "utf8");
    if (existsSync(entry.target) && readFileSync(entry.target, "utf8") === source) {
      console.log(`${entry.name} 已是最新。`);
      continue;
    }
    mkdirSync(dirname(entry.target), { recursive: true });
    writeFileSync(entry.target, source);
    console.log(`已同步 ${entry.name}。`);
  }
}

syncAndroidSources();
patchMainActivity();

/**
 * 端侧声纹试点：sherpa-onnx arm64 原生库 + CAM++ ONNX 模型。
 * 原生库进 jniLibs；模型进 assets，首次使用由 AlwaysOnVoiceprint 复制到私有目录再加载。
 * 大文件若不在工作区，运行 `scripts/fetch-sherpa-voiceprint.sh` 重新拉取（附 SHA-256 校验）。
 */
const sherpaRoot = resolve(repoRoot, "app/src-tauri/mobile/sherpa");
const sherpaNativeDir = resolve(androidRoot, "jniLibs/arm64-v8a");
const sherpaAssetDir = resolve(androidRoot, "assets");
for (const lib of ["libonnxruntime.so", "libsherpa-onnx-jni.so"]) {
  const source = resolve(sherpaRoot, "jniLibs/arm64-v8a", lib);
  const target = resolve(sherpaNativeDir, lib);
  if (!existsSync(source)) {
    console.warn(`缺少 ${source}，跳过 ${lib}；声纹试点将无法加载原生库。`);
    continue;
  }
  mkdirSync(sherpaNativeDir, { recursive: true });
  if (existsSync(target) && statSync(target).size === statSync(source).size) continue;
  copyFileSync(source, target);
  console.log(`已同步 ${lib} → jniLibs/arm64-v8a/`);
}
const sherpaModel = "3dspeaker_speech_campplus_sv_zh-cn_16k-common.onnx";
const sherpaModelSource = resolve(sherpaRoot, "models", sherpaModel);
const sherpaModelTarget = resolve(sherpaAssetDir, sherpaModel);
if (existsSync(sherpaModelSource)) {
  mkdirSync(sherpaAssetDir, { recursive: true });
  if (
    !existsSync(sherpaModelTarget) ||
    statSync(sherpaModelTarget).size !== statSync(sherpaModelSource).size
  ) {
    copyFileSync(sherpaModelSource, sherpaModelTarget);
    console.log(`已同步 ${sherpaModel} → assets/`);
  }
} else {
  console.warn(`缺少 ${sherpaModelSource}，跳过声纹模型复制。`);
}
