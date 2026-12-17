// Mandy only. Use her own wardrobe for ordinary appearance requests.
use super::{ask_files, look_of, lookup, mem, settings, Regs, RECORD_WARDROBE, TICKS};
use std::sync::{
    atomic::{AtomicUsize, Ordering::Relaxed},
    Mutex,
};

const MANDY: u64 = 0x9546_0bfd_b390_7738;
#[derive(Clone, Copy)]
struct Ready {
    choice: usize,
    number: u32,
    record: usize,
    ptr: usize,
}
static READY: Mutex<Option<Ready>> = Mutex::new(None);
static ACTIVE: AtomicUsize = AtomicUsize::new(0);
static EPOCH: AtomicUsize = AtomicUsize::new(0);
static NEXT: AtomicUsize = AtomicUsize::new(0);
pub(super) fn reset() {
    RETRIES.store(0, Relaxed);
    *LIVE.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *LAST.lock().unwrap_or_else(|e| e.into_inner()) = None;
    ACTIVE.store(0, Relaxed);
    EPOCH.fetch_add(1, Relaxed);
    *READY.lock().unwrap_or_else(|e| e.into_inner()) = None;
    NEXT.store(0, Relaxed);
}

const WARDROBE: u32 = 0xd7c0cdff;
fn preset(choice: usize) -> Option<(usize, u32)> {
    match choice {
        1 => Some((2, 0x1c412922)),
        2 => Some((5, 0x363faaa8)),
        _ => None,
    }
}
fn id(data: &[u8; 16]) -> u32 {
    u32::from_le_bytes(data[..4].try_into().unwrap())
}
fn compatible(data: &[u8; 16]) -> bool {
    data[8] & 15 == 4 && data[4..8] == WARDROBE.to_le_bytes() && id(data) != 0
}
fn prepare() {
    let choice = settings::mandy_index();
    if choice == 0 || settings::restore() {
        return;
    }
    let tick = TICKS.load(Relaxed) as usize;
    if ACTIVE.load(Relaxed) == choice || tick < NEXT.load(Relaxed) {
        return;
    }
    let epoch = EPOCH.load(Relaxed);
    NEXT.store(tick + 8, Relaxed);
    let Some((index, expected)) = preset(choice) else {
        return;
    };
    let Some(original) = lookup(MANDY) else {
        return;
    };
    if mem::u32(original.record + RECORD_WARDROBE) != Some(WARDROBE) {
        return;
    }
    let (look, _) = look_of(original.number, index);
    if !compatible(&look) || id(&look) != expected {
        if RETRIES.load(Relaxed) != 0 {
            crate::log("Mandy outfit: wardrobe entry mismatch, skipped");
        }
        return;
    }
    let ptr = persistent(look);
    ask_files(original.number, ptr);
    let mut slot = READY.lock().unwrap_or_else(|e| e.into_inner());
    if epoch != EPOCH.load(Relaxed) || settings::mandy_index() != choice {
        return;
    }
    *slot = Some(Ready {
        choice,
        number: original.number,
        record: original.record,
        ptr,
    });
    ACTIVE.store(choice, Relaxed);
    NEXT.store(0, Relaxed);
    drop(slot);
    crate::log(&format!(
        "Mandy outfit: requested {} id={expected:08x}",
        settings::MANDY_OPTIONS[choice]
    ));
}
fn matches(r: Ready, number: Option<u32>, record: Option<u64>, kind: u8) -> bool {
    kind & 15 == 4 && (number == Some(r.number) || record == Some(r.record as u64))
}
pub(super) fn apply(regs: &mut Regs, number: Option<u32>, record: Option<u64>) -> bool {
    let choice = ACTIVE.load(Relaxed);
    if choice == 0 || choice != settings::mandy_index() || settings::restore() {
        return false;
    }
    let Ok(slot) = READY.try_lock() else {
        return false;
    };
    let Some(r) = *slot else { return false };
    drop(slot);
    if r.choice != choice || !matches(r, number, record, 4) {
        return false;
    }
    if regs.rdx < 65536 || mem::u8((regs.rdx as usize).wrapping_add(8)).map(|v| v & 15) != Some(4) {
        return false;
    }
    if mem::u32((regs.rdx as usize).wrapping_add(4)) != Some(WARDROBE) {
        return false;
    }
    if lookup(MANDY).map(|m| (m.number, m.record)) != Some((r.number, r.record)) {
        return false;
    }
    #[cfg(feature = "field-study")]
    super::study::mandy(regs, r.ptr);
    regs.rdx = r.ptr as u64;
    true
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_mandy() {
        let r = Ready {
            choice: 1,
            number: 7,
            record: 300,
            ptr: 1,
        };
        assert!(matches(r, Some(7), None, 4));
        assert!(matches(r, None, Some(300), 0x14));
        assert!(!matches(r, Some(8), None, 4));
        assert!(!matches(r, None, Some(400), 4));
        assert!(!matches(r, None, None, 4));
    }
    #[test]
    fn own_presets_only() {
        assert_eq!(preset(0), None);
        assert_eq!(preset(3), None);
        let mut data = [0u8; 16];
        data[8] = 4;
        for (choice, index, expected) in [(1, 2, 0x1c412922u32), (2, 5, 0x363faaa8)] {
            assert_eq!(preset(choice), Some((index, expected)));
            data[..4].copy_from_slice(&expected.to_le_bytes());
            data[4..8].copy_from_slice(&WARDROBE.to_le_bytes());
            assert!(compatible(&data));
            data[4] ^= 1;
            assert!(!compatible(&data));
        }
        data[4] ^= 1;
        data[8] = 3;
        assert!(!compatible(&data));
    }
}

