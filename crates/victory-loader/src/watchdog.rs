//! The title's hang watchdog, kept from ending the run (`VICTORY_TITLE_WATCHDOG=1` leaves it).
//!
//! What the title does (game_scarlett_master.exe, the thread started at image +0x2215a20 with a
//! 40 KiB stack, its body at +0x2215a60): once a second it reads the performance counter, sleeps
//! a second and reads it again. A sleep that took far longer than a second is taken for the
//! process having been suspended, and the count starts over; otherwise a count from 30 goes down
//! unless a heartbeat the title's main loop writes (image +0x71b6338) moved, or a byte of the
//! title's (+0x71b6330, raised by the title's own notifications, +0x22159c0) says it is
//! suspended. When the count reaches nothing it calls an optional hook and stores to address 0
//! (+0x2215c35): the run ends.
//!
//! Why here: a start that stands more than 30 seconds without a frame (shader translation, the
//! PC paging while the title commits its 38 GB) ended about one run in thirteen at "System
//! Init, frame 0" (runs fl-tb1, prof-1 and others: `crashes.log`, an access violation writing
//! 0x0 at +0x2215c35); recording a frame ends it too. A hang of the title's own now stands in
//! place of ending: the window can be closed.
//!
//! What is done: the two branches that test the "suspended" byte (one in each of the body's two
//! loops, +0x2215b59 and +0x2215cfd, `je` over the heartbeat taken anew) become two no-ops, so
//! every round takes the heartbeat anew and the count never runs out. The bytes around each are
//! checked first: another build of the title is left alone.
//!
//! Ported from advantyx/VIctyx (`crates/victory-loader/src/watchdog.rs`). Under Proton a freeze of
//! about 30 s while the PC paged (the game holding 21-24 GB) ended a run at the Marina this way.

/// One branch: its offset in the image.
struct Site {
    at: usize,
}

/// The two branches, one in each loop.
const SITES: [Site; 2] = [Site { at: 0x2215b59 }, Site { at: 0x2215cfd }];

/// The instructions expected from 9 bytes before each branch to 2 after it, as encodings with
/// the rip-relative displacement left open (`None`): `mov cl, [rip + disp32]` (`8A 0D`),
/// `test cl, 1` (`F6 C1 01`), `je +0x11` (`74 11`) and the REX.W prefix of the `mov` it jumps
/// over (`48`).
const EXPECT: [Option<u8>; 12] =
    [Some(0x8a), Some(0x0d), None, None, None, None, Some(0xf6), Some(0xc1), Some(0x01), Some(0x74), Some(0x11), Some(0x48)];

/// Where the branch is in [`EXPECT`].
const BRANCH: usize = 9;

/// Whether the watchdog is left as the title has it.
pub fn kept() -> bool {
    std::env::var("VICTORY_TITLE_WATCHDOG").is_ok_and(|v| v.trim() == "1")
}

/// The sites of `image` (its bytes, at offset 0) that hold the expected code, in [`SITES`]
/// order.
fn found(image: &[u8]) -> Vec<usize> {
    SITES
        .iter()
        .filter_map(|s| {
            let from = s.at.checked_sub(BRANCH)?;
            let bytes = image.get(from..from + EXPECT.len())?;
            bytes.iter().zip(EXPECT).all(|(&b, e)| e.is_none_or(|e| e == b)).then_some(s.at)
        })
        .collect()
}

/// Makes the watchdog's branches no-ops in the title's image mapped at `base` (`size` bytes),
/// unless [`kept`]: both or neither (a build whose code differs is left whole). Returns how many
/// were changed.
///
/// # Safety
/// `base..base + size` is the title's mapped image, and none of it runs yet.
pub unsafe fn quiet(base: usize, size: usize) -> usize {
    use windows_sys::Win32::System::Memory::{PAGE_EXECUTE_READWRITE, VirtualProtect};
    if kept() {
        return 0;
    }
    // SAFETY: by the caller.
    let image = unsafe { std::slice::from_raw_parts(base as *const u8, size) };
    let sites = found(image);
    if sites.len() != SITES.len() {
        tracing::info!(found = sites.len(), "the title's watchdog: not the code expected, left as it is");
        return 0;
    }
    let mut done = 0;
    for at in sites {
        let p = base + at;
        let mut old = 0;
        // SAFETY: two bytes of the image, checked above; made writable for the store and put back.
        unsafe {
            if VirtualProtect(p as *const _, 2, PAGE_EXECUTE_READWRITE, &mut old) == 0 {
                continue;
            }
            std::ptr::write_volatile(p as *mut [u8; 2], [0x90, 0x90]);
            VirtualProtect(p as *const _, 2, old, &mut old);
        }
        done += 1;
    }
    tracing::info!(done, "the title's hang watchdog kept from ending the run (VICTORY_TITLE_WATCHDOG=1: as the title has it)");
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Both sites are found in an image holding the expected bytes, none in one that differs.
    #[test]
    fn the_sites_are_checked_before_they_are_changed() {
        let mut image = vec![0u8; 0x2215d20];
        for s in &SITES {
            let from = s.at - BRANCH;
            for (k, e) in EXPECT.iter().enumerate() {
                image[from + k] = e.unwrap_or(0x5a);
            }
        }
        assert_eq!(found(&image), vec![0x2215b59, 0x2215cfd]);
        image[0x2215b59] = 0x75;
        assert_eq!(found(&image), vec![0x2215cfd]);
        assert!(found(&image[..0x1000]).is_empty());
    }
}
