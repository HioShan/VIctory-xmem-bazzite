//! Frames made by AMD's frame generation, presented by a thread of ours
//! (`VICTORY_FRAMEGEN=1` with `VICTORY_FRAMEGEN_DIRECT=1`; Claude Opus 5.5,
//! CGBJ-067). The library's side is [`crate::hostfg::direct`]; why and how
//! are there.
//!
//! [`Host::present_fg_direct`] runs on the thread that presents the title's
//! frame: the frame goes into a slot of ours (`real`, the panel drawn on it),
//! the frame before it is made into the same slot (`made`), the list is sent,
//! and the slot is handed to [`present_thread`]. That thread is the only one
//! that presents while it runs; it is stopped before the swap chain's
//! buffers are made again ([`Direct`]'s drop).
//!
//! Claude Fable 5.2, CGBJ-118: `VICTORY_FRAMEGEN_TIMED=1` ([`timed`]) and
//! `VICTORY_FRAMEGEN_LATENCY` ([`swap_chain_latency`]). In three drives of
//! 04.12.2026 the title presented 38-43 frames a second and the presenting
//! thread showed 31-35 of them, 17-18 % fewer every second: a slot it had not
//! taken when the next was handed over was replaced, and that real frame was
//! never shown.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::{Arc, Condvar};
use std::time::{Duration, Instant};

use super::*;

/// Slots: one being filled, one being shown, one between.
const SLOTS: usize = 3;
/// With [`timed`]: one more, for a second slot waiting for the presenting
/// thread.
const SLOTS_MOST: usize = 4;
/// With [`timed`]: the most lists the presenting thread makes for itself.
const LISTS_MOST: usize = 8;

/// `VICTORY_FRAMEGEN_TIMED=1`: the presenting thread keeps up with the title.
/// Without it (as before CGBJ-118) a slot's made frame came half an interval
/// after the moment the last real frame's present returned, and its real
/// frame half an interval after the made one's present returned, so a slot
/// took the title's interval and the time of two presents; each present
/// first waited for the list used two presents before (one of two) to finish
/// on a card that runs about a frame behind, and could block in the swap
/// chain ([`swap_chain_latency`]). The thread fell behind by that much every
/// frame, until a slot was replaced untaken.
///
/// With it:
/// - a slot's real frame is shown a set time after the title handed the slot
///   over, and its made frame in the middle between that and the real frame
///   before ([`Timed`]): what a present costs no longer adds up;
/// - the thread takes a list of its own that has finished, or makes one
///   more (up to [`LISTS_MOST`]), in place of waiting for one of two;
/// - two slots may wait for it, not one ([`SLOTS_MOST`]), so a slot is
///   replaced only when the thread is two frames behind.
fn timed() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let on = crate::switch::on("VICTORY_FRAMEGEN_TIMED");
        tracing::info!(on, "frame generation (direct): frames shown at times set from the hand-over (VICTORY_FRAMEGEN_TIMED)");
        on
    })
}

/// `VICTORY_FRAMEGEN_LATENCY=<1..16>`: how many presents may wait to be shown
/// before a `Present` blocks. vkd3d-proton keeps that to 3 by itself
/// ("Ensure maximum latency of 3 frames" in the log) and counts presents, of
/// which there are two for each frame of the title's here; the title's
/// frames reach the card about a frame late, so three are often waiting.
/// Its own switch for that, `VKD3D_SWAPCHAIN_LATENCY_FRAMES`, is read when
/// the swap chain is made: set here before that, unless it is set already.
/// (Upstream's own direct frame generation sets 6 the same way,
/// `framegen.rs`.) Without the switch nothing is set.
pub(super) fn swap_chain_latency() {
    const THEIRS: &str = "VKD3D_SWAPCHAIN_LATENCY_FRAMES";
    let Ok(asked) = std::env::var("VICTORY_FRAMEGEN_LATENCY") else {
        return;
    };
    match asked.trim().parse::<u32>() {
        Ok(frames) if (1..=16).contains(&frames) => {
            if let Ok(theirs) = std::env::var(THEIRS) {
                tracing::info!(theirs, "frame generation (direct): {THEIRS} is set already, left as it is");
                return;
            }
            // SAFETY: Windows locks its environment block; nothing keeps a pointer into it.
            unsafe { std::env::set_var(THEIRS, frames.to_string()) };
            tracing::info!(frames, "frame generation (direct): presents that may wait to be shown (VICTORY_FRAMEGEN_LATENCY)");
        }
        _ => tracing::warn!(asked, "VICTORY_FRAMEGEN_LATENCY is not a count from 1 to 16: left alone"),
    }
}

/// From the card having a slot to its real frame's time, over the half
/// interval the made frame stands before it.
const MARGIN: Duration = Duration::from_millis(2);

/// When a slot's two frames are shown with [`timed`]: the real frame
/// [`Timed::delay`] after the title handed the slot over, the made frame in
/// the middle between the real frame before and it. The delay follows what
/// the card needs: the made frame can be shown once the card has the slot
/// (`ready`), and should then stand half an interval before the real one.
struct Timed {
    /// From the hand-over of a slot to the showing of its real frame.
    delay: Duration,
}

/// A slot's times, and whether the made frame comes more than a quarter
/// interval after the middle it was meant for.
struct Times {
    made: Instant,
    real: Instant,
    late: bool,
}