fn persistent(look: [u8; 16]) -> usize {
    // Keep immutable look data alive for any pending streaming request.
    static LOOKS: Mutex<Vec<&'static [u8; 16]>> = Mutex::new(Vec::new());
    let ptr = {
        let mut pool = LOOKS.lock().unwrap_or_else(|e| e.into_inner());
        let i = pool.iter().position(|x| **x == look).unwrap_or_else(|| {
            pool.push(Box::leak(Box::new(look)));
            pool.len() - 1
        });
        pool[i].as_ptr() as usize
    };
    ptr
}

use std::time::{Duration, Instant};

#[derive(Clone, Copy)]
struct Actor {
    ped: u64,
    record: u64,
    vtable: u64,
    epoch: usize,
    observed: Instant,
    original: Option<[u8; 16]>,
}
static LIVE: Mutex<Option<Actor>> = Mutex::new(None);
static LAST: Mutex<Option<usize>> = Mutex::new(None);
static RETRIES: AtomicUsize = AtomicUsize::new(0);
fn target() -> usize {
    if settings::restore() {
        0
    } else {
        settings::mandy_index()
    }
}

// Observe even while Off. Requesting files doesn't update an already spawned actor.
pub(super) fn observe(r: &Regs, record: Option<u64>) {
    let Some(rec) = record.filter(|x| *x >= 65536) else {
        return;
    };
    if mem::u64((rec as usize).wrapping_add(0x60)) != Some(MANDY) {
        return;
    }
    let Some(vtable) = mem::u64(r.rcx as usize).filter(|v| *v >= 65536) else {
        return;
    };
    let mut data = [0u8; 16];
    if !mem::bytes(r.rdx as usize, &mut data[..12]) {
        return;
    }
    let Ok(mut slot) = LIVE.lock() else { return };
    // A composed or single-piece request is not safe to replace as a full look.
    if !compatible(&data) {
        *slot = None;
        return;
    }
    // The live redraw re-enters this hook. Never save our own preset as the restore look.
    let own_request =
        preset(ACTIVE.load(Relaxed)).is_some_and(|(_, expected)| id(&data) == expected);
    let original = if own_request {
        slot.filter(|a| a.ped == r.rcx && a.record == rec)
            .and_then(|a| a.original)
    } else {
        Some(data)
    };
    *slot = Some(Actor {
        ped: r.rcx,
        record: rec,
        vtable,
        epoch: EPOCH.load(Relaxed),
        observed: Instant::now(),
        original,
    });
}

fn valid(a: Actor) -> bool {
    a.epoch == EPOCH.load(Relaxed)
        && a.observed.elapsed() < Duration::from_secs(120)
        && a.ped != super::local_player()
        && mem::u64(a.ped as usize) == Some(a.vtable)
        && mem::u64((a.ped as usize).wrapping_add(0x20)) == Some(a.record)
        && mem::u64((a.record as usize).wrapping_add(0x60)) == Some(MANDY)
}

fn changed(last: &mut Option<usize>, now: usize) -> bool {
    last.replace(now).is_some_and(|old| old != now)
}
pub(super) fn tick() {
    let choice = target();
    let change = {
        let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
        changed(&mut last, choice)
    };
    if change {
        NEXT.store(0, Relaxed);
        ACTIVE.store(0, Relaxed);
        RETRIES.store(6, Relaxed);
    }
    prepare();
    let left = RETRIES.load(Relaxed);
    if left == 0 {
        return;
    }
    RETRIES.store(left - 1, Relaxed);
    let actor = *LIVE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(a) = actor.filter(|a| valid(*a)) else {
        crate::log("Mandy: no recent validated ordinary appearance. Waiting for next game dress.");
        RETRIES.store(0, Relaxed);
        return;
    };
    let Some(m) = lookup(MANDY).filter(|m| m.record as u64 == a.record) else {
        return;
    };
    let ptr = if choice == 0 {
        let own = a.original.unwrap_or_else(|| look_of(m.number, 0).0);
        if !compatible(&own) {
            return;
        }
        let p = persistent(own);
        if change {
            ask_files(m.number, p)
        }
        p
    } else {
        let ready = *READY.lock().unwrap_or_else(|e| e.into_inner());
        let Some(r) = ready.filter(|r| {
            r.record == m.record && r.choice == choice && ACTIVE.load(Relaxed) == choice
        }) else {
            return;
        };
        r.ptr
    };
    // Give the file request a tick before asking the game for a live refresh.
    if change {
        return;
    }
    if !valid(a) || choice != target() {
        return;
    }
    // No mutex held. The game re-enters the ordinary dress hook here.
    let ok = super::dress_now(a.ped, ptr, "Mandy menu selection");
    if ok || left == 1 {
        crate::log(&format!(
            "Mandy outfit live: {} {}",
            settings::MANDY_OPTIONS[choice],
            if ok { "submitted" } else { "refused" }
        ));
        RETRIES.store(0, Relaxed)
    }
}

#[test]
fn menu_edges() {
    let mut last = None;
    assert!(!changed(&mut last, 0));
    assert!(changed(&mut last, 1));
    assert!(!changed(&mut last, 1));
    assert!(changed(&mut last, 3));
    assert!(changed(&mut last, 0));
}
