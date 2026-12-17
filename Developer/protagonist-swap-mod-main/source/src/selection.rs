//! Filter only temporary candidate lists. The game's random draw, exclusions,
// previous-index bookkeeping and model-specific criteria run unchanged.
use super::{mem, restrictions, settings, word, Regs, KINDS};
use crate::hook::{self, Patch};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
pub(super) static FILTERED: AtomicUsize = AtomicUsize::new(0);
pub(super) static EMPTY: AtomicUsize = AtomicUsize::new(0);
const LIST: usize = 0x75f3f4;
const BITS: usize = 0x27ab0ed;
const LIST_CODE: &[u8] = &[0xc4, 0xc1, 0x7a, 0x2a, 0xc1];
const BITS_CODE: &[u8] = &[0x8b, 0x74, 0x24, 0x30, 0x4c, 0x8b, 0x74, 0x24, 0x48];

pub(crate) fn install(base: usize, p: &mut Vec<Patch>) -> Result<(), String> {
    p.push(hook::hook_mid(
        base + LIST,
        LIST_CODE,
        list,
        "ordinary candidate list",
    )?);
    p.push(hook::hook_mid(
        base + BITS,
        BITS_CODE,
        bits,
        "criteria candidate mask",
    )?);
    Ok(())
}
fn kind(record: usize) -> Option<u8> {
    let key = mem::u64(record.checked_add(0x60)?)?;
    KINDS.get(&key).copied()
}
fn allowed(row: &[u8], k: u8, mask: usize) -> bool {
    word(row, 12) != 0 || word(row, 0) == 0 || restrictions(word(row, 4), k) & mask == 0
}
fn compact(rows: &[u8], input: &[u32], out: &mut [u32], k: u8, mask: usize) -> Option<usize> {
    let mut n = 0;
    for &i in input {
        let j = i as usize * 32;
        let row = rows.get(j..j + 32)?;
        if row[24] == 0 {
            return None;
        }
        if allowed(row, k, mask) {
            out[n] = i;
            n += 1;
        }
    }
    Some(n)
}
fn reduce(rows: &[u8], mut bits: [u32; 8], k: u8, mask: usize) -> Option<[u32; 8]> {
    for (block, v) in bits.iter_mut().enumerate() {
        let mut rest = *v;
        while rest != 0 {
            let bit = rest.trailing_zeros() as usize;
            let j = (block * 32 + bit) * 32;
            let row = rows.get(j..j + 32)?;
            if row[24] != 1 {
                return None;
            }
            if !allowed(row, k, mask) {
                *v &= !(1 << bit)
            }
            rest &= rest - 1;
        }
    }
    Some(bits)
}
// The middle-of-function thunk supplies RDI (model) and RBX. At this
// instruction RAX points to the current frame's initialized index array.
unsafe extern "C" fn list(r: *mut Regs, model: usize, _: usize) {
    let mask = settings::rules();
    if mask == 0 || settings::restore() {
        return;
    }
    let sp = unsafe { std::ptr::addr_of!((*r).ret) as usize };
    let (ptr, rows, count, total) = unsafe {
        (
            (*r).rax as usize,
            (*r).rcx as usize,
            (*r).r8 as usize,
            (*r).r10 as usize,
        )
    };
    if ptr != sp || !(1..=512).contains(&total) || count < 2 || count > total {
        return;
    }
    let Some(k) = kind(model) else { return };
    let mut short = [0u8; 2048];
    let mut big;
    let data = if total <= 64 {
        &mut short[..total * 32]
    } else {
        big = vec![0; total * 32];
        big.as_mut_slice()
    };
    if !mem::bytes(rows, data) {
        return;
    }
    let mut kept = [0u32; 512];
    // Do not form a Rust reference to Regs: its last field aliases this list.
    let input = unsafe { std::slice::from_raw_parts(ptr as *const u32, count) };
    let Some(n) = compact(data, input, &mut kept, k, mask) else {
        return;
    };
    if n == 0 {
        EMPTY.fetch_add(1, Relaxed);
        return;
    }
    if n < count {
        unsafe {
            std::ptr::copy_nonoverlapping(kept.as_ptr(), ptr as *mut u32, n);
            (*r).r8 = n as u64;
        }
        FILTERED.fetch_add(1, Relaxed);
    }
}
// Both criteria branches converge here after setting up the 256-bit mask.
// Empty-table exits skip this site. RBX still points at the wardrobe header.
unsafe extern "C" fn bits(r: *mut Regs, _: usize, header: usize) {
    let mask = settings::rules();
    if mask == 0 || settings::restore() {
        return;
    }
    let sp = unsafe { std::ptr::addr_of!((*r).ret) as usize };
    let dst = (sp + 0x60) as *mut [u32; 8];
    let old = unsafe { dst.read_unaligned() };
    if old.iter().map(|v| v.count_ones()).sum::<u32>() < 2 {
        return;
    }
    let Some(model) = mem::u64(sp + 0x40) else {
        return;
    };
    let Some(k) = kind(model as usize) else {
        return;
    };
    let mut h = [0; 16];
    if !mem::bytes(header, &mut h) {
        return;
    }
    let n = word(&h, 4) as usize;
    if !(1..=512).contains(&n) {
        return;
    }
    let mut short = [0u8; 2048];
    let mut big;
    let data = if n <= 64 {
        &mut short[..n * 32]
    } else {
        big = vec![0; n.min(256) * 32];
        big.as_mut_slice()
    };
    if !mem::bytes(
        u64::from_le_bytes(h[8..].try_into().unwrap()) as usize,
        data,
    ) {
        return;
    }
    let Some(new) = reduce(data, old, k, mask) else {
        return;
    };
    if new == [0; 8] {
        EMPTY.fetch_add(1, Relaxed);
        return;
    }
    if new != old {
        unsafe {
            dst.write_unaligned(new);
        }
        FILTERED.fetch_add(1, Relaxed);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn callback_frames() {
        let mut model = [0u64; 16];
        let first = super::super::MODELS
            .chunks_exact(9)
            .find(|r| r[8] & 1 != 0)
            .unwrap();
        model[12] = u64::from_le_bytes(first[..8].try_into().unwrap());
        let rec = model.as_ptr() as usize;
        let mut rows = [0u8; 128];
        for (i, row) in rows.chunks_exact_mut(32).enumerate() {
            row[0] = 1;
            row[24] = 1;
            let id: u32 = if i % 2 == 0 { 0x6e97c26c } else { 0x1fd29117 };
            row[4..8].copy_from_slice(&id.to_le_bytes());
        }
        let mut frame = [0u64; 27];
        let r = frame.as_mut_ptr() as *mut Regs;
        let base = frame[8..].as_ptr() as usize;
        frame[8] = 1u64 << 32;
        frame[9] = 2 | (3u64 << 32);
        unsafe {
            (*r).rax = base as u64;
            (*r).rcx = rows.as_ptr() as u64;
            (*r).r8 = 4;
            (*r).r10 = 4;
            list(r, rec, 0);
            assert_eq!((*r).r8, 2);
        }
        assert_eq!(frame[8], 1 | (3u64 << 32));
        let header = [4u64 << 32, rows.as_ptr() as u64];
        frame[8 + 8] = rec as u64;
        frame[8 + 12] = 0b1011;
        unsafe {
            bits(r, 0, header.as_ptr() as usize);
        }
        assert_eq!(frame[8 + 12], 0b1010);
        frame[8 + 12] = 0b0101;
        unsafe {
            bits(r, 0, header.as_ptr() as usize);
        }
        assert_eq!(frame[8 + 12], 0b0101);
    }
    #[test]
    fn check_native_candidates() {
        let mut rows = vec![0; 256 * 32];
        for (i, row) in rows.chunks_exact_mut(32).enumerate() {
            row[0] = 1;
            row[24] = 1;
            let h: u32 = if i % 2 == 0 { 0x6e97c26c } else { 0x1fd29117 };
            row[4..8].copy_from_slice(&h.to_le_bytes());
        }
        let mut out = [0; 512];
        for mask in 0..=8191 {
            let n = compact(&rows, &[255, 2, 0, 33], &mut out, 1, mask).unwrap();
            let mut b = [0u32; 8];
            b[0] = 5;
            b[1] = 2;
            b[7] = 1 << 31;
            let new = reduce(&rows, b, 1, mask).unwrap();
            if mask & 5 == 0 {
                assert_eq!(&out[..n], &[255, 2, 0, 33]);
                assert_eq!(new, b)
            } else {
                assert_eq!(&out[..n], &[255, 33]);
                b[0] = 0;
                assert_eq!(new, b)
            }
        }
        assert_eq!(compact(&rows, &[256], &mut out, 1, 1), None);
        assert_eq!(compact(&rows, &[0, 2], &mut out, 1, 1), Some(0));
    }
    #[test]
    #[ignore = "requires local game"]
    fn selector_sites() {
        let b = std::fs::read("../../../game/game_scarlett_master.exe").unwrap();
        let p = word(&b, 60) as usize;
        let s = p + 24 + (word(&b, p + 20) & 65535) as usize;
        for (addr, bytes) in [(LIST, LIST_CODE), (BITS, BITS_CODE)] {
            let i = addr - word(&b, s + 12) as usize + word(&b, s + 20) as usize;
            assert_eq!(&b[i..i + bytes.len()], bytes);
        }
    }
}

