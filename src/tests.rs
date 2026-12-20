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

// 固定旧版输出，同时约束同权节点顺序、位序、CRC 和填充。
#[test]
fn v1_compatibility() {
    let data = b"200\n200\n404\n";
    let expected = [
        0x48, 0x4c, 0x4f, 0x47, 1, 12, 0, 0, 0, 0, 0, 0, 0, 23, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0x9f,
        0x53, 0xec, 0x77, 0x4c, 0x10, 0xa4, 0xca, 0x68, 0xc5, 0x8b, 0xbc,
    ];
    assert_eq!(archive(data, 1), expected);
    for offset in [31, 34] {
        let mut bad = expected;
        bad[offset] |= 1;
        assert!(codec::decompress(&bad[..], io::sink()).is_err());
    }
}

#[test]
fn long_codes_and_partial_final_buffer() {
    let mut data = Vec::new();
    for i in 0..15 {
        data.extend(std::iter::repeat_n(i, 1 << i));
    }
    let model = scan(&mut data.as_slice(), false).unwrap();
    assert!(model.table.iter().any(|code| code.len() > 8));
    archive(&data, 1);
}

#[test]
fn reject_changed_source_and_invalid_workers() {
    let model = scan(&mut &b"ab"[..], false).unwrap();
    for data in ["a", "aba", "ac", "ba"] {
        assert!(codec::compress(&mut Cursor::new(data), io::sink(), &model, 1).is_err());
    }
    for jobs in [0, codec::MAX_THREADS + 1] {
        assert!(codec::compress(&mut Cursor::new("ab"), io::sink(), &model, jobs).is_err());
    }
}

#[test]
fn output_preserves_existing_files_and_cleans_up_failed_extraction() {
    use std::fs;
    let dir = env::temp_dir().join(format!("hufflog-output-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("result");
    let dest = path.to_str().unwrap();
    let mut bad = archive(&[42; 16384], 1);
    bad[23] ^= 1;
    assert!(output(dest, |w| codec::decompress(&bad[..], w)).is_err());
    assert!(!path.exists());
    fs::write(&path, b"original").unwrap();
    assert_eq!(
        output(dest, |_| panic!("existing file opened"))
            .unwrap_err()
            .kind(),
        io::ErrorKind::AlreadyExists
    );
    assert_eq!(fs::read(&path).unwrap(), b"original");
    fs::remove_file(path).unwrap();
    fs::remove_dir(dir).unwrap();
}
