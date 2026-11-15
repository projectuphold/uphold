#[cfg(target_os = "android")]
use eframe::egui;
#[cfg(target_os = "android")]
use std::path::PathBuf;
#[cfg(target_os = "android")]
use std::sync::{Mutex, OnceLock};
#[cfg(target_os = "android")]
use uphold_core::media_bridge::{push_media_command, set_media_metadata_callback, MediaCommand};
#[cfg(target_os = "android")]
use uphold_ui::UpholdApp;
#[cfg(target_os = "android")]
use winit::platform::android::EventLoopBuilderExtAndroid;

#[cfg(target_os = "android")]
struct AndroidBridge {
    vm: jni::JavaVM,
    activity: jni::objects::GlobalRef,
    service_class: Option<jni::objects::GlobalRef>,
}

#[cfg(target_os = "android")]
static ANDROID_BRIDGE: OnceLock<Mutex<Option<AndroidBridge>>> = OnceLock::new();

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
        _ => return,
    };
    push_media_command(cmd);
}

#[cfg(target_os = "android")]
fn send_metadata_to_android(title: &str, artist: &str, playing: bool) {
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
        let jtitle = env.new_string(title)?;
        let jartist = env.new_string(artist)?;
        let svc_cls: &jni::objects::JClass<'_> = svc_ref.as_obj().into();
        let _ = env.call_static_method(
            svc_cls,
            "updateMetadata",
            "(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;Z)V",
            &[
                jni::objects::JValue::Object(bridge.activity.as_obj()),
                jni::objects::JValue::Object(&jtitle),
                jni::objects::JValue::Object(&jartist),
                jni::objects::JValue::Bool(if playing { 1 } else { 0 }),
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

            let sdk_int = env
                .get_static_field("android/os/Build$VERSION", "SDK_INT", "I")?
                .i()?;

            // needed on Android 13+ for local audio
            let perm_name = if sdk_int >= 33 {
                "android.permission.READ_MEDIA_AUDIO"
            } else {
                "android.permission.READ_EXTERNAL_STORAGE"
            };
            let jperm = env.new_string(perm_name)?;
            let granted = env
                .call_method(
                    &activity,
                    "checkSelfPermission",
                    "(Ljava/lang/String;)I",
                    &[jni::objects::JValue::Object(&jperm)],
                )?
                .i()?;
            if granted != 0 {
                let str_cls = env.find_class("java/lang/String")?;
                let perms = env.new_object_array(1, str_cls, &jperm)?;
                let _ = env.call_method(
                    &activity,
                    "requestPermissions",
                    "([Ljava/lang/String;I)V",
                    &[jni::objects::JValue::Object(&perms), jni::objects::JValue::Int(101)],
                )?;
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
                        activity: global_act,
                        service_class: cached_service_class,
                    });
                }
                set_media_metadata_callback(send_metadata_to_android);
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
    let panic_path = data_dir.join("panic.log");
    if panic_path.exists() {
        let _ = std::fs::rename(&panic_path, data_dir.join("panic_prev.log"));
    }
    let panic_path_hook = panic_path.clone();
    std::panic::set_hook(Box::new(move |info| {
        use std::io::Write;
        eprintln!("UPHOLD PANIC: {}", info);
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&panic_path_hook)
        {
            let _ = writeln!(f, "PANIC: {}", info);
        }
    }));
    let config_path = data_dir.join("config.toml");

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
        let class_loader = env
            .call_method(bridge.activity.as_obj(), "getClassLoader", "()Ljava/lang/ClassLoader;", &[])?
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
                jni::objects::JValue::Object(bridge.activity.as_obj()),
                jni::objects::JValue::Object(&svc_class_obj),
            ],
        )?;
        let _ = env.call_method(
            bridge.activity.as_obj(),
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
