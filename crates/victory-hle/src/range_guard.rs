//! `VICTORY_RANGE_GUARD=1`: watches the title's range allocator for the list
//! damage behind the long-session hang (upstream issue #57; CGBJ-083).
//!
//! The hang: a title worker spins at `+0xad522d..+0xad5241`. Having moved a
//! range's node down to a free slot, it follows `next` from it while the index
//! is below the slot search's start, to link the node into the second list;
//! a loop in the first list kept it there, frames stopped and the title's
//! watchdog ended the game 20 s later (`+0x2215c35`/`+0x2215c40`). The
//! allocator (this title build): `[+0x908f020]` the node array, `[+0x908f01c]`
//! its node count, `[+0x908f02e]` where the search for a free slot starts. A
//! node: `u16 prev, u16 next`, `u16 prev2, u16 next2`, `u32 start`,
//! `u32 size`; seen in play, both lists are doubly linked and end in 0xffff,
//! and a node off them has 0xffff links. It is the title's own code under the
//! title's own lock; the node array sits in title memory the card may write
//! (protection 0x22004), which with xmem the card reaches directly.
//!
//! What this does: every 100 ms, read-only and without the title's lock,
//! copies the node array (`ReadProcessMemory`: a bad pointer is an error, not
//! a fault) and checks both lists ([`damaged`]). Damage seen in three reads in
//! a row, the same bytes each time (not a read across the title's own
//! update), is logged once: which nodes, their bytes now and in the last whole
//! read, and every node that changed since that read. Whether the damaged
//! bytes are list links (a race) or something else (floats, colours,
//! addresses: a stray write) is what the log is for. Nothing is written to
//! title memory.

use std::time::{Duration, Instant};

use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
use windows_sys::Win32::System::Threading::GetCurrentProcess;

/// The node array's pointer, the node count and the free-slot search start, as
/// offsets into the title image (this title build only: the guard checks the
/// image's size and stays off on another).
const ARRAY: usize = 0x908f020;
const COUNT: usize = 0x908f01c;
const FIRST: usize = 0x908f02e;
const NODE: usize = 20;
const NONE: u16 = 0xffff;
/// The title image this build of the guard was read from has at least this
/// many bytes (the globals above are inside it).
const IMAGE_AT_LEAST: usize = 0x9090000;

/// Copies `len` bytes at `from` in this process into `to`; false if any of
/// them cannot be read.
fn read(from: usize, to: &mut [u8]) -> bool {
    let mut done = 0usize;
    // SAFETY: the kernel checks the source; `to` is ours and `to.len()` long.
    let ok = unsafe {
        ReadProcessMemory(GetCurrentProcess(), from as *const _, to.as_mut_ptr().cast(), to.len(), &mut done)
    };
    ok != 0 && done == to.len()
}

fn read_u64(at: usize) -> Option<u64> {
    let mut b = [0u8; 8];
    read(at, &mut b).then(|| u64::from_le_bytes(b))
}

fn read_u32(at: usize) -> Option<u32> {
    let mut b = [0u8; 4];
    read(at, &mut b).then(|| u32::from_le_bytes(b))
}

fn read_u16(at: usize) -> Option<u16> {
    let mut b = [0u8; 2];
    read(at, &mut b).then(|| u16::from_le_bytes(b))
}

fn word(nodes: &[u8], index: usize, field: usize) -> u16 {
    let at = index * NODE + field;
    u16::from_le_bytes([nodes[at], nodes[at + 1]])
}