impl Timed {
    const fn new() -> Self {
        Timed { delay: Duration::ZERO }
    }

    /// The times of the slot handed over at `handed` that the card had at
    /// `ready` (now), after a real frame shown at `last_real` and a present
    /// that returned at `last_present`; `interval` is the title's.
    fn plan(
        &mut self,
        handed: Instant,
        ready: Instant,
        last_real: Option<Instant>,
        last_present: Option<Instant>,
        interval: Duration,
    ) -> Times {
        // Up at once by half of what is missing (a made frame that comes
        // late stands right before its real one), down slowly (a shorter
        // delay is only a little less latency).
        let want = ready.saturating_duration_since(handed) + interval / 2 + MARGIN;
        self.delay = if self.delay.is_zero() {
            want
        } else if want > self.delay {
            self.delay + (want - self.delay) / 2
        } else {
            self.delay - (self.delay - want) / 32
        };
        self.delay = self.delay.clamp(interval / 2, interval * 2);
        let real = handed + self.delay;
        // After a long frame the middle is not reached anyway: a made frame
        // three quarters of an interval before its real one at most.
        let gap = match last_real {
            Some(at) if real > at => (real - at).min(interval * 3 / 2),
            _ => interval,
        };
        let middle = real.checked_sub(gap / 2).unwrap_or(real);
        let mut made = middle.max(ready);
        if let Some(any) = last_present {
            made = made.max(any + interval / 4);
        }
        Times {
            made,
            real: real.max(made + interval / 4),
            late: made > middle + interval / 4,
        }
    }
}
/// The swap chain's buffers when frames are presented this way.
pub(super) const BUFFERS_DIRECT: u32 = 3;

/// A slot's textures: the title's frame (`real`) and the frame made between
/// the one before and it (`made`); both rest in `COPY_SOURCE`.
struct Slot {
    real: ID3D12Resource,
    made: ID3D12Resource,
    /// With two planes: the made frame with the interface laid over it
    /// (what is shown); with one, unused.
    made_ui: ID3D12Resource,
}

// SAFETY: D3D12 resources are free-threaded; the slots are only read by
// the presenting thread (copies recorded into its own lists).
unsafe impl Send for Slot {}
unsafe impl Sync for Slot {}

/// The swap chain, moved to the presenting thread (DXGI swap chains may be
/// used from any thread; only that thread presents while it runs).
struct Chain(IDXGISwapChain3);
// SAFETY: as above.
unsafe impl Send for Chain {}

/// A slot handed to the presenting thread: its list's submission, and
/// whether a frame was made.
struct Job {
    slot: usize,
    number: u64,
    made: bool,
    /// The made frame is shown from `made_ui` (two planes), else `made`.
    ui: bool,
    /// When the title's thread handed it over.
    handed: Instant,
}

struct Shared {
    /// Slots handed over and not taken yet, the oldest first: one, replaced
    /// by a newer; with [`timed`] two, the older going for a third.
    job: Mutex<VecDeque<Job>>,
    /// Slots that went from `job` untaken: real frames never shown.
    replaced: AtomicU64,
    moved: Condvar,
    stop: AtomicBool,
    /// The title's running frame interval, nanoseconds, measured on its
    /// thread at every hand-over (never from what the presenting thread
    /// takes: when it skips slots that would feed its own slowness back).
    interval_ns: std::sync::atomic::AtomicU64,
    /// The last hand-over.
    handed: Mutex<Option<Instant>>,
    /// Per slot: the presenting thread holds it (took its job, last copy not
    /// sent yet), and the submission of its last copy out of it. A slot is
    /// written again only when neither the card nor the thread may still
    /// read it. (Claude Opus 5.5, CGBJ-069, after Codex's audit FG-01.)
    held: [AtomicBool; SLOTS_MOST],
    read: [std::sync::atomic::AtomicU64; SLOTS_MOST],
    /// The presenting thread is up (it set this before its loop).
    alive: AtomicBool,
    /// A wait on the card failed or timed out: frame generation stops.
    broken: AtomicBool,
}

/// Frames presented by us: the slots and the presenting thread.
pub(super) struct Direct {
    slots: Arc<Vec<Slot>>,
    /// Lists of the title's side, each with the submission it last ran in.
    lists: Vec<(HostList, u64)>,
    /// Per slot: the submission of the list that last wrote it.
    written: [u64; SLOTS_MOST],
    next: usize,
    size: (u32, u32),
    format: DXGI_FORMAT,
    shared: Arc<Shared>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Drop for Direct {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Release);
        self.shared.moved.notify_all();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// A texture of ours of the swap chain's size and format, in `COPY_SOURCE`.
fn texture(
    device: &ID3D12Device,
    size: (u32, u32),
    format: DXGI_FORMAT,
    flags: D3D12_RESOURCE_FLAGS,
) -> windows::core::Result<ID3D12Resource> {
    let heap = D3D12_HEAP_PROPERTIES {
        Type: D3D12_HEAP_TYPE_DEFAULT,
        ..Default::default()
    };
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Width: u64::from(size.0),
        Height: size.1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: format,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Flags: flags,
        ..Default::default()
    };
    let mut made: Option<ID3D12Resource> = None;
    // SAFETY: plain descriptions; the out pointer is ours.
    unsafe {
        device.CreateCommittedResource(
            &heap,
            D3D12_HEAP_FLAG_NONE,
            &desc,
            D3D12_RESOURCE_STATE_COPY_SOURCE,
            None,
            &mut made,
        )?;
    }
    made.ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))
}

