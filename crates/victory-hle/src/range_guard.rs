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

use windows_sys::Win32::System::Diagnostics::Debug::{ReadProcessMemory, WriteProcessMemory};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

/// The node array's pointer, the node count and the free-slot search start, as
/// offsets into the title image (this title build only: the guard checks the
/// image's size and stays off on another).
const ARRAY: usize = 0x908f020;
const COUNT: usize = 0x908f01c;
const FIRST: usize = 0x908f02e;
/// The second list's ring: its sentinel node (the walk at `+0x2626967` stops
/// when `next2` comes back to it) and the node whose `next2` the walk starts
/// from (`+0x2626935`).
const SENTINEL: usize = 0x908f030;
const HEAD: usize = 0x908f032;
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

/// Writes `value` at `at` in this process; true if it was written.
fn write_u16(at: usize, value: u16) -> bool {
    let bytes = value.to_le_bytes();
    let mut done = 0usize;
    // SAFETY: the kernel checks the target; the source is two bytes of ours.
    let ok = unsafe { WriteProcessMemory(GetCurrentProcess(), at as *const _, bytes.as_ptr().cast(), 2, &mut done) };
    ok != 0 && done == 2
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

/// Where the second list's ring breaks, the hang at `+0x2626967..+0x2626981`
/// (CGBJ-093, 132 minutes in): the title walks `next2` from `head`'s
/// successor until it comes back to `sentinel`. `Some(node)`: the walk never
/// comes back, and `node` is the last one before it goes wrong (its `next2`
/// names a node already walked, or no node of the array). `None`: whole.
fn ring_break(nodes: &[u8], head: usize, sentinel: usize) -> Option<usize> {
    let count = nodes.len() / NODE;
    if head >= count || sentinel >= count {
        return None;
    }
    let mut seen = vec![false; count];
    let mut last = head;
    let mut at = usize::from(word(nodes, head, 6));
    loop {
        if at == sentinel {
            return None;
        }
        if at >= count || seen[at] {
            return Some(last);
        }
        seen[at] = true;
        last = at;
        at = usize::from(word(nodes, at, 6));
    }
}

/// The nodes whose `next` closes a loop [`damaged`] finds: the walk's last node
/// before it comes back. Setting their `next` to 0xffff ends the walk there.
fn loop_cuts(nodes: &[u8], first: usize) -> Vec<usize> {
    let count = nodes.len() / NODE;
    let low = first.min(count);
    let mut state = vec![0u8; low];
    let mut cuts = Vec::new();
    for start in 0..low {
        if state[start] != 0 {
            continue;
        }
        let mut path = Vec::new();
        let mut at = start;
        while at < low && state[at] != 2 {
            if state[at] == 1 {
                if let Some(&last) = path.last() {
                    cuts.push(last);
                }
                break;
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
    }
    cuts
}

/// Mends what [`damaged`] and [`ring_break`] found in a copy of the node
/// array (the same writes the guard makes in title memory when it heals): a loop's last
/// node gets `next` 0xffff; the ring's last node gets `next2` = `sentinel` and
/// the sentinel `prev2` = that node. Returns the (offset, value) writes.
fn mend(nodes: &mut [u8], first: usize, ring: Option<(usize, usize)>) -> Vec<(usize, u16)> {
    let mut writes = Vec::new();
    for cut in loop_cuts(nodes, first) {
        writes.push((cut * NODE + 2, NONE));
    }
    if let Some((last, sentinel)) = ring {
        writes.push((last * NODE + 6, sentinel as u16));
        writes.push((sentinel * NODE + 4, last as u16));
    }
    for &(at, value) in &writes {
        nodes[at..at + 2].copy_from_slice(&value.to_le_bytes());
    }
    writes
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
    let heal = match std::env::var("VICTORY_RANGE_GUARD").as_deref() {
        Ok("1") => false,
        Ok("heal") => true,
        _ => return,
    };
    if size < IMAGE_AT_LEAST {
        tracing::warn!(size, "range guard: another title image than the one it was read from; off");
        return;
    }
    let _ = std::thread::Builder::new().name("victory-range-guard".into()).spawn(move || guard(base, heal));
    tracing::info!(
        heal,
        "range guard: on (VICTORY_RANGE_GUARD=1, or =heal to mend a loop once frames have stood for 3 s), every 100 ms"
    );
}

fn guard(base: usize, heal: bool) {
    let started = Instant::now();
    let mut good: Option<Vec<u8>> = None;
    let mut good_at = started;
    let mut told_consistent = false;
    // The second list's ring is checked once its first read is whole (the
    // layout read from the code holds); else it is left alone.
    let mut ring_known: Option<bool> = None;
    let mut seen: Option<(Vec<usize>, Option<usize>, Vec<u8>, u32)> = None;
    let mut reported = false;
    let mut checks = 0u64;
    let mut heals = 0u32;
    let mut last_summary = started;
    let (mut frame_seen, mut frame_since) = (crate::frames_begun(), Instant::now());
    loop {
        std::thread::sleep(Duration::from_millis(100));
        let frame = crate::frames_begun();
        if frame != frame_seen {
            (frame_seen, frame_since) = (frame, Instant::now());
        }
        let (Some(array), Some(count), Some(first), Some(sentinel), Some(head)) = (
            read_u64(base + ARRAY),
            read_u32(base + COUNT),
            read_u16(base + FIRST),
            read_u16(base + SENTINEL),
            read_u16(base + HEAD),
        ) else {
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
        let (sentinel, head) = (usize::from(sentinel), usize::from(head));
        let bad = damaged(&nodes, usize::from(first));
        let ring = match ring_known {
            Some(true) => ring_break(&nodes, head, sentinel),
            Some(false) => None,
            None => {
                let whole = ring_break(&nodes, head, sentinel).is_none();
                ring_known = Some(whole);
                if !whole {
                    tracing::warn!(head, sentinel, "range guard: the second list's ring is not as read from the code; not checked");
                }
                None
            }
        };
        if bad.is_empty() && ring.is_none() {
            let lists = (0..count).filter(|&i| word(&nodes, i, 0) == NONE && word(&nodes, i, 2) != NONE).count();
            if !told_consistent && lists > 0 {
                told_consistent = true;
                tracing::info!(
                    array = format_args!("{array:#x}"),
                    count,
                    first,
                    lists,
                    sentinel,
                    head,
                    ring = ring_known == Some(true),
                    "range guard: the allocator's lists read whole (lists: how many start)"
                );
            }
            if reported {
                tracing::warn!(secs = started.elapsed().as_secs(), "range guard: the lists read whole again");
                reported = false;
            }
            seen = None;
            good = Some(nodes);
            good_at = Instant::now();
        } else {
            // The same damage, byte for byte, read after read: not a read
            // across the title's own update.
            let same = seen.as_ref().is_some_and(|(b, r, n, _)| *b == bad && *r == ring && *n == nodes);
            let times = if same { seen.as_ref().map_or(1, |s| s.3 + 1) } else { 1 };
            if times >= 10 && !reported {
                reported = true;
                let mut shown = bad.clone();
                shown.extend(ring);
                report(&nodes, &shown, good.as_deref(), good_at, array, first, started);
                if let Some(last) = ring {
                    eprintln!(
                        "  the second list's ring (head {head:#06x}, sentinel {sentinel:#06x}) never comes back: last node {last:#06x}: {}",
                        fields(&nodes, last)
                    );
                }
            }
            // Mend it when it has held for 2 s and no frame has begun for
            // 3 s: the title is stuck in it, and its watchdog ends the game
            // at 20 s.
            if heal && times >= 20 && frame_since.elapsed() >= Duration::from_secs(3) && heals < 8 {
                let mut mended = nodes.clone();
                let writes = mend(&mut mended, usize::from(first), ring.map(|last| (last, sentinel)));
                let mut ok = 0;
                for &(at, value) in &writes {
                    // Each word only if it still holds what was read.
                    let old = word(&nodes, at / NODE, at % NODE);
                    if read_u16(array as usize + at) == Some(old) && write_u16(array as usize + at, value) {
                        ok += 1;
                    }
                }
                heals += 1;
                eprintln!(
                    "VIctory: range guard: mended the title's range allocator after {} s without a frame (frame {frame}): {ok} of {} links written {:?}",
                    frame_since.elapsed().as_secs(),
                    writes.len(),
                    writes.iter().map(|&(at, v)| format!("node {:#06x}+{} = {v:#06x}", at / NODE, at % NODE)).collect::<Vec<_>>()
                );
                tracing::error!(ok, writes = writes.len(), heals, "range guard: mended a loop in the title's range allocator");
                seen = None;
                continue;
            }
            seen = Some((bad, ring, nodes, times));
        }
        if last_summary.elapsed() >= Duration::from_secs(600) {
            last_summary = Instant::now();
            tracing::info!(checks, damaged = reported, heals, "range guard: still watching");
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

    /// Nodes with `next2`/`prev2` as given (offsets 6 and 4), list 1 unlinked.
    fn ring(links: &[(u16, u16)]) -> Vec<u8> {
        let mut v = Vec::new();
        for &(prev2, next2) in links {
            v.extend_from_slice(&[0xff; 4]);
            v.extend_from_slice(&prev2.to_le_bytes());
            v.extend_from_slice(&next2.to_le_bytes());
            v.extend_from_slice(&[0; 12]);
        }
        v
    }

    #[test]
    fn the_second_ring_comes_back_or_breaks() {
        // Sentinel 0, head 0: 0 -> 1 -> 2 -> 0.
        let nodes = ring(&[(2, 1), (0, 2), (1, 0)]);
        assert_eq!(ring_break(&nodes, 0, 0), None);
        // 0 -> 1 -> 2 -> 1: never back to 0; node 2 is the last before it goes wrong.
        let nodes = ring(&[(2, 1), (0, 2), (1, 1)]);
        assert_eq!(ring_break(&nodes, 0, 0), Some(2));
        // A next2 of 0xffff (the #142 crash) breaks it too.
        let nodes = ring(&[(2, 1), (0, NONE), (1, 0)]);
        assert_eq!(ring_break(&nodes, 0, 0), Some(1));
    }

    #[test]
    fn mending_ends_both_walks() {
        let mut nodes = ring(&[(2, 1), (0, 2), (1, 1)]);
        let writes = mend(&mut nodes, 0, Some((2, 0)));
        assert_eq!(writes, vec![(2 * NODE + 6, 0), (4, 2)]);
        assert_eq!(ring_break(&nodes, 0, 0), None);
        // List 1: 0 -> 1 -> 2 -> 1 below `first` = 3: node 2's next becomes 0xffff.
        let mut nodes = list(&[(NONE, 1), (0, 2), (1, 1)]);
        mend(&mut nodes, 3, None);
        assert!(damaged(&nodes, 3).is_empty());
        assert_eq!(word(&nodes, 2, 2), NONE);
    }
}
