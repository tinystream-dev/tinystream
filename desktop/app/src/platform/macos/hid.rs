// SPDX-License-Identifier: AGPL-3.0-or-later

//! Security keys through IOKit: any HID device whose primary usage is FIDO's CTAPHID. Input
//! reports only arrive on a run loop, so each open key gets a thread running one.

use std::ffi::c_void;
use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;

use core_foundation::base::{CFIndex, CFRelease, CFRetain, CFType, TCFType};
use core_foundation::dictionary::CFDictionary;
use core_foundation::number::CFNumber;
use core_foundation::string::CFString;
use core_foundation_sys::dictionary::CFDictionaryRef;
use core_foundation_sys::runloop::{CFRunLoopGetCurrent, CFRunLoopRef, CFRunLoopRunInMode, kCFRunLoopDefaultMode};
use core_foundation_sys::set::{CFSetGetCount, CFSetGetValues, CFSetRef};
use core_foundation_sys::string::CFStringRef;

use crate::passkeys::{Error, Hid};

type IOReturn = i32;
type IOHIDManagerRef = *mut c_void;
type IOHIDDeviceRef = *mut c_void;
type ReportCallback = extern "C" fn(*mut c_void, IOReturn, *mut c_void, u32, u32, *mut u8, CFIndex);

const FIDO_USAGE_PAGE: i32 = 0xF1D0;
const FIDO_USAGE_CTAPHID: i32 = 0x01;
const REPORT_TYPE_OUTPUT: u32 = 1;

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOHIDManagerCreate(allocator: *const c_void, options: u32) -> IOHIDManagerRef;
    fn IOHIDManagerSetDeviceMatching(manager: IOHIDManagerRef, matching: CFDictionaryRef);
    fn IOHIDManagerCopyDevices(manager: IOHIDManagerRef) -> CFSetRef;
    fn IOHIDDeviceOpen(device: IOHIDDeviceRef, options: u32) -> IOReturn;
    fn IOHIDDeviceClose(device: IOHIDDeviceRef, options: u32) -> IOReturn;
    fn IOHIDDeviceSetReport(
        device: IOHIDDeviceRef,
        kind: u32,
        id: CFIndex,
        report: *const u8,
        length: CFIndex,
    ) -> IOReturn;
    fn IOHIDDeviceRegisterInputReportCallback(
        device: IOHIDDeviceRef,
        report: *mut u8,
        length: CFIndex,
        callback: Option<ReportCallback>,
        context: *mut c_void,
    );
    fn IOHIDDeviceScheduleWithRunLoop(device: IOHIDDeviceRef, run_loop: CFRunLoopRef, mode: CFStringRef);
    fn IOHIDDeviceUnscheduleFromRunLoop(device: IOHIDDeviceRef, run_loop: CFRunLoopRef, mode: CFStringRef);
}

/// An IOKit device reference, retained.
struct Device(IOHIDDeviceRef);

// SAFETY: IOHIDDevice calls may come from any thread; input is only read on the key's own.
unsafe impl Send for Device {}
unsafe impl Sync for Device {}

impl Drop for Device {
    fn drop(&mut self) {
        unsafe {
            IOHIDDeviceClose(self.0, 0);
            CFRelease(self.0);
        }
    }
}

