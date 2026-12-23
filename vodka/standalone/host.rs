// SPDX-License-Identifier: GPL-3.0-or-later
//! Vodka bindings for the shared phone widget code.
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
use windows_sys::Win32::System::Threading::GetCurrentProcess;

pub mod hooks {
    #[repr(C)]
    pub struct Regs {
        pub rcx: u64,
        pub rdx: u64,
        pub r8: u64,
    }

    pub type HookCallback = unsafe extern "C" fn(usize, *mut Regs);
}

use hooks::{HookCallback, Regs};

#[derive(Clone, Copy)]
pub struct Host(usize);
pub enum LogLevel { Info }

impl Host {
    pub fn new(base: usize) -> Self { Self(base) }
    pub fn title_base(self) -> usize { self.0 }
    pub fn memory(self) -> Memory { Memory }
    pub fn hooks(self) -> Hooks { Hooks }
    pub fn log(self, _: LogLevel, message: &str) { tracing::info!("{message}"); }
}

pub struct Memory;
impl Memory {
    pub fn read(self, address: usize, data: &mut [u8]) -> bool {
        let mut read = 0;
        // SAFETY: ReadProcessMemory checks the complete range before copying into this slice.
        unsafe {
            ReadProcessMemory(GetCurrentProcess(), address as _, data.as_mut_ptr().cast(),
                data.len(), &mut read) != 0 && read == data.len()
        }
    }

    pub unsafe fn call_win64(self, address: usize, args: &[u64]) -> Option<u64> {
        type Function = unsafe extern "system" fn(u64, u64, u64, u64, u64, u64, u64, u64) -> u64;
        let mut cells = [0; 8];
        cells[..args.len()].copy_from_slice(args);
        let [a, b, c, d, e, f, g, h] = cells;
        // SAFETY: the shared touch module verifies the entry and the argument ABI.
        let function: Function = unsafe { std::mem::transmute(address) };
        Some(unsafe { function(a, b, c, d, e, f, g, h) })
    }
}

const HOOK_COUNT: usize = 6;
static CALLBACKS: [OnceLock<HookCallback>; HOOK_COUNT] = [const { OnceLock::new() }; HOOK_COUNT];
static GATE: OnceLock<&'static AtomicU64> = OnceLock::new();

#[unsafe(no_mangle)]
static IFRUIT_ORIGINALS: [AtomicUsize; HOOK_COUNT] = [const { AtomicUsize::new(0) }; HOOK_COUNT];

#[unsafe(no_mangle)]
extern "system" fn ifruit_touch_dispatch(index: usize, regs: *mut Regs) {
    if GATE.get().is_some_and(|gate| gate.load(Ordering::Acquire) != 0)
        && let Some(callback) = CALLBACKS[index].get()
    {
        // SAFETY: the stub supplies the saved arguments and the shared callback handles panics.
        unsafe { callback(0, regs) };
    }
}

std::arch::global_asm!(r#"
    .text
    .macro ifruit_stub number
    .global ifruit_touch_entry\number
    .seh_proc ifruit_touch_entry\number
ifruit_touch_entry\number:
    sub rsp, 0xa8
    .seh_stackalloc 0xa8
    .seh_endprologue
    mov [rsp + 0x20], rcx
    mov [rsp + 0x28], rdx
    mov [rsp + 0x30], r8
    mov [rsp + 0x38], r9
    movdqu [rsp + 0x40], xmm0
    movdqu [rsp + 0x50], xmm1
    movdqu [rsp + 0x60], xmm2
    movdqu [rsp + 0x70], xmm3
    movdqu [rsp + 0x80], xmm4
    movdqu [rsp + 0x90], xmm5
    lea rdx, [rsp + 0x20]
    mov ecx, \number
    call ifruit_touch_dispatch
    mov rcx, [rsp + 0x20]
    mov rdx, [rsp + 0x28]
    mov r8,  [rsp + 0x30]
    mov r9,  [rsp + 0x38]
    movdqu xmm0, [rsp + 0x40]
    movdqu xmm1, [rsp + 0x50]
    movdqu xmm2, [rsp + 0x60]
    movdqu xmm3, [rsp + 0x70]
    movdqu xmm4, [rsp + 0x80]
    movdqu xmm5, [rsp + 0x90]
    add rsp, 0xa8
    jmp qword ptr [rip + IFRUIT_ORIGINALS + 8 * \number]
    .seh_endproc
    .endm
    ifruit_stub 0
    ifruit_stub 1
    ifruit_stub 2
    ifruit_stub 3
    ifruit_stub 4
    ifruit_stub 5
"#);

unsafe extern "system" {
    fn ifruit_touch_entry0();
    fn ifruit_touch_entry1();
    fn ifruit_touch_entry2();
    fn ifruit_touch_entry3();
    fn ifruit_touch_entry4();
    fn ifruit_touch_entry5();
}

pub struct Hooks;
impl Hooks {
    pub unsafe fn stage_entry(self, target: usize, expected: &[u8], before: Option<HookCallback>,
        after: Option<HookCallback>, user: usize, gate: Option<&'static AtomicU64>) -> bool {
        let (Some(callback), None, 0, Some(gate)) = (before, after, user, gate) else {
            return false;
        };
        let _ = GATE.set(gate);
        let entries = [ifruit_touch_entry0, ifruit_touch_entry1, ifruit_touch_entry2,
            ifruit_touch_entry3, ifruit_touch_entry4, ifruit_touch_entry5];
        let Some(index) = CALLBACKS.iter().position(|entry| entry.set(callback).is_ok()) else {
            return false;
        };
        // SAFETY: the title is stopped before startup and the shared module checked whole instructions.
        unsafe { larp_loader::detour(target, expected, &[], entries[index] as usize,
            &IFRUIT_ORIGINALS[index]).is_ok() }
    }
}
