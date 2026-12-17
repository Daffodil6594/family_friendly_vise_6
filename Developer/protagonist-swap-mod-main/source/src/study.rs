// Diagnostic build only. No file I/O, composer calls or blocking queue waits in callbacks.
use super::{hook, mem, record_of, Patch, Regs, BASE, NO_MODEL, TICKS};
use std::{
    io::{self, Write},
    sync::{
        atomic::{AtomicUsize, Ordering::Relaxed},
        Mutex,
    },
};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
const AREAS: [&str; 7] = [
    "Unmarked", "Street", "Beach", "Pool", "Club", "Mission", "Paused",
];
static AREA: AtomicUsize = AtomicUsize::new(0);
static SESSION: AtomicUsize = AtomicUsize::new(0);
static DROPS: AtomicUsize = AtomicUsize::new(0);
use std::sync::{
    mpsc::{sync_channel, Receiver, SyncSender},
    OnceLock,
};
struct Queue {
    tx: SyncSender<String>,
    rx: Mutex<Receiver<String>>,
}
fn queue() -> &'static Queue {
    static Q: OnceLock<Queue> = OnceLock::new();
    Q.get_or_init(|| {
        let (tx, rx) = sync_channel(8192);
        Queue {
            tx,
            rx: Mutex::new(rx),
        }
    })
}
const HEADER: &str =
    "unix_ms,session,frame,thread,area,event,caller_rva,model_key,look_id,filing,flags,details";
