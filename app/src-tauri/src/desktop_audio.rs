//! 桌面端本地麦克风：CoreAudio 设备枚举/热插拔、AVFoundation 权限与 AudioQueue 16kHz PCM16 采集。
//!
//! 只在桌面目标编译（不进 Android 包）；macOS 之外的桌面平台提供空实现兜底。

use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;

/// 桌面路由的三类大桶（按优先级顺序挑选，蓝牙归入 External）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MicCategory {
    Phone,
    External,
    Builtin,
}

impl MicCategory {
    pub const ALL: [Self; 3] = [Self::Phone, Self::External, Self::Builtin];
}

/// 本地音频输入设备类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LocalDeviceKind {
    External,
    Builtin,
    Virtual,
}

/// 枚举到的本地输入设备快照。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalMicDevice {
    pub uid: String,
    pub name: String,
    pub kind: LocalDeviceKind,
    pub is_default: bool,
    /// 设备首次出现的递增序号；同桶多外接设备且均非系统默认时取最新插入的一台。
    pub seen_order: u64,
}

/// 系统麦克风权限状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MicPermission {
    NotDetermined,
    Restricted,
    Denied,
    Authorized,
    Unsupported,
}

pub const fn fourcc(bytes: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*bytes)
}

const TRANSPORT_BUILTIN: u32 = fourcc(b"bltn");
const TRANSPORT_AGGREGATE: u32 = fourcc(b"grup");
const TRANSPORT_AUTO_AGGREGATE: u32 = fourcc(b"fgrp");
const TRANSPORT_VIRTUAL: u32 = fourcc(b"virt");
const TRANSPORT_CONTINUITY_WIRED: u32 = fourcc(b"ccwd");
const TRANSPORT_CONTINUITY_WIRELESS: u32 = fourcc(b"ccwl");
const TRANSPORT_CONTINUITY_LEGACY: u32 = fourcc(b"ccap");
const DATA_SOURCE_EXTERNAL_MIC: u32 = fourcc(b"emic");

/// 根据 CoreAudio `TransportType` 与可选 `DataSource` 对设备归类。
///
/// - `BuiltIn` 遇 3.5mm 外接麦 (`emic`) 归为 `External`，其余归 `Builtin`；
/// - 虚拟声卡、聚合设备及连续互通麦归为 `Virtual`（自动模式跳过，固定模式折叠可见）；
/// - 蓝牙、USB、雷电等其余传输类型统一归为 `External`。
pub fn classify_transport(transport_type: u32, data_source: Option<u32>) -> LocalDeviceKind {
    if transport_type == TRANSPORT_BUILTIN {
        return if data_source == Some(DATA_SOURCE_EXTERNAL_MIC) {
            LocalDeviceKind::External
        } else {
            LocalDeviceKind::Builtin
        };
    }

    if matches!(
        transport_type,
        TRANSPORT_VIRTUAL
            | TRANSPORT_AGGREGATE
            | TRANSPORT_AUTO_AGGREGATE
            | TRANSPORT_CONTINUITY_WIRED
            | TRANSPORT_CONTINUITY_WIRELESS
            | TRANSPORT_CONTINUITY_LEGACY
    ) {
        return LocalDeviceKind::Virtual;
    }

    LocalDeviceKind::External
}

/// 把小端 PCM16 切片转成 0.0–1.0 波形电平（供顶部 HUD 柱状条使用）。
pub fn pcm16_rms_level(pcm: &[u8]) -> f32 {
    let samples = pcm.len() / 2;
    if samples == 0 {
        return 0.0;
    }
    let mut sum_sq = 0.0_f64;
    for chunk in pcm.chunks_exact(2) {
        let sample = i16::from_le_bytes([chunk[0], chunk[1]]) as f64 / 32768.0;
        sum_sq += sample * sample;
    }
    let rms = (sum_sq / samples as f64).sqrt() as f32;
    (rms * 3.2).clamp(0.0, 1.0)
}

/// 压缩设备名以适配顶部 300×40 胶囊的窄文本区。
pub fn shorten_source_label(raw: &str, kind: Option<LocalDeviceKind>) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return match kind {
            Some(LocalDeviceKind::Builtin) => "Mac 麦".to_string(),
            Some(LocalDeviceKind::External) => "外接麦".to_string(),
            Some(LocalDeviceKind::Virtual) => "虚拟麦".to_string(),
            None => "正在听".to_string(),
        };
    }
    if kind == Some(LocalDeviceKind::Builtin) {
        return "Mac 麦".to_string();
    }
    // 常见蓝牙耳机带机主前缀（如「榆乾的 AirPods Pro」「Alice's AirPods」）：剥掉属主词更易读。
    let cleaned = trimmed
        .split_once("的 ")
        .map(|(_, rest)| rest.trim())
        .or_else(|| trimmed.split_once("'s ").map(|(_, rest)| rest.trim()))
        .or_else(|| trimmed.split_once("’s ").map(|(_, rest)| rest.trim()))
        .filter(|rest| !rest.is_empty())
        .unwrap_or(trimmed);
    cleaned.to_string()
}

pub fn list_input_devices() -> Vec<LocalMicDevice> {
    #[cfg(target_os = "macos")]
    {
        macos::list_input_devices()
    }
    #[cfg(not(target_os = "macos"))]
    {
        Vec::new()
    }
}

pub fn mic_permission_status() -> MicPermission {
    #[cfg(target_os = "macos")]
    {
        macos::mic_permission_status()
    }
    #[cfg(not(target_os = "macos"))]
    {
        MicPermission::Unsupported
    }
}

pub fn request_mic_permission(on_done: Box<dyn FnOnce(bool) + Send>) {
    #[cfg(target_os = "macos")]
    {
        macos::request_mic_permission(on_done);
    }
    #[cfg(not(target_os = "macos"))]
    {
        on_done(false);
    }
}

pub fn open_mic_settings() -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        macos::open_mic_settings()
    }
    #[cfg(not(target_os = "macos"))]
    {
        Err("当前系统不支持电脑端麦克风设置".to_string())
    }
}

pub fn start_device_watcher(tx: mpsc::UnboundedSender<()>) {
    #[cfg(target_os = "macos")]
    {
        macos::start_device_watcher(tx);
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = tx;
    }
}