/// The nodes of a loop the title's walk at `+0xad522d` cannot leave, at most
/// 64: following `next` from a node below `first` (the free-slot search's
/// start) while the index stays below it, and coming back to a node already
/// on the walk. A walk that reaches 0xffff, a node at or above `first`, or a
/// node already known to lead out ends. That is the hang's own condition, no
/// more: the first versions also took a link not named back for damage, and
/// in play (02.12.2026, 64 min) the title kept such states for 25-34 s while
/// it rebuilt the list, without a hang.
fn damaged(nodes: &[u8], first: usize) -> Vec<usize> {
    let count = nodes.len() / NODE;
    let low = first.min(count);
    // 0: not seen, 1: on the walk now, 2: known to lead out.
    let mut state = vec![0u8; low];
    let mut bad = Vec::new();
    for start in 0..low {
        if state[start] != 0 {
            continue;
        }
        let mut path = Vec::new();
        let mut at = start;
        loop {
            if at >= low {
                break;
            }
            match state[at] {
                2 => break,
                1 => {
                    // Back on the walk: the loop is from `at` to the end of the path.
                    let from = path.iter().position(|&n| n == at).unwrap_or(0);
                    bad.extend(path[from..].iter().copied());
                    break;
                }
                _ => {}
            }
            state[at] = 1;
            path.push(at);
            let next = word(nodes, at, 2);
            if next == NONE {
                break;
            }
            at = usize::from(next);
        }
        for &n in &path {
            state[n] = 2;
        }
        if bad.len() >= 64 {
            bad.truncate(64);
            break;
        }
    }
    bad.sort_unstable();
    bad
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ")
}

/// A node's fields, for the log.
fn fields(nodes: &[u8], i: usize) -> String {
    let at = i * NODE;
    let n = &nodes[at..at + NODE];
    let u16_at = |o: usize| u16::from_le_bytes([n[o], n[o + 1]]);
    let u32_at = |o: usize| u32::from_le_bytes([n[o], n[o + 1], n[o + 2], n[o + 3]]);
    format!(
        "prev={:#06x} next={:#06x} prev2={:#06x} next2={:#06x} start={:#010x} size={:#010x} [{}]",
        u16_at(0),
        u16_at(2),
        u16_at(4),
        u16_at(6),
        u32_at(8),
        u32_at(12),
        hex(n)
    )
}

/// Starts the guard if `VICTORY_RANGE_GUARD=1`; `base` and `size` are the
/// title image's.
pub fn start(base: usize, size: usize) {
    if std::env::var_os("VICTORY_RANGE_GUARD").is_none_or(|v| v != "1") {
        return;
    }
    if size < IMAGE_AT_LEAST {
        tracing::warn!(size, "range guard: another title image than the one it was read from; off");
        return;
    }
    let _ = std::thread::Builder::new().name("victory-range-guard".into()).spawn(move || guard(base));
    tracing::info!("range guard: on (VICTORY_RANGE_GUARD=1), every 100 ms, read only");
}

fn guard(base: usize) {
    let started = Instant::now();
    let mut good: Option<Vec<u8>> = None;
    let mut good_at = started;
    let mut told_consistent = false;
    let mut seen: Option<(Vec<usize>, Vec<u8>, u32)> = None;
    let mut reported = false;
    let mut checks = 0u64;
    let mut last_summary = started;
    loop {
        std::thread::sleep(Duration::from_millis(100));
        let (Some(array), Some(count), Some(first)) =
            (read_u64(base + ARRAY), read_u32(base + COUNT), read_u16(base + FIRST))
        else {
            continue;
        };
        let count = count as usize;
        if array == 0 || count == 0 || count > 0x10000 || usize::from(first) > count {
            continue;
        }
        let mut nodes = vec![0u8; count * NODE];
        if !read(array as usize, &mut nodes) {
            continue;
        }
        checks += 1;
        let bad = damaged(&nodes, usize::from(first));
        if bad.is_empty() {
            let lists = (0..count).filter(|&i| word(&nodes, i, 0) == NONE && word(&nodes, i, 2) != NONE).count();
            if !told_consistent && lists > 0 {
                told_consistent = true;
                tracing::info!(
                    array = format_args!("{array:#x}"),
                    count,
                    first,
                    lists,
                    "range guard: the allocator's lists read whole (lists: how many start)"
                );
            }
            if reported {
                tracing::warn!(
                    secs = started.elapsed().as_secs(),
                    "range guard: the lists read whole again"
                );
                reported = false;
            }
            seen = None;
            good = Some(nodes);
            good_at = Instant::now();
        } else {
            // The same damage, byte for byte, three reads in a row: not a
            // read across the title's own update.
            let same = seen.as_ref().is_some_and(|(b, n, _)| *b == bad && *n == nodes);
            let times = if same { seen.as_ref().map_or(1, |s| s.2 + 1) } else { 1 };
            if times >= 3 && !reported {
                reported = true;
                report(&nodes, &bad, good.as_deref(), good_at, array, first, started);
            }
            seen = Some((bad, nodes, times));
        }
        if last_summary.elapsed() >= Duration::from_secs(600) {
            last_summary = Instant::now();
            tracing::info!(checks, damaged = reported, "range guard: still watching");
        }
    }
}

