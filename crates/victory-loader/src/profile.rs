//! Where the process's time goes: `VICTORY_PROFILE=<from>,<to>,<ms>,<file>`
//! samples the stacks of the busiest threads every `<ms>` milliseconds
//! between two times (seconds, as `VICTORY_STACKS`), and writes them to
//! `<file>` as they are taken (several of them, one after another, with `;`
//! between). A thread that waits is sampled like one that runs: its top
//! frame says which (`ntdll`'s system calls). In every build (CGBJ-116; it
//! was in builds with diagnostics only, and wrote the stacks counted at the
//! end, which a title that ends first never reached).
//!
//! The file, a line each, what repeats named once by a number:
//! - `profile 2 <from s> <to s> <every us>`: the first line;
//! - `t <thread> <start> <name>`: a thread, before its first sample;
//! - `f <frame> <module+rva>`: an address, before its first use;
//! - `k <chain> <frame>;<frame>;...`: the callers of a sample's innermost
//!   frame, the nearest first, before the chain's first use;
//! - `r <us> <frames> <at us> <phase> <thread>:<frame>:<chain> ...`: a
//!   round of samples: the clock of the frame mark, the frames presented so
//!   far and the clock at the last present (so each frame's length from
//!   present to present can be told, and the samples that fell in it), what
//!   the caller's function says of the frame at that moment (0 in a build
//!   without diagnostics), and each sampled thread's innermost frame and
//!   its callers;
//! - `c <us> <thread>:<us of processor time since the last such line> ...`:
//!   every second, the threads that ran;
//! - `end <rounds> <walks cut short> <threads resumed by the watch>`: the
//!   last line of a profile that reached its end (the two counts are
//!   `walk`'s: a stack walk that read memory that is not there keeps the
//!   frames it had; a thread held suspended for a second is let go).

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::fmt::Write as _;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Write;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, HANDLE};
use windows_sys::Win32::System::Threading::{
    GetThreadTimes, OpenThread, THREAD_GET_CONTEXT, THREAD_QUERY_INFORMATION, THREAD_SUSPEND_RESUME,
};

use crate::crash::locate;
use crate::stacks::{frames_of, name_of, other_threads, start_of};

/// The threads sampled: those that ran most since they were last chosen.
const BUSIEST: usize = 32;
/// How often they are chosen anew, and what was written goes to the file.
const CHOOSE: Duration = Duration::from_secs(1);

/// What `VICTORY_PROFILE` says: from, to, every, the file.
fn asked(list: &str) -> Option<(Duration, Duration, Duration, String)> {
    let mut parts = list.splitn(4, ',');
    let mut seconds = || parts.next()?.trim().parse::<f64>().ok();
    let (from, to, ms) = (seconds()?, seconds()?, seconds()?);
    let of = |s: f64| Duration::try_from_secs_f64(s).ok();
    let file = parts.next()?.trim().to_string();
    Some((of(from)?, of(to)?, of(ms / 1000.0)?, file))
        .filter(|(a, b, ms, f)| a < b && !ms.is_zero() && !f.is_empty())
}

struct Thread {
    handle: HANDLE,
    /// Its processor time when last chosen, 100 ns.
    last: u64,
    /// Whether its `t` line is written.
    told: bool,
}

fn cpu(thread: HANDLE) -> u64 {
    // SAFETY: zeroed is a valid FILETIME, and the calls write them.
    let mut t: [FILETIME; 4] = unsafe { std::mem::zeroed() };
    let [a, b, c, d] = &mut t;
    // SAFETY: an open thread; the pointers are to the structures above.
    unsafe { GetThreadTimes(thread, a, b, c, d) };
    let of = |f: &FILETIME| u64::from(f.dwHighDateTime) << 32 | u64::from(f.dwLowDateTime);
    of(&t[2]) + of(&t[3])
}