/// Waits until the host's fence reaches `number` (0: nothing to wait for);
/// `false` once the fence fails (the device is gone: `u64::MAX` is what a
/// removed device's fence reads) or after a minute.
///
/// Claude Opus 5.5, CGBJ-075. A frame may take seconds on the card and that
/// is no failure: in a cutscene cutting between two places the title's frames
/// took over two seconds (01.12, an hour in), the old two-second limit took
/// it for a lost device and frame generation stayed off for the rest of the
/// run. The fence is looked at again every two seconds; the event (auto-reset)
/// may be signalled by an earlier wait's registration, which only makes the
/// loop look again.
fn wait_card(host: &Host, number: u64, event: HANDLE) -> bool {
    if number == 0 {
        return true;
    }
    // SAFETY: the host's fence and our event.
    unsafe {
        let mut registered = false;
        for _ in 0..30 {
            let done = host.fence.GetCompletedValue();
            if done == u64::MAX {
                return false;
            }
            if done >= number {
                return true;
            }
            if !registered {
                if host.fence.SetEventOnCompletion(number, event).is_err() {
                    return false;
                }
                registered = true;
            }
            let _ = WaitForSingleObject(event, 2000);
        }
        let done = host.fence.GetCompletedValue();
        done != u64::MAX && done >= number
    }
}

/// Sleeps until `until`, the last half millisecond spun.
fn sleep_until(until: Instant) {
    loop {
        let now = Instant::now();
        if now >= until {
            return;
        }
        let left = until - now;
        if left > Duration::from_micros(1500) {
            std::thread::sleep(left - Duration::from_micros(1000));
        } else if left > Duration::from_micros(500) {
            std::thread::sleep(Duration::from_micros(200));
        } else {
            std::hint::spin_loop();
        }
    }
}

/// Waits until `until`, or until a newer slot is handed over (`true` then).
#[allow(dead_code)]
fn wait_until(shared: &Shared, until: Instant) -> bool {
    let mut job = shared.job.lock().unwrap_or_else(|e| e.into_inner());
    loop {
        if !job.is_empty() || shared.stop.load(Ordering::Acquire) {
            return true;
        }
        let now = Instant::now();
        if now >= until {
            return false;
        }
        job = shared
            .moved
            .wait_timeout(job, until - now)
            .unwrap_or_else(|e| e.into_inner())
            .0;
    }
}

