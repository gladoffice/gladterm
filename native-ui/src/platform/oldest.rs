//! macOS 11 lacks two constants that GPUI and AccessKit name. A program that
//! imports a missing constant does not start, so define them here. The linker
//! prefers these. tests/macos_sdk.py finds such imports.
#![allow(non_upper_case_globals)]
use std::ffi::c_void;

/// A constant string as C compilers write it for CFSTR and @"".
#[repr(C)]
struct Text {
    class: *const c_void,
    flags: usize,
    bytes: *const u8,
    length: usize,
}

// SAFETY: the string never changes.
unsafe impl Sync for Text {}

impl Text {
    const fn new(text: &'static str) -> Self {
        assert!(text.is_ascii());
        Self {
            class: &raw const __CFConstantStringClassReference,
            flags: 0x7c8, // Constant ASCII bytes that end with NUL.
            bytes: text.as_ptr(),
            length: text.len() - 1,
        }
    }
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static __CFConstantStringClassReference: c_void;
}

#[unsafe(no_mangle)]
static NSProcessInfoPowerStateDidChangeNotification: &Text =
    &Text::new("NSProcessInfoPowerStateDidChangeNotification\0");
#[unsafe(no_mangle)]
static NSAccessibilityTextAlignmentAttribute: &Text = &Text::new("AXATextAlignmentValue\0");

#[test]
fn the_constants_equal_those_of_newer_systems() {
    use objc2_foundation::NSString;
    for (framework, name, ours) in [
        (
            c"/System/Library/Frameworks/Foundation.framework/Foundation",
            c"NSProcessInfoPowerStateDidChangeNotification",
            NSProcessInfoPowerStateDidChangeNotification,
        ),
        (
            c"/System/Library/Frameworks/AppKit.framework/AppKit",
            c"NSAccessibilityTextAlignmentAttribute",
            NSAccessibilityTextAlignmentAttribute,
        ),
    ] {
        // SAFETY: both names stand for a pointer to a constant string.
        unsafe {
            let library = libc::dlopen(framework.as_ptr(), libc::RTLD_LAZY);
            let system = libc::dlsym(library, name.as_ptr()).cast::<&NSString>();
            let ours = &*(&raw const *ours).cast::<NSString>();
            assert!(!system.is_null(), "{name:?}");
            assert_eq!(*system, ours);
        }
    }
}