/// Reads `VICTORY_PROFILE` and, if set, starts the thread that samples.
/// `phase` is asked at each round, and `mark` (the frames presented so far,
/// the microseconds at the last one, the same clock now): both are written
/// with the round.
pub fn profile_on_schedule(phase: fn() -> u32, mark: fn() -> (u64, u64, u64)) {
    let Ok(list) = std::env::var("VICTORY_PROFILE") else {
        return;
    };
    let start = Instant::now();
    let all: Vec<_> = list.split(';').filter_map(asked).collect();
    std::thread::spawn(move || {
        for one in all {
            let file = one.3.clone();
            match profile(one, start, phase, mark) {
                Ok(rounds) => eprintln!("VIctory: the profile is in {file}: {rounds} rounds"),
                Err(e) => eprintln!("VIctory: the profile was not written whole: {e}"),
            }
        }
    });
}

/// Numbers for what repeats, from 1 in the order first seen.
#[derive(Default)]
struct Seen(HashMap<u64, u32>);

impl Seen {
    /// The number of `key`, and whether it is new.
    fn number(&mut self, key: u64) -> (u32, bool) {
        let next = self.0.len() as u32 + 1;
        match self.0.entry(key) {
            Entry::Occupied(e) => (*e.get(), false),
            Entry::Vacant(e) => (*e.insert(next), true),
        }
    }
}

/// The addresses and the chains of callers written so far. A chain is
/// known by a hash of its addresses: a profile of minutes has hundreds of
/// thousands of them.
#[derive(Default)]
struct Tables {
    frames: Seen,
    chains: Seen,
}

impl Tables {
    /// Adds one thread's sample to the round's `line`, and to `new` the
    /// lines of what it names for the first time (`name` says what an
    /// address is).
    fn sample(
        &mut self,
        thread: u32,
        frames: &[u64],
        name: &mut impl FnMut(u64) -> String,
        new: &mut String,
        line: &mut String,
    ) {
        let Some((&innermost, callers)) = frames.split_first() else {
            return;
        };
        let mut frame = |tables: &mut Tables, new: &mut String, address: u64| {
            let (number, first) = tables.frames.number(address);
            if first {
                let _ = writeln!(new, "f {number} {}", name(address));
            }
            number
        };
        let top = frame(self, new, innermost);
        let mut hasher = DefaultHasher::new();
        callers.hash(&mut hasher);
        let (chain, first) = self.chains.number(hasher.finish());
        if first {
            let numbers: Vec<String> = callers
                .iter()
                .map(|&a| frame(self, new, a).to_string())
                .collect();
            let _ = writeln!(new, "k {chain} {}", numbers.join(";"));
        }
        let _ = write!(line, " {thread}:{top}:{chain}");
    }
}

fn profile(
    (from, to, every, file): (Duration, Duration, Duration, String),
    start: Instant,
    phase: fn() -> u32,
    mark: fn() -> (u64, u64, u64),
) -> std::io::Result<u64> {
    std::thread::sleep(from.saturating_sub(start.elapsed()));
    crate::walk::ready();
    let mut out = std::io::BufWriter::with_capacity(1 << 20, std::fs::File::create(&file)?);
    writeln!(
        out,
        "profile 2 {} {} {}",
        from.as_secs_f64(),
        to.as_secs_f64(),
        every.as_micros()
    )?;
    eprintln!("VIctory: the profile begins");
    let mut threads: HashMap<u32, Thread> = HashMap::new();
    let mut chosen: Vec<u32> = Vec::new();
    let mut tables = Tables::default();
    let mut name = |address: u64| locate(address as usize);
    let (mut new, mut line) = (String::new(), String::new());
    let mut choose_at = Instant::now();
    let mut rounds = 0u64;
    let mut result = Ok(());
    while start.elapsed() < to && result.is_ok() {
        let round = Instant::now();
        let (frames, at, now) = mark();
        new.clear();
        line.clear();
        if round >= choose_at {
            choose_at = round + CHOOSE;
            let _ = write!(line, "c {now}");
            choose(&mut threads, &mut chosen, &mut line);
            line.push('\n');
            // What the second before wrote goes to the file: a title that
            // ends loses a second of samples at most.
            result = out.flush();
        }
        let _ = write!(line, "r {now} {frames} {at} {}", phase());
        for id in &chosen {
            let Some(t) = threads.get_mut(id) else {
                continue;
            };
            let (stack, _) = frames_of(t.handle);
            if !t.told && !stack.is_empty() {
                t.told = true;
                let (start, name) = (locate(start_of(t.handle)), name_of(t.handle));
                let _ = writeln!(new, "t {id} {start} {name}");
            }
            tables.sample(*id, &stack, &mut name, &mut new, &mut line);
        }
        rounds += 1;
        if result.is_ok() {
            result = out
                .write_all(new.as_bytes())
                .and_then(|()| writeln!(out, "{line}"));
        }
        std::thread::sleep(every.saturating_sub(round.elapsed()));
    }
    for t in threads.values().filter(|t| !t.handle.is_null()) {
        // SAFETY: opened by `choose`.
        unsafe { CloseHandle(t.handle) };
    }
    result?;
    let (cut, resumed) = crate::walk::walk_faults();
    writeln!(out, "end {rounds} {cut} {resumed}")?;
    out.flush()?;
    Ok(rounds)
}

