# HuffLog

HuffLog 是用 Rust 编写的静态哈夫曼日志压缩工具。它能统计字节频率、展示建树过程、压缩日志、独立解压 `.hlog` 文件，并逐字节核对还原结果。

**适用场景**是已归档的日志。压缩时会读取原文件两遍，请使用内容不再变化的文件。程序按字节编码，中文、空格和换行符都会原样还原。

[安装依赖](#安装依赖) · [编译与测试](#编译与测试) · [快速体验](#快速体验) · [命令速查](#命令速查) · [常见问题](#常见问题)

## 安装依赖

Rust 代码只使用标准库，无需安装第三方 crate。Git 用于克隆仓库，Graphviz 仅在需要把 DOT 文件渲染成图片时使用。

### Windows（PowerShell）

1. 安装 [Git for Windows](https://git-scm.com/install/windows)。也可以在 GitHub 下载 ZIP 并解压，跳过克隆命令。
2. 从 [Rust 安装页](https://rust-lang.org/tools/install/) 下载并运行 `rustup-init.exe`，按提示安装 rustup、Rust 和 Cargo。
3. 使用默认 MSVC 工具链时，按安装器提示安装 [Visual Studio C++ 生成工具](https://visualstudio.microsoft.com/visual-cpp-build-tools/)，选择“使用 C++ 的桌面开发”，保留 MSVC 和 Windows SDK 组件。
4. 重新打开 PowerShell，执行 `rustup --version` 和 `git --version` 检查安装结果。使用 ZIP 时可跳过 Git 检查。

### Ubuntu / Debian 与 macOS

Ubuntu / Debian 先安装 Git、下载工具和编译工具。

```bash
sudo apt update
sudo apt install -y git curl build-essential
```

macOS 可运行 `xcode-select --install` 安装命令行开发工具。然后在 Linux 或 macOS 终端执行 [rustup 官方安装命令](https://rust-lang.org/tools/install/)，安装完成后重新打开终端。

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

## 编译与测试

首次获取项目时执行以下命令。已有源码时直接进入包含 `Cargo.toml` 的目录。

```shell
git clone https://github.com/MetalSO/HuffLog.git
cd HuffLog
```

[工具链配置](rust-toolchain.toml) 指定了 Rust 1.100.1。首次安装工具链需要联网，已安装对应版本时可以跳过第一行。

```shell
rustup toolchain install 1.100.1 --profile minimal
rustc --version
cargo --version
cargo test --locked
cargo build --release
cargo run --release -- --help
```

`cargo run --release --` 中的独立参数 `--` 将后续参数交给 HuffLog。编译完成后也能直接运行程序。

| 系统 | 查看帮助 |
| --- | --- |
| Windows PowerShell | `.\target\release\hufflog.exe --help` |
| Linux / macOS | `./target/release/hufflog --help` |

## 快速体验

以下命令均在项目根目录执行，不依赖仓库外的样例。先按系统任选一条命令，在新建的 `demo` 目录中生成三行状态码，分别为 `200`、`200` 和 `404`。每行以 LF 结尾，文件共 12 字节。

**Windows PowerShell**

```powershell
if (New-Item -ItemType Directory -Path demo -ErrorAction Stop) {
    [IO.File]::WriteAllText((Join-Path $PWD "demo/status.log"), "200`n200`n404`n", [Text.Encoding]::ASCII)
}
```

**Linux / macOS**

```bash
mkdir demo && printf '200\n200\n404\n' > demo/status.log
```

### 分析频率与手动译码

```shell
cargo run --release -- analyze demo/status.log --steps --tree --compare --dot demo/tree.dot
cargo run --release -- decode demo/status.log 1100010
```

| 字节 | 次数 | 编码 |
| --- | ---: | --- |
| `0` | 5 | `0` |
| LF 换行符 | 3 | `10` |
| `2` | 2 | `110` |
| `4` | 2 | `111` |

从根节点沿 0 走左边，沿 1 走右边。到达叶子就输出一个字节并回到根节点。因此 `110 0 0 10` 对应 `200` 和一个换行符。实际传给 `decode` 的位串不能包含空格。

### 压缩、独立解压与校验

```shell
cargo run --release -- compress demo/status.log -o demo/status.hlog
cargo run --release -- decompress demo/status.hlog -o demo/restored.log
cargo run --release -- verify demo/status.log demo/status.hlog
```

预期依次看到以下结果。

```text
12 B -> 35 B
已还原，CRC32 校验通过
逐字节一致
```

- `decompress` 从压缩包重建树，只需要 `.hlog` 文件和程序。CRC32 用于检测意外损坏，不能证明文件未被恶意篡改。
- `verify` 需要原始日志和压缩包，边解压边比较，不会再生成还原文件。
- 这里的 23 个有效编码位只占 3 字节，加上 27 字节文件头和 5 字节树，合计 35 字节。短日志可能越压越大。

**再次运行**时请换一个新目录或新输出文件名。HuffLog 要求输出目录已存在，且 `-o` 和 `--dot` 指定的文件尚不存在。

如果原文已移走，可运行 `cargo run --release -- test demo/status.hlog` 检查归档。该命令会读取整个压缩包，成功时退出码为 0，检测到损坏或读取失败时退出码为 1。仍保留原文时，可用 `verify` 进一步逐字节核对。

### 处理自己的日志

假设项目根目录已有 `audit.log`，可直接运行以下命令。路径含空格时请用双引号包住整个路径。

```shell
cargo run --release -- analyze audit.log --compare
cargo run --release -- compress audit.log -o audit.hlog --threads 4
cargo run --release -- verify audit.log audit.hlog
cargo run --release -- decompress audit.hlog -o restored.log
```

默认单线程。`--threads` 接受 1 到 32 的整数，须放在输出路径之后。每块为 256 KiB，只有一批包含多个块时才会并行编码。频率统计、写入和解压保持串行。

## 命令速查

以下省略 `cargo run --release --` 前缀。方括号表示可选参数，实际使用时不要输入方括号。

| 命令 | 功能 |
| --- | --- |
| `analyze INPUT [--steps] [--tree] [--compare] [--dot FILE]` | 输出频率、编码、前缀校验、信息熵和预计压缩大小 |
| `compress INPUT -o OUTPUT [--threads N]` | 压缩原始文件 |
| `decompress ARCHIVE -o OUTPUT` | 将压缩包还原到新文件 |
| `decode INPUT BITS` | 用原始样本建树，译码手动输入的 01 串 |
| `test ARCHIVE` | 无需原文，完整解码并检查树、填充位、长度及 CRC32，不生成文件 |
| `verify INPUT ARCHIVE` | 将原文件与压缩包还原内容逐字节比较 |

`analyze` 可组合使用以下选项。

- `--steps` 显示每次合并的节点编号和权值。叶节点以字节值编号，内部节点从 256 开始编号。
- `--tree` 在终端打印树。缩进表示深度，`*` 表示根节点。
- `--compare` 对比 8 位存储、按字节种类数计算的定长编码和哈夫曼编码。纯 ASCII 输入还会显示 7 位基准。
- `--dot FILE` 写出 Graphviz 树描述文件。导出本身无需安装 Graphviz。

### 可选的树形图

Windows 使用 [Graphviz 安装包](https://graphviz.org/download/) 并将其 `bin` 目录加入 PATH。Ubuntu / Debian 可运行 `sudo apt install graphviz`，已安装 Homebrew 的 macOS 可运行 `brew install graphviz`。完成快速体验后执行以下命令，用浏览器打开 `demo/tree.svg`。

```shell
dot -V
dot -Tsvg demo/tree.dot -o demo/tree.svg
```

## 常见问题

| 现象 | 处理方法 |
| --- | --- |
| 找不到 `cargo` | 安装 rustup 后重新打开终端，检查用户目录下的 `.cargo/bin` 是否在 PATH 中 |
| Windows 报错找不到 `link.exe` | 在 Visual Studio Installer 中补装 MSVC 和 Windows SDK |
| 找不到 `Cargo.toml` | 切换到 HuffLog 项目根目录 |
| 输出文件已存在 | 换一个未使用的输出路径，程序不会覆盖已有文件 |
| 译码不完整或结果不符 | 使用生成编码表的同一份样本，检查 LF、CRLF、末尾换行和 UTF-8 BOM 是否发生变化 |
| 两次扫描内容不同 | 先将正在追加写入的日志归档，再压缩稳定的副本 |

## 算法与文件格式

1. [频率统计与压缩](src/codec.rs) 首次扫描统计 256 种字节的频率和 CRC32。第二次扫描使用同一张编码表，各块按原顺序合并有效位。
2. [哈夫曼树](src/tree.rs) 用手写小根堆反复合并最小的两个节点，同权时按创建顺序选择。父节点通过 `Box` 持有子树。递归遍历只给叶子分配编码，保证前缀无歧义。空文件无树，单一字节编码为 `0`。
3. [文件格式](src/format.rs) 先序保存树。`0` 表示内部节点，其后依次是左右子树。`1` 表示叶子，其后为 8 位字节值。非空树含 k 种字节时占 10k−1 位。
4. [位流读写](src/bitstream.rs) 从高位开始，树与数据分别在末尾补零至整字节。固定线程数下，工作内存不随文件长度增长。

HLOG v1 的固定头共 27 字节，多字节整数使用小端序。文件头后依次存放树和压缩数据。

| 字段（按写入顺序） | 字节数 |
| --- | ---: |
| 文件标识 `HLOG` | 4 |
| 版本号 `1` | 1 |
| 原始字节数 | 8 |
| 有效编码位数 | 8 |
| 树字节数 | 2 |
| 原文 CRC32 | 4 |

有效编码位数 B 是各字节频率与码长乘积之和。预计文件大小为 `27 + 树字节数 + ceil(B / 8)`。编码节省只计算有效位，实际节省率为 `(1 − 压缩文件大小 / 原始文件大小) × 100%`。空文件不计算比例。
