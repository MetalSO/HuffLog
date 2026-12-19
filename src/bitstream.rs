use crate::check;
use std::io::{self, Read, Write};

// 从高位开始写。跨块时保留不足一个字节的部分。
pub struct Bits<W> {
    out: W,
    buf: u16,
    used: u8,
    pub len: u64,
}
impl<W: Write> Bits<W> {
    pub fn new(out: W) -> Self {
        Self {
            out,
            buf: 0,
            used: 0,
            len: 0,
        }
    }
    pub fn put(&mut self, value: u8, width: u8) -> io::Result<()> {
        self.buf = (self.buf << width) | value as u16;
        self.used += width;
        self.len += width as u64;
        if self.used >= 8 {
            self.used -= 8;
            self.out.write_all(&[(self.buf >> self.used) as u8])?;
            self.buf &= (1 << self.used) - 1;
        }
        Ok(())
    }
    pub fn append(&mut self, data: &[u8], bits: u64) -> io::Result<()> {
        let bytes = (bits / 8) as usize;
        if self.used == 0 {
            self.out.write_all(&data[..bytes])?;
            self.len += bytes as u64 * 8
        } else {
            for &v in &data[..bytes] {
                self.put(v, 8)?
            }
        }
        let rest = (bits % 8) as u8;
        if rest > 0 {
            self.put(data[bytes] >> (8 - rest), rest)?
        }
        Ok(())
    }
    pub fn finish(mut self) -> io::Result<W> {
        if self.used != 0 {
            self.out.write_all(&[(self.buf << (8 - self.used)) as u8])?
        }
        self.out.flush()?;
        Ok(self.out)
    }
}
pub struct Reader<R> {
    input: R,
    buf: u8,
    left: u8,
}
impl<R: Read> Reader<R> {
    pub fn new(input: R) -> Self {
        Self {
            input,
            buf: 0,
            left: 0,
        }
    }
    pub fn bit(&mut self) -> io::Result<u8> {
        if self.left == 0 {
            self.input.read_exact(std::slice::from_mut(&mut self.buf))?;
            self.left = 8
        }
        self.left -= 1;
        let bit = self.buf >> 7;
        self.buf <<= 1;
        Ok(bit)
    }
    pub fn end(mut self) -> io::Result<()> {
        check(
            self.buf == 0 && self.input.read(&mut [0])? == 0,
            "填充位非零或存在多余数据",
        )
    }
}
