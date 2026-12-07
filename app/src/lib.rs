#[cfg(target_os = "android")]
use eframe::egui;
#[cfg(target_os = "android")]
use std::path::PathBuf;
#[cfg(target_os = "android")]
use std::sync::{Mutex, OnceLock};
#[cfg(target_os = "android")]
use uphold_core::media_bridge::{
    push_media_command, push_picked_playlist_file, set_android_browse_callback,
    set_android_clipboard_callback, set_android_file_picker_callback,
    set_android_snapshot_callback, set_media_metadata_callback, AndroidMediaSnapshot, MediaCommand,
};
#[cfg(target_os = "android")]
use uphold_ui::UpholdApp;
#[cfg(target_os = "android")]
use winit::platform::android::EventLoopBuilderExtAndroid;

#[cfg(target_os = "android")]
struct AndroidBridge {
    vm: jni::JavaVM,
    activity: Option<jni::objects::GlobalRef>,
    service_class: Option<jni::objects::GlobalRef>,
}

#[cfg(target_os = "android")]
static ANDROID_BRIDGE: OnceLock<Mutex<Option<AndroidBridge>>> = OnceLock::new();

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_com_uphold_music_UpholdMediaService_ensureHeadlessAudio(
    mut env: jni::JNIEnv,
    service_class: jni::objects::JClass,
    data_dir: jni::objects::JString,
) {
    let dir_str: String = match env.get_string(&data_dir) {
        Ok(s) => s.into(),
        Err(_) => return,
    };
    if let Ok(vm) = env.get_java_vm() {
        let svc_ref = env.new_global_ref(&service_class).ok();
        let slot = ANDROID_BRIDGE.get_or_init(|| Mutex::new(None));
        if let Ok(mut guard) = slot.lock() {
            if guard.is_none() {
                *guard = Some(AndroidBridge {
                    vm,
                    activity: None,
                    service_class: svc_ref,
                });
                set_media_metadata_callback(send_metadata_to_android);
                set_android_snapshot_callback(send_snapshot_to_android);
                set_android_browse_callback(send_browse_to_android);
            } else if let Some(ref mut b) = *guard {
                if b.service_class.is_none() {
                    b.service_class = svc_ref;
                }
            }
        }
    }
    uphold_ui::ensure_headless_background_audio(PathBuf::from(dir_str));
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_com_uphold_music_UpholdMediaService_onMediaAction(
    _env: jni::JNIEnv,
    _class: jni::objects::JClass,
    action: jni::sys::jint,
) {
    let cmd = match action {
        0 => MediaCommand::Previous,
        1 => MediaCommand::PlayPause,
        2 => MediaCommand::Next,
        3 => MediaCommand::Play,
        4 => MediaCommand::Pause,
        5 => MediaCommand::Stop,
        _ => return,
    };
    push_media_command(cmd);
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_com_uphold_music_UpholdMediaService_onSeekTo(
    _env: jni::JNIEnv,
    _class: jni::objects::JClass,
    pos_ms: jni::sys::jlong,
) {
    if pos_ms >= 0 {
        push_media_command(MediaCommand::SeekToMs(pos_ms as u64));
    }
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_com_uphold_music_UpholdMediaService_onPlayMediaId(
    mut env: jni::JNIEnv,
    _class: jni::objects::JClass,
    media_id: jni::objects::JString,
) {
    let Ok(raw) = env.get_string(&media_id) else {
        return;
    };
    let id: String = raw.into();
    if let Some(tid) = id.strip_prefix("track:") {
        push_media_command(MediaCommand::PlayTrackId(tid.to_string()));
    } else if let Some(pid) = id.strip_prefix("playlist:") {
        push_media_command(MediaCommand::PlayPlaylistId(pid.to_string()));
    } else if let Some(ms_str) = id.strip_prefix("seek:") {
        if let Ok(ms) = ms_str.parse::<u64>() {
            push_media_command(MediaCommand::SeekToMs(ms));
        }
    } else if id == "cmd:play_pause" {
        push_media_command(MediaCommand::PlayPause);
    } else if id == "cmd:next" {
        push_media_command(MediaCommand::Next);
    } else if id == "cmd:prev" {
        push_media_command(MediaCommand::Previous);
    } else if !id.is_empty() {
        push_media_command(MediaCommand::PlayTrackId(id));
    }
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_com_uphold_music_UpholdMediaService_onPlaySearch(
    mut env: jni::JNIEnv,
    _class: jni::objects::JClass,
    query: jni::objects::JString,
) {
    if let Ok(raw) = env.get_string(&query) {
        let q: String = raw.into();
        push_media_command(MediaCommand::PlaySearchQuery(q));
    }
}

#[cfg(target_os = "android")]
fn send_metadata_to_android(title: &str, artist: &str, playing: bool) {
    let snap = AndroidMediaSnapshot {
        title: title.to_string(),
        artist: artist.to_string(),
        album: String::new(),
        prev_lyric: String::new(),
        active_lyric: String::new(),
        next_lyric: String::new(),
        cover_path: String::new(),
        playing,
        buffering: false,
        duration_ms: 0,
    };
    send_snapshot_to_android(&snap, 0);
}

#[cfg(target_os = "android")]
fn send_snapshot_to_android(snap: &AndroidMediaSnapshot, pos_ms: i64) {
    let Some(slot) = ANDROID_BRIDGE.get() else {
        return;
    };
    let Ok(guard) = slot.lock() else {
        return;
    };
    let Some(bridge) = guard.as_ref() else {
        return;
    };
    let Ok(mut env) = bridge.vm.attach_current_thread() else {
        return;
    };
    let result: jni::errors::Result<()> = (|| {
        let Some(ref svc_ref) = bridge.service_class else {
            return Ok(());
        };
        let jtitle = env.new_string(&snap.title)?;
        let jartist = env.new_string(&snap.artist)?;
        let jalbum = env.new_string(&snap.album)?;
        let jprev_lyric = env.new_string(&snap.prev_lyric)?;
        let jlyric = env.new_string(&snap.active_lyric)?;
        let jnext_lyric = env.new_string(&snap.next_lyric)?;
        let jcover = env.new_string(&snap.cover_path)?;
        let null_ctx = jni::objects::JObject::null();
        let ctx_obj = bridge
            .activity
            .as_ref()
            .map(|a| a.as_obj())
            .unwrap_or(&null_ctx);
        let svc_cls: &jni::objects::JClass<'_> = svc_ref.as_obj().into();
        let _ = env.call_static_method(
            svc_cls,
            "updateSnapshot",
            "(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;ZZJJ)V",
            &[
                jni::objects::JValue::Object(ctx_obj),
                jni::objects::JValue::Object(&jtitle),
                jni::objects::JValue::Object(&jartist),
                jni::objects::JValue::Object(&jalbum),
                jni::objects::JValue::Object(&jprev_lyric),
                jni::objects::JValue::Object(&jlyric),
                jni::objects::JValue::Object(&jnext_lyric),
                jni::objects::JValue::Object(&jcover),
                jni::objects::JValue::Bool(if snap.playing { 1 } else { 0 }),
                jni::objects::JValue::Bool(if snap.buffering { 1 } else { 0 }),
                jni::objects::JValue::Long(pos_ms),
                jni::objects::JValue::Long(snap.duration_ms),
            ],
        )?;
        Ok(())
    })();
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_clear();
    }
    let _ = result;
}

#[cfg(target_os = "android")]
fn send_browse_to_android(json: &str) {
    let Some(slot) = ANDROID_BRIDGE.get() else {
        return;
    };
    let Ok(guard) = slot.lock() else {
        return;
    };
    let Some(bridge) = guard.as_ref() else {
        return;
    };
    let Ok(mut env) = bridge.vm.attach_current_thread() else {
        return;
    };
    let result: jni::errors::Result<()> = (|| {
        let Some(ref svc_ref) = bridge.service_class else {
            return Ok(());
        };
        let jjson = env.new_string(json)?;
        let svc_cls: &jni::objects::JClass<'_> = svc_ref.as_obj().into();
        let _ = env.call_static_method(
            svc_cls,
            "updateBrowseCatalog",
            "(Ljava/lang/String;)V",
            &[jni::objects::JValue::Object(&jjson)],
        )?;
        Ok(())
    })();
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_clear();
    }
    let _ = result;
}

#[cfg(target_os = "android")]
fn init_android_services(app: &android_activity::AndroidApp) {
    unsafe {
        let Ok(vm) = jni::JavaVM::from_raw(app.vm_as_ptr() as *mut _) else {
            return;
        };
        let Ok(mut env) = vm.attach_current_thread() else {
            return;
        };
        let activity = jni::objects::JObject::from_raw(app.activity_as_ptr() as *mut _);
        let mut cached_service_class: Option<jni::objects::GlobalRef> = None;

        let result: jni::errors::Result<()> = (|| {
            let class_loader = env
                .call_method(&activity, "getClassLoader", "()Ljava/lang/ClassLoader;", &[])?
                .l()?;
            let svc_name = env.new_string("com.uphold.music.UpholdMediaService")?;
            let svc_class_obj = env
                .call_method(
                    &class_loader,
                    "loadClass",
                    "(Ljava/lang/String;)Ljava/lang/Class;",
                    &[jni::objects::JValue::Object(&svc_name)],
                )?
                .l()?;
            if let Ok(global_cls) = env.new_global_ref(&svc_class_obj) {
                cached_service_class = Some(global_cls);
            }
            Ok(())
        })();

        if result.is_err() && env.exception_check().unwrap_or(false) {
            let _ = env.exception_clear();
        }

        if let Ok(global_act) = env.new_global_ref(&activity) {
            if let Ok(vm_ref) = env.get_java_vm() {
                let slot = ANDROID_BRIDGE.get_or_init(|| Mutex::new(None));
                if let Ok(mut guard) = slot.lock() {
                    *guard = Some(AndroidBridge {
                        vm: vm_ref,
                        activity: Some(global_act),
                        service_class: cached_service_class,
                    });
                }
                set_media_metadata_callback(send_metadata_to_android);
                set_android_snapshot_callback(send_snapshot_to_android);
                set_android_browse_callback(send_browse_to_android);
                set_android_file_picker_callback(open_android_file_picker);
                set_android_clipboard_callback(read_android_clipboard_jni);
            }
        }
        std::mem::forget(activity);
    }
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "C" fn android_main(app: android_activity::AndroidApp) {
    init_android_services(&app);
    let data_dir = app
        .internal_data_path()
        .unwrap_or_else(|| PathBuf::from("/data/local/tmp"));
    let _ = std::fs::create_dir_all(&data_dir);
    let config_path = data_dir.join("config.toml");
    let initial_cfg = uphold_core::config::AppConfig::load_or_create(&config_path).unwrap_or_default();
    let log_dir = initial_cfg
        .storage
        .database_path
        .parent()
        .unwrap_or_else(|| data_dir.as_path())
        .join("logs");
    uphold_core::logging::init_logging(&log_dir, initial_cfg.advanced.debug_logging, env!("CARGO_PKG_VERSION"));

    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let native_options = eframe::NativeOptions {
            event_loop_builder: Some(Box::new(move |builder| {
                builder.with_android_app(app);
            })),
            viewport: egui::ViewportBuilder::default().with_title("UPHOLD"),
            vsync: true,
            ..Default::default()
        };

        let _ = eframe::run_native(
            "UPHOLD",
            native_options,
            Box::new(move |cc| Ok(Box::new(UpholdApp::new(cc, config_path)))),
        );
    }));
    stop_android_services();
    std::process::exit(0);
}

