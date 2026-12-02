//! `VICTORY_ALLOC_LOCK` (on unless `0`): two load-time fixes for the title's
//! range allocator, after the analysis in upstream issue #142 by Lightje
//! (2026-12-02), which a live capture of the lists confirmed: the long-session
//! hang (`+0xad522d`, `+0x2626877`, `+0x2626977`) and the crashes at
//! `+0xad533c` / `+0x2626911` come from the title's own code, not from a
//! stray write.
//!
//! 1. `+0xbc0380` (its only caller is the `call` at `+0x82cd41`) checks a
//!    slot's sizes without the allocator's lock, then frees and allocates the
//!    slot's ranges, each step taking and dropping the lock
//!    (`[+0x76b8e70]`, a recursive critical section: `+0x4b40` takes it,
//!    `+0x4d9dab0` drops it). Two workers in it for the same slot at once both
//!    allocate, and the second overwrites the first's live node in place: the
//!    first list goes out of order, and a later coalesce closes a ring in the
//!    second. The `call` now goes to a stub that holds the lock across the
//!    whole function; the inner takes nest (the lock is recursive).
//! 2. `is_free_node` (`+0xad52d0`) takes an index at or above the sentinel
//!    (`0xffff` among them) for a free node; its `je` after the sentinel test
//!    at `+0xad52e2` becomes `jbe`, so every index from the sentinel up is not
//!    free (above it there are only the sentinel and the head).
//!
//! Each site is compared byte for byte first and left alone if it differs.

use crate::frame_rate::Patched;
use crate::resolution::{Site, write};

/// The `call +0xbc0380` at its only call site.
const CALL: Site = Site {
    at: 0x82cd41,
    what: "range allocator slot refresh call (+0xbc0380)",
    bytes: &[0xe8, 0x3a, 0x36, 0x39, 0x00],
};
/// `je` after `cmp [sentinel], cx` in `is_free_node`.
const FREE_TEST: Site = Site {
    at: 0xad52e2,
    what: "range allocator is_free_node sentinel test",
    bytes: &[0x74, 0x0a],
};
const TARGET: usize = 0xbc0380;
const LOCK: usize = 0x76b8e70;
const TAKE: usize = 0x4b40;
const DROP: usize = 0x4d9dab0;

pub(crate) fn on() -> bool {
    std::env::var_os("VICTORY_ALLOC_LOCK").is_none_or(|v| v != "0")
}

/// The stub the call goes to: takes the lock, calls `+0xbc0380` with the
/// caller's registers, drops the lock, returns its `rax`. Windows x64: 0x88
/// bytes of frame keep the stack 16-aligned at each call and give the callees
/// their shadow space; rcx, rdx, r8, r9 and xmm0-xmm3 are kept across the
/// lock's call.
pub(crate) fn stub(base: usize) -> Vec<u8> {
    let imm = |v: usize| (v as u64).to_le_bytes();
    let mut c = Vec::with_capacity(160);
    c.extend_from_slice(&[0x48, 0x81, 0xec, 0x88, 0x00, 0x00, 0x00]); // sub rsp, 0x88
    c.extend_from_slice(&[0x48, 0x89, 0x4c, 0x24, 0x20]); // mov [rsp+0x20], rcx
    c.extend_from_slice(&[0x48, 0x89, 0x54, 0x24, 0x28]); // mov [rsp+0x28], rdx
    c.extend_from_slice(&[0x4c, 0x89, 0x44, 0x24, 0x30]); // mov [rsp+0x30], r8
    c.extend_from_slice(&[0x4c, 0x89, 0x4c, 0x24, 0x38]); // mov [rsp+0x38], r9
    c.extend_from_slice(&[0x0f, 0x11, 0x44, 0x24, 0x48]); // movups [rsp+0x48], xmm0
    c.extend_from_slice(&[0x0f, 0x11, 0x4c, 0x24, 0x58]); // movups [rsp+0x58], xmm1
    c.extend_from_slice(&[0x0f, 0x11, 0x54, 0x24, 0x68]); // movups [rsp+0x68], xmm2
    c.extend_from_slice(&[0x0f, 0x11, 0x5c, 0x24, 0x78]); // movups [rsp+0x78], xmm3
    c.extend_from_slice(&[0x48, 0xb9]); // mov rcx, lock
    c.extend_from_slice(&imm(base + LOCK));
    c.extend_from_slice(&[0x48, 0xb8]); // mov rax, take
    c.extend_from_slice(&imm(base + TAKE));
    c.extend_from_slice(&[0xff, 0xd0]); // call rax
    c.extend_from_slice(&[0x48, 0x8b, 0x4c, 0x24, 0x20]); // mov rcx, [rsp+0x20]
    c.extend_from_slice(&[0x48, 0x8b, 0x54, 0x24, 0x28]); // mov rdx, [rsp+0x28]
    c.extend_from_slice(&[0x4c, 0x8b, 0x44, 0x24, 0x30]); // mov r8, [rsp+0x30]
    c.extend_from_slice(&[0x4c, 0x8b, 0x4c, 0x24, 0x38]); // mov r9, [rsp+0x38]
    c.extend_from_slice(&[0x0f, 0x10, 0x44, 0x24, 0x48]); // movups xmm0, [rsp+0x48]
    c.extend_from_slice(&[0x0f, 0x10, 0x4c, 0x24, 0x58]); // movups xmm1, [rsp+0x58]
    c.extend_from_slice(&[0x0f, 0x10, 0x54, 0x24, 0x68]); // movups xmm2, [rsp+0x68]
    c.extend_from_slice(&[0x0f, 0x10, 0x5c, 0x24, 0x78]); // movups xmm3, [rsp+0x78]
    c.extend_from_slice(&[0x48, 0xb8]); // mov rax, target
    c.extend_from_slice(&imm(base + TARGET));
    c.extend_from_slice(&[0xff, 0xd0]); // call rax
    c.extend_from_slice(&[0x48, 0x89, 0x44, 0x24, 0x40]); // mov [rsp+0x40], rax
    c.extend_from_slice(&[0x48, 0xb9]); // mov rcx, lock
    c.extend_from_slice(&imm(base + LOCK));
    c.extend_from_slice(&[0x48, 0xb8]); // mov rax, drop
    c.extend_from_slice(&imm(base + DROP));
    c.extend_from_slice(&[0xff, 0xd0]); // call rax
    c.extend_from_slice(&[0x48, 0x8b, 0x44, 0x24, 0x40]); // mov rax, [rsp+0x40]
    c.extend_from_slice(&[0x48, 0x81, 0xc4, 0x88, 0x00, 0x00, 0x00]); // add rsp, 0x88
    c.push(0xc3); // ret
    c
}

