// JNI entry points for io.github.windusb.core.Core (Kotlin `object Core`).
//
// File descriptors: the ISO fd is detached from its ParcelFileDescriptor on
// the Kotlin side and owned (and closed) here. The USB fd stays owned by the
// UsbDeviceConnection; we only borrow it.

use std::cell::{Cell, RefCell};
use std::fs::File;
use std::io::Read;
use std::os::fd::FromRawFd;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use jni::objects::{JIntArray, JObject, JObjectArray, JString, JValue};
use jni::sys::{jboolean, jbyteArray, jint, jstring};
use jni::JNIEnv;

use crate::block::BlockDevice;
use crate::i18n::{tr, tr_msg};
use crate::usb::UsbMassStorage;
use crate::{donate, flash, log};

static CANCEL: AtomicBool = AtomicBool::new(false);
static LOG_VM: OnceLock<jni::JavaVM> = OnceLock::new();

fn register_log_vm(env: &JNIEnv) {
    if let Ok(vm) = env.get_java_vm() {
        let _ = LOG_VM.set(vm);
    }
}

pub(crate) fn forward_log_to_app(tag: &str, message: &str) {
    let Some(vm) = LOG_VM.get() else { return };
    let Ok(mut env) = vm.attach_current_thread() else {
        return;
    };
    let java_tag = match env.new_string(tag) {
        Ok(value) => value,
        Err(_) => {
            if env.exception_check().unwrap_or(false) {
                let _ = env.exception_clear();
            }
            return;
        }
    };
    let java_message = match env.new_string(message) {
        Ok(value) => value,
        Err(_) => {
            if env.exception_check().unwrap_or(false) {
                let _ = env.exception_clear();
            }
            return;
        }
    };
    let args = [JValue::Object(&java_tag), JValue::Object(&java_message)];
    if env
        .call_static_method(
            "io/github/windusb/OperationLog",
            "fromNative",
            "(Ljava/lang/String;Ljava/lang/String;)V",
            &args,
        )
        .is_err()
        && env.exception_check().unwrap_or(false)
    {
        let _ = env.exception_clear();
    }
}

fn get_string(env: &mut JNIEnv, s: &JString) -> jni::errors::Result<String> {
    env.get_string(s).map(Into::into)
}

fn new_string(env: &mut JNIEnv, s: &str) -> jstring {
    env.new_string(s)
        .map(|s| s.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

fn new_error_string(env: &mut JNIEnv, s: &str) -> jstring {
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_clear();
    }
    match env.new_string(s) {
        Ok(value) => value.into_raw(),
        Err(_) => {
            if env.exception_check().unwrap_or(false) {
                let _ = env.exception_clear();
            }
            let _ = env.throw_new(
                "java/io/IOException",
                "Flash failed; error message unavailable",
            );
            std::ptr::null_mut()
        }
    }
}

fn checked_usb_params(interface: jint, ep_in: jint, ep_out: jint) -> Result<(u16, u8, u8), String> {
    if !(0..=u16::MAX as jint).contains(&interface) {
        return Err("USB interface number is out of range".into());
    }
    let valid_endpoint = |address: jint| {
        (0..=u8::MAX as jint).contains(&address) && (address & 0x0f) != 0 && (address & 0x70) == 0
    };
    if !valid_endpoint(ep_in) || ep_in & 0x80 == 0 {
        return Err("USB IN endpoint address is invalid".into());
    }
    if !valid_endpoint(ep_out) || ep_out & 0x80 != 0 {
        return Err("USB OUT endpoint address is invalid".into());
    }
    Ok((interface as u16, ep_in as u8, ep_out as u8))
}

fn panic_text(p: Box<dyn std::any::Any + Send>) -> String {
    p.downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| p.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "Internal error".into())
}

#[no_mangle]
pub extern "system" fn Java_io_github_windusb_core_Core_setLanguage(
    mut env: JNIEnv,
    _this: JObject,
    tags: JString,
) {
    register_log_vm(&env);
    if let Ok(tags) = get_string(&mut env, &tags) {
        crate::set_language(&tags);
    }
}