#[cfg(target_os = "android")]
fn stop_android_services() {
    let Some(slot) = ANDROID_BRIDGE.get() else {
        return;
    };
    let Ok(mut guard) = slot.lock() else {
        return;
    };
    let Some(bridge) = guard.take() else {
        return;
    };
    let Ok(mut env) = bridge.vm.attach_current_thread() else {
        return;
    };
    let result: jni::errors::Result<()> = (|| {
        let Some(ref act) = bridge.activity else {
            return Ok(());
        };
        let class_loader = env
            .call_method(act.as_obj(), "getClassLoader", "()Ljava/lang/ClassLoader;", &[])?
            .l()?;
        let svc_name = env.new_string("com.uphold.music.UpholdMediaService")?;
        let svc_class_obj = env
            .call_method(
                &class_loader,
                "loadClass",
                "(Ljava/lang/String;)Ljava/lang/Class;",
                &[jni::objects::JValue::Object(&svc_name)],
            )?
            .l()?;
        let intent = env.new_object(
            "android/content/Intent",
            "(Landroid/content/Context;Ljava/lang/Class;)V",
            &[
                jni::objects::JValue::Object(act.as_obj()),
                jni::objects::JValue::Object(&svc_class_obj),
            ],
        )?;
        let _ = env.call_method(
            act.as_obj(),
            "stopService",
            "(Landroid/content/Intent;)Z",
            &[jni::objects::JValue::Object(&intent)],
        )?;
        Ok(())
    })();
    if result.is_err() && env.exception_check().unwrap_or(false) {
        let _ = env.exception_clear();
    }
}

