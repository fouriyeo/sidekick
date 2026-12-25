---
doc: EXPLORATIONS_HARDWARE_OPEN_SOURCE
title: 开源方案与影石 Mic 调研（D1「领口本地录 + 批量同步」实现参考）
status: draft
updated: 2026-12-24
load: on-demand
parents:
  - INDEX.md
related:
  - batch-upload-variant.md
  - first-principles.md
  - diy-plan.md
---

# 开源方案与影石 Mic 调研

> 2026-12-24 · 用户问：D1（领口本地录 + 定时/夜间批量传）到底能不能实现？成本多高？手上还有一支影石可内录麦克风（但嫌它要配 App）；帮我搜小红书、GitHub。

## 0. 结论

1. **D1 能实现，而且已有完整开源实现**：`suyiiyii/alldayrec`（全天录，MIT，37★）自带 LR-X1 / LR-P3 开源硬件固件（XIAO nRF52840 Sense + PDM 麦 + SD 卡 + 300mAh 电池）：PDM → Opus 16k → 一直写 SD + 蓝牙同步到手机 App；服务器自部署，默认用**百炼**转写（README 口径约 **¥0.05/小时**）。同架构的还有 `pocketmind`、`notapad`、`esp32-ble-audio-lab`、`open-plaud`、`NotPlaud`、`Omi`。
2. **D1 自制的硬件成本：约 ¥150–300**（板子 ¥100–150 + SD 模块 ¥10 + 卡 ¥15–30 + 300mAh 电池 ¥15 + 开关/线/壳 ¥20–60）。软件可参考/直接改造开源；若要接进 Sidekick，安卓端 BLE 接收/同步仍需写（或先用 AllDayRec 现成 App）。
3. **影石 Insta360 Mic 是个 0 元捷径**（若你手上就是它，且有一张 microSD）：官方明确「**发射器可通过 USB-C 数据线连接电脑或手机导出内录文件**」——**导出不需要 App**（App 只用于调参/固件/壁纸）。13h 续航、5 分钟快充 ≈ +2h20，能覆盖大半天。
4. **小红书**：搜索页被风控拦截（提示「当前网络存在风险」），未取到笔记；以下以 GitHub / 官网信息为准。

## 1. 开源项目清单（2026-12-24 抓取）