struct MacHid {
    device: Arc<Device>,
    reports: Receiver<[u8; 64]>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

extern "C" fn input(
    context: *mut c_void,
    result: IOReturn,
    _sender: *mut c_void,
    _kind: u32,
    _id: u32,
    report: *mut u8,
    length: CFIndex,
) {
    if result != 0 || report.is_null() {
        return;
    }
    // SAFETY: `context` is the `Sender` the key's thread keeps alive while it's registered.
    let send = unsafe { &*(context as *const Sender<[u8; 64]>) };
    let mut out = [0; 64];
    let length = (length.max(0) as usize).min(64);
    out[..length].copy_from_slice(unsafe { std::slice::from_raw_parts(report, length) });
    let _ = send.send(out);
}

/// Delivers `device`'s input reports to `send` until `stop` is set.
fn listen(device: Arc<Device>, send: Sender<[u8; 64]>, stop: Arc<AtomicBool>) {
    let mut buffer = Box::new([0u8; 64]);
    let context = Box::into_raw(Box::new(send));
    unsafe {
        let run_loop = CFRunLoopGetCurrent();
        IOHIDDeviceRegisterInputReportCallback(device.0, buffer.as_mut_ptr(), 64, Some(input), context.cast());
        IOHIDDeviceScheduleWithRunLoop(device.0, run_loop, kCFRunLoopDefaultMode);
        while !stop.load(Ordering::Relaxed) {
            CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.1, 0);
        }
        IOHIDDeviceUnscheduleFromRunLoop(device.0, run_loop, kCFRunLoopDefaultMode);
        IOHIDDeviceRegisterInputReportCallback(device.0, buffer.as_mut_ptr(), 64, None, std::ptr::null_mut());
        drop(Box::from_raw(context));
    }
}

impl Hid for MacHid {
    fn write(&mut self, report: &[u8; 64]) -> io::Result<()> {
        match unsafe { IOHIDDeviceSetReport(self.device.0, REPORT_TYPE_OUTPUT, 0, report.as_ptr(), 64) } {
            0 => Ok(()),
            code => Err(io::Error::other(format!("IOHIDDeviceSetReport failed ({code:#x})"))),
        }
    }

    fn read(&mut self, timeout: Duration) -> io::Result<Option<[u8; 64]>> {
        match self.reports.recv_timeout(timeout) {
            Ok(report) => Ok(Some(report)),
            Err(RecvTimeoutError::Timeout) => Ok(None),
            Err(RecvTimeoutError::Disconnected) => Err(io::Error::from(io::ErrorKind::BrokenPipe)),
        }
    }
}

impl Drop for MacHid {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Opens every security key plugged in.
pub fn find() -> Result<Vec<Box<dyn Hid>>, Error> {
    let matching = CFDictionary::from_CFType_pairs(&[
        (CFString::from_static_string("DeviceUsagePage"), CFNumber::from(FIDO_USAGE_PAGE).as_CFType()),
        (CFString::from_static_string("DeviceUsage"), CFNumber::from(FIDO_USAGE_CTAPHID).as_CFType()),
    ]);
    let manager = unsafe { IOHIDManagerCreate(std::ptr::null(), 0) };
    if manager.is_null() {
        return Err(Error::Failed("macOS couldn't list security keys.".into()));
    }
    let manager = unsafe { CFType::wrap_under_create_rule(manager.cast()) };
    unsafe { IOHIDManagerSetDeviceMatching(manager.as_CFTypeRef().cast_mut(), matching.as_concrete_TypeRef()) };
    let set = unsafe { IOHIDManagerCopyDevices(manager.as_CFTypeRef().cast_mut()) };
    if set.is_null() {
        return Ok(Vec::new());
    }
    let _set = unsafe { CFType::wrap_under_create_rule(set.cast()) };
    let mut devices = vec![std::ptr::null(); unsafe { CFSetGetCount(set) } as usize];
    unsafe {
        CFSetGetValues(set, devices.as_mut_ptr());
    }

    let mut keys: Vec<Box<dyn Hid>> = Vec::new();
    for device in devices {
        let device = device.cast_mut();
        if unsafe { IOHIDDeviceOpen(device, 0) } != 0 {
            continue;
        }
        unsafe { CFRetain(device) };
        let device = Arc::new(Device(device));
        let (send, reports) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let (thread_device, thread_stop) = (device.clone(), stop.clone());
        let thread = std::thread::Builder::new()
            .name("security key".into())
            .spawn(move || listen(thread_device, send, thread_stop))
            .map_err(|error| Error::Failed(error.to_string()))?;
        keys.push(Box::new(MacHid { device, reports, stop, thread: Some(thread) }));
    }
    Ok(keys)
}
