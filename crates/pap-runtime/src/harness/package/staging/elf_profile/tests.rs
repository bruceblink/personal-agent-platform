use super::*;
use std::io::Cursor;

fn put16(bytes: &mut [u8], offset: usize, n: u16) {
    bytes[offset..offset + 2].copy_from_slice(&n.to_le_bytes());
}
fn put32(bytes: &mut [u8], offset: usize, n: u32) {
    bytes[offset..offset + 4].copy_from_slice(&n.to_le_bytes());
}
fn put64(bytes: &mut [u8], offset: usize, n: u64) {
    bytes[offset..offset + 8].copy_from_slice(&n.to_le_bytes());
}
fn fixture() -> Vec<u8> {
    let mut b = vec![0u8; 0x5000];
    b[..16].copy_from_slice(&[0x7f, b'E', b'L', b'F', 2, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    put16(&mut b, 16, 3);
    put16(&mut b, 18, 62);
    put32(&mut b, 20, 1);
    put64(&mut b, 24, 0x1100);
    put64(&mut b, 32, 64);
    put16(&mut b, 52, 64);
    put16(&mut b, 54, 56);
    put16(&mut b, 56, 9);
    let segments = [
        (0, 0, 0x1000, 0x1000, 4096),
        (0x1000, 0x1000, 0x1000, 0x1000, 4096),
        (0x2000, 0x2000, 0x1000, 0x1000, 4096),
        (0x3000, 0x3000, 0x1000, 0x1000, 4096),
        (0x3100, 0x3100, 400, 400, 8),
        (0x3000, 0x3000, 8, 16, 8),
        (0x2100, 0x2100, 32, 32, 4),
        (0, 0, 0, 0, 16),
        (0x3000, 0x3000, 0x100, 0x100, 1),
    ];
    for (i, (off, addr, fs, ms, align)) in segments.into_iter().enumerate() {
        let p = 64 + i * 56;
        put32(&mut b, p, PH_TYPES[i]);
        put32(&mut b, p + 4, PH_FLAGS[i]);
        put64(&mut b, p + 8, off);
        put64(&mut b, p + 16, addr);
        put64(&mut b, p + 32, fs);
        put64(&mut b, p + 40, ms);
        put64(&mut b, p + 48, align);
    }
    for (i, tag) in DYNAMIC_TAGS.into_iter().enumerate() {
        let v = match tag {
            10 => 1,
            11 | 9 => 24,
            30 => 8,
            0x6fff_fffb => 0x0800_0001,
            _ => 0,
        };
        put64(&mut b, 0x3100 + i * 16, tag);
        put64(&mut b, 0x3100 + i * 16 + 8, v);
    }
    b
}
fn run(b: Vec<u8>) -> Result<(), StageError> {
    let len = b.len() as u64;
    verify(&mut Cursor::new(b), len)
}
#[test]
fn fixed_static_pie_profile() {
    assert_eq!(run(fixture()), Ok(()));
}
#[test]
fn rejects_wrong_architecture_and_interpreter() {
    let mut b = fixture();
    put16(&mut b, 18, 183);
    assert_eq!(run(b), Err(bad()));
    let mut b = fixture();
    put32(&mut b, 64 + 4 * 56, 3);
    assert_eq!(run(b), Err(bad()));
}
#[test]
fn rejects_wx_and_entry_outside_file_backed_rx() {
    let mut b = fixture();
    put32(&mut b, 64 + 56 + 4, 7);
    assert_eq!(run(b), Err(bad()));
    let mut b = fixture();
    put64(&mut b, 24, 0x2000);
    assert_eq!(run(b), Err(bad()));
    let mut b = fixture();
    put64(&mut b, 64 + 56 + 32, 0x80);
    assert_eq!(run(b), Err(bad()));
}
#[test]
fn rejects_exec_stack_and_external_dynamic_dependencies() {
    let mut b = fixture();
    put32(&mut b, 64 + 7 * 56 + 4, 7);
    assert_eq!(run(b), Err(bad()));
    let mut b = fixture();
    put64(&mut b, 0x3100, 1);
    assert_eq!(run(b), Err(bad()));
    let mut b = fixture();
    put64(&mut b, 0x3100 + 21 * 16, 1);
    assert_eq!(run(b), Err(bad()));
}
#[test]
fn rejects_out_of_bounds_overflow_and_dynamic_mapping_mismatch() {
    let mut b = fixture();
    put64(&mut b, 64 + 56 + 8, u64::MAX);
    assert_eq!(run(b), Err(bad()));
    let mut b = fixture();
    put64(&mut b, 64 + 4 * 56 + 8, 0x4f00);
    assert_eq!(run(b), Err(bad()));
    let mut b = fixture();
    put64(&mut b, 64 + 4 * 56 + 16, 0x3200);
    assert_eq!(run(b), Err(bad()));
    let mut b = fixture();
    b.truncate(64);
    assert_eq!(run(b), Err(bad()));
}