#[cfg(target_os = "android")]
fn open_android_file_picker() {
    let Some(slot) = ANDROID_BRIDGE.get() else {
        return;
    };
    let Ok(guard) = slot.lock() else {
        return;
    };
    let Some(bridge) = guard.as_ref() else {
        return;
    };
    let Ok(mut env) = bridge.vm.attach_current_thread() else {
        return;
    };
    let Some(ref act) = bridge.activity else {
        return;
    };
    let res = env.call_method(
        act.as_obj(),
        "openPlaylistFilePicker",
        "()V",
        &[],
    );
    if res.is_err() && env.exception_check().unwrap_or(false) {
        let _ = env.exception_clear();
    }
}

#[cfg(target_os = "android")]
fn read_android_clipboard_jni() -> Option<String> {
    let slot = ANDROID_BRIDGE.get()?;
    let guard = slot.lock().ok()?;
    let bridge = guard.as_ref()?;
    let mut env = bridge.vm.attach_current_thread().ok()?;
    let act = bridge.activity.as_ref()?;
    let val = env
        .call_method(
            act.as_obj(),
            "readClipboardText",
            "()Ljava/lang/String;",
            &[],
        )
        .ok()?;
    let obj = val.l().ok()?;
    if obj.is_null() {
        return None;
    }
    let jstr = jni::objects::JString::from(obj);
    let rust_str: String = env.get_string(&jstr).ok()?.into();
    if rust_str.trim().is_empty() {
        None
    } else {
        Some(rust_str)
    }
}

#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_com_uphold_music_UpholdActivity_onPlaylistFilePicked(
    mut env: jni::JNIEnv,
    _class: jni::objects::JClass,
    path: jni::objects::JString,
) {
    if let Ok(rust_path) = env.get_string(&path) {
        let p: String = rust_path.into();
        if !p.is_empty() {
            push_picked_playlist_file(p);
        }
    }
}
