//! A walk of another thread's stack that cannot take the process down.
//! (CGBJ-116)
//!
//! `stacks::frames_of` suspends a thread, reads its context and unwinds
//! it. Two things can go wrong, and with a profile that samples 32 threads
//! a hundred times a second for minutes they do:
//!
//! - The context is not always one the unwind data describes (a thread
//!   stopped inside the system-call dispatcher has registers of two
//!   moments; code without unwind data is taken for a leaf). The unwinder
//!   then follows a frame register that holds anything, and reads there:
//!   an access violation in the thread that walks, which ends the process
//!   (the first `profile-probe` on the PC ended so in its first second).
//!   [`guarded`] runs the walk so that such a fault ends the walk only: a
//!   vectored handler, first in line, puts back the context captured
//!   before the walk, and the frames found until then are kept.
//! - The unwinder takes the lock of the dynamic function tables for an
//!   address outside every image. A thread suspended while it holds that
//!   lock would stop the walk for good, and stay suspended itself.
//!   [`hold`] and [`resume`] bracket each suspension, and a watch thread
//!   resumes a thread held for a second: it then lets the lock go, and the
//!   walk goes on (over a stack that moves; see above).

use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, Once, OnceLock};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::System::Diagnostics::Debug::{
    AddVectoredExceptionHandler, CONTEXT, EXCEPTION_POINTERS, RtlCaptureContext,
};
use windows_sys::Win32::System::Threading::{GetCurrentThreadId, ResumeThread};

use crate::crash::Aligned16;

const EXCEPTION_CONTINUE_EXECUTION: i32 = -1;
const EXCEPTION_CONTINUE_SEARCH: i32 = 0;
/// What a read of memory that is not there, or is a stack's guard, raises.
const ACCESS_VIOLATION: i32 = 0xC000_0005_u32 as i32;
const IN_PAGE_ERROR: i32 = 0xC000_0006_u32 as i32;
const GUARD_PAGE: i32 = 0x8000_0001_u32 as i32;
/// How long a thread may stay suspended by a walk before the watch
/// resumes it: a walk takes a tenth of a millisecond.
const STUCK: Duration = Duration::from_secs(1);

/// The thread that walks now (its id), the context to go back to if it
/// faults, and whether it did.
static WALKER: AtomicU32 = AtomicU32::new(0);
static SAVED: AtomicPtr<CONTEXT> = AtomicPtr::new(null_mut());
static FAULTED: AtomicBool = AtomicBool::new(false);
/// Walks cut short by a fault, and threads the watch resumed, so far.
static FAULTS: AtomicU64 = AtomicU64::new(0);
static UNSTUCK: AtomicU64 = AtomicU64::new(0);
/// The thread a walk holds suspended, and since when (ms of [`now_ms`]).
static HELD: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
static HELD_AT: AtomicU64 = AtomicU64::new(0);
static EPOCH: OnceLock<Instant> = OnceLock::new();

fn now_ms() -> u64 {
    EPOCH.get().map_or(0, |e| e.elapsed().as_millis() as u64)
}

/// Installs the handler and starts the watch, once. Before the first
/// walk, and not from inside one: both allocate, and a suspended thread
/// may hold the heap.
pub(crate) fn ready() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        EPOCH.get_or_init(Instant::now);
        // SAFETY: the handler reads the exception it is given and statics.
        // First in line: the title's own handlers need not see a fault of
        // the walk, and report it as a crash.
        unsafe { AddVectoredExceptionHandler(1, Some(on_fault)) };
        std::thread::spawn(|| {
            loop {
                std::thread::sleep(STUCK / 4);
                let held = HELD.load(Relaxed);
                if !held.is_null()
                    && now_ms().saturating_sub(HELD_AT.load(Relaxed)) >= STUCK.as_millis() as u64
                    && HELD
                        .compare_exchange(held, null_mut(), Relaxed, Relaxed)
                        .is_ok()
                {
                    // SAFETY: a thread handle the walker keeps open; taken
                    // out of `HELD`, so the walker does not resume it too.
                    unsafe { ResumeThread(held) };
                    UNSTUCK.fetch_add(1, Relaxed);
                    eprintln!(
                        "VIctory: a stack walk held a thread for a second; the thread goes on"
                    );
                }
            }
        });
    });
}

/// `thread` was suspended for a walk.
pub(crate) fn hold(thread: HANDLE) {
    HELD_AT.store(now_ms(), Relaxed);
    HELD.store(thread, Relaxed);
}

