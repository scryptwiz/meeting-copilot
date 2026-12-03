//! Forced system-audio loopback for macOS (including AirPods / duplex headsets).
//!
//! Uses a **global stereo process tap** so playback keeps going to the current
//! output device (speakers or headphones). Device-UID taps can silence AirPods
//! while still delivering audio to the tap — which matches “it captures but I
//! hear nothing.”

use std::ffi::{c_void, CStr};
use std::mem::MaybeUninit;
use std::ptr::NonNull;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use objc2::rc::Retained;
use objc2::AnyThread;
use objc2_core_audio::{
    kAudioAggregateDeviceNameKey, kAudioAggregateDeviceTapAutoStartKey,
    kAudioAggregateDeviceTapListKey, kAudioAggregateDeviceUIDKey,
    kAudioEndPointDeviceIsPrivateKey, kAudioSubTapDriftCompensationKey, kAudioSubTapUIDKey,
    AudioHardwareCreateAggregateDevice, AudioHardwareCreateProcessTap,
    AudioHardwareDestroyAggregateDevice, AudioHardwareDestroyProcessTap, AudioObjectID,
    CATapDescription, CATapMuteBehavior,
};
use objc2_core_foundation::{
    kCFAllocatorDefault, kCFTypeArrayCallBacks, kCFTypeDictionaryKeyCallBacks,
    kCFTypeDictionaryValueCallBacks, CFArray, CFDictionary, CFMutableDictionary, CFRetained,
    CFString,
};
use objc2_foundation::{NSArray, NSNumber, NSString};

static AGGREGATE_COUNTER: AtomicU32 = AtomicU32::new(0);

/// Keeps the process tap + aggregate alive for as long as the cpal stream needs them.
pub struct LoopbackGuard {
    tap_id: AudioObjectID,
    aggregate_id: AudioObjectID,
    pub aggregate_name: String,
}

impl Drop for LoopbackGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = AudioHardwareDestroyAggregateDevice(self.aggregate_id);
            let _ = AudioHardwareDestroyProcessTap(self.tap_id);
        }
    }
}

pub fn create_default_output_loopback() -> Result<LoopbackGuard, String> {
    let pid = std::process::id();
    let instance = AGGREGATE_COUNTER.fetch_add(1, Ordering::Relaxed);
    let aggregate_name = format!("MeetingCopilot loopback {pid}.{instance}");
    let aggregate_uid = format!("com.meetingcopilot.Loopback.{pid}.{instance}");

    // Global stereo tap: mix all processes, exclude none.
    // This leaves hardware playback (AirPods/speakers) alone — unlike a
    // device-UID tap, which can mute headphones while still feeding the tap.
    let exclude: Retained<NSArray<NSNumber>> = NSArray::new();
    let tap_desc = unsafe {
        CATapDescription::initStereoGlobalTapButExcludeProcesses(
            CATapDescription::alloc(),
            &exclude,
        )
    };
    unsafe {
        // Critical: keep sending audio to the output device while we capture.
        tap_desc.setMuteBehavior(CATapMuteBehavior::Unmuted);
        tap_desc.setName(&NSString::from_str(&format!(
            "MeetingCopilot output tap {pid}.{instance}"
        )));
        tap_desc.setPrivate(true);
    }

    // Belt-and-suspenders: re-assert unmuted in case init defaults differ.
    unsafe {
        tap_desc.setMuteBehavior(CATapMuteBehavior::Unmuted);
    }

    let mut tap_obj_id = MaybeUninit::<AudioObjectID>::uninit();
    let tap_id = unsafe {
        let status =
            AudioHardwareCreateProcessTap(Some(tap_desc.as_ref()), tap_obj_id.as_mut_ptr());
        check_status(status, "AudioHardwareCreateProcessTap")?;
        tap_obj_id.assume_init()
    };
    let tap_uid = unsafe { tap_desc.UUID().UUIDString() };

    let properties = aggregate_properties(tap_uid, &aggregate_uid, &aggregate_name);
    let mut aggregate_id: AudioObjectID = 0;
    let status = unsafe {
        AudioHardwareCreateAggregateDevice(properties.as_ref(), NonNull::from(&mut aggregate_id))
    };
    if let Err(err) = check_status(status, "AudioHardwareCreateAggregateDevice") {
        unsafe {
            let _ = AudioHardwareDestroyProcessTap(tap_id);
        }
        return Err(err);
    }

    // Give Core Audio a beat to publish the private aggregate to this process.
    std::thread::sleep(Duration::from_millis(40));

    Ok(LoopbackGuard {
        tap_id,
        aggregate_id,
        aggregate_name,
    })
}