| 项目 | 是什么 | 亮点 / 与 D1 的关系 | 状态 |
| --- | --- | --- | --- |
| [suyiiyii/alldayrec](https://github.com/suyiiyii/alldayrec)（全天录，MIT，37★） | 自部署的全天录音记忆服务 + 开源硬件 + 安卓 App（APK） | **LR-X1**：XIAO nRF52840 Sense（板载麦）+ SD 模块 + 电池；**LR-P3**：ProMicro nRF52840 + PDM 麦 + SD + 300mAh + 3D 打印壳。固件（改自 Omi devkit）：PDM → **Opus 16k** → 上电即写 SD，手机连着时同记录流蓝牙推送，断开用 READ 补齐；服务器认人/摘要/待办/日报/MCP，默认百炼 | 有发布包；硬件说明、接线、固件构建全公开 |
| [9keshu/pocketmind](https://github.com/9keshu/pocketmind) | 一键穿戴录音器（XIAO nRF52840 Sense + Zephyr） | 离线录 microSD + **BLE 文件传手机**；配有 6 集 YouTube 教程（含 BLE 传输那一集） | 个人项目，代码分步公开 |
| [PZero/notapad](https://github.com/PZero/notapad) | 开源穿戴录音吊坠（nRF52840） | 41×17.5×9mm、~110mAh 电池（估 24–28h 连续单声道）、256MB NAND（约 20h 单声道）、BLE 同步 + 开放 MCP；CERN-OHL-S 硬件 + MIT 软件 | v0.1 设计阶段；开发板链路（录/下/转写）已跑通，成本估算 ¥19/台 |
| [GorgiasYeh/esp32-ble-audio-lab](https://github.com/GorgiasYeh/esp32-ble-audio-lab) | ESP32-S3 口袋录音器 + BLE 实时流 + iOS/Android App | ES8311 → **Opus 16k/24kbps** → SD + BLE；20ms 帧序号 + 丢帧重传 + CRC32；实测 30 分钟 0 丢帧；带协议自测与虚拟设备 | 电池续航未验证 |
| [guzus/open-plaud](https://github.com/guzus/open-plaud) | 开源版 Plaud：ESP32-S3 固件 + 自部署转写/总结服务器 | 硬件目标 Waveshare ESP32-S3 1.54" 屏 + 电池；录完 Wi-Fi 同步 WAV；可插拔 ASR（OpenAI/whisper.cpp）与总结 | 服务器链路已通，固件/硬件 v0 |
| [Ranbo-codez/NotPlaud](https://github.com/Ranbo-codez/NotPlaud) | 本地优先 DIY 录音器（ESP32-S3 药丸） | 4 麦阵列 + SD + 电池；BLE 配置 + **Wi-Fi 上传到桌面 app :8788** + USB 大容量存储；桌面本地 Whisper/GGUF | 桌面已测；固件未上真机 |
| [BasedHardware/Omi](https://github.com/BasedHardware/Omi) | 开源 AI 吊坠（14.2k★） | CV1：nRF5340 + 双 PDM 麦 + 512MB NAND + BLE；DevKit2：XIAO nRF52840 + microSD + 250mAh 可离线录；MIT 硬件/固件 | 生态成熟，可抄参考 |

> 注：AllDayRec 的 LR-X1 就是「D1 领口本地录 + 手机批量同步」的现成落地：协议是边录边写卡，手机在附近时同一条记录流也推给手机，断连部分回来补齐。

## 2. 成本拆解（D1 自制，参考价）

| 物料 | 估价 |
| --- | --- |
| XIAO nRF52840 Sense（板载 PDM 麦） | ¥100–150 |
| 3.3V microSD 模块 + microSD（2GB–32GB，FAT32/exFAT） | ¥25–45 |
| 300–500mAh 带保护板锂电（如 602030） | ¥15–25 |
| 拨动开关、细线、热缩管/3D 打印壳（代打 ¥20–60） | ¥20–70 |
| **合计** | **约 ¥160–290** |

- 焊接量：SD 模块 5 根 + 电池 2 根（约 7–8 个焊点）；通信工程背景 + 烙铁可搞定，或找代焊 ¥10–30。
- 云端：百炼 ASR 按量，AllDayRec README 口径 ≈ **¥0.05/小时**（批量）；本机流式实测 ≈ ¥0.32/小时。每天 16h 全转也就 ¥0.8–5。
- 若为省事直接用 AllDayRec 安卓 App（不接 Sidekick）：0 额外软件工作，1 周内出「能自动出日记」的版本；要接进 Sidekick 则需写 BLE 同步/导入（+2–3 周）。

## 3. 影石 Insta360 Mic（官方页核对，2026-12-24）

- 产品：**影石 Insta360 Mic**（轻旗舰墨水屏无线麦克风，2026-10-22 发布；另有更高端 Mic Pro、入门 Mic Air——**以你手上的型号为准**）。
- 内录：插 **microSD（8GB–1TB，需另购）** 后可 **32-bit 浮点 / 24-bit WAV，48kHz** 内录；「只想记录声音时也能单独开录」；独立编号/墨水屏可区分发射器。
- 续航：发射器 **13 小时**；接收器 11 小时；充电盒 34 小时；**充电 5 分钟 ≈ 2 小时 20 分钟**。
- 导出：**USB-C 数据线把发射器连到电脑或手机，直接导出内录文件**（不必用 App）。
- App 用途：调参、墨水屏壁纸、固件升级（官方原文），**不是导出的必要条件**。
- 形态/重量：发射器 **19.4g（含装饰片）、直径 38mm、高 12.2mm**；222mAh；蓝牙 5.4；400m 传输；有背夹（2.7g）/磁吸片（5.5g）。
- 文件体积估算（自己算）：32-bit 浮点 48kHz 单声道 ≈ **691MB/小时**（16h≈11GB）；24-bit ≈ 518MB/小时（16h≈8.3GB）。64GB 卡足够用 5 天+。
- 适用度：**如果就是这支 + 有一张 microSD**，就是「0 元 phase 0」：领口夹发射器 → 开内录 → 晚上 USB-C 插 Mac（LaunchAgent 自动导入，按日归档）→ 百炼 ASR → 日记。限制：13h 需中途 5 分钟快充；32-bit 文件大；是否每次开机需按一次开始内录、文件切分规则待查手册。
- 仍需注意：他说的「一般要配合他们 App 很烦」——导出可绕开；但**开关内录/设置参数可能在 App 或发射器墨水屏上操作**（待确认一次即可）。

### 3.1 余老板实际型号：Insta360 Mic Pro（旗舰，2026-12-24 官网核对）

| 项 | 数值 | 意义 |
| --- | --- | --- |
| 内置存储 | **32GB 内置**（无需 microSD）；24-bit 内录最长约 **60 小时** | 不用买卡；32-bit 浮点单声道 ≈691MB/h → 32GB 约 46h |
| 内录规格 | **32-bit 浮点 / 24-bit WAV，48kHz，可立体声**；**每 30 分钟自动保存一个文件** | 断片粒度 30 分钟，适合按片导入 |
| 单机内录 | 官方 FAQ 原文：「开启内录后，发射器可作为**独立录音设备**使用，音频文件直接存入内置储存」——**不需要接收器/相机/手机** | 领口夹上就能录 |
| 发射器续航 | **10 小时**；**充电 5 分钟 ≈ +1.5 小时**；约 24 分钟到 80%、60 分钟充满；电池 240mAh | 16h 需要中途补电一次（午饭时充 24 分钟即可） |
| 导出 | **USB-C 数据线把发射器连电脑/手机，直接导出内录文件**（App 只用于调参/固件/壁纸） | 不用 App、不用云 |
| 硬件 | 19.7g（不含背夹/磁吸片，背夹 2.7g、磁吸 5.5g），直径 38mm × 高 12.2mm；**三麦阵列**，可选全向/超高指向/心形/8 字形 + AI 降噪 | 领口佩戴、收音质量比 XIAO 板载麦好一个档 |
| 注意 | 官网提到「无连接超 15 分钟可自动关机 / 未检测到接收器信号自动休眠」（可设置） | 首次使用要确认关闭该选项，并实测**单机内录**全程不睡 |

**结论**：Mic Pro 已经把「领口近嘴 + 本地存 + 一天续航（补一次电）+ 导出到自己的电脑」全部覆盖，**0 元 phase 0 成立**，且不用 App、不用订阅。唯一没覆盖的是「自动 Wi-Fi 回传 / 手机零操作」——但它满足「晚上插一次线 + 自动导入」；Wi-Fi 自动回传只有 DIY 方案才有。

## 4. 下一步建议

1. 先确认余老板手上的影石是 **Insta360 Mic / Mic Pro / Mic Air** 哪一款、有没有 microSD → 若是 Insta360 Mic，直接走 **0 元 phase 0**（内录 → Mac 自动导入 → 百炼），先拿到真实日记。
2. D1 作为「去线 + 不靠手机」的正式硬件路线：**以 AllDayRec 的 LR-X1/LR-P3 为底座**（固件 MIT，手机 App 现成，服务器默认百炼），比自己从零写省 2–3 周；要接进 Sidekick 再加导入层。
3. 小红书的横评/体验笔记暂时抓不到（风控），如需要可以让余老板手动搜几个关键词截图给我，我做对比。
