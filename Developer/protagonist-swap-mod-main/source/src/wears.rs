//! NPC clothing only. Outfit callbacks never initiate a player swap.
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed};

use crate::hook::{self, Patch, Regs};
use crate::mem;
#[cfg(feature = "field-study")]
#[path = "mandy.rs"]
mod mandy;
#[cfg(not(feature = "field-study"))]
#[path = "npc.rs"]
mod npc;
#[cfg(feature = "field-study")]
#[path = "study.rs"]
pub(crate) mod study;
use crate::settings;
fn say(text: std::fmt::Arguments) {
    crate::log(&text.to_string());
}

/// Where the game keeps its models: a key-to-number map and the models' records.
const MAP_COUNT: usize = 0x076d_5cd4;
const MAP_BUCKETS: usize = 0x076d_5cd8;
const IN_USE: usize = 0x076d_5cc0;
const RECORDS: usize = 0x076d_5c98;
const STRIDE: usize = 0x076d_5ca0;
const BUCKET: usize = 0x58;
const NO_MODEL: u32 = 0x3f_ffff;

const LOCAL_PLAYER: usize = 0x0ab5_6e38;
/// The make-the-player routine: `push rsi; push rdi; push rbx; sub rsp, 0x1c0`.
const CREATE_PLAYER: usize = 0x0267_38d0;
const CREATE_PLAYER_PROLOGUE: [u8; 10] =
    [0x56, 0x57, 0x53, 0x48, 0x81, 0xEC, 0xC0, 0x01, 0x00, 0x00];
const APPLY_OUTFIT: usize = 0x0277_8520;
const APPLY_OUTFIT_PROLOGUE: [u8; 19] = [
    0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xEC, 0x08,
    0x01, 0x00, 0x00,
];
const BUILD_PED: usize = 0x00dc_3fb0;
const BUILD_PED_PROLOGUE: [u8; 14] = [
    0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xEC, 0x60,
];
const EVERY_FRAME_SITE: usize = 0x021f_1fe4;
const EVERY_FRAME_TARGET: usize = 0x00c4_ce10;
const DEFAULT_LOOK: usize = 0x05b5_6080;
const LOAD_LOOK: usize = 0x05ba_fa20;
const OUTFIT_RECORD_OF: usize = 0x0277_8940;
const DRESS: usize = 0x019e_4e60;
/// Where a model record keeps the hash its outfits are filed under.
const RECORD_WARDROBE: usize = 0x21c;
const LUCIA_KEY: u64 = 0x6b13_b6b4_3f95_9856;
const JASON_KEY: u64 = 0xfbf1_dae4_1545_b75d;
static BASE: AtomicUsize = AtomicUsize::new(0);
type Pieces = Vec<(u32, u32)>;
static IN_TICK: AtomicBool = AtomicBool::new(false);
static TICKS: AtomicU64 = AtomicU64::new(0);
/// Only called on the game tick with a validated ped and a persistent look buffer.
fn dress_now(player: u64, look: usize, what: &str) -> bool {
    // SAFETY: two of the game's routines with the arguments its own code gives them.
    let (record_of, dress): (OutfitRecordOf, Dress) = unsafe {
        (
            std::mem::transmute(at(OUTFIT_RECORD_OF)),
            std::mem::transmute(at(DRESS)),
        )
    };
    // SAFETY: as above, on the game's own thread.
    let record = unsafe { record_of(look as *const u8) } as usize;
    let Some(token) = record
        .checked_add(0x3d8)
        .filter(|_| record >= 0x10000)
        .and_then(mem::u64)
    else {
        say(format_args!(
            "  the outfit record of {what} was not found: it shows when the game next dresses them"
        ));
        return false;
    };
    let blocks = [[0u8; 32]; 2];
    // SAFETY: as above; the blocks are ours and empty.
    let done = unsafe {
        dress(
            player,
            look as *const u8,
            2,
            token,
            blocks[0].as_ptr(),
            blocks[1].as_ptr(),
        )
    };
    done != 0
}
fn at(rva: usize) -> usize {
    BASE.load(Relaxed) + rva
}

#[derive(Clone, Copy)]
struct Model {
    number: u32,
    record: usize,
}

fn record_of(number: u32) -> Option<usize> {
    if number == NO_MODEL {
        return None;
    }
    let in_use = mem::u64(at(IN_USE))? as usize;
    if mem::u8(in_use + (number >> 3) as usize)? >> (number & 7) & 1 == 0 {
        return None;
    }
    let records = mem::u64(at(RECORDS))? as usize;
    let stride = mem::u32(at(STRIDE))? as usize;
    if records == 0 {
        return None;
    }
    let record = mem::u64(records + number as usize * stride)? as usize;
    (record != 0).then_some(record)
}