pub(crate) fn area() -> &'static str {
    AREAS[AREA.load(Relaxed)]
}
fn on() -> bool {
    area() != "Paused"
}
pub(crate) fn cycle(step: i32) {
    AREA.store(
        (AREA.load(Relaxed) as i32 + step).rem_euclid(AREAS.len() as i32) as usize,
        Relaxed,
    );
    emit("marker", 0, 0, 0, String::new());
}
pub(super) fn session() {
    SESSION.fetch_add(1, Relaxed);
    if on() {
        emit("session", 0, 0, 0, String::new())
    }
}
fn read(p: u64, offset: usize) -> u32 {
    (p as usize)
        .checked_add(offset)
        .and_then(mem::u32)
        .unwrap_or(0)
}
fn key(record: u64) -> u64 {
    (record as usize)
        .checked_add(0x60)
        .and_then(mem::u64)
        .unwrap_or(0)
}
static TODO: Mutex<Vec<u64>> = Mutex::new(Vec::new());
fn schedule(k: u64) {
    if k != 0 {
        if let Ok(mut v) = TODO.try_lock() {
            if v.len() < 4096 {
                v.push(k)
            }
        }
    }
}
fn model(n: u32) -> u64 {
    record_of(n & NO_MODEL).map_or(0, |r| key(r as u64))
}
fn look(p: u64) -> String {
    let mut b = [0u8; 12];
    if !mem::bytes(p as usize, &mut b) {
        return ",,".into();
    }
    let words = b
        .chunks_exact(4)
        .map(|v| format!("{:08x}", u32::from_le_bytes([v[0], v[1], v[2], v[3]])))
        .collect::<Vec<_>>();
    words.join(",")
}
fn emit(kind: &str, ret: u64, k: u64, p: u64, detail: String) {
    if matches!(kind, "build" | "criteria" | "random" | "dress" | "load") {
        schedule(k)
    }
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let caller = ret
        .checked_sub(BASE.load(Relaxed) as u64)
        .filter(|a| *a < 0x10000000)
        .unwrap_or(0);
    let line = format!(
        "{ms},{},{},{},{},{kind},{caller:x},{k:016x},{},{detail}",
        SESSION.load(Relaxed),
        TICKS.load(Relaxed),
        unsafe { GetCurrentThreadId() },
        area(),
        look(p)
    );
    if queue().tx.try_send(line).is_err() {
        DROPS.fetch_add(1, Relaxed);
    }
}
fn write(batch: Vec<String>) -> io::Result<()> {
    let Some(dll) = crate::SELF_PATH.get() else {
        return Ok(());
    };
    let path = dll.with_file_name("npc-study.csv");
    if std::fs::metadata(&path).is_ok_and(|m| m.len() >= 32 * 1024 * 1024) {
        std::fs::rename(&path, dll.with_file_name("npc-study.previous.csv"))?;
    }
    let file = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(path)?;
    let empty = file.metadata()?.len() == 0;
    let mut out = io::BufWriter::new(file);
    if empty {
        writeln!(out, "{}", HEADER)?
    }
    for row in batch {
        writeln!(out, "{}", row)?
    }
    out.flush()
}
pub(crate) fn flush() {
    if on() {
        inventory();
    }
    let mut rows: Vec<_> = queue()
        .rx
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .try_iter()
        .take(8192)
        .collect();
    if rows.is_empty() {
        return;
    }
    let lost = DROPS.swap(0, Relaxed);
    if lost != 0 {
        rows.push(format!(",,,,,dropped,,,,,,{lost}"))
    }
    if let Err(e) = write(rows) {
        crate::log(&format!("NPC study: write failed {e}"))
    }
}
pub(super) fn build(r: &Regs, n: u32) {
    if on() {
        emit("build", r.ret, model(n), r.rdx, format!("number={n}"))
    }
}
fn ped_id(p: u64) -> u64 {
    // Session-local correlation token. Object addresses can be reused.
    (p ^ BASE.load(Relaxed) as u64).wrapping_mul(0x9e3779b97f4a7c15) >> 32
}
pub(super) fn dress(r: &Regs, record: Option<u64>) {
    if on() {
        emit(
            "dress",
            r.ret,
            key(record.unwrap_or(0)),
            r.rdx,
            format!("ped={:x}", ped_id(r.rcx)),
        )
    }
}
pub(super) fn mandy(r: &Regs, ptr: usize) {
    if on() {
        emit(
            "mandy_override",
            r.ret,
            0x95460bfdb3907738,
            ptr as u64,
            format!("choice={}", super::settings::mandy_index()),
        )
    }
}
pub(super) fn state(r: &Regs) {
    if !on() {
        return;
    }
    let rec = mem::u64((r.rcx as usize).wrapping_add(0x20)).unwrap_or(0);
    emit(
        "apply_state",
        r.ret,
        key(rec),
        0,
        format!("ped={:x} state={:x}", ped_id(r.rcx), r.rdx as u32),
    )
}
pub(super) fn finish(r: &Regs, h: u32, items: &[(u32, u32)], looks: usize, count: usize) {
    if !on() {
        return;
    }
    use std::fmt::Write;
    let mut detail = format!("state={h:x} looks={count} items={}", items.len());
    for i in 1..count {
        let _ = write!(
            detail,
            " extra={}",
            look(looks.wrapping_add(i * 12) as u64).replace(",", "/")
        );
    }
    for (a, b) in items {
        let _ = write!(detail, " {a:08x}:{b:08x}");
    }
    emit(
        "composing",
        r.ret,
        0,
        if count > 0 { looks as u64 } else { 0 },
        detail,
    )
}
unsafe extern "C" fn random(p: *mut Regs) {
    if !on() {
        return;
    }
    let r = unsafe { &*p };
    emit(
        "random",
        r.ret,
        key(r.rdx),
        0,
        format!("previous={}", read(r.rdx, 0x178) & 0xffff),
    )
}
unsafe extern "C" fn filtered(p: *mut Regs) {
    if !on() {
        return;
    }
    let r = unsafe { &*p };
    let n = read(r.r8, 4);
    let mut detail = format!(
        "previous={} mode={} count={n}",
        read(r.rdx, 0x178) & 0xffff,
        r.r9 as u8
    );
    for i in 0..n.min(16) {
        detail.push_str(&format!(" {:08x}", read(r.r8, 8 + i as usize * 4)))
    }
    emit("criteria", r.ret, key(r.rdx), 0, detail)
}
unsafe extern "C" fn variation(p: *mut Regs) {
    if !on() {
        return;
    }
    let r = unsafe { &*p };
    emit(
        "variation",
        r.ret,
        r.rdx,
        0,
        format!("base={:08x}", r.r8 as u32),
    )
}
unsafe extern "C" fn load(p: *mut Regs) {
    if !on() {
        return;
    }
    let r = unsafe { &*p };
    emit("load", r.ret, model(r.rdx as u32), r.r8, String::new())
}
unsafe extern "C" fn by_id(p: *mut Regs) {
    if !on() {
        return;
    }
    let r = unsafe { &*p };
    emit(
        "by_id",
        r.ret,
        model(r.rdx as u32),
        0,
        format!("id={:08x}", r.r8 as u32),
    )
}
// The resolver first checks request +0x8c, then the referenced source +0xc.
// Record inputs only. A request can be discarded before a character is built.
unsafe extern "C" fn request(p: *mut Regs) {
    if !on() {
        return;
    }
    let r = unsafe { &*p };
    let mut data = [0u8; 0x90];
    if !mem::bytes(r.rcx as usize, &mut data) {
        return;
    }
    let direct = word(&data, 0x8c);
    let source = u64::from_le_bytes(data[16..24].try_into().unwrap());
    let inherited = if direct == 0 && source >= 0x10000 {
        read(source, 12)
    } else {
        0
    };
    let n = word(&data, 8);
    emit(
        "request",
        r.ret,
        model(n),
        0,
        format!(
            "direct={direct:08x} inherited={inherited:08x} variant={} criteria={}",
            data[0x32],
            word(&data, 0x44)
        ),
    );
}
// Complete, position-independent instruction sequences for 1.0.2.1 only.
const WATCH: &[(usize, &[u8], hook::Before, &str)] = &[
    (
        0x75e7c0,
        &[0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x58],
        request,
        "request input",
    ),
    (
        0x75f310,
        &[0x55, 0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x20],
        random,
        "random look",
    ),
    (
        0x27aaa60,
        &[
            0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53,
        ],
        filtered,
        "criteria look",
    ),
    (
        0x27a73e0,
        &[
            0x56, 0x48, 0x83, 0xec, 0x20, 0x48, 0x89, 0xce, 0x48, 0x89, 0xd1, 0x44, 0x89, 0xc2,
        ],
        variation,
        "variation",
    ),
    (
        0x5bafa20,
        &[0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x70],
        load,
        "load request",
    ),
    (
        0x75e940,
        &[
            0x56, 0x48, 0x83, 0xec, 0x20, 0x48, 0xb8, 0, 0, 0, 0, 0, 0, 3, 0xff,
        ],
        by_id,
        "look ID",
    ),
];
pub(super) fn install(base: usize, patches: &mut Vec<Patch>) {
    for &(rva, bytes, callback, name) in WATCH {
        match hook::hook_entry(base + rva, bytes, callback, name) {
            Ok(p) => patches.push(p),
            Err(e) => crate::log(&format!("NPC study skipped {name}: {e}")),
        }
    }
    emit(
        "start",
        0,
        0,
        0,
        "legacy_filter=disabled version=mandy-outfit1".into(),
    );
    crate::log(
        "NPC study enabled. Old NPC swaps disabled. F5 labels samples. Output npc-study.csv",
    );
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn descriptor() {
        let l = [0x12345678u32, 0xabcdef01, 0xff030004];
        assert_eq!(look(l.as_ptr() as u64), "12345678,abcdef01,ff030004");
        assert_eq!(look(0), ",,");
    }
    #[test]
    fn schema() {
        emit("test", 0, 123, 0, "test".into());
        let q = queue().rx.lock().unwrap();
        assert_eq!(
            q.try_recv().unwrap().split(',').count(),
            HEADER.split(',').count()
        );
    }
}

