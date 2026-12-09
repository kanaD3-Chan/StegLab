# StegLab CTF 隐写与文件分析手册

本手册按 CTF Misc 的常用流程整理，重点参考：

- 《隐写术入门》：魔术字节、文件尾、strings、LSB、频谱图、盲水印差分、压缩包分析。
- 《图像取证与隐写分析》：文件类型、EXIF、PNG Chunk、JPEG 注释/隐写、颜色通道、位平面、频域。

StegLab 把其中可纯 Rust 实现、且课堂/比赛最常用的部分做成了桌面工具与 CLI。

> 分发版打开方式：进入 `StegLab` 文件夹，直接双击 **`steg-gui.exe`**。不要依赖批处理脚本。

---

## 1. 拿到文件先做什么

### 1.1 不信任扩展名

打开 **文件分析** 页，选择文件。第一眼只看：

- 真实类型：`PNG 图像`、`JPEG 图像`、`ZIP 压缩包`、`PDF 文档`……
- 魔术字节：PNG `89 50 4E 47`，JPEG `FF D8 FF`，ZIP `50 4B 03 04`。
- 大小与 SHA-256。
- 头 32 字节 / 尾 64 字节 Hex。

如果扩展名是 `.jpg`，真实类型却是 ZIP，先改后缀再分析，往往就是第一层。

### 1.2 检查文件尾

PNG 逻辑上以 `IEND` 结束，JPEG 以 `FF D9` 结束。文件尾之后如果还有数据，通常就是附加载荷。

StegLab 的 **文件分析 → 内嵌文件** 会扫描常见签名并给出偏移。点击 **提取内嵌文件** 可把每一段切出来。

CLI：

```powershell
.\steg-cli.exe analyze .\suspicious.png
.\steg-cli.exe carve .\suspicious.png --out-dir .\carved
```

### 1.3 strings

```powershell
.\steg-cli.exe strings .\suspicious.bin --min-length 4 --limit 300
```

GUI 的 **Strings** 标签直接列出偏移与文本，可一键复制。

### 1.4 内嵌文件

StegLab 识别：

- PNG / JPEG / GIF / BMP / WAV
- ZIP / PDF / RAR / 7z

对于 PNG/JPEG/ZIP/PDF/BMP/WAV，会尽量计算真实文件长度；未知格式从偏移切到文件尾。

---

## 2. 图像隐写

### 2.1 LSB 提取

GUI：

1. **图像隐写** → 打开载密图。
2. 算法选 **LSB 最低位**。
3. 位深 1，通道依次尝试 RGB / R / G / B。
4. 载荷模式先试 **Raw**，再试 **Framed**。
5. 点 **提取**。

CLI：

```powershell
.\steg-cli.exe extract image --in stego.png --method lsb --bits 1 --channels rgb
```

如果不知道通道/位深，直接看 **文件分析 → LSB 扫描**：它会尝试 R/G/B/RGB 的低 1–4 位与 0–7 单 bit 平面，在字节流里寻找可打印字符串。

### 2.2 通道与位平面

**图像隐写 → 通道与位平面**：

- 切换 R / G / B / 亮度。
- 查看 bit 0–7。
- 顺序 LSB 常在 bit 0 的前部/顶部留下规则噪点。
- 若题目把信息画在某个 bit 平面，直接肉眼读。

### 2.3 差分对比

两张图（原图/载密图）相减并放大：

- ×16 / ×64 灰度放大。
- 二值高亮。

适合盲水印、轻微改色、LSB 写入位置等问题。

### 2.4 PNG Chunk

**图像隐写 → PNG 结构**：

- 查看 `IHDR / IDAT / IEND / tEXt / zTXt / stEg`。
- CRC 错误标红；非标准块标“可疑”。
- 输入 Chunk 类型可直接提取并解码。

文件分析页还会自动解析 `tEXt / zTXt / iTXt` 文本。

### 2.5 JPEG 注释

文件分析页会解析 JPEG `COM`（`FF FE`）段。CTF 中常把提示或 Base64 放在这里。

### 2.6 频域

StegLab 不做完整 FFT 频谱图可视化成像，但保留图像分析中的通道/位平面与差分。若题目是 DCT/FFT 水印，建议结合 Python/OpenCV 与 StegSolve 继续分析。

---

## 3. 音频隐写

### 3.1 语谱图

**音频隐写** → 打开 WAV → **语谱图** → 勾选 **高频放大 10–20 kHz**。

CTF 中最常见的音频隐写就是直接在频谱图里写字。StegLab 使用 Inferno 伪彩色渲染。

### 3.2 WAV LSB

1. 算法选 **WAV 时域 LSB**。
2. 位深先 1，再试 2。
3. 有 Seed 时开启 PRNG 置乱。
4. 载荷模式先 Framed 再 Raw。

CLI：

```powershell
.\steg-cli.exe extract audio --in stego.wav --method lsb --bits 1
```

### 3.3 频谱图文字嵌入

StegLab 内置 16×16 点阵字库，可把 ASCII 文字画到 13–18 kHz 高频段，再通过同参数 OCR 回读。

```powershell
.\steg-cli.exe embed audio --in cover.wav --secret "STEG{SPECTR0}" --out spec.wav --method spectrogram
.\steg-cli.exe extract audio --in spec.wav --method spectrogram --band-low 13000 --band-high 18000
```

---

## 4. 文本隐写

### 4.1 X 光透视

**文本隐写** → 打开文本 → **X 光透视**：

- 零宽字符：彩色 `[200B]` / `[200C]` / `[200D]` / `[FEFF]` 标签。
- 同形字：红底字符，悬停查看视觉外观 vs 实际 Unicode 码点。
- 行尾空白：`·` 表示空格，`→` 表示 Tab。

### 4.2 三种算法

- **零宽字符**：2 bit/字符，复制粘贴仍保留。
- **Unicode 同形字**：拉丁 ↔ 西里尔/希腊，1 bit/字母。
- **行尾空白**：空格 0 / Tab 1，默认 8 bit/行。

CLI：

```powershell
.\steg-cli.exe extract text --in stego.txt --method zwc
.\steg-cli.exe extract text --in stego.txt --method homoglyph
.\steg-cli.exe extract text --in stego.md --method whitespace
```

文本页还提供 UTF-8 Hex 视图和“复制载密文本”，可验证复制粘贴是否保留隐写信息。

---

## 5. 常见 CTF 思路清单

1. **文件类型不对**：改后缀、看魔术字节。
2. **文件尾有附加数据**：分析页看尾 Hex / 内嵌文件。
3. **strings 出 flag**：直接搜索 `flag{`、`STEG{`、`CTF{`。
4. **PNG 结构异常**：看 CRC、可疑 Chunk、tEXt/zTXt。
5. **JPEG 注释**：看 COM 段。
6. **LSB**：先 LSB 扫描，再手动试通道/位深。
7. **位平面有图**：切到 bit 0–7 直接看。
8. **两张图**：差分放大。
9. **音频**：先看语谱图，再试 LSB。
10. **文本**：先开 X 光透视，检查零宽字符与同形字。

---

## 6. 工具边界

StegLab 不替代 StegSolve、zsteg、binwalk、exiftool、Audacity 等专业工具，而是提供一个离线、纯 Rust、操作统一的课堂/入门工具箱。遇到复杂 DCT/FFT 水印、伪加密 ZIP、二维码、流量分析等，仍建议配合专用工具。