/// The model of `key`, the way the game's own lookup goes through its map.
fn lookup(key: u64) -> Option<Model> {
    let buckets = u64::from(mem::u32(at(MAP_COUNT))?);
    if key == 0 || buckets == 0 {
        return None;
    }
    let bucket = at(MAP_BUCKETS) + (key % buckets) as usize * BUCKET;
    let entries = (mem::u32(bucket + 4)? as usize).min(1 << 20);
    let (keys, numbers) = (
        mem::u64(bucket + 8)? as usize,
        mem::u64(bucket + 0x18)? as usize,
    );
    let i = (0..entries).find(|&i| mem::u64(keys + i * 8) == Some(key))?;
    let number = mem::u32(numbers + i * 4)? & NO_MODEL;
    Some(Model {
        number,
        record: record_of(number)?,
    })
}

fn local_player() -> u64 {
    mem::u64(at(LOCAL_PLAYER)).unwrap_or(0)
}

type DefaultLook = unsafe extern "C" fn(*mut u8, u32, u32);
type LoadLook = unsafe extern "C" fn(*mut u8, u32, *const u8, u8);
type OutfitRecordOf = unsafe extern "C" fn(*const u8) -> u64;
type Dress = unsafe extern "C" fn(u64, *const u8, u8, u64, *const u8, *const u8) -> u8;

/// The game's routines this calls, on its own threads, with the arguments its own code gives them.
fn default_look() -> DefaultLook {
    unsafe { std::mem::transmute(at(DEFAULT_LOOK)) }
}
fn load_look() -> LoadLook {
    unsafe { std::mem::transmute(at(LOAD_LOOK)) }
}

/// A model's look of that number, as the game's routine fills it (12 bytes of the 16), and the
/// hash it is filed under.
fn look_of(number: u32, index: usize) -> ([u8; 16], u32) {
    let mut look = [0u8; 16];
    // SAFETY: the game's routine that fills a model's default appearance, 16 bytes of ours.
    unsafe { default_look()(look.as_mut_ptr(), number, index as u32) };
    (
        look,
        u32::from_le_bytes([look[4], look[5], look[6], look[7]]),
    )
}

/// Has the game load a look's files for a model, as its make-the-player routine does.
fn ask_files(number: u32, look: usize) {
    let out: &'static mut [u8; 0x40] = Box::leak(Box::new([0u8; 0x40]));
    // SAFETY: the game's loader with the arguments its make-the-player routine gives it.
    unsafe { load_look()(out.as_mut_ptr(), number, look as *const u8, 1) };
}

// Expand the two ordinary outfits on the game thread for Shirley.
#[cfg(not(feature = "field-study"))]
fn read_pieces(asked: u64) -> Option<Pieces> {
    type Alloc = unsafe extern "C" fn(*mut u32, *mut u8, u8);
    type OnState = unsafe extern "C" fn(u32);
    type AddLook = unsafe extern "C" fn(u32, *const u8, u8, u32) -> u8;
    type Get = unsafe extern "C" fn(u32) -> u64;
    type Lock = unsafe extern "C" fn(usize);
    // SAFETY: the game's routines (see playermodel.rs), with the arguments read for them.
    let (alloc, release, clear, add_look, get, lock, unlock): (
        Alloc,
        OnState,
        OnState,
        AddLook,
        Get,
        Lock,
        Lock,
    ) = unsafe {
        (
            std::mem::transmute(at(0x01ad_8d40)),
            std::mem::transmute(at(0x01ad_8a70)),
            std::mem::transmute(at(0x0277_50b0)),
            std::mem::transmute(at(0x0277_5560)),
            std::mem::transmute(at(0x0277_2490)),
            std::mem::transmute(at(0x0000_4b40)),
            std::mem::transmute(at(0x04d9_dab0)),
        )
    };
    let the_lock = at(0x0789_5ab8);
    let (mut state, mut reused) = (0u32, 0u8);
    let mut pieces: Option<Pieces> = None;
    // SAFETY: on the game's own thread, during outfit preparation; the lock is taken and
    // left as the game's composing routine does, and the state is ours until given back.
    unsafe {
        lock(the_lock);
        alloc(&mut state, &mut reused, 1);
        if state != 0 && state != u32::MAX {
            clear(state);
            add_look(state, asked as *const u8, 0, 0);
            let entry = get(state) as usize;
            if entry >= 0x1_0000 {
                if let (Some(count), Some(pairs)) = (
                    mem::u32(entry + 0x4c).filter(|n| *n <= 128),
                    mem::u64(entry + 0x50),
                ) {
                    pieces = (0..count as usize)
                        .map(|i| {
                            Some((
                                mem::u32(pairs as usize + i * 8)?,
                                mem::u32(pairs as usize + i * 8 + 4)?,
                            ))
                        })
                        .collect();
                }
            }
            clear(state);
            release(state);
        }
        unlock(the_lock);
    }
    pieces
}
/// The game's composer, as the base skin calls it (addresses read on 2026-12-02 and 03; the
/// test builds 0.5.3 to 0.5.6 made looks with it): a state is given (`alloc`) and given back
/// (`release`), emptied (`clear`), has one piece added (`add`); its entry (`entry_of`: the
/// look's 12 bytes at `+0`, the count of pieces at `+0x4c`, the pairs behind `+0x50`) is
/// recomputed (`recompute`) and made into a look (`make`). All under the game's lock for it.
struct Composer {
    alloc: unsafe extern "C" fn(*mut u32, *mut u8, u8),
    release: unsafe extern "C" fn(u32),
    clear: unsafe extern "C" fn(u32),
    add: unsafe extern "C" fn(*const u32, u32, u8, u8) -> u8,
    entry_of: unsafe extern "C" fn(u32) -> u64,
    recompute: unsafe extern "C" fn(u64),
    make: unsafe extern "C" fn(*mut u8, u64, u8, *const u8, *const u8, *const u8),
    lock: unsafe extern "C" fn(usize),
    unlock: unsafe extern "C" fn(usize),
    the_lock: usize,
}

