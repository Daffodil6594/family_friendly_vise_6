fn entries(table: usize, filing: u32) -> Option<Vec<u8>> {
    let size = mem::u32(table)?;
    if filing == 0 || !size.is_power_of_two() || size > (1 << 20) {
        return None;
    }
    let bins = mem::u64(table.checked_add(8)?)? as usize;
    for i in 0..size.min(64) {
        let cell = bins.checked_add(((filing.wrapping_add(i) & (size - 1)) as usize) * 24)?;
        let id = mem::u32(cell)?;
        if id == 0 {
            return None;
        }
        if id != filing {
            continue;
        }
        let n = mem::u32(cell.checked_add(12)?)? as usize;
        if !(1..=512).contains(&n) {
            return None;
        }
        let ptr = mem::u64(cell.checked_add(16)?)? as usize;
        let mut v = vec![0u8; n * 32];
        if mem::bytes(ptr, &mut v) && mem::u32(cell) == Some(filing) {
            return Some(v);
        }
        return None;
    }
    None
}
fn word(row: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([row[i], row[i + 1], row[i + 2], row[i + 3]])
}