pub type LocalCapture = platform::LocalCapture;
pub type AudioOutput = platform::AudioOutput;

pub fn start_capture(
    device_uid: &str,
    frame_tx: mpsc::UnboundedSender<Vec<u8>>,
) -> Result<LocalCapture, &'static str> {
    platform::start_capture(device_uid, frame_tx)
}

/// 选择电脑上的虚拟输出设备（优先 BlackHole 2ch，其次第一个虚拟设备）。
pub fn pick_virtual_output() -> Option<LocalMicDevice> {
    let virtuals: Vec<LocalMicDevice> = list_input_devices()
        .into_iter()
        .filter(|device| device.kind == LocalDeviceKind::Virtual)
        .collect();
    virtuals
        .iter()
        .find(|device| device.name.to_ascii_lowercase().contains("blackhole"))
        .cloned()
        .or_else(|| virtuals.into_iter().next())
}

/// 启动 48 kHz 立体声 PCM16 输出（单声道样本由 `AudioOutput::push_mono` 复制到左右声道）。
pub fn start_output(device_uid: &str) -> Result<AudioOutput, &'static str> {
    platform::start_output(device_uid)
}

#[cfg(target_os = "macos")]
use macos as platform;
#[cfg(not(target_os = "macos"))]
use stub as platform;

#[cfg(not(target_os = "macos"))]
mod stub {
    use tokio::sync::mpsc;

    pub struct LocalCapture;

    impl LocalCapture {
        pub fn stop(self, _flush: bool) {}
    }

