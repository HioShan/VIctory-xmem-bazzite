//! `victory profile-probe`: the sampling profile (`VICTORY_PROFILE`) tried
//! on this host without a title: threads of its own that run, sleep, make
//! system calls one after another and wait, as many as a profile samples
//! at once, until the profile's time is up. What it wrote is then read by
//! whoever asked. First the guard of the stack walks is tried by itself
//! (a walk made to fault must end as cut short, not end the process), and
//! a crash is reported as a run's would be. (CGBJ-116)

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};

/// Threads that run all the time, that sleep a millisecond at a time,
/// that yield over and over (a system call each time: where a suspended
/// thread's context is least sure), and that wait for a signal that comes
/// at the end: 32 together, a profile's round.
const RUNNING: usize = 8;
const NAPPING: usize = 4;
const CALLING: usize = 8;
const WAITING: usize = 12;

/// Work with a name of its own in a stack, and a caller's.
#[inline(never)]
fn probe_spin(done: &AtomicBool) -> u64 {
    let mut x = 0x9e37_79b9_7f4a_7c15u64;
    while !done.load(Relaxed) {
        for _ in 0..4096 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
        }
        x = std::hint::black_box(x);
    }
    x
}

#[inline(never)]
fn probe_nap(done: &AtomicBool) {
    while !done.load(Relaxed) {
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[inline(never)]
fn probe_call(done: &AtomicBool) {
    while !done.load(Relaxed) {
        std::thread::yield_now();
    }
}

pub fn run() -> Result<()> {
    victory_loader::report_crashes();
    let guard = victory_loader::walk_guard_holds();
    println!(
        "profile-probe: a stack walk made to fault ends as {}",
        if guard {
            "cut short: the guard holds"
        } else {
            "it should not"
        }
    );
    anyhow::ensure!(
        guard,
        "the guard of the stack walks does not hold on this host"
    );
    let spec = std::env::var("VICTORY_PROFILE")
        .context("set VICTORY_PROFILE=<from s>,<to s>,<every ms>,<file>")?;
    let to = spec
        .split(',')
        .nth(1)
        .and_then(|s| s.trim().parse::<f64>().ok())
        .filter(|s| (0.0..=600.0).contains(s))
        .context("VICTORY_PROFILE: <from s>,<to s>,<every ms>,<file>")?;
    let start = Instant::now();
    let done = Arc::new(AtomicBool::new(false));
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let mut threads = Vec::new();
    let mut spawn = |name: String, work: Box<dyn FnOnce() + Send>| -> Result<()> {
        threads.push(std::thread::Builder::new().name(name).spawn(work)?);
        Ok(())
    };
    for i in 0..RUNNING {
        let done = done.clone();
        spawn(
            format!("probe-run-{i}"),
            Box::new(move || {
                std::hint::black_box(probe_spin(&done));
            }),
        )?;
    }
    for i in 0..NAPPING {
        let done = done.clone();
        spawn(format!("probe-nap-{i}"), Box::new(move || probe_nap(&done)))?;
    }
    for i in 0..CALLING {
        let done = done.clone();
        spawn(
            format!("probe-call-{i}"),
            Box::new(move || probe_call(&done)),
        )?;
    }
    for i in 0..WAITING {
        let gate = gate.clone();
        spawn(
            format!("probe-wait-{i}"),
            Box::new(move || {
                let (open, signal) = &*gate;
                let mut open = open.lock().unwrap();
                while !*open {
                    open = signal.wait(open).unwrap();
                }
            }),
        )?;
    }
    victory_loader::profile_on_schedule(|| 0, victory_hle::frame_mark);
    // The profile's own thread says when it is done; a second more for it.
    std::thread::sleep(Duration::from_secs_f64(to + 1.0).saturating_sub(start.elapsed()));
    done.store(true, Relaxed);
    *gate.0.lock().unwrap() = true;
    gate.1.notify_all();
    for t in threads {
        let _ = t.join();
    }
    let (cut, resumed) = victory_loader::walk_faults();
    println!(
        "profile-probe: {RUNNING} running, {NAPPING} napping, {CALLING} calling, {WAITING} waiting threads for {:.1} s; walks cut short {} (one of them the guard's own trial), threads resumed by the watch {resumed}",
        start.elapsed().as_secs_f64(),
        cut
    );
    Ok(())
}

/// `victory frame-blocks-probe <the title's executable>`: the change of
/// `VICTORY_FRAME_BLOCKS` tried on the file as a run makes it on the image,
/// with the count the switch asks for (96 without it). The title is not
/// run and the file is not written. (CGBJ-117)
pub fn frame_blocks(file: &std::path::Path) -> Result<()> {
    let count = victory_loader::frame_blocks::asked().unwrap_or(96);
    let bytes = std::fs::read(file).with_context(|| format!("cannot read {}", file.display()))?;
    match victory_loader::frame_blocks::try_on_file(&bytes, count) {
        Ok(what) => {
            println!("frame-blocks-probe: {what}");
            Ok(())
        }
        Err(why) => anyhow::bail!("frame-blocks-probe: not patched: {why}"),
    }
}