fn report(nodes: &[u8], bad: &[usize], good: Option<&[u8]>, good_at: Instant, array: u64, first: u16, started: Instant) {
    let frame = crate::frames_begun();
    let count = nodes.len() / NODE;
    eprintln!(
        "VIctory: range guard: the title's range allocator lists are damaged at {} s (frame {frame}): array {array:#x}, {count} nodes, free-slot search from {first:#x}, last whole read {} ms before",
        started.elapsed().as_secs(),
        good_at.elapsed().as_millis()
    );
    for &i in bad.iter().take(16) {
        let next = usize::from(word(nodes, i, 2));
        eprintln!("  node {i:#06x} at {:#x}: {}", array as usize + i * NODE, fields(nodes, i));
        if next < count {
            eprintln!("    its next {next:#06x}: {}", fields(nodes, next));
        }
        if let Some(good) = good.filter(|g| g.len() >= (i + 1) * NODE) {
            eprintln!("    node {i:#06x} in the last whole read: {}", fields(good, i));
        }
    }
    let Some(good) = good else {
        eprintln!("  (no whole read before it)");
        return;
    };
    let common = good.len().min(nodes.len()) / NODE;
    let changed: Vec<usize> =
        (0..common).filter(|&i| good[i * NODE..(i + 1) * NODE] != nodes[i * NODE..(i + 1) * NODE]).collect();
    eprintln!("  {} nodes changed since the last whole read (up to 64 shown):", changed.len());
    for &i in changed.iter().take(64) {
        eprintln!("    {i:#06x}: was {}", fields(good, i));
        eprintln!("    {i:#06x}: now {}", fields(nodes, i));
    }
    tracing::error!(
        nodes = bad.len(),
        frame,
        "range guard: the title's range allocator lists are damaged (see the lines above in the log)"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Nodes with `prev`/`next` as given and the second list unlinked.
    fn list(links: &[(u16, u16)]) -> Vec<u8> {
        let mut v = Vec::new();
        for &(prev, next) in links {
            v.extend_from_slice(&prev.to_le_bytes());
            v.extend_from_slice(&next.to_le_bytes());
            v.extend_from_slice(&[0xff; 4]);
            v.extend_from_slice(&[0; 12]);
        }
        v
    }

    #[test]
    fn lists_that_lead_out_are_no_damage() {
        // 0 -> 1 -> 2 -> end; 3 -> 5 (at or above `first` = 4) -> 3: the walk leaves at 5.
        let nodes = list(&[(NONE, 1), (0, 2), (1, NONE), (NONE, 5), (NONE, NONE), (3, 3)]);
        assert!(damaged(&nodes, 4).is_empty());
        // A link not named back (seen in play while the title rebuilt its list) is no hang.
        let nodes = list(&[(NONE, 1), (7, 2), (1, NONE)]);
        assert!(damaged(&nodes, 3).is_empty());
    }

    #[test]
    fn a_loop_below_the_search_start_is_found() {
        // 0 -> 1 -> 2 -> 1, all below `first` = 3.
        let nodes = list(&[(NONE, 1), (0, 2), (1, 1)]);
        assert_eq!(damaged(&nodes, 3), vec![1, 2]);
        // A node pointing at itself.
        let nodes = list(&[(NONE, NONE), (1, 1)]);
        assert_eq!(damaged(&nodes, 2), vec![1]);
        // The same loop with `first` = 2: node 2 is a way out.
        let nodes = list(&[(NONE, 1), (0, 2), (1, 1)]);
        assert!(damaged(&nodes, 2).is_empty());
    }
}