/// Resumes `thread` after its walk, unless the watch already has.
pub(crate) fn resume(thread: HANDLE) {
    if HELD.swap(null_mut(), Relaxed) == thread {
        // SAFETY: suspended by the caller, and not resumed by the watch.
        unsafe { ResumeThread(thread) };
    }
}

/// Walks cut short by a fault, and threads the watch resumed, so far.
pub fn walk_faults() -> (u64, u64) {
    (FAULTS.load(Relaxed), UNSTUCK.load(Relaxed))
}

unsafe extern "system" fn on_fault(info: *mut EXCEPTION_POINTERS) -> i32 {
    let saved = SAVED.load(Relaxed);
    // SAFETY: a plain query.
    if saved.is_null() || unsafe { GetCurrentThreadId() } != WALKER.load(Relaxed) {
        return EXCEPTION_CONTINUE_SEARCH;
    }
    // SAFETY: the system passes the exception being dispatched.
    let code = unsafe { (*(*info).ExceptionRecord).ExceptionCode };
    if !matches!(code, ACCESS_VIOLATION | IN_PAGE_ERROR | GUARD_PAGE) {
        return EXCEPTION_CONTINUE_SEARCH;
    }
    FAULTED.store(true, Relaxed);
    FAULTS.fetch_add(1, Relaxed);
    // SAFETY: `saved` is the walker's own captured context, alive until
    // `twice` returns, and this is the walker; the record is ours to change.
    unsafe { std::ptr::copy_nonoverlapping(saved, (*info).ContextRecord, 1) };
    EXCEPTION_CONTINUE_EXECUTION
}

/// Runs `walk`. `false` if it read memory that is not there (what it had
/// done until then stays done), or if another thread walks right now
/// (nothing is run: that thread may be the one suspended).
pub(crate) fn guarded(walk: &mut dyn FnMut()) -> bool {
    static ONE: Mutex<()> = Mutex::new(());
    let Ok(_one) = ONE.try_lock() else {
        return false;
    };
    // SAFETY: a plain query.
    WALKER.store(unsafe { GetCurrentThreadId() }, Relaxed);
    // SAFETY: the only walker, by the lock.
    let whole = unsafe { twice(walk) };
    WALKER.store(0, Relaxed);
    whole
}

/// The capture below returns twice: once when called, and once more if
/// `walk` faults and the handler puts the captured context back. Nothing
/// set after the capture is read on the second way out but the statics.
///
/// # Safety
/// One caller at a time.
#[inline(never)]
unsafe fn twice(walk: &mut dyn FnMut()) -> bool {
    // SAFETY: zeroed is a valid CONTEXT.
    let mut saved = Aligned16(unsafe { std::mem::zeroed() });
    FAULTED.store(false, Relaxed);
    SAVED.store(&raw mut saved.0, Relaxed);
    // SAFETY: writes the context given.
    unsafe { RtlCaptureContext(&raw mut saved.0) };
    if FAULTED.load(Relaxed) {
        SAVED.store(null_mut(), Relaxed);
        return false;
    }
    walk();
    SAVED.store(null_mut(), Relaxed);
    true
}

/// Tries the guard itself: a walk that reads address 8 must end as cut
/// short, a walk that reads nothing as whole. For `victory profile-probe`.
pub fn walk_guard_holds() -> bool {
    ready();
    let before = FAULTS.load(Relaxed);
    let mut read = 0u64;
    let cut = !guarded(&mut || {
        // SAFETY: not safe at all: the fault is the point.
        read = unsafe { std::ptr::read_volatile(std::hint::black_box(8usize) as *const u64) };
    });
    let whole = guarded(&mut || {});
    cut && whole && FAULTS.load(Relaxed) == before + 1 && read == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_walk_that_faults_is_cut_short_and_the_next_is_whole() {
        assert!(walk_guard_holds());
        assert!(walk_guard_holds());
    }

    #[test]
    fn a_thread_held_is_resumed_once() {
        ready();
        // No thread behind the handle: `resume` must not touch one that the
        // watch took, and must clear the one it finds.
        let thread = 0x1234usize as HANDLE;
        HELD.store(thread, Relaxed);
        assert_eq!(HELD.swap(null_mut(), Relaxed), thread);
        resume(thread);
        assert!(HELD.load(Relaxed).is_null());
    }
}