/// The presenting thread: for each slot handed over, the made frame at the
/// midpoint between the last real frame and the next one expected, then the
/// real frame half an interval later; a newer slot cuts a wait short.
fn present_thread(chain: Chain, slots: Arc<Vec<Slot>>, shared: Arc<Shared>) {
    let swap_chain = chain.0;
    let Some(host) = host() else { return };
    let timed = timed();
    // Its lists, each with the submission it last ran in: two, used in
    // turn; with `timed` more are made when none has finished.
    let mut lists: Vec<(HostList, u64)> = (0..2).filter_map(|_| host.new_list().ok()).map(|list| (list, 0)).collect();
    if lists.len() != 2 {
        tracing::warn!("frame generation (direct): no lists for the presenting thread");
        return;
    }
    for (list, _) in &lists {
        list.close();
    }
    let mut which = 0;
    // For the line: microseconds a present waited for a list of its own,
    // microseconds in `Present`, presents, and the lists there are.
    let spent: [std::cell::Cell<u64>; 4] = Default::default();
    spent[3].set(lists.len() as u64);
    // SAFETY: a plain auto-reset event, ours.
    let Ok(event) = (unsafe { CreateEventW(None, false, false, None) }) else {
        return;
    };
    let mut last_real: Option<Instant> = None;
    let mut last_present: Option<Instant> = None;
    let (mut since, mut shown, mut real, mut made) = (Instant::now(), 0u32, 0u32, 0u32);
    let mut show = |source: &ID3D12Resource, slot: usize| -> bool {
        let began = Instant::now();
        if timed {
            // A list whose last run has finished, or one more; with the
            // most there may be, the one that ran longest ago is waited for.
            // SAFETY: the host's fence.
            let done = unsafe { host.fence.GetCompletedValue() };
            which = match lists.iter().position(|(_, flown)| *flown <= done) {
                Some(i) => i,
                None => {
                    let more = if lists.len() < LISTS_MOST { host.new_list().ok() } else { None };
                    match more {
                        Some(list) => {
                            list.close();
                            lists.push((list, 0));
                            spent[3].set(lists.len() as u64);
                            lists.len() - 1
                        }
                        None => (0..lists.len()).min_by_key(|&i| lists[i].1).unwrap_or(0),
                    }
                }
            };
        }
        if !wait_card(host, lists[which].1, event) {
            shared.broken.store(true, Ordering::Release);
            return false;
        }
        spent[0].set(spent[0].get() + began.elapsed().as_micros() as u64);
        let list = &lists[which].0;
        // SAFETY: our swap chain (only this thread presents), our list
        // (finished), our texture in COPY_SOURCE.
        unsafe {
            let index = swap_chain.GetCurrentBackBufferIndex();
            let Ok(back) = swap_chain.GetBuffer::<ID3D12Resource>(index) else {
                return false;
            };
            list.reset();
            list.keep(source);
            list.keep(&back);
            let commands = &list.list;
            commands.ResourceBarrier(&[transition(
                &back,
                D3D12_RESOURCE_STATE_PRESENT,
                D3D12_RESOURCE_STATE_COPY_DEST,
            )]);
            commands.CopyResource(&back, source);
            commands.ResourceBarrier(&[transition(
                &back,
                D3D12_RESOURCE_STATE_COPY_DEST,
                D3D12_RESOURCE_STATE_PRESENT,
            )]);
            list.close();
            let flown = host.execute_own(list);
            lists[which].1 = flown;
            shared.read[slot].fetch_max(flown, Ordering::AcqRel);
            if !timed {
                which ^= 1;
            }
            drop(back);
            let before = Instant::now();
            let presented = swap_chain.Present(0, DXGI_PRESENT(0)).is_ok();
            spent[1].set(spent[1].get() + before.elapsed().as_micros() as u64);
            spent[2].set(spent[2].get() + 1);
            presented
        }
    };
    let mut pace = Timed::new();
    // For the line: made frames that came late, microseconds slots waited
    // for the card after they were taken, slots taken, slots replaced at
    // the last line.
    let (mut late, mut card_us, mut taken_slots, mut replaced_before) = (0u32, 0u64, 0u32, 0u64);
    shared.alive.store(true, Ordering::Release);
    tracing::info!("frame generation (direct): presenting thread started");
    loop {
        let job = {
            let mut job = shared.job.lock().unwrap_or_else(|e| e.into_inner());
            while job.is_empty() && !shared.stop.load(Ordering::Acquire) {
                job = shared.moved.wait(job).unwrap_or_else(|e| e.into_inner());
            }
            if shared.stop.load(Ordering::Acquire) {
                break;
            }
            let taken = job.pop_front();
            // Held from the moment it is taken, under the same lock the
            // title's side picks slots under.
            if let Some(taken) = &taken {
                shared.held[taken.slot].store(true, Ordering::Release);
            }
            taken
        };
        let Some(job) = job else { continue };
        let interval = Duration::from_nanos(shared.interval_ns.load(Ordering::Acquire));
        let took = Instant::now();
        if !wait_card(host, job.number, event) {
            shared.broken.store(true, Ordering::Release);
            shared.held[job.slot].store(false, Ordering::Release);
            break;
        }
        let ready = Instant::now();
        card_us += (ready - took).as_micros() as u64;
        taken_slots += 1;
        let slot = &slots[job.slot];
        // With `timed`: when the real frame of a slot with a made frame is due.
        let mut real_due = None;
        if job.made && timed {
            let times = pace.plan(job.handed, ready, last_real, last_present, interval);
            late += u32::from(times.late);
            sleep_until(times.made);
            if show(if job.ui { &slot.made_ui } else { &slot.made }, job.slot) {
                shown += 1;
                made += 1;
                last_present = Some(Instant::now());
            }
            real_due = Some(times.real);
        } else if job.made {
            // The made frame at the midpoint after the last real one (at once
            // if the card had it ready later than that), and never sooner
            // than a quarter interval after the last present; never dropped
            // for a newer slot, which would leave the pair back to back.
            if let Some(at) = last_real {
                let mut target = at + interval / 2;
                if let Some(any) = last_present {
                    target = target.max(any + interval / 4);
                }
                sleep_until(target);
            }
            if show(if job.ui { &slot.made_ui } else { &slot.made }, job.slot) {
                shown += 1;
                made += 1;
                let at = Instant::now();
                last_present = Some(at);
                // The real frame half an interval after it; a quarter when
                // this slot waited more than two intervals since the title
                // handed it over (behind: catch up without a pair back to
                // back). A newer slot waiting is no sign of that: the card
                // ends each slot after the next one is handed over.
                let behind = at.duration_since(job.handed) > interval * 2;
                sleep_until(at + if behind { interval / 4 } else { interval / 2 });
            }
        }
        if let Some(due) = real_due {
            sleep_until(due);
        }
        if let Some(any) = last_present {
            sleep_until(any + interval / 4);
        }
        let due = Instant::now();
        let real_shown = show(&slot.real, job.slot);
        shared.held[job.slot].store(false, Ordering::Release);
        if real_shown {
            shown += 1;
            real += 1;
            let at = Instant::now();
            // With `timed` the time it was due, not the time its present
            // returned: what a present costs must not move the next frames.
            last_real = Some(if timed { due } else { at });
            last_present = Some(at);
        }
        let seconds = since.elapsed().as_secs_f64();
        if seconds >= 1.0 {
            crate::hostfg::direct::count_shown(shown, real, made, seconds);
            let replaced = shared.replaced.load(Ordering::Relaxed);
            let [list_us, present_us, presents] = [0, 1, 2].map(|i| spent[i].take());
            tracing::info!(
                timed,
                replaced = replaced - replaced_before,
                late,
                delay_ms = crate::two(pace.delay.as_secs_f64() * 1000.0),
                interval_ms = crate::two(interval.as_secs_f64() * 1000.0),
                card_ms = crate::two(card_us as f64 / 1000.0 / f64::from(taken_slots.max(1))),
                list_ms = crate::two(list_us as f64 / 1000.0 / presents.max(1) as f64),
                present_ms = crate::two(present_us as f64 / 1000.0 / presents.max(1) as f64),
                lists = spent[3].get(),
                "frame generation (direct): pace (replaced: real frames handed over and never shown this second; late: \
                 made frames shown over a quarter interval after their time; ms a slot waited for the card, and a \
                 present for a list and in Present)"
            );
            (since, shown, real, made) = (Instant::now(), 0, 0, 0);
            (late, card_us, taken_slots, replaced_before) = (0, 0, 0, replaced);
        }
    }
    for (_, flown) in &lists {
        wait_card(host, *flown, event);
    }
    // SAFETY: our event.
    unsafe {
        let _ = windows::Win32::Foundation::CloseHandle(event);
    }
    tracing::info!("frame generation (direct): presenting thread stopped");
}

