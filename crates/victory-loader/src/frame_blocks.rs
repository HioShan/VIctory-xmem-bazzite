//! `VICTORY_FRAME_BLOCKS=<n>` (off without it): how many blocks of frame
//! memory the title's render threads share. With the title's own 32 they
//! run out in a busy city frame and stand until the card has finished the
//! frame before (CGBJ-117).
//!
//! What the title does (game_scarlett_master.exe 1.0.2.1, image offsets):
//!
//! - Its threads that record a frame take memory for it from a context of
//!   their own (`+0x4d9f400(context, bytes, align)`), which fills one block
//!   at a time. The blocks are one run of graphics memory cut into equal
//!   pieces: `+0x5c5ff00` sizes it, `count` blocks (`[+0xa943914]`, or 32 if
//!   that is 0) of `size` bytes (`[+0xa943910]`, or 256 KiB), and
//!   `+0x247ac20` makes the list of them (`+0x75df1d8`, a node of 0x58 bytes
//!   each, `+0x18` what frees it).
//! - A block a frame is done with goes back on the list (`+0x24749d0`) with
//!   the value the queue's fence will have when the card has run that frame.
//!   `+0x5c280` hands out the oldest block whose value the fence has reached
//!   (`+0x4dad000`: the queue's `GetCompletedValue`), and only while two more
//!   such are left behind it. So 30 are in use at most.
//! - Each frame the render thread (`+0x43c3a23`) shares out `count - 4`
//!   takings among the recording threads (`+0x7d1550`: a fifth for all at
//!   `+0x9c3d7ec`, the rest by thread).
//! - A thread that may take a block and finds none free (`+0x49b0`) sleeps a
//!   millisecond and asks again, for as long as it takes: `Sleep(1)` at
//!   `+0x4b01`.
//!
//! Here the card is about a frame behind the title, so the blocks of the
//! frame before are still held when the next is recorded: past 15 blocks a
//! frame the recording threads stand in that loop until the card ends the
//! frame before, the render thread waits for them, nothing is submitted
//! meanwhile and the card runs dry. In a sampled drive through the night
//! city (04.12.2026 20:18, 32 thousand rounds) all five recording threads
//! stood there together in 266 of the 373 frames of 50 ms and more.
//!
//! The count is the title's own number: everything made of it is sized from
//! it (the memory, the list, a table of 0x30 bytes a block at `+0x161cef0`,
//! the takings a frame). So the 32 the title falls back to becomes the
//! number asked for: `mov r14d, 0x20` at `+0x5c5ff4a` gets another
//! immediate. A count the title was given itself (`[+0xa943914]` not 0)
//! still wins, as before. The bytes there are compared first; if they
//! differ, nothing is written (another build of the title).

#[cfg(windows)]
use crate::frame_rate::Patched;
use crate::resolution::Site;

/// `mov r14d, 0x20 ; mov r15d, 0x40000` in `+0x5c5ff00`: the count and the
/// size the title falls back to.
pub(crate) const DEFAULT_COUNT: Site = Site {
    at: 0x5c5ff4a,
    what: "frame memory blocks: the count the title falls back to",
    bytes: &[
        0x41, 0xbe, 0x20, 0x00, 0x00, 0x00, 0x41, 0xbf, 0x00, 0x00, 0x04, 0x00,
    ],
};

/// The title's own count.
pub const TITLE_COUNT: u32 = 32;
/// The most that is taken: the takings of a frame (`count - 4`) are kept in
/// bytes beside each thread's count of blocks.
pub const MOST: u32 = 192;

/// The switch: the count asked for; `None` if unset, the title's own, or
/// malformed (said why).
pub fn asked() -> Option<u32> {
    let spec = std::env::var("VICTORY_FRAME_BLOCKS").ok()?;
    let parsed = parse(&spec);
    if parsed.is_none() && spec.trim() != TITLE_COUNT.to_string() {
        eprintln!(
            "VIctory: VICTORY_FRAME_BLOCKS={spec}: expected a count from {TITLE_COUNT} to {MOST}; the title's own {TITLE_COUNT} kept"
        );
    }
    parsed
}

/// A count above the title's own and at most [`MOST`].
pub(crate) fn parse(spec: &str) -> Option<u32> {
    let count: u32 = spec.trim().parse().ok()?;
    (count > TITLE_COUNT && count <= MOST).then_some(count)
}

/// `mov r14d, count`.
pub(crate) fn replacement(count: u32) -> [u8; 6] {
    let c = count.to_le_bytes();
    [0x41, 0xbe, c[0], c[1], c[2], c[3]]
}

/// Megabytes the blocks take at the title's block size.
pub fn megabytes(count: u32) -> u32 {
    count / 4
}

/// Makes the title fall back to `count` blocks. What became of it, said in
/// the log too.
///
/// # Safety
/// The image of `size` bytes at `base` stays mapped and no thread runs its
/// code yet.
#[cfg(windows)]
pub unsafe fn apply(base: usize, size: usize, count: u32) -> Patched {
    // SAFETY: the caller's promise.
    let done = unsafe { crate::resolution::write(base, size, &DEFAULT_COUNT, &replacement(count)) };
    let offset = format_args!("{:#x}", DEFAULT_COUNT.at);
    match done {
        Patched::Done => tracing::info!(site = %offset, count, megabytes = megabytes(count), "frame memory blocks: the title falls back to this count in place of its 32 (VICTORY_FRAME_BLOCKS)"),
        Patched::Differs => tracing::warn!(site = %offset, "frame memory blocks: not patched, the title's bytes there are not the ones expected (another build?)"),
        Patched::Failed(why) => tracing::warn!(site = %offset, why, "frame memory blocks: not patched"),
    }
    done
}

