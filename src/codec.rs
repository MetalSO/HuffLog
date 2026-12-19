use crate::{
    bitstream::{Bits, Reader},
    check,
    format::{Header, serialize},
    tree::{self, Codes, Counts, Node},
};
use std::{
    io::{self, Read, Seek, Write},
    thread,
};

const CRC: [u32; 256] = {
    let mut t = [0; 256];
    let mut i = 0;
    while i < 256 {
        let mut v = i as u32;
        let mut j = 0;
        while j < 8 {
            v = if v & 1 == 1 {
                (v >> 1) ^ 0xedb88320
            } else {
                v >> 1
            };
            j += 1
        }
        t[i] = v;
        i += 1;
    }
    t
};
fn update(crc: u32, c: u8) -> u32 {
    (crc >> 8) ^ CRC[((crc as u8) ^ c) as usize]
}

pub struct Model {
    pub freq: Counts,
    pub root: Option<Node>,
    pub table: Codes,
    pub header: Header,
    pub tree: Vec<u8>,
}
pub fn scan(r: &mut impl Read, steps: bool) -> io::Result<Model> {
    let mut freq = [0u64; 256];
    let mut buf = vec![0; 65536];
    let mut crc = !0;
    loop {
        let n = r.read(&mut buf)?;
        if n == 0 {
            break;
        }
        for &c in &buf[..n] {
            freq[c as usize] += 1;
            crc = update(crc, c)
        }
    }
    let root = tree::build(&freq, steps);
    let table = tree::codes(root.as_ref());
    let bits: u128 = freq
        .iter()
        .zip(&table)
        .map(|(&f, p)| f as u128 * p.len() as u128)
        .sum();
    let header = Header {
        size: freq.iter().sum(),
        bits: bits.try_into().map_err(|_| io::Error::other("编码过长"))?,
        crc: !crc,
    };
    let tree = serialize(root.as_ref())?;
    Ok(Model {
        freq,
        root,
        table,
        header,
        tree,
    })
}

fn encode(data: &[u8], table: &Codes, b: &mut Bits<impl Write>) -> io::Result<()> {
    for &c in data {
        let code = &table[c as usize];
        check(!code.is_empty(), "源文件已改变")?;
        for &bit in code {
            b.put(bit, 1)?
        }
    }
    Ok(())
}

pub const BLOCK: usize = 256 * 1024;
pub fn compress(
    r: &mut (impl Read + Seek),
    w: impl Write,
    m: &Model,
    jobs: usize,
) -> io::Result<()> {
    r.rewind()?;
    let mut w = w;
    m.header.write(&mut w, &m.tree)?;
    let mut writer = Bits::new(w);
    let mut crc = !0;
    let mut left = m.header.size;
    let mut buf = vec![0; left.min((BLOCK * jobs) as u64) as usize];
    while left > 0 {
        let n = left.min(buf.len() as u64) as usize;
        let batch = &mut buf[..n];
        r.read_exact(batch)?;
        left -= n as u64;
        for &c in batch.iter() {
            crc = update(crc, c)
        }
        if n <= BLOCK {
            encode(batch, &m.table, &mut writer)?;
            continue;
        }
        // 每批最多 jobs 块，按提交顺序取回结果，不写入块间填充。
        thread::scope(|s| -> io::Result<()> {
            let mut handles = vec![];
            for chunk in batch.chunks(BLOCK) {
                handles.push(thread::Builder::new().spawn_scoped(
                    s,
                    move || -> io::Result<_> {
                        let mut b = Bits::new(Vec::with_capacity(chunk.len()));
                        encode(chunk, &m.table, &mut b)?;
                        let len = b.len;
                        Ok((b.finish()?, len))
                    },
                )?);
            }
            for h in handles {
                let (bytes, len) = h.join().map_err(|_| io::Error::other("编码线程异常"))??;
                writer.append(&bytes, len)?;
            }
            Ok(())
        })?;
    }
    check(
        writer.len == m.header.bits && !crc == m.header.crc && r.read(&mut [0])? == 0,
        "两次扫描内容不同",
    )?;
    writer.finish()?;
    Ok(())
}

fn walk<'a>(root: &'a Node, current: &mut &'a Node, bit: u8) -> io::Result<Option<u8>> {
    match current {
        Node::Leaf(..) => check(bit == 0, "单字符编码必须是 0")?,
        Node::Branch(_, l, r) => *current = if bit == 0 { l } else { r },
    }
    if let Node::Leaf(c, _) = **current {
        *current = root;
        Ok(Some(c))
    } else {
        Ok(None)
    }
}
pub fn decode(root: Option<&Node>, bits: &str) -> io::Result<Vec<u8>> {
    let mut out = vec![];
    let Some(root) = root else {
        check(bits.is_empty(), "空树无法译码")?;
        return Ok(out);
    };
    let mut cur = root;
    for bit in bits.bytes() {
        check(matches!(bit, b'0' | b'1'), "仅接受 0 和 1")?;
        if let Some(c) = walk(root, &mut cur, bit - b'0')? {
            out.push(c)
        }
    }
    check(std::ptr::eq(cur, root), "编码不完整")?;
    Ok(out)
}
pub fn decompress(mut r: impl Read, mut w: impl Write) -> io::Result<()> {
    let (h, tree) = Header::read(&mut r)?;
    let mut input = Reader::new(r);
    let mut crc = !0;
    let mut size = 0;
    if let Some(root) = tree.as_ref() {
        let mut cur = root;
        for _ in 0..h.bits {
            if let Some(c) = walk(root, &mut cur, input.bit()?)? {
                size += 1;
                check(size <= h.size, "译码长度超限")?;
                crc = update(crc, c);
                w.write_all(&[c])?;
            }
        }
        check(std::ptr::eq(cur, root), "编码不完整")?;
    }
    input.end()?;
    check(size == h.size && !crc == h.crc, "长度或 CRC32 校验失败")?;
    w.flush()
}