// Read the wardrobe index on the background worker, never call game routines here.
// Snapshot the bounded, fixed-size entries only. Availability is not proof of wear.
include!("wardrobe_table.rs");
fn inventory() {
    use std::collections::HashSet;
    use std::fmt::Write;
    thread_local! {static SEEN:std::cell::RefCell<(usize,HashSet<u64>)>=Default::default();}
    let Ok(mut guard) = TODO.lock() else { return };
    let keys = std::mem::take(&mut *guard);
    drop(guard);
    if keys.is_empty() {
        return;
    }
    let epoch = SESSION.load(Relaxed);
    let Some(table) = mem::u64(super::at(0x078a9640)) else {
        return;
    };
    SEEN.with(|cell| {
        let mut seen = cell.borrow_mut();
        if seen.0 != epoch {
            seen.1.clear();
            seen.0 = epoch
        }
        let mut tried = HashSet::new();
        for k in keys {
            if seen.1.contains(&k) || !tried.insert(k) {
                continue;
            }
            let Some(m) = super::lookup(k) else { continue };
            let filing = read(m.record as u64, super::RECORD_WARDROBE);
            let Some(v) = entries(table as usize, filing) else {
                continue;
            };
            if SESSION.load(Relaxed) != epoch {
                break;
            }
            let mut details = format!("wardrobe={filing:08x} count={}", v.len() / 32);
            for r in v.chunks_exact(32) {
                let _ = write!(
                    details,
                    " {:08x}/{:08x}/{}/{}",
                    word(r, 0),
                    word(r, 4),
                    r[24],
                    word(r, 12)
                );
            }
            emit("wardrobe", 0, k, 0, details);
            seen.1.insert(k);
        }
    });
}

#[cfg(test)]
mod inventory_tests {
    use super::*;
    #[test]
    fn bounded_lookup() {
        let row = [7u32, 8, 0, 3, 0, 0, 1, 0];
        let bins = [5u64, 1u64 << 32, row.as_ptr() as u64];
        let table = [1u64, bins.as_ptr() as u64];
        let v = entries(table.as_ptr() as usize, 5).unwrap();
        assert_eq!(
            (word(&v, 0), word(&v, 4), word(&v, 12), v[24]),
            (7, 8, 3, 1)
        );
        assert!(entries(table.as_ptr() as usize, 9).is_none());
        assert!(entries(0, 1).is_none());
    }
    #[test]
    #[ignore = "requires the local 1.0.2.1 executable"]
    fn installed_image() {
        let image = std::fs::read("../../../game/game_scarlett_master.exe").unwrap();
        let pe = word(&image, 60) as usize;
        let section = pe + 24 + (word(&image, pe + 20) & 65535) as usize;
        let va = word(&image, section + 12) as usize;
        let raw = word(&image, section + 20) as usize;
        for &(rva, bytes, _, name) in WATCH {
            let off = raw + rva - va;
            assert_eq!(&image[off..off + bytes.len()], bytes, "{name}")
        }
    }
}
