//! Fixed ELF preflight for the three pinned x86-64 musl images.
//! Not a general ELF loader or permission to execute.
use super::StageError;
use std::io::{Read, Seek, SeekFrom};

const PH_TYPES: [u32; 9] = [1, 1, 1, 1, 2, 7, 0x6474_e550, 0x6474_e551, 0x6474_e552];
const PH_FLAGS: [u32; 9] = [4, 5, 4, 6, 6, 4, 4, 6, 4];
const DYNAMIC_TAGS: [u64; 21] = [
    12,
    13,
    25,
    27,
    26,
    28,
    4,
    0x6fff_fef5,
    5,
    6,
    10,
    11,
    21,
    3,
    7,
    8,
    9,
    30,
    0x6fff_fffb,
    0x6fff_fff9,
    0,
];
fn bad() -> StageError {
    StageError::InvalidExecutableProfile
}
fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(b[at..at + 2].try_into().unwrap())
}
fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}
fn u64_at(b: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(b[at..at + 8].try_into().unwrap())
}

pub(super) fn verify(reader: &mut (impl Read + Seek), len: u64) -> Result<(), StageError> {
    // All read sizes are compile-time fixed. Never allocate or seek using
    // unchecked ELF-supplied lengths. Whole-file digests are checked separately.
    if len < 64 + 9 * 56 {
        return Err(bad());
    }
    let mut header = [0; 64];
    reader.seek(SeekFrom::Start(0))?;
    reader.read_exact(&mut header)?;
    if header[..16] != [0x7f, b'E', b'L', b'F', 2, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0]
        || u16_at(&header, 16) != 3
        || u16_at(&header, 18) != 62
        || u32_at(&header, 20) != 1
        || u64_at(&header, 32) != 64
        || u32_at(&header, 48) != 0
        || u16_at(&header, 52) != 64
        || u16_at(&header, 54) != 56
        || u16_at(&header, 56) != 9
    {
        return Err(bad());
    }
    let entry = u64_at(&header, 24);
    let mut table = [0; 9 * 56];
    reader.read_exact(&mut table)?;
    let mut dynamic = None;
    let mut writable_load = None;
    for (i, h) in table.as_chunks::<56>().0.iter().enumerate() {
        let (offset, addr, filesz, memsz, align) = (
            u64_at(h, 8),
            u64_at(h, 16),
            u64_at(h, 32),
            u64_at(h, 40),
            u64_at(h, 48),
        );
        let end = offset.checked_add(filesz).ok_or_else(bad)?;
        let mem_end = addr.checked_add(memsz).ok_or_else(bad)?;
        if u32_at(h, 0) != PH_TYPES[i]
            || u32_at(h, 4) != PH_FLAGS[i]
            || filesz > memsz
            || end > len
            || !align.is_power_of_two()
        {
            return Err(bad());
        }
        if i < 4 && (align != 4096 || offset % align != addr % align || filesz == 0) {
            return Err(bad());
        }
        if i == 1 && !(entry >= addr && entry < addr.checked_add(filesz).ok_or_else(bad)?) {
            return Err(bad());
        }
        if i == 3 {
            writable_load = Some((offset, end, addr, mem_end));
        }
        if i == 4 {
            let (lo, hi, va, ve) = writable_load.ok_or_else(bad)?;
            if filesz != 400
                || memsz != filesz
                || offset < lo
                || end > hi
                || addr < va
                || mem_end > ve
                || offset - lo != addr - va
            {
                return Err(bad());
            }
            dynamic = Some(offset);
        }
        if i == 7 && (filesz != 0 || memsz != 0) {
            return Err(bad());
        }
    }
    // Exact pinned dynamic-tag profile: no PT_INTERP (exact PH_TYPES), no
    // DT_NEEDED/RPATH/RUNPATH or unknown dynamic tags. No claim about
    // runtime dlopen, syscalls, libraries, or successful execution.
    let mut tags = [0; 400];
    reader.seek(SeekFrom::Start(dynamic.ok_or_else(bad)?))?;
    reader.read_exact(&mut tags)?;
    for (i, pair) in tags.as_chunks::<16>().0.iter().enumerate() {
        let tag = u64_at(pair, 0);
        let value = u64_at(pair, 8);
        if tag != DYNAMIC_TAGS.get(i).copied().unwrap_or(0)
            || (tag == 0 && value != 0)
            || (tag == 10 && value != 1)
            || ((tag == 11 || tag == 9) && value != 24)
            || (tag == 30 && value != 8)
            || (tag == 0x6fff_fffb && value != 0x0800_0001)
        {
            return Err(bad());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