impl Direct {
    /// Slots of `size` in `format` and the presenting thread on `swap_chain`.
    pub(super) fn new(
        host: &Host,
        swap_chain: &IDXGISwapChain3,
        size: (u32, u32),
        format: DXGI_FORMAT,
    ) -> windows::core::Result<Direct> {
        let count = if timed() { SLOTS_MOST } else { SLOTS };
        let mut slots = Vec::with_capacity(count);
        for _ in 0..count {
            slots.push(Slot {
                real: texture(&host.device, size, format, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET)?,
                made: texture(&host.device, size, format, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS)?,
                made_ui: texture(&host.device, size, format, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET)?,
            });
        }
        let slots = Arc::new(slots);
        let shared = Arc::new(Shared {
            job: Mutex::new(VecDeque::new()),
            replaced: AtomicU64::new(0),
            moved: Condvar::new(),
            stop: AtomicBool::new(false),
            interval_ns: std::sync::atomic::AtomicU64::new(33_000_000),
            handed: Mutex::new(None),
            held: [const { AtomicBool::new(false) }; SLOTS_MOST],
            read: [const { std::sync::atomic::AtomicU64::new(0) }; SLOTS_MOST],
            alive: AtomicBool::new(false),
            broken: AtomicBool::new(false),
        });
        let thread = {
            let (chain, slots, shared) = (Chain(swap_chain.clone()), slots.clone(), shared.clone());
            std::thread::Builder::new()
                .name("victory-fg-present".into())
                .spawn(move || present_thread(chain, slots, shared))
                .ok()
        };
        if thread.is_none() {
            return Err(windows::core::Error::from(windows::Win32::Foundation::E_FAIL));
        }
        tracing::info!(width = size.0, height = size.1, format = format.0, "frame generation (direct): slots made");
        Ok(Direct {
            slots,
            lists: Vec::new(),
            written: [0; SLOTS_MOST],
            next: 0,
            size,
            format,
            shared,
            thread,
        })
    }

    pub(super) fn fits(&self, size: (u32, u32), format: DXGI_FORMAT) -> bool {
        self.size == size && self.format == format
    }
}

/// The interface plane of a two-plane frame: the texture, its state, and the
/// view formats of the base plane and of it.
pub(super) type Overlay<'a> = (&'a ID3D12Resource, D3D12_RESOURCE_STATES, DXGI_FORMAT, DXGI_FORMAT);

const COMPOSE_BASE: usize = 64;

/// Set once frame generation presented by us gave up for the run (a wait on
/// the card failed): frames are presented as before.
pub(super) static DIRECT_OFF: AtomicBool = AtomicBool::new(false);

