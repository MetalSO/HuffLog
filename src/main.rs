mod bitstream;
mod codec;
mod format;
mod tree;
use codec::{Model, scan};
use std::{
    env,
    fs::{File, remove_file},
    io::{self, BufReader, BufWriter, Read, Write},
};
const HELP: &str = "HuffLog | 静态哈夫曼日志压缩
  analyze INPUT [--steps] [--tree] [--compare] [--dot FILE]
  compress INPUT -o OUTPUT [--threads 1..32]
  decompress ARCHIVE -o OUTPUT
  decode INPUT BITS
  test ARCHIVE
  verify INPUT ARCHIVE
输出路径须为新文件。decode 使用原日志的频率表。";
fn check(ok: bool, msg: &str) -> io::Result<()> {
    if ok {
        Ok(())
    } else {
        Err(io::Error::new(io::ErrorKind::InvalidData, msg.to_owned()))
    }
}
fn open(path: &str) -> io::Result<File> {
    File::open(path).map_err(|e| io::Error::new(e.kind(), format!("无法打开 {path}：{e}")))
}

fn output(path: &str, write: impl FnOnce(BufWriter<File>) -> io::Result<()>) -> io::Result<()> {
    let file = File::create_new(path)
        .map_err(|e| io::Error::new(e.kind(), format!("无法创建 {path}：{e}")))?;
    let result = write(BufWriter::new(file));
    if result.is_err() {
        let _ = remove_file(path);
    }
    result
}
fn report(m: &Model, compare: bool) -> io::Result<()> {
    let n = m.header.size;
    let bits = m.header.bits;
    let size = format::HEADER + m.tree.len() as u64 + bits.div_ceil(8);
    let mut entropy = 0.;
    let mut k = 0u32;
    println!("字节\t符号\t次数\t占比\t编码");
    for (i, code) in m.table.iter().enumerate() {
        if code.is_empty() {
            continue;
        }
        k += 1;
        check(
            !m.table
                .iter()
                .enumerate()
                .any(|(j, b)| i != j && b.starts_with(code)),
            "编码存在前缀冲突",
        )?;
        let f = m.freq[i];
        let p = f as f64 / n as f64;
        entropy -= p * p.log2();
        println!(
            "{i}\t{}\t{f}\t{:.2}%\t{}",
            tree::label(i as u8),
            p * 100.,
            code.iter()
                .map(|&v| char::from(b'0' + v))
                .collect::<String>()
        );
    }
    println!("前缀校验通过 | {k} 种字节 | 原始 {n} B | 有效编码 {bits} bit");
    println!(
        "文件头 {} B + 树 {} B + 数据 {} B = 预计 {size} B",
        format::HEADER,
        m.tree.len(),
        bits.div_ceil(8)
    );
    if n > 0 {
        let avg = bits as f64 / n as f64;
        let ratio = size as f64 / n as f64 * 100.;
        println!("信息熵 {entropy:.4} | 平均码长 {avg:.4} bit/字节");
        println!(
            "编码节省 {:.2}% | 文件占比 {ratio:.2}% | 实际节省 {:.2}%",
            100. - avg * 12.5,
            100. - ratio
        );
        if compare {
            let width = (32 - (k - 1).leading_zeros()).max(1);
            println!(
                "有效位数对比 | 8 位存储 {} | {width} 位定长 {} | 哈夫曼 {bits}",
                n as u128 * 8,
                n as u128 * width as u128
            );
            if m.freq[128..].iter().all(|&v| v == 0) {
                println!("7 位 ASCII {} bit", n as u128 * 7)
            }
        }
    }
    Ok(())
}
struct Compare(BufReader<File>);
impl Write for Compare {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        let mut buf = [0; 8192];
        let n = b.len().min(buf.len());
        self.0.read_exact(&mut buf[..n])?;
        check(b[..n] == buf[..n], "原文与还原内容不同")?;
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
fn run() -> io::Result<()> {
    let args = env::args_os()
        .skip(1)
        .map(|arg| {
            arg.into_string()
                .map_err(|_| io::Error::other("参数必须是有效的 Unicode 文本"))
        })
        .collect::<io::Result<Vec<_>>>()?;
    let a: Vec<_> = args.iter().map(String::as_str).collect();
    match a.as_slice() {
        [] | ["--help" | "-h"] => println!("{HELP}"),
        ["analyze", src, options @ ..] => {
            let mut flags = options;
            let (mut steps, mut show, mut compare, mut dot) = (false, false, false, None);
            while !flags.is_empty() {
                match flags {
                    ["--steps", rest @ ..] => {
                        steps = true;
                        flags = rest
                    }
                    ["--tree", rest @ ..] => {
                        show = true;
                        flags = rest
                    }
                    ["--compare", rest @ ..] => {
                        compare = true;
                        flags = rest
                    }
                    ["--dot", file, rest @ ..] if dot.is_none() && !file.starts_with("--") => {
                        dot = Some(file);
                        flags = rest
                    }
                    _ => return Err(io::Error::other(HELP)),
                }
            }
            let m = scan(&mut open(src)?, steps)?;
            report(&m, compare)?;
            if show {
                tree::draw(m.root.as_ref(), io::stdout().lock(), false)?
            }
            if let Some(path) = dot {
                output(path, |mut w| {
                    tree::draw(m.root.as_ref(), &mut w, true)?;
                    w.flush()
                })?
            }
        }
        ["compress", src, "-o", dest, opts @ ..] => {
            let jobs = match opts {
                [] => 1,
                ["--threads", j] => j.parse().unwrap_or(0),
                _ => return Err(io::Error::other(HELP)),
            };
            check(
                (1..=codec::MAX_THREADS).contains(&jobs),
                "线程数应在 1 至 32 之间",
            )?;
            let mut r = open(src)?;
            let m = scan(&mut r, false)?;
            output(dest, |w| codec::compress(&mut r, w, &m, jobs))?;
            println!(
                "{} B -> {} B",
                m.header.size,
                std::fs::metadata(dest)?.len()
            );
        }
        ["decompress", src, "-o", dest] => {
            let r = BufReader::new(open(src)?);
            output(dest, |w| codec::decompress(r, w))?;
            println!("已还原，CRC32 校验通过");
        }
        ["test", archive] => {
            codec::decompress(BufReader::new(open(archive)?), io::sink())?;
            println!("归档结构、长度及 CRC32 校验通过");
        }
        ["verify", src, archive] => {
            let mut cmp = Compare(BufReader::new(open(src)?));
            codec::decompress(BufReader::new(open(archive)?), &mut cmp)?;
            check(cmp.0.read(&mut [0])? == 0, "原文更长")?;
            println!("逐字节一致");
        }
        ["decode", src, bits] => {
            let m = scan(&mut open(src)?, false)?;
            io::stdout().write_all(&codec::decode(m.root.as_ref(), bits)?)?;
        }
        _ => return Err(io::Error::other(HELP)),
    }
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("错误：{e}");
        std::process::exit(1)
    }
}

#[cfg(test)]
mod tests;