/// The `call rel32` at [`CALL`] to `stub_at`, if it is in reach.
fn call_to(base: usize, stub_at: usize) -> Option<[u8; 5]> {
    let next = (base + CALL.at + 5) as i64;
    let rel = i32::try_from(stub_at as i64 - next).ok()?;
    let mut c = [0xe8, 0, 0, 0, 0];
    c[1..].copy_from_slice(&rel.to_le_bytes());
    Some(c)
}

/// Applies both fixes; a log line each. Returns how many went in.
///
/// # Safety
/// The image of `size` bytes at `base` stays mapped and no thread runs its
/// code yet.
#[cfg(windows)]
pub unsafe fn apply(base: usize, size: usize) -> usize {
    use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
    use windows_sys::Win32::System::Memory::{PAGE_EXECUTE_READ, VirtualProtect};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    if !on() {
        tracing::info!("range allocator fixes off (VICTORY_ALLOC_LOCK=0)");
        return 0;
    }
    let mut applied = 0;
    // SAFETY: the caller's promise.
    let free = unsafe { write(base, size, &FREE_TEST, &[0x76, 0x0a]) };
    tracing::info!(result = ?free, "range allocator: is_free_node takes no index from the sentinel up (VICTORY_ALLOC_LOCK)");
    applied += usize::from(free == Patched::Done);
    // SAFETY: as above.
    if unsafe { crate::resolution::matches(base, size, &CALL) } != Patched::Done {
        tracing::warn!("range allocator: the call to +0xbc0380 is not the expected one; the lock fix is left out");
        return applied;
    }
    let Ok(page) = crate::tls::near(base, size) else {
        tracing::warn!("range allocator: no page near the image for the lock stub; the lock fix is left out");
        return applied;
    };
    let code = stub(base);
    let Some(call) = call_to(base, page as usize) else {
        tracing::warn!("range allocator: the lock stub is out of reach; the fix is left out");
        return applied;
    };
    // SAFETY: a fresh page of ours, 4096 bytes, written then made executable.
    unsafe {
        std::ptr::copy_nonoverlapping(code.as_ptr(), page, code.len());
        let mut old = 0;
        VirtualProtect(page as *const _, 4096, PAGE_EXECUTE_READ, &mut old);
        FlushInstructionCache(GetCurrentProcess(), page as *const _, code.len());
    }
    // SAFETY: the caller's promise; the bytes were compared above.
    let done = unsafe { write(base, size, &CALL, &call) };
    tracing::info!(
        result = ?done,
        stub = format_args!("{:#x}", page as usize),
        "range allocator: +0xbc0380 runs under the allocator's lock (VICTORY_ALLOC_LOCK)"
    );
    applied + usize::from(done == Patched::Done)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stub_keeps_the_stack_aligned_and_ends_in_ret() {
        let c = stub(0x1_4000_0000);
        // sub rsp, 0x88: entry rsp is 8 mod 16, so each call sees 16-aligned.
        assert_eq!(&c[..7], &[0x48, 0x81, 0xec, 0x88, 0, 0, 0]);
        assert_eq!((8 + 0x88) % 16, 0);
        assert_eq!(*c.last().unwrap(), 0xc3);
        // The three absolute targets are in it.
        for v in [0x1_4000_0000usize + LOCK, 0x1_4000_0000 + TAKE, 0x1_4000_0000 + TARGET, 0x1_4000_0000 + DROP] {
            let b = (v as u64).to_le_bytes();
            assert!(c.windows(8).any(|w| w == b));
        }
    }

    #[test]
    fn the_call_reaches_the_stub_or_says_no() {
        let base = 0x1_4000_0000usize;
        let c = call_to(base, base + 0x0910_0000).unwrap();
        assert_eq!(c[0], 0xe8);
        let rel = i32::from_le_bytes([c[1], c[2], c[3], c[4]]) as i64;
        assert_eq!((base + CALL.at + 5) as i64 + rel, (base + 0x0910_0000) as i64);
        assert!(call_to(base, base + (3usize << 31)).is_none());
    }
}