fn composer() -> Composer {
    // SAFETY: the game's routines named above, each with the signature read for it.
    unsafe {
        Composer {
            alloc: std::mem::transmute(at(0x01ad_8d40)),
            release: std::mem::transmute(at(0x01ad_8a70)),
            clear: std::mem::transmute(at(0x0277_50b0)),
            add: std::mem::transmute(at(0x01d8_e120)),
            entry_of: std::mem::transmute(at(0x0277_2490)),
            recompute: std::mem::transmute(at(0x0277_43b0)),
            make: std::mem::transmute(at(0x007a_0e80)),
            lock: std::mem::transmute(at(0x0000_4b40)),
            unlock: std::mem::transmute(at(0x04d9_dab0)),
            the_lock: at(0x0789_5ab8),
        }
    }
}

#[repr(C, align(16))]
struct Sixteen([u8; 16]);
fn state_items(entry: usize) -> Pieces {
    let (Some(count), Some(pairs)) = (
        mem::u32(entry + 0x4c).filter(|n| *n <= 255),
        mem::u64(entry + 0x50),
    ) else {
        return Vec::new();
    };
    (0..count as usize)
        .filter_map(|i| {
            Some((
                mem::u32(pairs as usize + i * 8)?,
                mem::u32(pairs as usize + i * 8 + 4)?,
            ))
        })
        .collect()
}
#[cfg(feature = "field-study")]
mod observations {
    use super::*;
    const FINISH_STATE: usize = 0x0277_3c10;
    const FINISH_STATE_PROLOGUE: [u8; 19] = [
        0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xEC,
        0xA8, 0x00, 0x00, 0x00,
    ];
    const FROM_STATE: usize = 0x0277_82f0;
    const FROM_STATE_PROLOGUE: [u8; 13] = [
        0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xEC, 0x80, 0x00, 0x00, 0x00,
    ];
    unsafe extern "C" fn state_finished(regs: *mut Regs) {
        let regs = unsafe { &*regs };
        let handle = regs.rcx as u32;
        let c = composer();
        // SAFETY: the game's own getter for a state's entry, under the game's lock for its composer.
        let entry = unsafe {
            (c.lock)(c.the_lock);
            let entry = (c.entry_of)(handle) as usize;
            (c.unlock)(c.the_lock);
            entry
        };
        if entry < 0x1_0000 {
            return;
        }
        let items = state_items(entry);
        let list = |at: u64| {
            (
                mem::u32(at as usize + 4).unwrap_or(0).min(8) as usize,
                mem::u64(at as usize + 8).unwrap_or(0) as usize,
            )
        };
        let (looks, looks_at) = list(regs.r8);
        #[cfg(feature = "field-study")]
        study::finish(regs, handle, &items, looks_at, looks);
    }
    unsafe extern "C" fn state_put_on(regs: *mut Regs) {
        study::state(unsafe { &*regs });
    }
    pub(super) fn install(base: usize, patches: &mut Vec<Patch>) {
        for result in [
            hook::hook_entry(
                base + FINISH_STATE,
                &FINISH_STATE_PROLOGUE,
                state_finished,
                "study finish",
            ),
            hook::hook_entry(
                base + FROM_STATE,
                &FROM_STATE_PROLOGUE,
                state_put_on,
                "study dress",
            ),
        ] {
            match result {
                Ok(p) => patches.push(p),
                Err(e) => crate::log(&e),
            }
        }
        study::install(base, patches);
    }
}