/// The change tried on a title's file, without running it: the code around
/// the site is laid out as the mapped image has it and takes `count`
/// ([`apply`], as a run does it). What the site reads afterwards, or why it
/// was left alone. (`victory frame-blocks-probe`)
#[cfg(windows)]
pub fn try_on_file(file: &[u8], count: u32) -> Result<String, String> {
    const AROUND: usize = 32;
    let info = victory_pe::ImageInfo::parse(file).map_err(|e| format!("not an image: {e}"))?;
    let at = DEFAULT_COUNT.at;
    let offset = info
        .rva_to_file_offset(at as u32)
        .ok_or("the site is not in the file")? as usize;
    let code = offset
        .checked_sub(AROUND)
        .and_then(|start| file.get(start..offset + AROUND))
        .ok_or("the file ends before the site")?;
    let mut image = vec![0u8; at + AROUND];
    image[at - AROUND..].copy_from_slice(code);
    // SAFETY: a buffer of ours, laid out as the image is around the site;
    // nothing runs it.
    let done = unsafe { apply(image.as_mut_ptr() as usize, image.len(), count) };
    if done != Patched::Done {
        return Err(format!("{done:?}"));
    }
    let now = &image[at - AROUND..];
    let wanted = replacement(count);
    let kept = now[..AROUND] == code[..AROUND] && now[AROUND + wanted.len()..] == code[AROUND + wanted.len()..];
    if now[AROUND..AROUND + wanted.len()] != wanted || !kept {
        return Err("the bytes written are not the ones meant".into());
    }
    Ok(format!(
        "title+{at:#x} (file offset {offset:#x}): mov r14d, {TITLE_COUNT} becomes mov r14d, {count}; the {} bytes around it are as they were",
        2 * AROUND - wanted.len()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_above_the_titles_own_are_taken() {
        assert_eq!(parse("96"), Some(96));
        assert_eq!(parse(" 64 "), Some(64));
        assert_eq!(parse("192"), Some(192));
        // The title's own, less, too many, and nonsense: left alone.
        assert_eq!(parse("32"), None);
        assert_eq!(parse("8"), None);
        assert_eq!(parse("193"), None);
        assert_eq!(parse("0x60"), None);
        assert_eq!(parse(""), None);
        assert_eq!(parse("-1"), None);
    }

    #[test]
    fn the_site_is_the_titles_fallback_and_the_replacement_fits_it() {
        // mov r14d, 0x20
        assert_eq!(&DEFAULT_COUNT.bytes[..2], &[0x41, 0xbe]);
        assert_eq!(
            u32::from_le_bytes(DEFAULT_COUNT.bytes[2..6].try_into().unwrap()),
            TITLE_COUNT
        );
        // mov r15d, 0x40000: the block size, compared and left as it is.
        assert_eq!(&DEFAULT_COUNT.bytes[6..8], &[0x41, 0xbf]);
        assert_eq!(
            u32::from_le_bytes(DEFAULT_COUNT.bytes[8..12].try_into().unwrap()),
            256 * 1024
        );
        let code = replacement(96);
        assert_eq!(code, [0x41, 0xbe, 96, 0, 0, 0]);
        assert!(code.len() <= DEFAULT_COUNT.bytes.len());
        // The same instruction, another immediate.
        assert_eq!(code[..2], DEFAULT_COUNT.bytes[..2]);
        assert_eq!(megabytes(96), 24);
        assert_eq!(megabytes(TITLE_COUNT), 8);
    }

    #[test]
    fn a_frames_takings_stay_within_a_byte() {
        // `count - 4` takings a frame, counted in bytes by the title.
        assert!(MOST - 4 < 256);
    }

    #[cfg(windows)]
    #[test]
    fn the_count_goes_in_and_other_bytes_are_left_alone() {
        let at = DEFAULT_COUNT.at;
        let mut image = vec![0xccu8; at + 64];
        image[at..at + DEFAULT_COUNT.bytes.len()].copy_from_slice(DEFAULT_COUNT.bytes);
        // SAFETY: a buffer of ours, nothing runs it.
        let done = unsafe { apply(image.as_mut_ptr() as usize, image.len(), 96) };
        assert_eq!(done, Patched::Done);
        assert_eq!(&image[at..at + 6], &[0x41, 0xbe, 96, 0, 0, 0]);
        assert_eq!(&image[at + 6..at + 12], &DEFAULT_COUNT.bytes[6..]);
        assert_eq!(image[at - 1], 0xcc);
        assert_eq!(image[at + 12], 0xcc);
        // Another build: nothing written.
        let mut other = vec![0xccu8; at + 64];
        // SAFETY: as above.
        let done = unsafe { apply(other.as_mut_ptr() as usize, other.len(), 96) };
        assert_eq!(done, Patched::Differs);
        assert!(other.iter().all(|b| *b == 0xcc));
        // Too short an image.
        let mut short = vec![0u8; at + 4];
        // SAFETY: as above.
        let done = unsafe { apply(short.as_mut_ptr() as usize, short.len(), 96) };
        assert!(matches!(done, Patched::Failed(_)));
    }
}
