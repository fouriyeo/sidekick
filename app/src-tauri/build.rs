use std::path::PathBuf;

fn main() {
    // 手机安装包跟着桌面端一起分发：把 release/Sidekick-Android.apk 嵌进二进制，
    // 这样换一台电脑、源码目录被移动或清理后，手机扫码仍能下载到安装包。
    // 文件不存在（还没打过安卓包）时不嵌入，服务端运行时会回退到磁盘候选路径。
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let apk = manifest_dir.join("../../release/Sidekick-Android.apk");
    println!("cargo:rerun-if-changed={}", apk.display());

    let generated = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("embedded_apk.rs");
    let source = if apk.is_file() {
        format!(
            "/// 编译期嵌入的 Android 安装包（release 签名）。\npub static EMBEDDED_APK: Option<&[u8]> = Some(include_bytes!(r#\"{}\"#));\n",
            apk.display()
        )
    } else {
        "/// 编译时没有找到 release/Sidekick-Android.apk。\npub static EMBEDDED_APK: Option<&[u8]> = None;\n".to_string()
    };
    std::fs::write(&generated, source).expect("写入 embedded_apk.rs 失败");

    // 机主声纹：sherpa-onnx 用动态库，最终 app 二进制必须带 rpath 才找得到。
    // dev 下指向本机 vendor；打包后优先 @executable_path/../Frameworks。
    #[cfg(target_os = "macos")]
    {
        println!("cargo:rustc-link-arg=-Wl,-rpath,@executable_path/../Frameworks");
        if let Ok(dir) = std::env::var("SHERPA_ONNX_LIB_DIR") {
            let dir = PathBuf::from(dir);
            let dir = if dir.is_absolute() {
                dir
            } else {
                manifest_dir.join(dir)
            };
            if dir.is_dir() {
                println!("cargo:rustc-link-arg=-Wl,-rpath,{}", dir.display());
                println!("cargo:rerun-if-changed={}", dir.display());
            }
        }
    }

    tauri_build::build()
}
