use super::*;
use std::io::Cursor;
fn archive(data: &[u8], jobs: usize) -> Vec<u8> {
    let mut r = Cursor::new(data);
    let m = scan(&mut r, false).unwrap();
    let mut out = vec![];
    codec::compress(&mut r, &mut out, &m, jobs).unwrap();
    assert_eq!(
        out.len() as u64,
        format::HEADER + m.tree.len() as u64 + m.header.bits.div_ceil(8)
    );
    let mut restored = vec![];
    codec::decompress(&out[..], &mut restored).unwrap();
    assert_eq!(restored, data);
    out
}
#[test]
fn special_cases() {
    archive(&[], 1);
    archive(&[255; 333], 1);
    archive(&(0..=255).collect::<Vec<u8>>(), 1);
    archive("中文日志\r\n\t\0".as_bytes(), 1);
}
#[test]
fn known_wpl() {
    let mut f = [0; 256];
    f[65..71].copy_from_slice(&[5, 9, 12, 13, 16, 45]);
    let root = tree::build(&f, false);
    let table = tree::codes(root.as_ref());
    assert_eq!(
        table
            .iter()
            .zip(f)
            .map(|(c, n)| c.len() as u64 * n)
            .sum::<u64>(),
        224
    );
    assert_eq!(
        codec::decode(root.as_ref(), "01100100111").unwrap(),
        b"FACE"
    );
    for s in ["1", "110", "0x"] {
        assert!(codec::decode(root.as_ref(), s).is_err())
    }
}
#[test]
fn parallel_join() {
    let data: Vec<_> = (0..codec::BLOCK * 5 + 7).map(|i| b"abaca"[i % 5]).collect();
    let one = archive(&data, 1);
    for jobs in [2, 4] {
        assert_eq!(archive(&data, jobs), one)
    }
}
#[test]
fn damaged() {
    let a = archive(b"123456789", 1);
    assert_eq!(a[23..27], 0xcbf43926u32.to_le_bytes());
    for end in 0..a.len() {
        assert!(codec::decompress(&a[..end], io::sink()).is_err())
    }
    for i in 0..a.len() {
        let mut b = a.clone();
        b[i] ^= 128;
        assert!(codec::decompress(&b[..], io::sink()).is_err());
    }
    let mut b = a;
    b.push(0);
    assert!(codec::decompress(&b[..], io::sink()).is_err())
}