/// Opens the threads that are new, chooses the ones to sample, and adds to
/// `line` the processor time of each that ran since the last choice.
fn choose(threads: &mut HashMap<u32, Thread>, chosen: &mut Vec<u32>, line: &mut String) {
    for id in other_threads() {
        threads.entry(id).or_insert_with(|| {
            // SAFETY: opens a thread of our own process; kept open for the
            // profile's life, so the id stays its own.
            let handle = unsafe {
                OpenThread(
                    THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT | THREAD_QUERY_INFORMATION,
                    0,
                    id,
                )
            };
            Thread {
                handle,
                last: if handle.is_null() { 0 } else { cpu(handle) },
                told: false,
            }
        });
    }
    let mut ran: Vec<(u64, u32)> = Vec::new();
    for (&id, t) in threads.iter_mut().filter(|(_, t)| !t.handle.is_null()) {
        let now = cpu(t.handle);
        // A thread that ended reads as no time at all.
        ran.push((now.saturating_sub(t.last), id));
        t.last = now.max(t.last);
    }
    ran.sort_unstable_by(|a, b| b.cmp(a));
    for (time, id) in ran.iter().filter(|(time, _)| *time > 0) {
        let _ = write!(line, " {id}:{}", time / 10);
    }
    *chosen = ran.into_iter().take(BUSIEST).map(|(_, id)| id).collect();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_asked_is_read_whole_or_not_at_all() {
        assert_eq!(
            asked("150, 160.5,5,D:\\a b,c.txt"),
            Some((
                Duration::from_secs(150),
                Duration::from_millis(160_500),
                Duration::from_millis(5),
                "D:\\a b,c.txt".to_string()
            ))
        );
        assert_eq!(asked("150,160,5"), None);
        assert_eq!(asked("160,150,5,x"), None);
        assert_eq!(asked("a,160,5,x"), None);
        assert_eq!(asked("-1,160,5,x"), None);
        assert_eq!(asked("1,160,0,x"), None);
    }

    #[test]
    fn what_repeats_is_numbered_once() {
        let mut seen = Seen::default();
        assert_eq!(seen.number(70), (1, true));
        assert_eq!(seen.number(50), (2, true));
        assert_eq!(seen.number(70), (1, false));
    }

    #[test]
    fn a_sample_names_its_frames_and_callers_before_it_uses_them() {
        let mut tables = Tables::default();
        let mut name = |a: u64| format!("m+{a:#x}");
        let (mut new, mut line) = (String::new(), String::from("r"));
        tables.sample(7, &[0x10, 0x20, 0x30], &mut name, &mut new, &mut line);
        assert_eq!(new, "f 1 m+0x10\nf 2 m+0x20\nf 3 m+0x30\nk 1 2;3\n");
        // Another place in the same function's callers: only the place is new.
        new.clear();
        tables.sample(9, &[0x14, 0x20, 0x30], &mut name, &mut new, &mut line);
        assert_eq!(new, "f 4 m+0x14\n");
        // Nothing but the innermost frame, and no frames at all.
        new.clear();
        tables.sample(9, &[0x30], &mut name, &mut new, &mut line);
        tables.sample(5, &[], &mut name, &mut new, &mut line);
        assert_eq!(new, "k 2 \n");
        assert_eq!(line, "r 7:1:1 9:4:1 9:3:2");
    }
}