#[no_mangle]
pub extern "system" fn Java_io_github_windusb_core_Core_tr(
    mut env: JNIEnv,
    _this: JObject,
    s: JString,
) -> jstring {
    let Ok(s) = get_string(&mut env, &s) else {
        return std::ptr::null_mut();
    };
    new_string(&mut env, &tr(&s))
}

#[no_mangle]
pub extern "system" fn Java_io_github_windusb_core_Core_trMsg(
    mut env: JNIEnv,
    _this: JObject,
    s: JString,
) -> jstring {
    let Ok(s) = get_string(&mut env, &s) else {
        return std::ptr::null_mut();
    };
    new_string(&mut env, &tr_msg(&s))
}

#[no_mangle]
pub extern "system" fn Java_io_github_windusb_core_Core_version(
    mut env: JNIEnv,
    _this: JObject,
) -> jstring {
    new_string(&mut env, env!("CARGO_PKG_VERSION"))
}

#[no_mangle]
pub extern "system" fn Java_io_github_windusb_core_Core_licenseText(
    mut env: JNIEnv,
    _this: JObject,
) -> jstring {
    new_string(&mut env, include_str!("../../../LICENSE"))
}

#[no_mangle]
pub extern "system" fn Java_io_github_windusb_core_Core_paypalUrl(
    mut env: JNIEnv,
    _this: JObject,
) -> jstring {
    new_string(&mut env, donate::PAYPAL_URL)
}

#[no_mangle]
pub extern "system" fn Java_io_github_windusb_core_Core_pixCode(
    mut env: JNIEnv,
    _this: JObject,
) -> jstring {
    new_string(&mut env, donate::PIX_CODE)
}

