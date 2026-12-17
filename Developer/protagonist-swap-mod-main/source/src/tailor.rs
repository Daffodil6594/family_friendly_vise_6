//! Live outfit fallback for scripted characters. No character IDs or preset names.
use super::super::{
    composer, dress_now, local_player, read_pieces, state_items, Pieces, Sixteen, TICKS,
};
use super::{intern, mem, settings, word, Look, Regs, CACHE, EPOCH, RECORD_WARDROBE};
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicUsize, Ordering::Relaxed},
        LazyLock, Mutex,
    },
    time::{Duration, Instant},
};
type Piece = (u32, u32);
type Key = (u32, u32, u32, usize); // model, wardrobe, requested outfit, blocked components
const LIMIT: usize = 24;
fn part((a, t): Piece) -> u8 {
    let data = include_bytes!("parts.bin");
    let (mut lo, mut hi) = (0, data.len() / 9);
    while lo < hi {
        let mid = (lo + hi) / 2;
        let j = mid * 9;
        let p = (word(data, j + 4), word(data, j));
        if p == (t, a) {
            return data[j + 8];
        }
        if p < (t, a) {
            lo = mid + 1
        } else {
            hi = mid
        }
    }
    0
}
fn clothing(base: &[Piece], donor: &[Piece], blocked: usize) -> Option<Pieces> {
    if !(16..=100).contains(&base.len()) || blocked == 0 {
        return None;
    }
    let has = |s: u8| base.iter().any(|&x| part(x) == s);
    let dress = has(7);
    let top = has(1) || has(2) || has(3);
    let bottom = has(4) || has(5) || has(6) || has(11);
    let both = dress && blocked & 16 != 0;
    let exposed = blocked & (8 | 32 | 64) != 0 && !dress;
    let upper = both
        || blocked & 0x103 != 0
        || (exposed && !top && !has(10))
        || (blocked & 128 != 0 && (has(3) || !top || has(8)));
    let lower = both
        || blocked & (4 | 16 | 0x1e00) != 0
        || (exposed && !bottom)
        || (blocked & 128 != 0 && has(11));
    if !upper && !lower {
        return None;
    }
    // Only borrow a recognized garment from a library the original already uses.
    // A slot-specific change never copies face, body, shoes or accessories.
    let borrow = |slot| {
        let mut choices = donor
            .iter()
            .copied()
            .filter(|&p| part(p) == slot && base.iter().filter(|x| x.1 == p.1).count() >= 3);
        let picked = choices.next()?;
        choices.next().is_none().then_some(picked)
    };
    let mut v: Pieces = base
        .iter()
        .copied()
        .filter(|&p| match part(p) {
            1..=3 => !upper,
            4..=6 | 11 => !lower,
            7 => !both,
            _ => true,
        })
        .collect();
    if upper {
        v.push(borrow(1)?)
    }
    if lower {
        v.push(borrow(4)?)
    }
    if verified(base, &v) {
        return None;
    }
    Some(v)
}
fn verified(plan: &[Piece], got: &[Piece]) -> bool {
    plan.len() == got.len()
        && plan.iter().all(|p| got.contains(p))
        && got.iter().all(|p| plan.contains(p))
}
#[derive(Clone, Copy)]
struct Actor {
    ped: u64,
    record: usize,
    vt: u64,
    epoch: usize,
    serial: usize,
    when: Instant,
    num: u32,
    original: [u8; 16],
    bits: usize,
    applied: usize,
    next: u64,
    attempts: u8,
}
impl Actor {
    fn key(&self, want: usize) -> Key {
        (
            self.num,
            word(&self.original, 4),
            word(&self.original, 0),
            want,
        )
    }
    fn valid(&self) -> bool {
        self.epoch == EPOCH.load(Relaxed)
            && self.when.elapsed() < Duration::from_secs(120)
            && self.ped != local_player()
            && mem::u64(self.ped as usize) == Some(self.vt)
            && mem::u64((self.ped as usize).wrapping_add(0x20)) == Some(self.record as u64)
            && mem::u32(self.record.wrapping_add(RECORD_WARDROBE)) == Some(word(&self.original, 4))
            && super::super::record_of(self.num) == Some(self.record)
    }
}
#[derive(Default)]
struct Session {
    actors: Vec<Actor>,
    ready: HashMap<Key, &'static [u8; 16]>,
    failed: std::collections::HashSet<Key>,
    owned: Vec<(u32, Pieces)>,
    reclaim: Vec<(u32, Pieces)>,
    serial: usize,
}
static S: LazyLock<Mutex<Session>> = LazyLock::new(Default::default);
static LIVE: AtomicUsize = AtomicUsize::new(0);
pub(super) fn reset() {
    let mut s = S.lock().unwrap_or_else(|e| e.into_inner());
    let mut old = std::mem::take(&mut *s);
    old.reclaim.append(&mut old.owned);
    s.reclaim = old.reclaim;
}
fn mask() -> usize {
    if settings::restore() {
        0
    } else {
        settings::rules()
    }
}
pub(super) fn live(ped: u64) -> bool {
    LIVE.load(Relaxed) == ped as usize
}
pub(super) fn forget(ped: u64) {
    if let Ok(mut s) = S.lock() {
        s.actors.retain(|a| a.ped != ped);
    }
}
pub(super) fn observe(
    r: &mut Regs,
    rec: usize,
    num: u32,
    d: [u8; 12],
    bits: usize,
    want: usize,
    choice: Option<Look>,
) {
    let Some(vt) = mem::u64(r.rcx as usize).filter(|&x| x >= 65536) else {
        return;
    };
    let Ok(mut s) = S.lock() else { return };
    let mut original = [0; 16];
    original[..12].copy_from_slice(&d);
    s.serial = s.serial.wrapping_add(1);
    let mut a = Actor {
        ped: r.rcx,
        record: rec,
        vt,
        epoch: EPOCH.load(Relaxed),
        serial: s.serial,
        when: Instant::now(),
        num,
        original,
        bits,
        applied: 0,
        next: 0,
        attempts: 0,
    };
    if want != 0 {
        if let Some(p) = choice
            .filter(|v| v.number == num)
            .map(|v| v.data)
            .or_else(|| s.ready.get(&a.key(want)).copied())
        {
            r.rdx = p.as_ptr() as u64;
            a.applied = want;
        }
    }
    s.actors
        .retain(|x| x.ped != a.ped && x.when.elapsed() < Duration::from_secs(120));
    if s.actors.len() >= 64 {
        s.actors.remove(0);
    }
    s.actors.push(a);
}
fn compose(pieces: Pieces, filing: u32, original: u32) -> Option<(&'static [u8; 16], u32, Pieces)> {
    let reclaim = std::mem::take(&mut S.lock().ok()?.reclaim);
    let tag = (filing ^ original.rotate_left(7) ^ 0x5a5a0015).max(1);
    let c = composer();
    let mut out = Sixteen([0; 16]);
    let (place, blocks) = (Sixteen([0; 16]), [[0u8; 32]; 2]);
    let (mut state, mut reused) = (0, 0);
    let mut ok = false;
    // Use the game composer on the main thread. Keep one
    // owned state alive across draws. Never edit a game-owned outfit table.
    unsafe {
        (c.lock)(c.the_lock);
        for (old, expected) in reclaim {
            let ptr = (c.entry_of)(old) as usize;
            if ptr >= 65536 && verified(&expected, &state_items(ptr)) {
                (c.clear)(old);
                (c.release)(old);
            }
        }
        (c.alloc)(&mut state, &mut reused, 1);
        if state != 0 && state != u32::MAX {
            (c.clear)(state);
            for &(id, lib) in &pieces {
                (c.add)([id, lib].as_ptr(), state, 0, 0);
            }
            let entry = (c.entry_of)(state) as usize;
            if entry >= 65536
                && verified(&pieces, &state_items(entry))
                && mem::u32(entry + 4)
                    .is_some_and(|current| current != 0 || mem::write_u32(entry + 4, tag))
            {
                (c.recompute)(entry as u64);
                (c.make)(
                    out.0.as_mut_ptr(),
                    entry as u64,
                    1,
                    place.0.as_ptr(),
                    blocks[0].as_ptr(),
                    blocks[1].as_ptr(),
                );
                ok = out.0[8] & 15 == 3
                    && word(&out.0, 0) != 0
                    && verified(&pieces, &state_items(entry));
            }
            if !ok {
                (c.clear)(state);
                (c.release)(state);
            }
        }
        (c.unlock)(c.the_lock);
    }
    if !ok {
        return None;
    }

    Some((intern(out.0), state, pieces))
}
fn finish(a: Actor, want: usize, ok: bool) {
    if let Ok(mut s) = S.lock() {
        if let Some(x) = s
            .actors
            .iter_mut()
            .find(|x| x.serial == a.serial && x.epoch == a.epoch)
        {
            if ok {
                x.applied = want;
                x.attempts = 0;
                x.next = 0;
            } else {
                x.next = u64::MAX;
            }
        }
    }
}
pub(super) fn tick() {
    let rules = mask();
    let t = TICKS.load(Relaxed);
    let (a, want, ready, full) = {
        let Ok(s) = S.try_lock() else { return };
        let Some(a) = s
            .actors
            .iter()
            .find(|x| {
                x.next <= t
                    && (x.bits & rules) != x.applied
                    && !s.failed.contains(&x.key(x.bits & rules))
            })
            .copied()
        else {
            return;
        };
        let want = rules & a.bits;
        (
            a,
            want,
            s.ready.get(&a.key(want)).copied(),
            s.owned.len() >= LIMIT,
        )
    };
    if !a.valid() {
        finish(a, want, false);
        return;
    }
    let key = a.key(want);
    let req: [u8; 12] = a.original[..12].try_into().unwrap();
    let choice = if want != 0 && ready.is_none() {
        let Ok(c) = CACHE.try_read() else { return };
        c.choose(a.num, &req, false, rules)
    } else {
        None
    };
    let ptr = if want == 0 {
        intern(a.original)
    } else if let Some(p) = ready {
        p
    } else if let Some(d) = choice.filter(|v| v.number == a.num) {
        d.data
    } else {
        if !settings::story() {
            finish(a, want, false);
            return;
        }
        if full {
            crate::log("Clothing: live outfit limit reached, original retained");
            finish(a, want, false);
            return;
        }
        // The donor's files were requested during wardrobe preparation. Do not load
        // or compose anything in the game's selector or dressing callbacks.
        let made = choice.and_then(|d| {
            let base = read_pieces(intern(a.original).as_ptr() as u64)?;
            let donor = read_pieces(d.data.as_ptr() as u64)?;
            compose(clothing(&base, &donor, want)?, key.1, key.2)
        });
        let Ok(mut s) = S.lock() else { return };
        if let Some((data, h, items)) = made {
            if a.epoch != EPOCH.load(Relaxed) {
                s.reclaim.push((h, items));
                return;
            }
            s.owned.push((h, items));
            s.ready.insert(key, data);
            crate::log(&format!(
                "Clothing: verified garments for wardrobe {:08x} look {:08x}",
                key.1, key.2
            ));
        } else if let Some(x) = s
            .actors
            .iter_mut()
            .find(|x| x.serial == a.serial && x.epoch == a.epoch)
        {
            x.attempts += 1;
            if x.attempts < 3 || (choice.is_none() && x.attempts < 8) {
                x.next = t + 8;
            } else {
                if choice.is_some() {
                    s.failed.insert(key);
                } else {
                    x.next = u64::MAX;
                }
                crate::log(&format!(
                    "Clothing: no verified outfit for {:08x}/{:08x}, original retained",
                    key.1, key.2
                ));
            }
        }
        return;
    };
    if !a.valid() || mask() & a.bits != want {
        return;
    }
    if !S.lock().is_ok_and(|s| {
        s.actors
            .iter()
            .any(|x| x.serial == a.serial && x.epoch == a.epoch)
    }) {
        return;
    }
    LIVE.store(a.ped as usize, Relaxed);
    let ok = dress_now(a.ped, ptr.as_ptr() as usize, "NPC clothing");
    LIVE.store(0, Relaxed);
    finish(a, want, ok);
    crate::log(&format!(
        "Clothing live: {:08x}/{:08x} mask={want:04x} submitted={ok}",
        key.1, key.2
    ));
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dress_to_separates() {
        let items: Pieces = include_bytes!("../../../NPC-Audit/shirley-test.bin")
            .chunks_exact(8)
            .map(|r| (word(r, 0), word(r, 4)))
            .collect();
        let (base, donor) = items.split_at(34);
        let out = clothing(base, donor, 16).unwrap();
        assert_eq!(out.len(), 35);
        assert!(base.iter().all(|p| part(*p) == 7 || out.contains(p)));
        assert!(out.contains(&(0xbd1bf3e5, 0x44e21c90)) && out.contains(&(0x6204c493, 0x44e21c90)));
        assert!(clothing(base, &[], 16).is_none());
        assert!(clothing(base, donor, 0).is_none());
        assert!(!verified(&out, &out[..34]));
    }
    #[test]
    fn garment_changes_keep_unblocked_pieces() {
        let mut samples = HashMap::new();
        for r in include_bytes!("parts.bin").chunks_exact(9) {
            if word(r, 4) == 0x44e21c90 {
                samples.insert(r[8], (word(r, 0), word(r, 4)));
            }
        }
        let mut base: Pieces = (1..=25).map(|i| (i, 0x44e21c90)).collect();
        let donor = [samples[&1], samples[&4]];
        for (mask, up, low) in [
            (1, true, false),
            (4, false, true),
            (5, true, true),
            (256, true, false),
            (512, false, true),
        ] {
            base.truncate(25);
            base.extend([samples[&2], samples[&5]]);
            let out = clothing(&base, &donor, mask).unwrap();
            assert_eq!(&out[..25], &base[..25]);
            assert_eq!(out.contains(&donor[0]), up);
            assert_eq!(out.contains(&donor[1]), low);
            assert_ne!(out.contains(&samples[&2]), up);
            assert_ne!(out.contains(&samples[&5]), low);
        }
        base.truncate(25);
        assert!(clothing(&base, &donor, 64).unwrap().contains(&donor[0]));
        let male = clothing(&base, &donor, 4096).unwrap();
        assert!(!male.contains(&donor[0]));
        assert!(male.contains(&donor[1]));
    }
}
#[cfg(test)]
#[test]
fn recorded_component_fallbacks() {
    let mut data = &include_bytes!("../../../NPC-Audit/garment-cases.bin")[..];
    let mut rows = Vec::new();
    while !data.is_empty() {
        let n = word(data, 12) as usize * 8;
        let x: Pieces = data[16..16 + n]
            .chunks_exact(8)
            .map(|r| (word(r, 0), word(r, 4)))
            .collect();
        rows.push((word(data, 0), word(data, 4), word(data, 8) as usize, x));
        data = &data[16 + n..];
    }
    let mut count = [0; 3];
    for (sex, h, mask, base) in &rows {
        if *mask == 0 {
            continue;
        }
        let mut passed = 0;
        let mut total = 0;
        for (other, _, m, donor) in &rows {
            if *m != 0 || sex != other {
                continue;
            }
            total += 1;
            if let Some(plan) = clothing(base, donor, *mask) {
                assert!(base
                    .iter()
                    .filter(|&&p| part(p) == 0)
                    .all(|p| plan.contains(p)));
                assert!(plan
                    .iter()
                    .filter(|p| !base.contains(p))
                    .all(|&p| matches!(part(p), 1 | 4)));
                passed += 1;
            }
        }
        if passed == 0 {
            println!(
                "unresolved {:08x} mask={:04x} items={} parts={:?}",
                h,
                mask,
                base.len(),
                base.iter()
                    .map(|&p| part(p))
                    .filter(|n| *n != 0)
                    .collect::<Vec<_>>()
            );
        }
        count[0] += 1;
        count[1] += usize::from(passed > 0);
        count[2] += usize::from(passed == total);
    }
    println!("Story cases [total, compatible, all donors usable] = {count:?}");
    assert_eq!(count[0], 55);
    assert_eq!(count[1], 55);
}
