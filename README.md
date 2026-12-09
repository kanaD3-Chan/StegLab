# StegLab · 图像 / 音频 / 文本隐写与 CTF 文件分析

StegLab 是一个纯 Rust 的轻量隐写工具箱，界面参考深色玻璃 + Aqua 强调色的桌面设计。

- **图像**：LSB 嵌入/提取（1–4 bit、通道选择、PRNG 置乱）、PNG 自定义 Chunk、IEND 文件尾附加、通道/位平面、差分。
- **音频**：WAV LSB、STFT 频谱图文字、波形/语谱图、试听。
- **文本**：零宽字符、Unicode 同形字、行尾空白、X 光透视、UTF-8 Hex。
- **文件分析**：魔术字节、头尾 Hex、strings、内嵌文件扫描/提取、PNG Chunk/tEXt/zTXt、JPEG COM、LSB 快速扫描。

> 不再包含实验包、自动批改、DCT 盲水印、Echo Hiding 与教师/学生分发包。

## 快速开始

```powershell
cargo test --workspace
cargo build --release --workspace
.\target\release\steg-gui.exe
```

学生拿到 `dist\StegLab\` 后，直接双击 **`steg-gui.exe`** 即可打开；无需批处理脚本。

## GUI

左侧导航四个模块，快捷键 `1–4` 切换：

1. **图像隐写**
2. **音频隐写**
3. **文本隐写**
4. **文件分析**

文件分析页按 CTF 习惯组织：先看真实类型与魔术字节，再看头尾、strings、内嵌文件、PNG/JPEG 结构和 LSB 命中。

## CLI

```powershell
# 文件分析
.\steg-cli.exe analyze .\unknown.bin
.\steg-cli.exe analyze .\unknown.bin --json

# strings
.\steg-cli.exe strings .\unknown.bin --min-length 4 --limit 200

# 提取内嵌文件
.\steg-cli.exe carve .\unknown.jpg --out-dir .\carved

# 图像 LSB
.\steg-cli.exe embed image --carrier cover.png --secret "flag{...}" --out stego.png
.\steg-cli.exe extract image --in stego.png --method lsb --bits 1 --channels rgb

# PNG Chunk / 文件尾
.\steg-cli.exe embed image --carrier cover.png --secret "flag{...}" --out chunk.png --method chunk --chunk-type tEXt
.\steg-cli.exe extract image --in chunk.png --method chunk --chunk-type tEXt

# 音频
.\steg-cli.exe embed audio --in cover.wav --secret "flag{...}" --out stego.wav --method lsb
.\steg-cli.exe extract audio --in stego.wav --method lsb

# 频谱图文字
.\steg-cli.exe embed audio --in cover.wav --secret "STEG{SPECTR0}" --out spec.wav --method spectrogram
.\steg-cli.exe extract audio --in spec.wav --method spectrogram

# 文本
.\steg-cli.exe embed text --in carrier.txt --secret "flag{...}" --out stego.txt --method zwc
.\steg-cli.exe extract text --in stego.txt --method zwc
```

## 设计

- 纯 Rust：eframe/egui、image、hound、rustfft、crc32fast、sha2、flate2。
- 无 Python / OpenCV / FFmpeg / 外部字体运行时依赖。
- 深色玻璃面板、程序化背景光晕、Aqua 强调色，参考 `music-player-rs` 的 Spatial Aero 视觉语言。
- 所有分析与隐写处理都在本机完成。

## License

AGPL-3.0-or-later，详见仓库根目录 `LICENSE`。