#[no_mangle]
pub extern "system" fn Java_io_github_windusb_core_Core_qrModules(
    mut env: JNIEnv,
    _this: JObject,
    text: JString,
) -> jbyteArray {
    let Ok(text) = get_string(&mut env, &text) else {
        return std::ptr::null_mut();
    };
    let m = donate::qr_modules(&text);
    env.byte_array_from_slice(&m)
        .map(|a| a.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

/// What kind of ISO this is: "W\t<1 if Windows 11 or unknown, else 0>" for
/// Windows, "D\t<volume label>" for a hybrid ISO written in DD mode, or
/// "E\t<translated reason>" if it can't be used. Takes ownership of `fd`.
#[no_mangle]
pub extern "system" fn Java_io_github_windusb_core_Core_checkIso(
    mut env: JNIEnv,
    _this: JObject,
    fd: jint,
) -> jstring {
    register_log_vm(&env);
    if fd < 0 {
        return new_error_string(&mut env, "Invalid ISO file descriptor");
    }
    let file = unsafe { File::from_raw_fd(fd) };
    let r = catch_unwind(AssertUnwindSafe(|| flash::identify(file)))
        .unwrap_or_else(|p| Err(panic_text(p)));
    match r {
        Ok(flash::IsoKind::Image(img)) => {
            log("iso", &format!("DD image detected ({} bytes)", img.size));
            new_string(&mut env, &format!("D\t{}", img.label))
        }
        Ok(flash::IsoKind::Windows(info)) => {
            log(
                "iso",
                &format!(
                    "valid Windows ISO ({} bytes, build {:?}, arch {:?})",
                    info.install_size, info.build, info.arch
                ),
            );
            new_string(&mut env, &format!("W\t{}", info.is_windows_11() as u8))
        }
        Err(e) => {
            log("iso", &format!("invalid: {}", e));
            new_string(&mut env, &format!("E\t{}", tr_msg(&e)))
        }
    }
}

/// Opens the drive and returns "Vendor Product|size in bytes".
/// Throws java.io.IOException if it does not answer as a mass storage device.
#[no_mangle]
pub extern "system" fn Java_io_github_windusb_core_Core_probeDrive(
    mut env: JNIEnv,
    _this: JObject,
    usb_fd: jint,
    interface: jint,
    ep_in: jint,
    ep_out: jint,
) -> jstring {
    register_log_vm(&env);
    if usb_fd < 0 {
        let _ = env.throw_new("java/io/IOException", "Invalid USB device descriptor");
        return std::ptr::null_mut();
    }
    let (interface, ep_in, ep_out) = match checked_usb_params(interface, ep_in, ep_out) {
        Ok(params) => params,
        Err(error) => {
            let _ = env.throw_new("java/io/IOException", error);
            return std::ptr::null_mut();
        }
    };
    let r = catch_unwind(|| {
        UsbMassStorage::open(usb_fd, interface, ep_in, ep_out).map_err(|e| e.to_string())
    })
    .unwrap_or_else(|p| Err(panic_text(p)));
    match r {
        Ok(dev) => {
            let name = format!("{} {}", dev.vendor, dev.product).trim().to_string();
            log("usb", "mass-storage probe completed");
            new_string(&mut env, &format!("{}|{}", name, dev.size_bytes()))
        }
        Err(e) => {
            log("usb", &format!("mass-storage probe failed: {}", e));
            let _ = env.throw_new("java/io/IOException", e);
            std::ptr::null_mut()
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_io_github_windusb_core_Core_cancel(_env: JNIEnv, _this: JObject) {
    CANCEL.store(true, Ordering::SeqCst);
}

#[no_mangle]
pub extern "system" fn Java_io_github_windusb_core_Core_resetCancel(_env: JNIEnv, _this: JObject) {
    CANCEL.store(false, Ordering::SeqCst);
}

/// Which step of the job an (untranslated) progress message belongs to:
/// 0 format/prepare, 1 boot files/copy, 2 install/verify, 3 finish, 4 DD image; -1 unknown.
fn stage_of(text: &str) -> i32 {
    match text {
        t if t.starts_with("Formatting drive") => 0,
        t if t.starts_with("Extracting boot files") => 1,
        t if t.starts_with("Writing install image") => 2,
        t if t.starts_with("Finishing writes") => 3,
        t if t.starts_with("Writing image") => 4,
        t if t.starts_with("Preparing multiboot") || t.starts_with("Formatting multiboot") => 0,
        t if t.starts_with("Copying boot images") => 1,
        t if t.starts_with("Verifying multiboot") || t.starts_with("Verifying boot images") => 2,
        t if t.starts_with("Finishing multiboot") => 2,
        t if t.starts_with("Multiboot USB is ready") => 3,
        _ => -1,
    }
}

/// Sends progress to the Kotlin listener, at most every 150 ms unless the text changes.
struct JavaReporter<'a, 'e> {
    env: RefCell<&'a mut JNIEnv<'e>>,
    listener: &'a JObject<'e>,
    last: Cell<Option<Instant>>,
    last_text: RefCell<String>,
}

impl JavaReporter<'_, '_> {
    fn send(&self, text: &str, fraction: f64) {
        let now = Instant::now();
        let same = *self.last_text.borrow() == text;
        if same
            && self
                .last
                .get()
                .is_some_and(|t| now - t < Duration::from_millis(150))
        {
            return;
        }
        self.last.set(Some(now));
        *self.last_text.borrow_mut() = text.to_string();
        let mut env = self.env.borrow_mut();
        let Ok(js) = env.new_string(tr_msg(text)) else {
            if env.exception_check().unwrap_or(false) {
                let _ = env.exception_clear();
            }
            log(
                "jni",
                "could not allocate progress string; cleared pending JNI exception",
            );
            return;
        };
        let _ = env.call_method(
            self.listener,
            "onProgress",
            "(Ljava/lang/String;DI)V",
            &[
                JValue::Object(&js),
                JValue::Double(fraction),
                JValue::Int(stage_of(text)),
            ],
        );
        let _ = env.delete_local_ref(js);
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_clear();
        }
    }
}

impl flash::Reporter for JavaReporter<'_, '_> {
    fn progress(&self, text: &str, fraction: f64) {
        self.send(text, fraction.clamp(0.0, 1.0));
    }
    fn pulse(&self, text: &str) {
        self.send(text, -1.0);
    }
}

/// Runs the whole flash on the calling (background) thread.
/// Returns null on success, else the translated error. Takes ownership of `iso_fd`.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub extern "system" fn Java_io_github_windusb_core_Core_flash<'e>(
    mut env: JNIEnv<'e>,
    _this: JObject<'e>,
    usb_fd: jint,
    interface: jint,
    ep_in: jint,
    ep_out: jint,
    drive_name: JString<'e>,
    iso_fd: jint,
    bypass: jboolean,
    listener: JObject<'e>,
) -> jstring {
    register_log_vm(&env);
    if iso_fd < 0 {
        return new_error_string(&mut env, "Invalid ISO file descriptor");
    }
    let iso = unsafe { File::from_raw_fd(iso_fd) };
    let drive_name = match get_string(&mut env, &drive_name) {
        Ok(name) => name,
        Err(error) => {
            return new_error_string(&mut env, &format!("Could not read drive name: {error}"));
        }
    };
    if usb_fd < 0 {
        return new_error_string(&mut env, "Invalid USB device descriptor");
    }
    let (interface, ep_in, ep_out) = match checked_usb_params(interface, ep_in, ep_out) {
        Ok(params) => params,
        Err(error) => return new_error_string(&mut env, &error),
    };
    let bypass = bypass != 0;

    let result = {
        let reporter = JavaReporter {
            env: RefCell::new(&mut env),
            listener: &listener,
            last: Cell::new(None),
            last_text: RefCell::new(String::new()),
        };
        catch_unwind(AssertUnwindSafe(|| -> Result<(), String> {
            let mut dev = UsbMassStorage::open(usb_fd, interface, ep_in, ep_out)
                .map_err(|e| format!("Device not found: {}", e))?;
            log(
                "flash",
                &format!("USB write target opened ({} bytes)", dev.size_bytes()),
            );
            flash::flash(&mut dev, &drive_name, iso, bypass, &CANCEL, &reporter)
        }))
        .unwrap_or_else(|p| Err(panic_text(p)))
    };
    match result {
        Ok(()) => {
            log("flash", "done");
            std::ptr::null_mut()
        }
        Err(e) => {
            log("flash", &format!("failed: {}", e));
            new_error_string(&mut env, &tr_msg(&e))
        }
    }
}

/// Writes a Ventoy-compatible multi-image USB. Owns all image and asset descriptors; borrows the USB descriptor.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub extern "system" fn Java_io_github_windusb_core_Core_multiboot<'e>(
    mut env: JNIEnv<'e>,
    _this: JObject<'e>,
    usb_fd: jint,
    interface: jint,
    ep_in: jint,
    ep_out: jint,
    drive_name: JString<'e>,
    image_fds: JIntArray<'e>,
    image_names: JObjectArray<'e>,
    boot_fd: jint,
    core_fd: jint,
    efi_fd: jint,
    listener: JObject<'e>,
) -> jstring {
    register_log_vm(&env);
    let asset_files =
        [boot_fd, core_fd, efi_fd].map(|fd| (fd >= 0).then(|| unsafe { File::from_raw_fd(fd) }));
    if asset_files.iter().any(Option::is_none) {
        return new_error_string(&mut env, "Invalid bundled multiboot asset descriptor");
    }
    if usb_fd < 0 {
        return new_error_string(&mut env, "Invalid USB device descriptor");
    }
    let (interface, ep_in, ep_out) = match checked_usb_params(interface, ep_in, ep_out) {
        Ok(params) => params,
        Err(error) => return new_error_string(&mut env, &error),
    };
    let drive_name = match get_string(&mut env, &drive_name) {
        Ok(name) => name,
        Err(error) => {
            return new_error_string(&mut env, &format!("Could not read drive name: {error}"));
        }
    };
    let count = match env.get_array_length(&image_fds) {
        Ok(count) => count,
        Err(error) => {
            return new_error_string(&mut env, &format!("Could not read image list: {error}"))
        }
    };
    let mut fds = vec![0; count as usize];
    if let Err(error) = env.get_int_array_region(&image_fds, 0, &mut fds) {
        return new_error_string(
            &mut env,
            &format!("Could not read image descriptors: {error}"),
        );
    }
    let mut invalid_image_fd = false;
    let image_files: Vec<File> = fds
        .into_iter()
        .filter_map(|fd| {
            if fd < 0 {
                invalid_image_fd = true;
                None
            } else {
                Some(unsafe { File::from_raw_fd(fd) })
            }
        })
        .collect();
    if invalid_image_fd {
        return new_error_string(&mut env, "Invalid image file descriptor");
    }
    match env.get_array_length(&image_names) {
        Ok(names_count) if names_count == count => {}
        Ok(_) => return new_error_string(&mut env, "Image file list is incomplete"),
        Err(error) => {
            return new_error_string(&mut env, &format!("Could not read image names: {error}"))
        }
    }
    let [Some(boot_file), Some(core_file), Some(efi_file)] = asset_files else {
        return new_error_string(&mut env, "Invalid bundled multiboot asset descriptor");
    };
    let mut images = Vec::with_capacity(count as usize);
    for (index, file) in image_files.into_iter().enumerate() {
        let object = match env.get_object_array_element(&image_names, index as i32) {
            Ok(object) => object,
            Err(error) => {
                return new_error_string(&mut env, &format!("Could not read image name: {error}"))
            }
        };
        let name = match get_string(&mut env, &JString::from(object)) {
            Ok(name) => name,
            Err(error) => {
                return new_error_string(&mut env, &format!("Could not read image name: {error}"));
            }
        };
        images.push(crate::multiboot::Image { file, name });
    }
    let mut boot = Vec::new();
    let mut core_xz = Vec::new();
    let mut efi_xz = Vec::new();
    let assets = boot_file
        .take(1_048_576)
        .read_to_end(&mut boot)
        .and_then(|_| core_file.take(16 * 1024 * 1024).read_to_end(&mut core_xz))
        .and_then(|_| efi_file.take(32 * 1024 * 1024).read_to_end(&mut efi_xz));
    if let Err(error) = assets {
        return new_error_string(
            &mut env,
            &format!("Could not read bundled multiboot assets: {error}"),
        );
    }
    let result = {
        let reporter = JavaReporter {
            env: RefCell::new(&mut env),
            listener: &listener,
            last: Cell::new(None),
            last_text: RefCell::new(String::new()),
        };
        catch_unwind(AssertUnwindSafe(|| -> Result<(), String> {
            let mut dev = UsbMassStorage::open(usb_fd, interface, ep_in, ep_out)
                .map_err(|e| format!("Device not found: {e}"))?;
            crate::multiboot::install(
                &mut dev,
                &drive_name,
                &mut images,
                &boot,
                &core_xz,
                &efi_xz,
                &CANCEL,
                &reporter,
            )
        }))
        .unwrap_or_else(|panic| Err(panic_text(panic)))
    };
    match result {
        Ok(()) => {
            log("multiboot", "multi-image USB write completed and verified");
            std::ptr::null_mut()
        }
        Err(error) => {
            log("multiboot", &format!("write failed: {error}"));
            new_error_string(&mut env, &tr_msg(&error))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::checked_usb_params;

    #[test]
    fn validates_usb_interface_and_bulk_endpoint_addresses_before_casting() {
        assert_eq!(checked_usb_params(2, 0x81, 0x02), Ok((2, 0x81, 0x02)));
        assert!(checked_usb_params(-1, 0x81, 0x02).is_err());
        assert!(checked_usb_params(i32::MAX, 0x81, 0x02).is_err());
        assert!(checked_usb_params(0, 0x01, 0x02).is_err());
        assert!(checked_usb_params(0, 0x81, 0x82).is_err());
        assert!(checked_usb_params(0, 0x91, 0x02).is_err());
        assert!(checked_usb_params(0, 0x80, 0x02).is_err());
        assert!(checked_usb_params(0, 0x81, 0x00).is_err());
    }
}