impl Host {
    /// Presents the title's `texture` (in `state`, left in it) through
    /// [`Direct`]: into a slot, the frame before made, handed to the
    /// presenting thread. With an `overlay` (the interface plane) the frame
    /// is made from the base plane alone and the interface laid over both
    /// frames. `false` if it could not (presented as before then).
    pub(super) fn present_fg_direct(
        &self,
        p: &mut Presenter,
        texture: &ID3D12Resource,
        state: D3D12_RESOURCE_STATES,
        overlay: Option<Overlay<'_>>,
        size: (u32, u32),
        format: DXGI_FORMAT,
    ) -> bool {
        if DIRECT_OFF.load(Ordering::Acquire) || (overlay.is_some() && p.composer.is_none()) {
            return false;
        }
        if p.fg_direct.as_ref().is_some_and(|d| !d.fits(size, format)) {
            p.fg_direct = None;
        }
        if p.fg_direct.is_none() {
            match Direct::new(self, &p.swap_chain, size, format) {
                Ok(d) => p.fg_direct = Some(d),
                Err(e) => {
                    static ONCE: std::sync::Once = std::sync::Once::new();
                    ONCE.call_once(|| tracing::warn!(error = %e, "frame generation (direct): no slots; presented as before"));
                    return false;
                }
            }
        }
        if p.fg_direct.as_ref().is_some_and(|d| d.shared.broken.load(Ordering::Acquire)) {
            static ONCE: std::sync::Once = std::sync::Once::new();
            ONCE.call_once(|| tracing::warn!("frame generation (direct): a wait on the card failed; presented as before from now on"));
            p.fg_direct = None;
            DIRECT_OFF.store(true, Ordering::Release);
            return false;
        }
        let Some(direct) = p.fg_direct.as_mut() else { return false };
        // A slot neither the presenting thread holds nor the card may still
        // read (its last copy out and its last writing list, which also wrote
        // its composer views, have run).
        let count = direct.slots.len();
        let free = {
            let pending = direct.shared.job.lock().unwrap_or_else(|e| e.into_inner());
            // Not held by the presenting thread, and not the slot of a job
            // handed over and not taken yet (even one that is replaced below).
            (0..count)
                .map(|i| (direct.next + i) % count)
                .find(|&i| {
                    !direct.shared.held[i].load(Ordering::Acquire)
                        && pending.iter().all(|j| j.slot != i)
                })
        };
        let Some(slot) = free else {
            // All held: show this frame without a made one, as before.
            return false;
        };
        direct.next = (slot + 1) % count;
        for number in [direct.shared.read[slot].load(Ordering::Acquire), direct.written[slot]] {
            if !crate::host::wait_submission_ok(number) {
                direct.shared.broken.store(true, Ordering::Release);
                return false;
            }
        }
        // A list whose last run has finished, or a new one.
        // SAFETY: the host's fence.
        let done = unsafe { self.fence.GetCompletedValue() };
        let index = match direct.lists.iter().position(|(_, ran)| *ran <= done) {
            Some(i) => i,
            None => {
                let Ok(list) = self.new_list() else { return false };
                list.close();
                direct.lists.push((list, 0));
                direct.lists.len() - 1
            }
        };
        let copy = &direct.lists[index].0;
        copy.reset();
        let textures = &direct.slots[slot];
        let (real, made, made_ui) = (&textures.real, &textures.made, &textures.made_ui);
        let frame = crate::hostfg::direct::take_frame();
        let made_one;
        let mut made_ui_ok = true;
        const READ: D3D12_RESOURCE_STATES = D3D12_RESOURCE_STATES(
            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE.0 | D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE.0,
        );
        // SAFETY: an open list of ours; live textures in the states named.
        unsafe {
            for t in [texture, real, made, made_ui] {
                copy.keep(t);
            }
            let list = &copy.list;
            match overlay {
                Some((over, over_state, base_fmt, over_fmt)) => {
                    copy.keep(over);
                    // The base plane is read by the composer and the
                    // library; the interface by the composer.
                    let mut pre = vec![
                        transition(real, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_RENDER_TARGET),
                        transition(made, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_UNORDERED_ACCESS),
                    ];
                    if state != READ {
                        pre.push(transition(texture, state, READ));
                    }
                    if over_state != D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE {
                        pre.push(transition(over, over_state, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE));
                    }
                    list.ResourceBarrier(&pre);
                    let Some(composer) = p.composer.as_mut() else { return false };
                    if composer
                        .record(self, COMPOSE_BASE + 2 * slot, list, [(texture, base_fmt), (over, over_fmt)], real, size, (0, 0, size.0, size.1))
                        .is_err()
                    {
                        copy.close();
                        return false;
                    }
                    made_one = crate::hostfg::direct::record(list, texture, made, size, frame);
                    let mut mid = vec![
                        transition(real, D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_COPY_DEST),
                        transition(made, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE),
                    ];
                    if made_one {
                        mid.push(transition(made_ui, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_RENDER_TARGET));
                    }
                    list.ResourceBarrier(&mid);
                    if made_one {
                        let made_fmt = crate::compose::view(&made.GetDesc()).unwrap_or(base_fmt);
                        let laid = composer.record(
                            self,
                            COMPOSE_BASE + 2 * slot + 1,
                            list,
                            [(made, made_fmt), (over, over_fmt)],
                            made_ui,
                            size,
                            (0, 0, size.0, size.1),
                        );
                        list.ResourceBarrier(&[transition(
                            made_ui,
                            D3D12_RESOURCE_STATE_RENDER_TARGET,
                            D3D12_RESOURCE_STATE_COPY_DEST,
                        )]);
                        if laid.is_ok() {
                            p.panel.draw(self, copy, made_ui, size, size, format);
                        } else {
                            // The made frame without its interface is not shown.
                            made_ui_ok = false;
                        }
                    }
                    p.panel.draw(self, copy, real, size, size, format);
                    let mut post = vec![
                        transition(real, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COPY_SOURCE),
                        transition(made, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE, D3D12_RESOURCE_STATE_COPY_SOURCE),
                    ];
                    if made_one {
                        post.push(transition(made_ui, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COPY_SOURCE));
                    }
                    if state != READ {
                        post.push(transition(texture, READ, state));
                    }
                    if over_state != D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE {
                        post.push(transition(over, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE, over_state));
                    }
                    copy.list.ResourceBarrier(&post);
                }
                None => {
                    let mut pre = vec![transition(
                        real,
                        D3D12_RESOURCE_STATE_COPY_SOURCE,
                        D3D12_RESOURCE_STATE_COPY_DEST,
                    )];
                    if state != D3D12_RESOURCE_STATE_COPY_SOURCE {
                        pre.push(transition(texture, state, D3D12_RESOURCE_STATE_COPY_SOURCE));
                    }
                    list.ResourceBarrier(&pre);
                    list.CopyResource(real, texture);
                    if state != D3D12_RESOURCE_STATE_COPY_SOURCE {
                        list.ResourceBarrier(&[transition(texture, D3D12_RESOURCE_STATE_COPY_SOURCE, state)]);
                    }
                    // The panel goes on the frame (the made one carries it too).
                    p.panel.draw(self, copy, real, size, size, format);
                    copy.list.ResourceBarrier(&[
                        transition(real, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE),
                        transition(made, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_UNORDERED_ACCESS),
                    ]);
                    made_one = crate::hostfg::direct::record(&copy.list, real, made, size, frame);
                    copy.list.ResourceBarrier(&[
                        transition(real, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE, D3D12_RESOURCE_STATE_COPY_SOURCE),
                        transition(made, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE),
                    ]);
                }
            }
        }
        copy.close();
        let number = self.execute_own(copy);
        direct.lists[index].1 = number;
        direct.written[slot] = number;
        if made_one {
            crate::hostfg::direct::generated(frame, number);
        }
        let now = Instant::now();
        {
            let mut handed = direct.shared.handed.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(before) = *handed {
                let between = now - before;
                if between < Duration::from_millis(250) {
                    let old = Duration::from_nanos(direct.shared.interval_ns.load(Ordering::Acquire));
                    let new = old.mul_f64(0.85) + between.mul_f64(0.15);
                    direct.shared.interval_ns.store(new.as_nanos() as u64, Ordering::Release);
                }
            }
            *handed = Some(now);
        }
        {
            let mut waiting = direct.shared.job.lock().unwrap_or_else(|e| e.into_inner());
            // One slot waits for the presenting thread, two with `timed`:
            // the oldest goes for the new one, its real frame never shown.
            let most = if count > SLOTS { 2 } else { 1 };
            while waiting.len() >= most {
                waiting.pop_front();
                direct.shared.replaced.fetch_add(1, Ordering::Relaxed);
            }
            waiting.push_back(Job {
                slot,
                number,
                made: made_one && made_ui_ok,
                ui: overlay.is_some(),
                handed: now,
            });
        }
        direct.shared.moved.notify_all();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the presenting thread did with a drive: slots replaced untaken,
    /// and for each slot shown its number and when its made and real frames
    /// were presented, milliseconds.
    struct Drive {
        replaced: usize,
        shown: Vec<(usize, f64, f64)>,
    }

    /// The presenting thread's loop without a card, over the title's
    /// hand-overs at `hands` (milliseconds): slot `n` is ready `card(n)` ms
    /// after its hand-over, a present takes `present` ms, the title's
    /// interval is `interval` ms. `timed`: the times of [`Timed`], two slots
    /// may wait; else the arithmetic of the way before CGBJ-118 (the made
    /// frame half an interval after the last real frame's present returned,
    /// the real one half an interval after the made one's returned), one
    /// slot waits.
    fn drive(hands: &[f64], card: impl Fn(usize) -> f64, present: f64, interval: f64, timed: bool) -> Drive {
        let base = Instant::now();
        let at = |ms: f64| base + Duration::from_secs_f64(ms / 1000.0);
        let ms = |t: Instant| (t - base).as_secs_f64() * 1000.0;
        let every = Duration::from_secs_f64(interval / 1000.0);
        let most = if timed { 2 } else { 1 };
        let mut pace = Timed::new();
        let mut waiting = VecDeque::new();
        let (mut next, mut replaced, mut free) = (0, 0, 0.0f64);
        let (mut last_real, mut last_present): (Option<f64>, Option<f64>) = (None, None);
        let mut shown = Vec::new();
        loop {
            if waiting.is_empty() {
                let Some(&handed) = hands.get(next) else { break };
                free = free.max(handed);
            }
            // What was handed over while the thread was busy.
            while next < hands.len() && hands[next] <= free {
                if waiting.len() == most {
                    waiting.pop_front();
                    replaced += 1;
                }
                waiting.push_back(next);
                next += 1;
            }
            let Some(n) = waiting.pop_front() else { break };
            let ready = free.max(hands[n] + card(n));
            let (made, real);
            if timed {
                let times = pace.plan(at(hands[n]), at(ready), last_real.map(at), last_present.map(at), every);
                made = ms(times.made);
                real = ms(times.real).max(made + present + interval / 4.0);
                last_real = Some(real);
            } else {
                let mut target = ready;
                if let Some(before) = last_real {
                    target = target.max(before + interval / 2.0);
                    if let Some(any) = last_present {
                        target = target.max(any + interval / 4.0);
                    }
                }
                made = target;
                let returned = made + present;
                let behind = returned - hands[n] > 2.0 * interval;
                real = returned + if behind { interval / 4.0 } else { interval / 2.0 };
                last_real = Some(real + present);
            }
            last_present = Some(real + present);
            free = real + present;
            shown.push((n, made, real));
        }
        Drive { replaced, shown }
    }

    const INTERVAL: f64 = 25.0;

    /// 1000 frames 25 ms apart, each up to 5 ms early or late.
    fn uneven() -> Vec<f64> {
        (0..1000).map(|n| 100.0 + n as f64 * INTERVAL + ((n * 7919) % 11) as f64 - 5.0).collect()
    }

    /// The way before CGBJ-118 lost the frames the drives of 04.12.2026
    /// show lost (17-18 % of the title's frames): a present that takes
    /// 2.5 ms makes a slot take 30 ms where the title hands one over every
    /// 25. With the times set from the hand-over none is lost.
    #[test]
    fn what_two_presents_cost_no_longer_adds_up() {
        let hands: Vec<f64> = (0..1000).map(|n| n as f64 * INTERVAL).collect();
        let before = drive(&hands, |_| 10.0, 2.5, INTERVAL, false);
        assert!((120..=220).contains(&before.replaced), "the old way: {} replaced", before.replaced);
        let now = drive(&hands, |_| 10.0, 2.5, INTERVAL, true);
        assert_eq!(now.replaced, 0);
        assert_eq!(now.shown.len(), hands.len());
    }

    /// Uneven frames, a card about a frame behind, presents that take
    /// 2.5 ms: every frame is shown, the real frames as far apart as the
    /// title's, each no more than two intervals after its hand-over, and
    /// nine made frames in ten within an eighth of an interval of the middle
    /// between their two real ones.
    #[test]
    fn every_frame_is_shown_at_the_titles_pace() {
        let hands = uneven();
        let now = drive(&hands, |n| 18.0 + ((n * 31) % 9) as f64, 2.5, INTERVAL, true);
        assert_eq!(now.replaced, 0);
        assert_eq!(now.shown.len(), hands.len());
        let mut off_middle = Vec::new();
        for pair in now.shown.windows(2) {
            let ((before, _, real_before), (n, made, real)) = (pair[0], pair[1]);
            assert!(made > real_before && real > made, "slot {n}: the frames are out of order");
            assert!(real - hands[n] <= 2.0 * INTERVAL + 0.5, "slot {n}: shown {} ms after its hand-over", real - hands[n]);
            let apart = (real - real_before) - (hands[n] - hands[before]);
            assert!(apart.abs() <= INTERVAL / 4.0, "slot {n}: {apart} ms off the title's pace");
            off_middle.push((made - (real_before + real) / 2.0).abs());
        }
        off_middle.sort_by(f64::total_cmp);
        assert!(off_middle[off_middle.len() * 9 / 10] <= INTERVAL / 8.0);
        // The way before lost more than a tenth of these too.
        let before = drive(&hands, |n| 18.0 + ((n * 31) % 9) as f64, 2.5, INTERVAL, false);
        assert!(before.replaced > hands.len() / 10, "the old way: {} replaced", before.replaced);
    }

    /// A card one and a half frames behind, and presents that block for
    /// 6 ms: the frames come later, none is replaced.
    #[test]
    fn a_slow_card_or_a_slow_present_loses_no_frame() {
        let hands: Vec<f64> = (0..1000).map(|n| n as f64 * INTERVAL).collect();
        let slow_card = drive(&hands, |_| 35.0, 1.0, INTERVAL, true);
        assert_eq!(slow_card.replaced, 0);
        assert!(slow_card.shown.iter().all(|&(n, _, real)| real - hands[n] <= 2.0 * INTERVAL + 0.5));
        let slow_present = drive(&hands, |_| 20.0, 6.0, INTERVAL, true);
        assert_eq!(slow_present.replaced, 0);
        // Long frames among short ones.
        let mut at = 0.0;
        let long: Vec<f64> = (0..1000)
            .map(|n| {
                let handed = at;
                at += if n % 40 == 39 { 70.0 } else { 25.0 + ((n * 7919) % 7) as f64 - 3.0 };
                handed
            })
            .collect();
        assert_eq!(drive(&long, |_| 20.0, 1.0, INTERVAL, true).replaced, 0);
    }

    /// The delay goes up at once when the card has a slot too late for its
    /// made frame, comes down slowly, and stays between half an interval
    /// and two; a made frame the card has too late is counted late and still
    /// stands a quarter interval before its real one.
    #[test]
    fn the_delay_follows_the_card() {
        let base = Instant::now();
        // Microseconds, so that the times are exact.
        let at = |us: u64| base + Duration::from_micros(us);
        let every = Duration::from_millis(25);
        let mut pace = Timed::new();
        // The card has the slot 10 ms after the hand-over: 10 + 12.5 + 2.
        let times = pace.plan(at(1_000_000), at(1_010_000), None, None, every);
        assert_eq!(pace.delay, Duration::from_micros(24_500));
        assert_eq!(times.real, at(1_024_500));
        assert_eq!(times.made, at(1_012_000));
        assert!(!times.late);
        // 30 ms after it: half of the 20 ms missing at once.
        let times = pace.plan(at(1_025_000), at(1_055_000), Some(at(1_024_500)), Some(at(1_025_000)), every);
        assert_eq!(pace.delay, Duration::from_micros(34_500));
        assert_eq!(times.made, at(1_055_000));
        assert_eq!(times.real, at(1_061_250));
        assert!(times.late);
        // 10 ms again: down by a thirty-second of the difference.
        pace.plan(at(1_050_000), at(1_060_000), Some(at(1_061_250)), Some(at(1_062_000)), every);
        assert_eq!(pace.delay, Duration::from_micros(34_500) - Duration::from_micros(10_000) / 32);
        // A card three frames behind: two intervals at most.
        for n in 0..20u64 {
            let handed = 2_000_000 + n * 25_000;
            pace.plan(at(handed), at(handed + 80_000), None, None, every);
        }
        assert_eq!(pace.delay, every * 2);
    }
}