// Exclude both protagonists even if an older INI or wardrobe requests a different look.
fn player_record(record: usize) -> bool {
    matches!(
        record.checked_add(0x60).and_then(mem::u64),
        Some(LUCIA_KEY | JASON_KEY)
    )
}
unsafe extern "C" fn outfit_entered(regs: *mut Regs) {
    let regs = unsafe { &mut *regs };
    if regs.rcx < 0x10000 {
        return;
    }
    let Some(record) = (regs.rcx as usize).checked_add(0x20).and_then(mem::u64) else {
        return;
    };
    if record < 0x10000 || player_record(record as usize) {
        return;
    }
    #[cfg(feature = "field-study")]
    {
        study::dress(regs, Some(record));
        mandy::observe(regs, Some(record));
        mandy::apply(regs, None, Some(record));
    }
    #[cfg(not(feature = "field-study"))]
    npc::redress(regs, record as usize);
}
unsafe extern "C" fn build_entered(regs: *mut Regs) {
    let regs = unsafe { &mut *regs };
    let n = regs.rcx as u32 & NO_MODEL;
    #[cfg(feature = "field-study")]
    {
        study::build(regs, n);
        mandy::apply(regs, Some(n), None);
    }
    #[cfg(not(feature = "field-study"))]
    {
        // The population table excludes both player keys. No request to load a
        // protagonist's files is made here or in the dress callback.
        if n != NO_MODEL {
            npc::replace(regs);
        }
    }
}
unsafe extern "C" fn create_entered(_regs: *mut Regs) {
    if IN_TICK.load(Relaxed) {
        return;
    }
    #[cfg(feature = "field-study")]
    {
        mandy::reset();
        study::session();
    }
    #[cfg(not(feature = "field-study"))]
    npc::reset();
}
unsafe extern "C" fn tick(_regs: *mut Regs) {
    if IN_TICK.swap(true, Relaxed) {
        return;
    }
    TICKS.fetch_add(1, Relaxed);
    #[cfg(feature = "field-study")]
    mandy::tick();
    #[cfg(not(feature = "field-study"))]
    {
        npc::prepare();
        npc::live_tick();
    }
    IN_TICK.store(false, Relaxed);
}
pub fn install(base: usize) -> Result<(), String> {
    BASE.store(base, Relaxed);
    let patches: Vec<Patch> = vec![
        hook::hook_entry(
            base + APPLY_OUTFIT,
            &APPLY_OUTFIT_PROLOGUE,
            outfit_entered,
            "dress hook",
        )?,
        hook::hook_entry(
            base + BUILD_PED,
            &BUILD_PED_PROLOGUE,
            build_entered,
            "build hook",
        )?,
        hook::hook_entry(
            base + CREATE_PLAYER,
            &CREATE_PLAYER_PROLOGUE,
            create_entered,
            "session hook",
        )?,
        hook::redirect_call(
            base + EVERY_FRAME_SITE,
            base + EVERY_FRAME_TARGET,
            tick,
            false,
            "every-frame hook",
        )?,
    ];

    #[cfg(feature = "field-study")]
    let patches = {
        let mut p = patches;
        observations::install(base, &mut p);
        p
    };
    #[cfg(not(feature="field-study"))]
    let patches = {let mut p=patches;npc::selection::install(base,&mut p)?;p};
    hook::write_live(&patches)?;
    say(format_args!(
        "{} hooks placed (NPC clothing)",
        patches.len()
    ));
    Ok(())
}
pub fn code_ready(base: usize) -> bool {
    let check = |rva: usize, bytes: &[u8]| {
        let mut b = vec![0u8; bytes.len()];
        mem::bytes(base + rva, &mut b) && b == bytes
    };
    let call = |site: usize, target: usize| {
        let mut b = [0u8; 5];
        mem::bytes(base + site, &mut b) && hook::is_call_to(&b, base + site, base + target)
    };
    check(APPLY_OUTFIT, &APPLY_OUTFIT_PROLOGUE)
        && check(BUILD_PED, &BUILD_PED_PROLOGUE)
        && check(CREATE_PLAYER, &CREATE_PLAYER_PROLOGUE)
        && call(EVERY_FRAME_SITE, EVERY_FRAME_TARGET)
}

#[cfg(all(test, not(feature = "field-study")))]
#[test]
fn protagonists_are_never_eligible() {
    let mut rec = [0u64; 13];
    let models = include_bytes!("population.bin");
    for key in [LUCIA_KEY, JASON_KEY] {
        rec[12] = key;
        assert!(player_record(rec.as_ptr() as usize));
        assert!(!models.chunks_exact(9).any(|m| m[..8] == key.to_le_bytes()));
    }
    rec[12] = 0xf46eb42f183dd48b;
    assert!(!player_record(rec.as_ptr() as usize));
}
