use crate::{
    bitstream::{Bits, Reader},
    check,
    tree::Node,
};
use std::io::{self, Read, Write};

pub const HEADER: u64 = 27;
pub struct Header {
    pub size: u64,
    pub bits: u64,
    pub crc: u32,
}
fn save(n: &Node, b: &mut Bits<Vec<u8>>) -> io::Result<()> {
    match n {
        Node::Leaf(c, _) => {
            b.put(1, 1)?;
            b.put(*c, 8)
        }
        Node::Branch(_, l, r) => {
            b.put(0, 1)?;
            save(l, b)?;
            save(r, b)
        }
    }
}
pub fn serialize(root: Option<&Node>) -> io::Result<Vec<u8>> {
    let mut b = Bits::new(vec![]);
    if let Some(n) = root {
        save(n, &mut b)?
    }
    b.finish()
}
fn restore(r: &mut Reader<&[u8]>, depth: usize, seen: &mut [bool; 256]) -> io::Result<Node> {
    if r.bit()? == 1 {
        let mut c = 0;
        for _ in 0..8 {
            c = (c << 1) | r.bit()?
        }
        check(!seen[c as usize], "重复叶节点")?;
        seen[c as usize] = true;
        // 译码只依赖树形和字节值，文件不存频率。
        Ok(Node::Leaf(c, 0))
    } else {
        check(depth < 255, "树深超过限制")?;
        Ok(Node::join(
            restore(r, depth + 1, seen)?,
            restore(r, depth + 1, seen)?,
        ))
    }
}
impl Header {
    pub fn write(&self, w: &mut impl Write, tree: &[u8]) -> io::Result<()> {
        w.write_all(b"HLOG\x01")?;
        w.write_all(&self.size.to_le_bytes())?;
        w.write_all(&self.bits.to_le_bytes())?;
        w.write_all(&(tree.len() as u16).to_le_bytes())?;
        w.write_all(&self.crc.to_le_bytes())?;
        w.write_all(tree)
    }
    pub fn read(r: &mut impl Read) -> io::Result<(Self, Option<Node>)> {
        fn take<const N: usize>(r: &mut impl Read) -> io::Result<[u8; N]> {
            let mut a = [0; N];
            r.read_exact(&mut a)?;
            Ok(a)
        }
        check(&take::<5>(r)? == b"HLOG\x01", "文件标识或版本错误")?;
        let size = u64::from_le_bytes(take(r)?);
        let bits = u64::from_le_bytes(take(r)?);
        let len = u16::from_le_bytes(take(r)?) as usize;
        let crc = u32::from_le_bytes(take(r)?);
        check(
            len <= 320
                && (len == 0) == (size == 0)
                && bits >= size
                && bits <= size.saturating_mul(255),
            "文件头长度异常",
        )?;
        let root = if len == 0 {
            None
        } else {
            let mut tree = vec![0; len];
            r.read_exact(&mut tree)?;
            let mut reader = Reader::new(tree.as_slice());
            let n = restore(&mut reader, 0, &mut [false; 256])?;
            reader.end()?;
            Some(n)
        };
        Ok((Self { size, bits, crc }, root))
    }
}