fn aggregate_properties(
    tap_uid: Retained<NSString>,
    agg_uid: &str,
    agg_name: &str,
) -> CFRetained<CFDictionary> {
    unsafe {
        let tap_inner = CFMutableDictionary::new(
            kCFAllocatorDefault,
            2,
            &kCFTypeDictionaryKeyCallBacks,
            &kCFTypeDictionaryValueCallBacks,
        )
        .unwrap();
        CFMutableDictionary::set_value(
            Some(tap_inner.as_ref()),
            &*to_cfstring(kAudioSubTapUIDKey) as *const _ as *const c_void,
            &*tap_uid as *const _ as *const c_void,
        );
        CFMutableDictionary::set_value(
            Some(tap_inner.as_ref()),
            &*to_cfstring(kAudioSubTapDriftCompensationKey) as *const _ as *const c_void,
            &*NSNumber::initWithBool(NSNumber::alloc(), true) as *const _ as *const c_void,
        );

        let taps_list = [tap_inner];
        let taps = CFArray::new(
            kCFAllocatorDefault,
            taps_list.as_ptr() as *mut *const c_void,
            taps_list.len() as _,
            &kCFTypeArrayCallBacks,
        )
        .unwrap();

        let dict = CFMutableDictionary::new(
            kCFAllocatorDefault,
            5,
            &kCFTypeDictionaryKeyCallBacks,
            &kCFTypeDictionaryValueCallBacks,
        )
        .unwrap();
        CFMutableDictionary::set_value(
            Some(dict.as_ref()),
            &*to_cfstring(kAudioAggregateDeviceNameKey) as *const _ as *const c_void,
            &*CFString::from_str(agg_name) as *const _ as *const c_void,
        );
        CFMutableDictionary::set_value(
            Some(dict.as_ref()),
            &*to_cfstring(kAudioAggregateDeviceUIDKey) as *const _ as *const c_void,
            &*CFString::from_str(agg_uid) as *const _ as *const c_void,
        );
        CFMutableDictionary::set_value(
            Some(dict.as_ref()),
            &*to_cfstring(kAudioAggregateDeviceTapListKey) as *const _ as *const c_void,
            &*taps as *const _ as *const c_void,
        );
        CFMutableDictionary::set_value(
            Some(dict.as_ref()),
            &*to_cfstring(kAudioAggregateDeviceTapAutoStartKey) as *const _ as *const c_void,
            &*NSNumber::initWithBool(NSNumber::alloc(), true) as *const _ as *const c_void,
        );
        CFMutableDictionary::set_value(
            Some(dict.as_ref()),
            &*to_cfstring(kAudioEndPointDeviceIsPrivateKey) as *const _ as *const c_void,
            &*NSNumber::initWithBool(NSNumber::alloc(), true) as *const _ as *const c_void,
        );

        CFRetained::cast_unchecked::<CFDictionary>(dict)
    }
}

fn to_cfstring(cstr: &'static CStr) -> CFRetained<CFString> {
    unsafe {
        CFString::with_c_string(
            kCFAllocatorDefault,
            cstr.as_ptr(),
            0x08000100, /* UTF8 */
        )
    }
    .unwrap()
}

fn check_status(status: i32, what: &str) -> Result<(), String> {
    if status == 0 {
        Ok(())
    } else {
        Err(format!("{what} failed with OSStatus {status}"))
    }
}