    pub fn start_capture(
        _device_uid: &str,
        _frame_tx: mpsc::UnboundedSender<Vec<u8>>,
    ) -> Result<LocalCapture, &'static str> {
        Err("desktop_capture_unsupported")
    }

    pub struct AudioOutput;

    impl AudioOutput {
        pub fn push_mono(&self, _pcm: &[u8]) {}
        pub fn stop(self) {}
    }

    pub fn start_output(_device_uid: &str) -> Result<AudioOutput, &'static str> {
        Err("audio_output_unsupported")
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use std::collections::{HashMap, VecDeque};
    use std::ffi::{CStr, c_char, c_void};
    use std::mem::size_of;
    use std::process::Command;
    use std::ptr;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::mpsc as std_mpsc;
    use std::sync::{Arc, Mutex, Once, OnceLock};
    use std::thread::{self, JoinHandle};

    use block2::RcBlock;
    use objc2::msg_send;
    use objc2::runtime::{AnyClass, AnyObject, Bool};
    use tokio::sync::mpsc;

    use super::{LocalDeviceKind, LocalMicDevice, MicPermission, classify_transport, fourcc};

    type OSStatus = i32;
    type AudioObjectID = u32;
    type AudioObjectPropertySelector = u32;
    type AudioObjectPropertyScope = u32;
    type AudioObjectPropertyElement = u32;
    type AudioQueueRef = *mut c_void;
    type AudioQueueBufferRef = *mut AudioQueueBuffer;
    type CFStringRef = *const c_void;
    type CFIndex = isize;
    type CFStringEncoding = u32;

    const K_CF_STRING_ENCODING_UTF8: CFStringEncoding = 0x0800_0100;
    const K_AUDIO_OBJECT_SYSTEM_OBJECT: AudioObjectID = 1;
    const K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL: AudioObjectPropertyScope = fourcc(b"glob");
    const K_AUDIO_OBJECT_PROPERTY_SCOPE_INPUT: AudioObjectPropertyScope = fourcc(b"inpt");
    const K_AUDIO_OBJECT_PROPERTY_ELEMENT_MAIN: AudioObjectPropertyElement = 0;

    const K_AUDIO_HARDWARE_PROPERTY_DEVICES: AudioObjectPropertySelector = fourcc(b"dev#");
    const K_AUDIO_HARDWARE_PROPERTY_DEFAULT_INPUT_DEVICE: AudioObjectPropertySelector =
        fourcc(b"dIn ");
    const K_AUDIO_OBJECT_PROPERTY_NAME: AudioObjectPropertySelector = fourcc(b"lnam");
    const K_AUDIO_DEVICE_PROPERTY_DEVICE_UID: AudioObjectPropertySelector = fourcc(b"uid ");
    const K_AUDIO_DEVICE_PROPERTY_TRANSPORT_TYPE: AudioObjectPropertySelector = fourcc(b"tran");
    const K_AUDIO_DEVICE_PROPERTY_STREAM_CONFIGURATION: AudioObjectPropertySelector =
        fourcc(b"slay");
    const K_AUDIO_DEVICE_PROPERTY_DATA_SOURCE: AudioObjectPropertySelector = fourcc(b"ssrc");

    const K_AUDIO_FORMAT_LINEAR_PCM: u32 = fourcc(b"lpcm");
    const K_AUDIO_FORMAT_FLAG_IS_SIGNED_INTEGER: u32 = 1 << 2;
    const K_AUDIO_FORMAT_FLAG_IS_PACKED: u32 = 1 << 3;
    const K_AUDIO_QUEUE_PROPERTY_CURRENT_DEVICE: u32 = fourcc(b"aqcd");

    const SAMPLE_RATE: f64 = 16_000.0;
    /// 100ms @ 16kHz mono PCM16（与手机端后台待命一致）。
    const CAPTURE_BUFFER_BYTES: u32 = 3_200;
    const CAPTURE_BUFFER_COUNT: usize = 3;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct AudioObjectPropertyAddress {
        m_selector: AudioObjectPropertySelector,
        m_scope: AudioObjectPropertyScope,
        m_element: AudioObjectPropertyElement,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct AudioBuffer {
        m_number_channels: u32,
        m_data_byte_size: u32,
        m_data: *mut c_void,
    }

    #[repr(C)]
    struct AudioStreamBasicDescription {
        m_sample_rate: f64,
        m_format_id: u32,
        m_format_flags: u32,
        m_bytes_per_packet: u32,
        m_frames_per_packet: u32,
        m_bytes_per_frame: u32,
        m_channels_per_frame: u32,
        m_bits_per_channel: u32,
        m_reserved: u32,
    }

    #[repr(C)]
    struct AudioQueueBuffer {
        m_audio_data_bytes_capacity: u32,
        m_audio_data: *mut c_void,
        m_audio_data_byte_size: u32,
        m_user_data: *mut c_void,
        m_packet_description_capacity: u32,
        m_packet_descriptions: *mut c_void,
        m_packet_description_count: u32,
    }

    type AudioObjectPropertyListenerProc = unsafe extern "C" fn(
        in_object_id: AudioObjectID,
        in_number_addresses: u32,
        in_addresses: *const AudioObjectPropertyAddress,
        in_client_data: *mut c_void,
    ) -> OSStatus;

    type AudioQueueInputCallback = unsafe extern "C" fn(
        in_user_data: *mut c_void,
        in_aq: AudioQueueRef,
        in_buffer: AudioQueueBufferRef,
        in_start_time: *const c_void,
        in_number_packet_descriptions: u32,
        in_packet_descs: *const c_void,
    );

    type AudioQueueOutputCallback = unsafe extern "C" fn(
        in_user_data: *mut c_void,
        in_aq: AudioQueueRef,
        in_buffer: AudioQueueBufferRef,
    );

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFRelease(cf: *const c_void);
        fn CFStringGetLength(the_string: CFStringRef) -> CFIndex;
        fn CFStringGetMaximumSizeForEncoding(
            length: CFIndex,
            encoding: CFStringEncoding,
        ) -> CFIndex;
        fn CFStringGetCString(
            the_string: CFStringRef,
            buffer: *mut c_char,
            buffer_size: CFIndex,
            encoding: CFStringEncoding,
        ) -> u8;
        fn CFStringCreateWithBytes(
            alloc: *const c_void,
            bytes: *const u8,
            num_bytes: CFIndex,
            encoding: CFStringEncoding,
            is_external_representation: u8,
        ) -> CFStringRef;
    }

    #[link(name = "CoreAudio", kind = "framework")]
    unsafe extern "C" {
        fn AudioObjectHasProperty(
            in_object_id: AudioObjectID,
            in_address: *const AudioObjectPropertyAddress,
        ) -> u8;
        fn AudioObjectGetPropertyDataSize(
            in_object_id: AudioObjectID,
            in_address: *const AudioObjectPropertyAddress,
            in_qualifier_data_size: u32,
            in_qualifier_data: *const c_void,
            out_data_size: *mut u32,
        ) -> OSStatus;
        fn AudioObjectGetPropertyData(
            in_object_id: AudioObjectID,
            in_address: *const AudioObjectPropertyAddress,
            in_qualifier_data_size: u32,
            in_qualifier_data: *const c_void,
            io_data_size: *mut u32,
            out_data: *mut c_void,
        ) -> OSStatus;
        fn AudioObjectAddPropertyListener(
            in_object_id: AudioObjectID,
            in_address: *const AudioObjectPropertyAddress,
            in_listener: AudioObjectPropertyListenerProc,
            in_client_data: *mut c_void,
        ) -> OSStatus;
    }

    #[link(name = "AudioToolbox", kind = "framework")]
    unsafe extern "C" {
        fn AudioQueueNewInput(
            in_format: *const AudioStreamBasicDescription,
            in_callback_proc: AudioQueueInputCallback,
            in_user_data: *mut c_void,
            in_callback_run_loop: *const c_void,
            in_callback_run_loop_mode: *const c_void,
            in_flags: u32,
            out_aq: *mut AudioQueueRef,
        ) -> OSStatus;
        fn AudioQueueNewOutput(
            in_format: *const AudioStreamBasicDescription,
            in_callback_proc: AudioQueueOutputCallback,
            in_user_data: *mut c_void,
            in_callback_run_loop: *const c_void,
            in_callback_run_loop_mode: *const c_void,
            in_flags: u32,
            out_aq: *mut AudioQueueRef,
        ) -> OSStatus;
        fn AudioQueueAllocateBuffer(
            in_aq: AudioQueueRef,
            in_buffer_byte_size: u32,
            out_buffer: *mut AudioQueueBufferRef,
        ) -> OSStatus;
        fn AudioQueueEnqueueBuffer(
            in_aq: AudioQueueRef,
            in_buffer: AudioQueueBufferRef,
            in_num_packet_descs: u32,
            in_packet_descs: *const c_void,
        ) -> OSStatus;
        fn AudioQueueSetProperty(
            in_aq: AudioQueueRef,
            in_id: u32,
            in_data: *const c_void,
            in_data_size: u32,
        ) -> OSStatus;
        fn AudioQueueStart(in_aq: AudioQueueRef, in_start_time: *const c_void) -> OSStatus;
        fn AudioQueueStop(in_aq: AudioQueueRef, in_immediate: u8) -> OSStatus;
        fn AudioQueueDispose(in_aq: AudioQueueRef, in_immediate: u8) -> OSStatus;
    }

    #[link(name = "AVFoundation", kind = "framework")]
    unsafe extern "C" {
        static AVMediaTypeAudio: *const AnyObject;
    }

    static SEEN_COUNTER: AtomicU64 = AtomicU64::new(1);
    static SEEN_ORDER: OnceLock<Mutex<HashMap<String, u64>>> = OnceLock::new();

    fn record_seen_order(uids: &[String]) -> HashMap<String, u64> {
        let map = SEEN_ORDER.get_or_init(|| Mutex::new(HashMap::new()));
        let mut guard = map.lock().unwrap();
        // 只保留仍在线设备的序号；若设备拔掉再插回，应获得更大序号，表示“最新插入”。
        guard.retain(|uid, _| uids.iter().any(|item| item == uid));
        for uid in uids {
            guard
                .entry(uid.clone())
                .or_insert_with(|| SEEN_COUNTER.fetch_add(1, Ordering::Relaxed));
        }
        guard.clone()
    }

    fn cf_string_to_rust(cf_str: CFStringRef) -> Option<String> {
        if cf_str.is_null() {
            return None;
        }
        unsafe {
            let len = CFStringGetLength(cf_str);
            let max_bytes = CFStringGetMaximumSizeForEncoding(len, K_CF_STRING_ENCODING_UTF8) + 1;
            if max_bytes <= 0 {
                return None;
            }
            let mut buf = vec![0u8; max_bytes as usize];
            let ok = CFStringGetCString(
                cf_str,
                buf.as_mut_ptr() as *mut c_char,
                max_bytes,
                K_CF_STRING_ENCODING_UTF8,
            );
            if ok == 0 {
                return None;
            }
            CStr::from_ptr(buf.as_ptr() as *const c_char)
                .to_str()
                .ok()
                .map(str::to_string)
        }
    }

    fn get_cf_string_prop(
        object_id: AudioObjectID,
        address: AudioObjectPropertyAddress,
    ) -> Option<String> {
        let mut cf_str: CFStringRef = ptr::null();
        let mut size = size_of::<CFStringRef>() as u32;
        let status = unsafe {
            AudioObjectGetPropertyData(
                object_id,
                &address,
                0,
                ptr::null(),
                &mut size,
                (&mut cf_str as *mut CFStringRef).cast::<c_void>(),
            )
        };
        if status != 0 || cf_str.is_null() {
            return None;
        }
        let value = cf_string_to_rust(cf_str);
        unsafe { CFRelease(cf_str) };
        value
    }

    fn get_u32_prop(object_id: AudioObjectID, address: AudioObjectPropertyAddress) -> Option<u32> {
        unsafe {
            if AudioObjectHasProperty(object_id, &address) == 0 {
                return None;
            }
            let mut val: u32 = 0;
            let mut size = size_of::<u32>() as u32;
            let status = AudioObjectGetPropertyData(
                object_id,
                &address,
                0,
                ptr::null(),
                &mut size,
                (&mut val as *mut u32).cast::<c_void>(),
            );
            (status == 0).then_some(val)
        }
    }

    fn input_channel_count(device_id: AudioObjectID) -> u32 {
        let address = AudioObjectPropertyAddress {
            m_selector: K_AUDIO_DEVICE_PROPERTY_STREAM_CONFIGURATION,
            m_scope: K_AUDIO_OBJECT_PROPERTY_SCOPE_INPUT,
            m_element: K_AUDIO_OBJECT_PROPERTY_ELEMENT_MAIN,
        };
        let mut size: u32 = 0;
        let status = unsafe {
            AudioObjectGetPropertyDataSize(device_id, &address, 0, ptr::null(), &mut size)
        };
        if status != 0 || size < 4 {
            return 0;
        }
        // AudioBufferList 在 64 位 ABI 下为：mNumberBuffers(u32) + 4B 对齐填充 + [AudioBuffer]。
        // 按 u64 缓冲区分配以保证 8 字节对齐。
        let words = (size as usize).div_ceil(size_of::<u64>());
        let mut storage = vec![0u64; words];
        let status = unsafe {
            AudioObjectGetPropertyData(
                device_id,
                &address,
                0,
                ptr::null(),
                &mut size,
                storage.as_mut_ptr().cast::<c_void>(),
            )
        };
        if status != 0 || size < 4 {
            return 0;
        }

        let base = storage.as_ptr().cast::<u8>();
        let num_buffers = unsafe { *(base.cast::<u32>()) } as usize;
        let header_offset = align_offset_for_audio_buffer();
        let required = header_offset + num_buffers.saturating_mul(size_of::<AudioBuffer>());
        if (size as usize) < required {
            return 0;
        }
        let buffers =
            unsafe { std::slice::from_raw_parts(base.add(header_offset).cast::<AudioBuffer>(), num_buffers) };
        buffers.iter().map(|buf| buf.m_number_channels).sum()
    }

    const fn align_offset_for_audio_buffer() -> usize {
        let align = align_of::<AudioBuffer>();
        if align > size_of::<u32>() {
            align
        } else {
            size_of::<u32>()
        }
    }

    pub fn list_input_devices() -> Vec<LocalMicDevice> {
        let devices_addr = AudioObjectPropertyAddress {
            m_selector: K_AUDIO_HARDWARE_PROPERTY_DEVICES,
            m_scope: K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL,
            m_element: K_AUDIO_OBJECT_PROPERTY_ELEMENT_MAIN,
        };
        let mut size: u32 = 0;
        let status = unsafe {
            AudioObjectGetPropertyDataSize(
                K_AUDIO_OBJECT_SYSTEM_OBJECT,
                &devices_addr,
                0,
                ptr::null(),
                &mut size,
            )
        };
        if status != 0 || size == 0 {
            return Vec::new();
        }
        let count = size as usize / size_of::<AudioObjectID>();
        let mut ids = vec![0u32; count];
        let status = unsafe {
            AudioObjectGetPropertyData(
                K_AUDIO_OBJECT_SYSTEM_OBJECT,
                &devices_addr,
                0,
                ptr::null(),
                &mut size,
                ids.as_mut_ptr().cast::<c_void>(),
            )
        };
        if status != 0 {
            return Vec::new();
        }

        let default_id = get_u32_prop(
            K_AUDIO_OBJECT_SYSTEM_OBJECT,
            AudioObjectPropertyAddress {
                m_selector: K_AUDIO_HARDWARE_PROPERTY_DEFAULT_INPUT_DEVICE,
                m_scope: K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL,
                m_element: K_AUDIO_OBJECT_PROPERTY_ELEMENT_MAIN,
            },
        )
        .unwrap_or(0);

        struct RawDevice {
            uid: String,
            name: String,
            kind: LocalDeviceKind,
            is_default: bool,
        }

        let mut raw_devices = Vec::new();
        let mut uids = Vec::new();

        for id in ids {
            if input_channel_count(id) == 0 {
                continue;
            }
            let Some(uid) = get_cf_string_prop(
                id,
                AudioObjectPropertyAddress {
                    m_selector: K_AUDIO_DEVICE_PROPERTY_DEVICE_UID,
                    m_scope: K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL,
                    m_element: K_AUDIO_OBJECT_PROPERTY_ELEMENT_MAIN,
                },
            ) else {
                continue;
            };
            let name = get_cf_string_prop(
                id,
                AudioObjectPropertyAddress {
                    m_selector: K_AUDIO_OBJECT_PROPERTY_NAME,
                    m_scope: K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL,
                    m_element: K_AUDIO_OBJECT_PROPERTY_ELEMENT_MAIN,
                },
            )
            .unwrap_or_else(|| uid.clone());
            let transport = get_u32_prop(
                id,
                AudioObjectPropertyAddress {
                    m_selector: K_AUDIO_DEVICE_PROPERTY_TRANSPORT_TYPE,
                    m_scope: K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL,
                    m_element: K_AUDIO_OBJECT_PROPERTY_ELEMENT_MAIN,
                },
            )
            .unwrap_or(0);
            let data_source = get_u32_prop(
                id,
                AudioObjectPropertyAddress {
                    m_selector: K_AUDIO_DEVICE_PROPERTY_DATA_SOURCE,
                    m_scope: K_AUDIO_OBJECT_PROPERTY_SCOPE_INPUT,
                    m_element: K_AUDIO_OBJECT_PROPERTY_ELEMENT_MAIN,
                },
            );

            uids.push(uid.clone());
            raw_devices.push(RawDevice {
                uid,
                name,
                kind: classify_transport(transport, data_source),
                is_default: id == default_id,
            });
        }

        let order_map = record_seen_order(&uids);
        raw_devices
            .into_iter()
            .map(|dev| {
                let seen_order = order_map.get(&dev.uid).copied().unwrap_or(0);
                LocalMicDevice {
                    uid: dev.uid,
                    name: dev.name,
                    kind: dev.kind,
                    is_default: dev.is_default,
                    seen_order,
                }
            })
            .collect()
    }

    pub fn mic_permission_status() -> MicPermission {
        let Some(cls) = AnyClass::get(c"AVCaptureDevice") else {
            return MicPermission::Unsupported;
        };
        let status: isize = unsafe {
            let media_type = AVMediaTypeAudio;
            if media_type.is_null() {
                return MicPermission::Unsupported;
            }
            msg_send![cls, authorizationStatusForMediaType: media_type]
        };
        match status {
            0 => MicPermission::NotDetermined,
            1 => MicPermission::Restricted,
            2 => MicPermission::Denied,
            3 => MicPermission::Authorized,
            _ => MicPermission::Unsupported,
        }
    }

    pub fn request_mic_permission(on_done: Box<dyn FnOnce(bool) + Send>) {
        let Some(cls) = AnyClass::get(c"AVCaptureDevice") else {
            on_done(false);
            return;
        };
        let media_type = unsafe { AVMediaTypeAudio };
        if media_type.is_null() {
            on_done(false);
            return;
        }
        let slot: Mutex<Option<Box<dyn FnOnce(bool) + Send>>> = Mutex::new(Some(on_done));
        let block = RcBlock::new(move |granted: Bool| {
            let cb = slot.lock().ok().and_then(|mut guard| guard.take());
            if let Some(cb) = cb {
                cb(granted.as_bool());
            }
        });
        unsafe {
            let _: () = msg_send![
                cls,
                requestAccessForMediaType: media_type,
                completionHandler: &*block
            ];
        }
    }

    pub fn open_mic_settings() -> Result<(), String> {
        Command::new("open")
            .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone")
            .status()
            .map_err(|error| format!("打开系统设置失败: {error}"))?;
        Ok(())
    }

    unsafe extern "C" fn on_coreaudio_changed(
        _object_id: AudioObjectID,
        _num_addresses: u32,
        _addresses: *const AudioObjectPropertyAddress,
        client_data: *mut c_void,
    ) -> OSStatus {
        if !client_data.is_null() {
            let tx = unsafe { &*(client_data as *const mpsc::UnboundedSender<()>) };
            let _ = tx.send(());
        }
        0
    }

    pub fn start_device_watcher(tx: mpsc::UnboundedSender<()>) {
        static WATCHER_ONCE: Once = Once::new();
        WATCHER_ONCE.call_once(|| {
            // 进程期常驻监听通道，不释放，确保 CoreAudio 回调永不悬空。
            let raw = Box::into_raw(Box::new(tx)).cast::<c_void>();
            let devices_addr = AudioObjectPropertyAddress {
                m_selector: K_AUDIO_HARDWARE_PROPERTY_DEVICES,
                m_scope: K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL,
                m_element: K_AUDIO_OBJECT_PROPERTY_ELEMENT_MAIN,
            };
            let default_addr = AudioObjectPropertyAddress {
                m_selector: K_AUDIO_HARDWARE_PROPERTY_DEFAULT_INPUT_DEVICE,
                m_scope: K_AUDIO_OBJECT_PROPERTY_SCOPE_GLOBAL,
                m_element: K_AUDIO_OBJECT_PROPERTY_ELEMENT_MAIN,
            };
            unsafe {
                let s1 = AudioObjectAddPropertyListener(
                    K_AUDIO_OBJECT_SYSTEM_OBJECT,
                    &devices_addr,
                    on_coreaudio_changed,
                    raw,
                );
                let s2 = AudioObjectAddPropertyListener(
                    K_AUDIO_OBJECT_SYSTEM_OBJECT,
                    &default_addr,
                    on_coreaudio_changed,
                    raw,
                );
                if s1 != 0 || s2 != 0 {
                    eprintln!("[audio] 注册设备变化监听失败: devices={s1} default={s2}");
                }
            }
        });
    }

    struct CaptureCtx {
        forward: AtomicBool,
        enqueue: AtomicBool,
        tx: mpsc::UnboundedSender<Vec<u8>>,
    }

    pub struct LocalCapture {
        queue_raw: usize,
        ctx_ptr: usize,
        stopped: bool,
    }

    impl LocalCapture {
        /// 停止并释放 AudioQueue；必须在阻塞线程中调用（`flush=true` 会冲出最后排队帧）。
        pub fn stop(mut self, flush: bool) {
            self.teardown(flush);
        }

        fn teardown(&mut self, flush: bool) {
            if self.stopped {
                return;
            }
            self.stopped = true;
            let queue = self.queue_raw as AudioQueueRef;
            let ctx_ptr = self.ctx_ptr as *mut CaptureCtx;
            unsafe {
                if !flush {
                    (*ctx_ptr).enqueue.store(false, Ordering::Release);
                    (*ctx_ptr).forward.store(false, Ordering::Release);
                    let _ = AudioQueueStop(queue, 1);
                } else {
                    // 同步停止前先停掉继续入队，再冲完系统已填充的尾音缓冲，防止重复入队挂起。
                    (*ctx_ptr).enqueue.store(false, Ordering::Release);
                    let _ = AudioQueueStop(queue, 0);
                    (*ctx_ptr).forward.store(false, Ordering::Release);
                }
                let _ = AudioQueueDispose(queue, 1);
                drop(Box::from_raw(ctx_ptr));
            }
        }
    }

    impl Drop for LocalCapture {
        fn drop(&mut self) {
            self.teardown(false);
        }
    }

    unsafe extern "C" fn capture_callback(
        in_user_data: *mut c_void,
        in_aq: AudioQueueRef,
        in_buffer: AudioQueueBufferRef,
        _in_start_time: *const c_void,
        _in_number_packet_descriptions: u32,
        _in_packet_descs: *const c_void,
    ) {
        if in_user_data.is_null() || in_buffer.is_null() {
            return;
        }
        unsafe {
            let ctx = &*(in_user_data as *const CaptureCtx);
            if ctx.forward.load(Ordering::Acquire) {
                let buf = &*in_buffer;
                if buf.m_audio_data_byte_size > 0 && !buf.m_audio_data.is_null() {
                    let slice = std::slice::from_raw_parts(
                        buf.m_audio_data.cast::<u8>(),
                        buf.m_audio_data_byte_size as usize,
                    );
                    let _ = ctx.tx.send(slice.to_vec());
                }
            }
            if ctx.enqueue.load(Ordering::Acquire) {
                let _ = AudioQueueEnqueueBuffer(in_aq, in_buffer, 0, ptr::null());
            }
        }
    }

    pub fn start_capture(
        device_uid: &str,
        frame_tx: mpsc::UnboundedSender<Vec<u8>>,
    ) -> Result<LocalCapture, &'static str> {
        let asbd = AudioStreamBasicDescription {
            m_sample_rate: SAMPLE_RATE,
            m_format_id: K_AUDIO_FORMAT_LINEAR_PCM,
            m_format_flags: K_AUDIO_FORMAT_FLAG_IS_SIGNED_INTEGER | K_AUDIO_FORMAT_FLAG_IS_PACKED,
            m_bytes_per_packet: 2,
            m_frames_per_packet: 1,
            m_bytes_per_frame: 2,
            m_channels_per_frame: 1,
            m_bits_per_channel: 16,
            m_reserved: 0,
        };

        let ctx_ptr = Box::into_raw(Box::new(CaptureCtx {
            forward: AtomicBool::new(true),
            enqueue: AtomicBool::new(true),
            tx: frame_tx,
        }));
        let mut queue: AudioQueueRef = ptr::null_mut();

        let status = unsafe {
            AudioQueueNewInput(
                &asbd,
                capture_callback,
                ctx_ptr.cast::<c_void>(),
                ptr::null(),
                ptr::null(),
                0,
                &mut queue,
            )
        };
        if status != 0 || queue.is_null() {
            unsafe { drop(Box::from_raw(ctx_ptr)) };
            eprintln!("[audio] AudioQueueNewInput failed: {status}");
            return Err("mic_open_failed");
        }

        if !device_uid.is_empty() {
            let cf_uid = unsafe {
                CFStringCreateWithBytes(
                    ptr::null(),
                    device_uid.as_ptr(),
                    device_uid.len() as CFIndex,
                    K_CF_STRING_ENCODING_UTF8,
                    0,
                )
            };
            if cf_uid.is_null() {
                unsafe {
                    let _ = AudioQueueDispose(queue, 1);
                    drop(Box::from_raw(ctx_ptr));
                }
                return Err("mic_open_failed");
            }
            let set_status = unsafe {
                AudioQueueSetProperty(
                    queue,
                    K_AUDIO_QUEUE_PROPERTY_CURRENT_DEVICE,
                    (&cf_uid as *const CFStringRef).cast::<c_void>(),
                    size_of::<CFStringRef>() as u32,
                )
            };
            unsafe { CFRelease(cf_uid) };
            if set_status != 0 {
                eprintln!("[audio] 绑定输入设备失败 status={set_status} uid={device_uid}");
                unsafe {
                    let _ = AudioQueueDispose(queue, 1);
                    drop(Box::from_raw(ctx_ptr));
                }
                return Err("mic_open_failed");
            }
        }

        for _ in 0..CAPTURE_BUFFER_COUNT {
            let mut buffer: AudioQueueBufferRef = ptr::null_mut();
            let alloc_status =
                unsafe { AudioQueueAllocateBuffer(queue, CAPTURE_BUFFER_BYTES, &mut buffer) };
            if alloc_status != 0 || buffer.is_null() {
                eprintln!("[audio] AudioQueueAllocateBuffer failed: {alloc_status}");
                unsafe {
                    (*ctx_ptr).enqueue.store(false, Ordering::Release);
                    (*ctx_ptr).forward.store(false, Ordering::Release);
                    let _ = AudioQueueDispose(queue, 1);
                    drop(Box::from_raw(ctx_ptr));
                }
                return Err("mic_open_failed");
            }
            let enq_status = unsafe { AudioQueueEnqueueBuffer(queue, buffer, 0, ptr::null()) };
            if enq_status != 0 {
                eprintln!("[audio] AudioQueueEnqueueBuffer failed: {enq_status}");
                unsafe {
                    (*ctx_ptr).enqueue.store(false, Ordering::Release);
                    (*ctx_ptr).forward.store(false, Ordering::Release);
                    let _ = AudioQueueDispose(queue, 1);
                    drop(Box::from_raw(ctx_ptr));
                }
                return Err("mic_open_failed");
            }
        }

        let start_status = unsafe { AudioQueueStart(queue, ptr::null()) };
        if start_status != 0 {
            eprintln!("[audio] AudioQueueStart failed: {start_status}");
            unsafe {
                (*ctx_ptr).enqueue.store(false, Ordering::Release);
                (*ctx_ptr).forward.store(false, Ordering::Release);
                let _ = AudioQueueDispose(queue, 1);
                drop(Box::from_raw(ctx_ptr));
            }
            return Err("mic_open_failed");
        }

        Ok(LocalCapture {
            queue_raw: queue as usize,
            ctx_ptr: ctx_ptr as usize,
            stopped: false,
        })
    }

    const OUTPUT_SAMPLE_RATE: f64 = 48_000.0;
    const OUTPUT_BUFFER_FRAMES: usize = 1_920; // 40 ms
    const OUTPUT_BUFFER_BYTES: u32 = (OUTPUT_BUFFER_FRAMES * 4) as u32;
    const OUTPUT_BUFFER_COUNT: usize = 3;

    struct OutputCtx {
        stop: Arc<AtomicBool>,
        pending: Mutex<VecDeque<u8>>,
    }

    unsafe extern "C" fn output_callback(
        in_user_data: *mut c_void,
        in_aq: AudioQueueRef,
        in_buffer: AudioQueueBufferRef,
    ) {
        if in_user_data.is_null() || in_buffer.is_null() {
            return;
        }
        unsafe {
            let ctx = &*(in_user_data as *const OutputCtx);
            if ctx.stop.load(Ordering::Acquire) {
                return;
            }
            let buf = &mut *in_buffer;
            if buf.m_audio_data.is_null() || buf.m_audio_data_bytes_capacity == 0 {
                return;
            }
            let cap = buf.m_audio_data_bytes_capacity as usize;
            let dst = std::slice::from_raw_parts_mut(buf.m_audio_data.cast::<u8>(), cap);
            let copied = match ctx.pending.lock() {
                Ok(mut pending) => {
                    let count = cap.min(pending.len());
                    for slot in dst.iter_mut().take(count) {
                        *slot = pending.pop_front().unwrap_or(0);
                    }
                    count
                }
                Err(_) => 0,
            };
            if copied < cap {
                dst[copied..].fill(0);
            }
            buf.m_audio_data_byte_size = cap as u32;
            let _ = AudioQueueEnqueueBuffer(in_aq, in_buffer, 0, ptr::null());
        }
    }

    /// 48 kHz 单声道 → 立体声 PCM16 输出到指定 CoreAudio 设备。
    /// 手机来的样本由 `push_mono` 入队；队列不足时输出静音，保持虚拟麦持续在线。
    pub struct AudioOutput {
        tx: Option<std_mpsc::Sender<Vec<u8>>>,
        stop: Arc<AtomicBool>,
        join: Option<JoinHandle<()>>,
    }

    impl AudioOutput {
        pub fn push_mono(&self, pcm: &[u8]) {
            let Some(tx) = &self.tx else {
                return;
            };
            let samples = pcm.len() / 2;
            if samples == 0 {
                return;
            }
            let mut stereo = Vec::with_capacity(samples * 4);
            for chunk in pcm.chunks_exact(2) {
                stereo.extend_from_slice(chunk);
                stereo.extend_from_slice(chunk);
            }
            let _ = tx.send(stereo);
        }

        pub fn stop(self) {
            drop(self);
        }
    }

    impl Drop for AudioOutput {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Release);
            self.tx.take();
            if let Some(join) = self.join.take() {
                let _ = join.join();
            }
        }
    }

    fn output_thread(
        device_uid: &str,
        rx: std_mpsc::Receiver<Vec<u8>>,
        stop: Arc<AtomicBool>,
        ready: std_mpsc::Sender<Result<(), &'static str>>,
    ) {
        let asbd = AudioStreamBasicDescription {
            m_sample_rate: OUTPUT_SAMPLE_RATE,
            m_format_id: K_AUDIO_FORMAT_LINEAR_PCM,
            m_format_flags: K_AUDIO_FORMAT_FLAG_IS_SIGNED_INTEGER | K_AUDIO_FORMAT_FLAG_IS_PACKED,
            m_bytes_per_packet: 4,
            m_frames_per_packet: 1,
            m_bytes_per_frame: 4,
            m_channels_per_frame: 2,
            m_bits_per_channel: 16,
            m_reserved: 0,
        };
        let ctx_ptr = Box::into_raw(Box::new(OutputCtx {
            stop: stop.clone(),
            pending: Mutex::new(VecDeque::new()),
        }));
        let mut queue: AudioQueueRef = ptr::null_mut();
        let status = unsafe {
            AudioQueueNewOutput(
                &asbd,
                output_callback,
                ctx_ptr.cast::<c_void>(),
                ptr::null(),
                ptr::null(),
                0,
                &mut queue,
            )
        };
        if status != 0 || queue.is_null() {
            eprintln!("[hifi-output] AudioQueueNewOutput failed: {status}");
            unsafe { drop(Box::from_raw(ctx_ptr)) };
            let _ = ready.send(Err("audio_output_open_failed"));
            return;
        }
        if !device_uid.is_empty() {
            let cf_uid = unsafe {
                CFStringCreateWithBytes(
                    ptr::null(),
                    device_uid.as_ptr(),
                    device_uid.len() as CFIndex,
                    K_CF_STRING_ENCODING_UTF8,
                    0,
                )
            };
            if cf_uid.is_null() {
                unsafe {
                    let _ = AudioQueueDispose(queue, 1);
                    drop(Box::from_raw(ctx_ptr));
                }
                let _ = ready.send(Err("audio_output_device_failed"));
                return;
            }
            let set_status = unsafe {
                AudioQueueSetProperty(
                    queue,
                    K_AUDIO_QUEUE_PROPERTY_CURRENT_DEVICE,
                    (&cf_uid as *const CFStringRef).cast::<c_void>(),
                    size_of::<CFStringRef>() as u32,
                )
            };
            unsafe { CFRelease(cf_uid) };
            if set_status != 0 {
                eprintln!("[hifi-output] bind device failed status={set_status} uid={device_uid}");
                unsafe {
                    let _ = AudioQueueDispose(queue, 1);
                    drop(Box::from_raw(ctx_ptr));
                }
                let _ = ready.send(Err("audio_output_device_failed"));
                return;
            }
        }
        for _ in 0..OUTPUT_BUFFER_COUNT {
            let mut buffer: AudioQueueBufferRef = ptr::null_mut();
            let alloc_status =
                unsafe { AudioQueueAllocateBuffer(queue, OUTPUT_BUFFER_BYTES, &mut buffer) };
            if alloc_status != 0 || buffer.is_null() {
                eprintln!("[hifi-output] AudioQueueAllocateBuffer failed: {alloc_status}");
                unsafe {
                    let _ = AudioQueueDispose(queue, 1);
                    drop(Box::from_raw(ctx_ptr));
                }
                let _ = ready.send(Err("audio_output_buffer_failed"));
                return;
            }
            unsafe {
                let buf = &mut *buffer;
                if !buf.m_audio_data.is_null() {
                    std::slice::from_raw_parts_mut(
                        buf.m_audio_data.cast::<u8>(),
                        OUTPUT_BUFFER_BYTES as usize,
                    )
                    .fill(0);
                }
                buf.m_audio_data_byte_size = OUTPUT_BUFFER_BYTES;
                let _ = AudioQueueEnqueueBuffer(queue, buffer, 0, ptr::null());
            }
        }
        let start_status = unsafe { AudioQueueStart(queue, ptr::null()) };
        if start_status != 0 {
            eprintln!("[hifi-output] AudioQueueStart failed: {start_status}");
            stop.store(true, Ordering::Release);
            unsafe {
                let _ = AudioQueueStop(queue, 1);
                let _ = AudioQueueDispose(queue, 1);
                drop(Box::from_raw(ctx_ptr));
            }
            let _ = ready.send(Err("audio_output_start_failed"));
            return;
        }
        if ready.send(Ok(())).is_err() {
            stop.store(true, Ordering::Release);
        }

        let ctx = unsafe { &*ctx_ptr };
        const MAX_PENDING_BYTES: usize = 48_000 * 4 * 6 / 10; // 600 ms 上限，防网络抖动累积成延迟
        let append = |chunk: Vec<u8>| {
            if let Ok(mut pending) = ctx.pending.lock() {
                pending.extend(chunk);
                while pending.len() > MAX_PENDING_BYTES {
                    let drop_count = (pending.len() - MAX_PENDING_BYTES + 3) & !3;
                    for _ in 0..drop_count {
                        let _ = pending.pop_front();
                    }
                }
            }
        };
        loop {
            if stop.load(Ordering::Acquire) {
                break;
            }
            match rx.recv_timeout(std::time::Duration::from_millis(15)) {
                Ok(chunk) => {
                    append(chunk);
                    while let Ok(more) = rx.try_recv() {
                        append(more);
                    }
                }
                Err(std_mpsc::RecvTimeoutError::Timeout) => {}
                Err(std_mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        stop.store(true, Ordering::Release);
        unsafe {
            let _ = AudioQueueStop(queue, 1);
            let _ = AudioQueueDispose(queue, 1);
            drop(Box::from_raw(ctx_ptr));
        }
    }

    pub fn start_output(device_uid: &str) -> Result<AudioOutput, &'static str> {
        let (tx, rx) = std_mpsc::channel::<Vec<u8>>();
        let stop = Arc::new(AtomicBool::new(false));
        let (ready_tx, ready_rx) = std_mpsc::channel::<Result<(), &'static str>>();
        let device = device_uid.to_string();
        let stop_thread = stop.clone();
        let join = thread::Builder::new()
            .name("sidekick-hifi-output".into())
            .spawn(move || {
                output_thread(&device, rx, stop_thread, ready_tx);
            })
            .map_err(|_| "audio_output_thread_failed")?;
        match ready_rx.recv_timeout(std::time::Duration::from_millis(2500)) {
            Ok(Ok(())) => Ok(AudioOutput { tx: Some(tx), stop, join: Some(join) }),
            Ok(Err(error)) => {
                let _ = join.join();
                Err(error)
            }
            Err(_) => {
                stop.store(true, Ordering::Release);
                drop(tx);
                let _ = join.join();
                Err("audio_output_timeout")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_coreaudio_transports_correctly() {
        assert_eq!(
            classify_transport(TRANSPORT_BUILTIN, None),
            LocalDeviceKind::Builtin
        );
        assert_eq!(
            classify_transport(TRANSPORT_BUILTIN, Some(fourcc(b"imic"))),
            LocalDeviceKind::Builtin
        );
        // 3.5mm 外部有线耳机麦在部分 Mac 上 TransportType 仍报 BuiltIn，靠 emic 识别成外接
        assert_eq!(
            classify_transport(TRANSPORT_BUILTIN, Some(DATA_SOURCE_EXTERNAL_MIC)),
            LocalDeviceKind::External
        );

        for transport in [
            fourcc(b"blue"),
            fourcc(b"blea"),
            fourcc(b"usb "),
            fourcc(b"thun"),
            fourcc(b"airp"),
        ] {
            assert_eq!(
                classify_transport(transport, None),
                LocalDeviceKind::External
            );
        }

        for transport in [
            TRANSPORT_VIRTUAL,
            TRANSPORT_AGGREGATE,
            TRANSPORT_AUTO_AGGREGATE,
            TRANSPORT_CONTINUITY_WIRED,
            TRANSPORT_CONTINUITY_WIRELESS,
            TRANSPORT_CONTINUITY_LEGACY,
        ] {
            assert_eq!(
                classify_transport(transport, None),
                LocalDeviceKind::Virtual
            );
        }
    }

    #[test]
    fn computes_pcm16_rms_level_safely() {
        assert_eq!(pcm16_rms_level(&[]), 0.0);
        assert_eq!(pcm16_rms_level(&[0x00, 0x00, 0x00, 0x00]), 0.0);
        // 奇数字节不 panic
        assert_eq!(pcm16_rms_level(&[0x00]), 0.0);

        let full_scale = i16::MAX.to_le_bytes();
        let mut buf = Vec::new();
        for _ in 0..8 {
            buf.extend_from_slice(&full_scale);
        }
        assert_eq!(pcm16_rms_level(&buf), 1.0);
    }

    #[test]
    fn shortens_device_labels_for_narrow_hud() {
        assert_eq!(
            shorten_source_label("MacBook Pro 麦克风", Some(LocalDeviceKind::Builtin)),
            "Mac 麦"
        );
        assert_eq!(
            shorten_source_label("榆乾的 AirPods Pro", Some(LocalDeviceKind::External)),
            "AirPods Pro"
        );
        assert_eq!(
            shorten_source_label("Alice’s AirPods Max", Some(LocalDeviceKind::External)),
            "AirPods Max"
        );
        assert_eq!(
            shorten_source_label("Shure MV7", Some(LocalDeviceKind::External)),
            "Shure MV7"
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_device_enumeration_and_permission_do_not_panic() {
        let _ = list_input_devices();
        let status = mic_permission_status();
        assert_ne!(status, MicPermission::Unsupported);
    }
}
