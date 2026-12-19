# HuffLog

用 Rust 实现的静态哈夫曼日志压缩工具。适用于已归档、两遍扫描期间内容不变的文件。按字节统计，UTF-8 中文会拆成多个字节，解压保留原始内容。核心程序只依赖 Rust 标准库。

## 运行

项目选用 Rust 1.100.1。将自己的日志放在项目根目录并命名为 audit.log，在项目目录执行以下 PowerShell 命令。输出文件须使用新路径，以免覆盖已有文件。

```powershell
cargo test
cargo build --release
$exe = ".\target\release\hufflog.exe"
& $exe analyze audit.log --compare
& $exe compress audit.log -o audit.hlog --threads 4
& $exe decompress audit.hlog -o restored.log
& $exe verify audit.log audit.hlog
```

解压只需要程序和压缩文件。verify 额外读取原始日志，边解压边逐字节比较，不写出临时日志。内置 CRC32 可发现意外损坏，不能用于证明日志未被恶意修改。

## 看懂一棵树

以下命令会写入 status.log，请先确认同名文件无需保留。

```powershell
[IO.File]::WriteAllText((Join-Path $PWD "status.log"), "200`n200`n404`n", [Text.Encoding]::ASCII)
& $exe analyze status.log --steps --tree --compare --dot tree.dot
& $exe decode status.log 1100010
```



样例是三行 HTTP 状态码，使用 LF 换行。蓝色节点是合并权值，绿色叶子显示字节及次数。从根出发沿标有 0 或 1 的边走，到达叶子就输出字节，随后回到根。110 | 0 | 0 | 10 译成 200 和换行。decode 根据原始样本生成树，输入必须与该树的编码规则匹配。

--steps 中叶节点编号等于字节值，内部节点从 256 递增。--dot 导出 Graphviz 文本，已安装 Graphviz 时可用 `dot -Tsvg tree.dot -o tree.svg` 生成新图。样例换行符会影响编码表，建议保持 LF。

## 实现与实验

1. src/codec.rs 第一遍扫描统计 256 项频率与 CRC32。src/tree.rs 用数组实现小根堆，按权值及创建顺序选出两个最小节点。先出堆的作为左孩子。合并后父节点通过 Box 持有两个孩子。
2. DFS 递归追加 0 或 1，返回时回溯。只有叶子拥有编码，故不存在一个码字是另一个的前缀。空文件无树，单一字节约定使用 0。
3. 第二遍扫描按表编码。默认单线程，可指定 1 到 32 个线程。每批最多处理线程数乘以 256 KiB 的输入，超过一块才并行。各块共用同一棵树，按原顺序拼入位缓冲区，丢弃中间块填充。统计、写出和解压串行。多线程有调度和拼接成本，速度需按实际文件测量。
4. src/format.rs 先序保存树。src/bitstream.rs 高位优先，树与数据分别在末尾补零至整字节。译码检查树、填充、有效长度、结束位置和 CRC32。

### HLOG v1

固定头依次为 HLOG（4 字节）、版本 1（1）、原始字节数（8）、有效编码位数（8）、树字节数（2）、原文 CRC32（4）。整数用小端序。后接树和压缩数据。树中 0 表示内部节点并递归跟随左右子树，1 后接 8 位原始字节表示叶子。共 k 种字节时非空树占 10k−1 位。

有效编码位数 B 等于各频率与对应码长乘积之和。文件大小为 27 + 树字节数 + ceil(B/8)。文件占比为压缩文件大小除以原文件大小，空间节省率等于 1 减去文件占比。空文件不计算比例。--compare 仅比较有效位，纯 ASCII 输入还会显示 7 位基准。

| 样例 | 原始字节 | 编码位数 | 文件字节 | 实际节省率 |
|---|---:|---:|---:|---:|
| audit.log | 756 | 3571 | 521 | 31.08% |
| status.log | 12 | 23 | 35 | −191.67% |

小文件可能因文件头和树而变大。字节种类固定时，压缩和解压均为线性时间，线程数固定时工作内存不随文件长度增长。自适应哈夫曼和词元字典留作后续拓展。
