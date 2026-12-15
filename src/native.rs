//! The location test from MLBB Items (see LICENSE), isolated for TFM2 0.8.0.
//! Only the four failed rectangle checks can opt in. All purchases,
//! inventory changes and gold calculations remain with the host.
use std::sync::atomic::{AtomicUsize, Ordering};
type HMODULE = isize;
type BOOL = i32;
#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> HMODULE;
    fn VirtualQuery(addr: *const core::ffi::c_void, buf: *mut MemBasicInfo, len: usize) -> usize;
    fn VirtualProtect(addr: usize, size: usize, new_protect: u32, old_protect: *mut u32) -> BOOL;
    fn VirtualAlloc(addr: usize, size: usize, alloc_type: u32, protect: u32) -> usize;
    fn FlushInstructionCache(proc: usize, addr: usize, size: usize) -> BOOL;
    fn GetCurrentProcess() -> usize;
}
#[repr(C)]
#[derive(Default)]
struct MemBasicInfo {
    base: usize,
    alloc_base: usize,
    alloc_protect: u32,
    _pad0: u32,
    region_size: usize,
    state: u32,
    protect: u32,
    mtype: u32,
    _pad1: u32,
}

unsafe fn readable(addr: usize, len: usize) -> bool {
    if addr < 0x10000 || len == 0 {
        return false;
    }
    let mut mbi = MemBasicInfo::default();
    let n = VirtualQuery(
        addr as *const _,
        &mut mbi,
        core::mem::size_of::<MemBasicInfo>(),
    );
    if n == 0 {
        return false;
    }
    const MEM_COMMIT: u32 = 0x1000;
    const READABLE: u32 = 0x02 | 0x04 | 0x20 | 0x40;
    const NOACCESS_GUARD: u32 = 0x01 | 0x100;
    if mbi.state != MEM_COMMIT {
        return false;
    }
    if mbi.protect & NOACCESS_GUARD != 0 {
        return false;
    }
    if mbi.protect & READABLE == 0 {
        return false;
    }
    addr + len <= mbi.base + mbi.region_size
}
static EXE_BASE_CACHE: AtomicUsize = AtomicUsize::new(0);
fn exe_base_addr() -> usize {
    let b = EXE_BASE_CACHE.load(Ordering::Relaxed);
    if b != 0 {
        return b;
    }
    let v = unsafe { GetModuleHandleW(core::ptr::null()) as usize };
    EXE_BASE_CACHE.store(v, Ordering::Relaxed);
    v
}

const LOCATION: usize = 0x1c3d86c;
const SKIP_ATHLETE: usize = 0x1c3d6b8;
const LOCATION_BYTES: &[u8] = &[
    0x48, 0x8b, 0x90, 0xe0, 0x06, 0x00, 0x00, 0x48, 0x3b, 0x94, 0x0d, 0xe0, 0x58, 0x00, 0x00, 0x0f,
    0x82, 0x37, 0xfe, 0xff, 0xff, 0x48, 0x3b, 0x94, 0x0d, 0xf0, 0x58, 0x00, 0x00, 0x0f, 0x87, 0x29,
    0xfe, 0xff, 0xff, 0x48, 0x01, 0xe9, 0x48, 0x81, 0xc1, 0xe0, 0x58, 0x00, 0x00, 0x48, 0x8b, 0x80,
    0xe8, 0x06, 0x00, 0x00, 0x48, 0x3b, 0x41, 0x08, 0x0f, 0x82, 0x0e, 0xfe, 0xff, 0xff, 0x48, 0x3b,
    0x41, 0x18, 0x0f, 0x87, 0x04, 0xfe, 0xff, 0xff,
];
const FRAME_PROVIDER: usize = 0x60a0;

const PROVIDER_SEED: usize = 0x143e0;

// The matched shop frame is valid only during this synchronous callback.
unsafe extern "win64" fn allow_field(frame: usize) -> u64 {
    let provider = core::ptr::read_unaligned((frame + FRAME_PROVIDER) as *const usize);
    if provider < 0x10000 {
        return 0;
    }
    let seed = core::ptr::read_unaligned((provider + PROVIDER_SEED) as *const u64);
    crate::allow(seed) as u64
}

pub fn mlbb_loaded() -> bool {
    let name: Vec<_> = "mlbb_items.dll".encode_utf16().chain([0]).collect();
    unsafe { GetModuleHandleW(name.as_ptr()) != 0 }
}

pub fn install() -> bool {
    unsafe { install_location() }
}

fn jump(code: &mut Vec<u8>, target: usize) {
    code.extend_from_slice(&[0xff, 0x25, 0, 0, 0, 0]); // jmp qword ptr [rip]
    code.extend_from_slice(&target.to_le_bytes());
}

