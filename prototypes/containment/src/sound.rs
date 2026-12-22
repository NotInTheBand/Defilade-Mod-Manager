//! Lets the game notice in the fence that the person chose another sound device.
//!
//! Windows won't tell a fenced program about it. The program may still ask which device is
//! chosen, so when Windows refuses, this asks once a second and tells the game about changes.

use std::ffi::c_void;
use std::io::{Error, Result};
use std::ptr::null_mut;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use windows_sys::core::{GUID, HRESULT};
use windows_sys::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree};
use windows_sys::Win32::System::Memory::{VirtualProtect, PAGE_READWRITE};

type Object = *mut c_void;
type Listen = unsafe extern "system" fn(Object, Object) -> HRESULT;
type Count = unsafe extern "system" fn(Object) -> u32;

const DEVICES: GUID = GUID::from_u128(0xBCDE0395_E52F_467C_8E3D_C4579291692E);
const DEVICES_LIST: GUID = GUID::from_u128(0xA95664D2_9614_4F35_A746_DE8DB63617E6);

// Places in the tables of functions, from mmdeviceapi.h.
const ADD: usize = 1;
const RELEASE: usize = 2;
const DEFAULT_DEVICE: usize = 4;
const DEVICE_ID: usize = 5;
const LISTEN: usize = 6;
const STOP_LISTENING: usize = 7;
const DEFAULT_CHANGED: usize = 6;

static BEFORE: OnceLock<(Listen, Listen)> = OnceLock::new();
/// The game's listeners that Windows refused.
static LISTENERS: Mutex<Vec<usize>> = Mutex::new(Vec::new());

unsafe fn function(object: Object, at: usize) -> *mut *mut c_void {
    (*object.cast::<*mut *mut c_void>()).add(at)
}

unsafe fn devices() -> Result<Object> {
    CoInitializeEx(std::ptr::null(), 0);
    let mut list = null_mut();
    match CoCreateInstance(&DEVICES, null_mut(), 1, &DEVICES_LIST, &mut list) {
        0.. => Ok(list),
        e => Err(Error::from_raw_os_error(e)),
    }
}

pub fn install() -> Result<()> {
    // On its own thread, because the game's hasn't set up COM yet.
    std::thread::spawn(|| unsafe {
        // Never released: every such list shares the table that is changed here.
        let list = devices()?;
        let slot = function(list, LISTEN);
        let mut old = 0;
        if VirtualProtect(slot.cast(), 16, PAGE_READWRITE, &mut old) == 0 {
            return Err(Error::last_os_error());
        }
        let _ = BEFORE.set((
            std::mem::transmute::<*mut c_void, Listen>(*slot),
            std::mem::transmute::<*mut c_void, Listen>(*function(list, STOP_LISTENING)),
        ));
        *slot = listen as *mut c_void;
        *function(list, STOP_LISTENING) = stop_listening as *mut c_void;
        VirtualProtect(slot.cast(), 16, old, &mut old);
        Ok(())
    })
    .join()
    .unwrap_or_else(|_| Err(Error::other("stopped")))
}

unsafe extern "system" fn listen(list: Object, who: Object) -> HRESULT {
    let result = BEFORE.get().unwrap().0(list, who);
    if result >= 0 || who.is_null() {
        return result;
    }
    std::mem::transmute::<*mut c_void, Count>(*function(who, ADD))(who);
    let mut all = LISTENERS.lock().unwrap();
    all.push(who as usize);
    if all.len() == 1 {
        static ONCE: OnceLock<()> = OnceLock::new();
        ONCE.get_or_init(|| {
            std::thread::spawn(watch);
        });
    }
    0
}

unsafe extern "system" fn stop_listening(list: Object, who: Object) -> HRESULT {
    let mut all = LISTENERS.lock().unwrap();
    let Some(at) = all.iter().position(|&w| w == who as usize) else {
        drop(all);
        return BEFORE.get().unwrap().1(list, who);
    };
    all.remove(at);
    drop(all);
    std::mem::transmute::<*mut c_void, Count>(*function(who, RELEASE))(who);
    0
}

/// The id of the chosen device, with its closing zero, or nothing if there is none.
unsafe fn chosen(list: Object, flow: i32) -> Vec<u16> {
    type Default = unsafe extern "system" fn(Object, i32, i32, *mut Object) -> HRESULT;
    type Id = unsafe extern "system" fn(Object, *mut *mut u16) -> HRESULT;
    let (mut device, mut id) = (null_mut(), null_mut::<u16>());
    let ask = std::mem::transmute::<*mut c_void, Default>(*function(list, DEFAULT_DEVICE));
    if ask(list, flow, 0, &mut device) < 0 {
        return Vec::new();
    }
    std::mem::transmute::<*mut c_void, Id>(*function(device, DEVICE_ID))(device, &mut id);
    let name = if id.is_null() {
        Vec::new()
    } else {
        let len = (0..).take_while(|&i| *id.add(i) != 0).count();
        std::slice::from_raw_parts(id, len + 1).to_vec()
    };
    CoTaskMemFree(id.cast());
    std::mem::transmute::<*mut c_void, Count>(*function(device, RELEASE))(device);
    name
}

fn watch() {
    type Changed = unsafe extern "system" fn(Object, i32, i32, *const u16) -> HRESULT;
    unsafe {
        let Ok(list) = devices() else { return };
        // 0 is for playing and 1 for recording.
        let mut last = [0, 1].map(|flow| chosen(list, flow));
        // The test asks far more often, so that this is sure to run while the game closes.
        let often = std::env::var_os("DMM_TRIAL_OFTEN").is_some();
        let pause = Duration::from_millis(if often { 5 } else { 1000 });
        loop {
            std::thread::sleep(pause);
            for (flow, last) in last.iter_mut().enumerate() {
                let now = chosen(list, flow as i32);
                if now == *last {
                    continue;
                }
                let id = if now.is_empty() { std::ptr::null() } else { now.as_ptr() };
                // Held meanwhile, so that a listener can't go away halfway.
                for &who in LISTENERS.lock().unwrap().iter() {
                    let who = who as Object;
                    let tell = *function(who, DEFAULT_CHANGED);
                    std::mem::transmute::<*mut c_void, Changed>(tell)(who, flow as i32, 0, id);
                }
                *last = now;
            }
        }
    }
}
