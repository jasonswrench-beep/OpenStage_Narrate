//! macOS only (docs/macos-port.md, item 8). When the narrator has refused this program the microphone, CoreAudio
//! still opens the input and delivers silent buffers with no error: the meter would read nothing and a take would
//! record digital silence. So the permission is asked of AVFoundation before the input is opened, and a refusal is
//! said in words. The first time, when nothing has been decided yet, opening the input makes macOS ask the narrator
//! (with `NSMicrophoneUsageDescription` from Info.plist).

use objc2::msg_send;
use objc2::runtime::AnyClass;
use objc2_foundation::NSString;

// AVCaptureDevice lives in AVFoundation; linking it makes the class available to the runtime.
#[link(name = "AVFoundation", kind = "framework")]
extern "C" {}

/// `AVAuthorizationStatus`: not decided yet, restricted (by a profile or parental controls), denied, authorized.
const RESTRICTED: isize = 1;
const DENIED: isize = 2;

/// Ok unless the microphone has been refused to this program; then why, and where to change it.
pub fn microphone_allowed() -> Result<(), String> {
    let Some(class) = AnyClass::get(c"AVCaptureDevice") else {
        return Ok(()); // no AVFoundation: nothing to ask; the input itself will say what is wrong
    };
    // AVMediaTypeAudio is the string "soun".
    let audio = NSString::from_str("soun");
    // SAFETY: +[AVCaptureDevice authorizationStatusForMediaType:] takes an NSString and returns an NSInteger.
    let status: isize = unsafe { msg_send![class, authorizationStatusForMediaType: &*audio] };
    match status {
        DENIED => Err("macOS is not letting OpenStage Narrate use the microphone, so a take would record only silence. \
                       Allow it in System Settings, Privacy & Security, Microphone, then open the booth again."
            .into()),
        RESTRICTED => Err("The microphone is restricted on this Mac (by a profile or by Screen Time), so OpenStage Narrate \
                           cannot record. Ask whoever manages the Mac to allow it."
            .into()),
        _ => Ok(()),
    }
}