fn call_with_saved_registers(code: &mut Vec<u8>, args: &[u8], callee: usize, return_bool: bool) {
    // Mid-function, after run_tick's aligned prologue. Save flags, every
    // volatile register and XMM0–5, and provide the Win64 shadow space.
    code.extend_from_slice(&[
        0x9c, 0x50, 0x51, 0x52, 0x41, 0x50, 0x41, 0x51, 0x41, 0x52, 0x41, 0x53,
    ]);
    code.extend_from_slice(&[0x48, 0x81, 0xec, 0x80, 0, 0, 0]); // sub rsp, 128
    for register in 0..6 {
        code.extend_from_slice(&[
            0xf3,
            0x0f,
            0x7f,
            0x44 | register << 3,
            0x24,
            0x20 + register * 16,
        ]);
    }
    code.extend_from_slice(args);
    code.extend_from_slice(&[0x48, 0xb8]);
    code.extend_from_slice(&callee.to_le_bytes());
    code.extend_from_slice(&[0xff, 0xd0]);
    if return_bool {
        code.extend_from_slice(&[0x48, 0x89, 0x84, 0x24, 0xb0, 0, 0, 0]); // saved RAX
    }
    for register in 0..6 {
        code.extend_from_slice(&[
            0xf3,
            0x0f,
            0x6f,
            0x44 | register << 3,
            0x24,
            0x20 + register * 16,
        ]);
    }
    code.extend_from_slice(&[0x48, 0x81, 0xc4, 0x80, 0, 0, 0]);
    code.extend_from_slice(&[
        0x41, 0x5b, 0x41, 0x5a, 0x41, 0x59, 0x41, 0x58, 0x5a, 0x59, 0x58, 0x9d,
    ]);
}

unsafe fn matches(rva: usize, signature: &[u8]) -> bool {
    let site = exe_base_addr() + rva;
    readable(site, signature.len())
        && core::slice::from_raw_parts(site as *const u8, signature.len()) == signature
}

unsafe fn patch(rva: usize, signature: &[u8], stub: &[u8]) -> bool {
    const RW: u32 = 0x04;
    const RX: u32 = 0x20;
    const RWX: u32 = 0x40;
    let site = exe_base_addr() + rva;
    if signature.len() < 14 || !matches(rva, signature) {
        return false;
    }

    let addr = VirtualAlloc(0, stub.len(), 0x3000, RW);
    if addr == 0 {
        return false;
    }
    core::ptr::copy_nonoverlapping(stub.as_ptr(), addr as *mut u8, stub.len());
    let mut prev = 0;
    if VirtualProtect(addr, stub.len(), RX, &mut prev) == 0 {
        return false;
    }
    FlushInstructionCache(GetCurrentProcess(), addr, stub.len());
    let mut bytes = Vec::new();
    jump(&mut bytes, addr);
    bytes.resize(signature.len(), 0x90);
    if VirtualProtect(site, signature.len(), RWX, &mut prev) == 0 {
        return false;
    }
    core::ptr::copy_nonoverlapping(bytes.as_ptr(), site as *mut u8, bytes.len());
    VirtualProtect(site, signature.len(), prev, &mut prev);
    FlushInstructionCache(GetCurrentProcess(), site, signature.len());
    true
}

unsafe fn install_location() -> bool {
    let base = exe_base_addr();
    let allowed = base + LOCATION + LOCATION_BYTES.len();
    let mut stub = LOCATION_BYTES.to_vec();
    jump(&mut stub, allowed);
    let rejected = stub.len();
    // Point the original four out-of-fountain branches to the optional path.
    for branch in [15, 29, 56, 66] {
        let after = branch + 6;
        let delta = (rejected - after) as i32;
        stub[branch + 2..after].copy_from_slice(&delta.to_le_bytes());
    }
    // RAX is dead on both destinations. The inactive fast exit avoids
    // the Rust call entirely when outside a single-player save.
    stub.extend_from_slice(&[0x48, 0xb8]);
    stub.extend_from_slice(&(crate::ACTIVE.as_ptr() as usize).to_le_bytes());
    stub.extend_from_slice(&[0x80, 0x38, 0, 0x75, 14]); // cmp byte ptr [rax], 0; jne call
    jump(&mut stub, base + SKIP_ATHLETE);
    call_with_saved_registers(
        &mut stub,
        &[0x48, 0x89, 0xe9],
        allow_field as *const () as usize,
        true,
    );
    stub.extend_from_slice(&[0x84, 0xc0, 0x74, 14]); // test al, al; je denied
    jump(&mut stub, allowed);
    jump(&mut stub, base + SKIP_ATHLETE);
    patch(LOCATION, LOCATION_BYTES, &stub)
}
