# 任务书：StegLab — 教学向跨模态隐写工具集（Rust GUI + CLI）

> **致 OpenCode 开发者**：  
> 本任务书用于构建一套面向高校信息安全课堂展示与学生分组实验的**跨模态隐写工具集（StegLab）**，覆盖**图像、音频、文本**三大模态。  
> 项目以 **Pure Rust** 构建独立桌面 GUI 可执行程序（零 Python/OpenCV/FFmpeg 运行时依赖，学生机房双击即用），同时提供配套 CLI、自动化实验样本生成器、实验指导手册及作业自动校验工具。

---

## 1. 项目目标与核心原则

1. **课堂演示友好（Demo-First）**：
   - 讲台投影清晰可读：支持「课堂大屏模式」（放大字号与控件间距）、内置一键教学示例载体、实时可视化原载体与载密体差异。
   - **可视化即原理**：不仅能“藏入/提取”，还要让肉眼直接看见隐写发生的物理位置（位平面异常、差分热点图、音频频谱图文字、不可见字符 X 光透视）。
2. **学生实验免折腾（Zero-Friction Distribution）**：
   - `cargo build --release` 产出独立 Windows 可执行文件（`steg-gui.exe`、`steg-cli.exe`），不依赖外部动态库或脚本环境。
   - 提供一键打包脚本，直接输出「学生分发包」与「教师批改包」。
3. **工程结构原则**：
   - 采用 Cargo Workspace，严格分离核心算法层（`steg-core`）、图形界面层（`steg-gui`）、命令行工具层（`steg-cli`）。
   - **接口先行、组合优于继承**：所有算法统一实现简洁的 Trait 或纯函数接口，禁止过度抽象；核心层不得包含任何 GUI 状态或阻塞 UI 的设计。
   - 杜绝引入需要复杂 C/C++ 构建链（如 `opencv`、`ffmpeg-next`、`gtk`）的依赖。

---

## 2. 推荐技术栈与 Cargo Workspace 结构

### 2.1 推荐纯 Rust 依赖选型（无外部 C++ 工具链要求）
- **GUI 框架**：`eframe` + `egui`（`wgpu` 或 `glow` 后端，建议 `glow` 兼容老旧机房集显）+ `rfd`（原生文件选择对话框）
- **图像处理**：`image`（PNG/BMP/JPEG 编解码）+ `png`（底层 Chunk 读取与注入）
- **音频处理与播放**：`hound`（WAV 读写）+ `rustfft`（FFT/IFFT、STFT 语谱图与倒谱计算）+ `rodio`（WAV 试听，**注意处理无声卡设备时的优雅降级，严禁 panic**）
- **密码与校验**：`crc32fast`、`sha2`、`rand` + `rand_chacha`（确定性伪随机置乱与实验样本生成）
- **CLI 与序列化**：`clap`（derive）、`serde`、`serde_json`、`thiserror`

### 2.2 仓库目录规划

```text
StegLab/
├── Cargo.toml                      # Workspace 配置
├── start_demo.bat                  # Windows 一键启动演示端脚本
├── crates/
│   ├── steg-core/                  # 核心隐写算法、分析指标、载荷封包、实验生成与校验
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── lib.rs
│   │       ├── error.rs            # 统一错误类型 StegError（中文友好错误描述）
│   │       ├── payload.rs          # Raw / Framed 载荷编码与可选口令混淆
│   │       ├── image_steg/         # LSB、PNG Chunk、8x8 DCT 盲水印、位平面与指标计算
│   │       ├── audio_steg/         # WAV LSB、STFT 频谱图绘制、Echo Hiding、SNR/倒谱
│   │       ├── text_steg/          # 零宽字符、Unicode 同形字、行尾空白编码与 X 光解析
│   │       └── lab.rs              # 实验样本自动生成与 Flag/报告校验核心逻辑
│   ├── steg-gui/                   # 桌面端 GUI (eframe/egui)
│   │   ├── Cargo.toml
│   │   └── src/
│   │       ├── main.rs             # 字体初始化（加载中文字体）、应用入口
│   │       ├── app.rs              # 主框架、导航栏、课堂大屏模式、后台任务通道
│   │       ├── assets.rs           # 内置教学示例载体生成器（免外部素材依赖）
│   │       ├── audio_player.rs     # rodio 封装（原音/载密音切换播放与安全降级）
│   │       └── views/
│   │           ├── mod.rs
│   │           ├── image_view.rs   # 图像隐写与位平面/直方图/压缩对抗演示页
│   │           ├── audio_view.rs   # 音频隐写与波形/STFT频谱图/试听页
│   │           ├── text_view.rs    # 文本隐写与 X 光透视/Hex 视图页
│   │           └── lab_view.rs     # 综合实验说明与样本一键校验页
│   └── steg-cli/                   # 命令行与批改工具
│       ├── Cargo.toml
│       └── src/
│           └── main.rs             # embed / extract / analyze / generate-labs / grade
├── scripts/
│   ├── build_release.ps1           # 测试 -> Release编译 -> 生成样本 -> 打包学生/教师ZIP
│   └── grade_submissions.ps1       # 批量批改学生实验提交 JSON 并输出汇总报告
├── docs/
│   ├── LAB_MANUAL.md               # 学生实验指导书（原理、步骤、思考题、提交规范）
│   └── TEACHER_DEMO_GUIDE.md       # 课堂 15~20 分钟现场演示路线图
└── labs/                           # 由 steg-cli generate-labs 确定性生成的样本目录
    ├── student_pack/               # 分发给学生的实验素材与 submission_template.json
    └── teacher_key.json            # 教师标准答案与校验哈希（学生包打包时剔除）
```

---

## 3. 核心协议与算法规格（`steg-core`）

### 3.1 统一载荷模式（Payload Framing）
为兼顾**底层原理教学**与**完整工程隐写**，所有隐写算法均须支持两种载荷封装模式：
1. **Raw 模式（教学裸模式）**：
   - 直接写入 UTF-8 字节流 + `\0` 结束符（或指定长度），方便学生在实验中使用十六进制编辑器或自写脚本手动提取验证。
2. **Framed 模式（标准安全封包模式）**：
   - 结构：`[Magic: "STEG"(4B)] + [Version: 1B] + [Flags: 1B] + [PayloadLen: u32 BE(4B)] + [CRC32: u32 BE(4B)] + [Body]`
   - 若用户填写了口令（Passphrase），使用 `SHA-256(passphrase || magic)` 派生的 `ChaCha20` 密钥流（`rand_chacha`）对 `Body` 进行加密，并在 `Flags` 中标记加密位；口令错误或数据损坏时能给出明确的 CRC/解密失败提示。
   - **容量检查**：嵌入前必须精确计算载体可用容量，超限时返回包含「当前最大容量字节数」与「所需字节数」的明确错误。

---

### 3.2 图像隐写模块（`image_steg`）

支持输入格式：PNG、BMP（及频域输出支持 JPEG 模拟测试）。

1. **算法 A：空域 LSB 隐写（Spatial LSB）**
   - 参数：位深 `bits_per_channel`（1..=4）、通道选择（RGB / R / G / B / RGBA）、写入策略（顺序写入 vs 基于口令/Seed 的 PRNG 伪随机像素索引置乱）。
   - **分析与可视化输出**：
     - **8 个位平面图（Bit Plane 0..7）**：支持选择 R / G / B / 亮度通道，将指定 bit 放大为 `0`（黑）或 `255`（白）灰度图，直观揭示顺序 LSB 在第 0 位平面留下的顶部截断噪点带。
     - **像素差分热点图（Diff Map）**：支持 `×16 / ×64 / 二值高亮` 放大原图与载密图差异。
     - **RGB 柱状直方图对比**：计算原图与载密图 256 级亮度/通道直方图（展示 LSB 成对值效应 PoVs）。
     - **客观失真指标**：`MSE`、`PSNR (dB)`、`SSIM`（简化滑动窗口结构相似度）。

2. **算法 B：PNG 文件结构层隐写（PNG Chunk / EOF）**
   - 支持两种模式：
     - **自定义辅助 Chunk 注入**：按 PNG 规范（大写/小写首字母规则，如私有辅助块 `stEg` 或标准文本块 `tEXt`）计算 CRC32 并插入 `IDAT` 之后、`IEND` 之前，确保所有看图软件仍可正常打开图片。
     - **IEND 尾部附加（EOF Append）**：在 `IEND` 块之后附加隐藏载荷或文件。
   - **结构透视能力**：解析 PNG 文件所有 Chunk，输出列表（`Offset`、`Length`、`Type`、`CRC 是否合法`、`是否为非标准/可疑隐藏块`），支持在 GUI 中直接高亮显示并一键提取隐藏 Chunk 内容。

3. **算法 C：频域 8×8 分块 DCT 盲水印/隐写（Frequency-Domain DCT）**
   - 纯 Rust 实现 8×8 2D-DCT 与 IDCT（作用于亮度分量 Y）。
   - 在每个 8×8 块中选取一对中频系数（如 `(4, 1)` 与 `(3, 2)`），通过调节两者差值大小关系（引入鲁棒强度阈值 `alpha`，默认可调如 `15.0..=40.0`）编码 1 bit，并加入 **3 倍重复多数表决（3x Repetition Coding）** 提升抗噪性。
   - **课堂抗攻击模拟测试（GUI 一键对比按钮）**：在内存中对载密图执行「JPEG 75% 压缩再解码」或「高斯/椒盐噪声微扰」，现场演示**空域 LSB 提取失败而频域 DCT 仍能完整恢复**的鲁棒性对比。

---

### 3.3 音频隐写模块（`audio_steg`）

支持标准 16-bit PCM WAV（单声道或双声道），同时提供内置程序化生成的纯净和弦/旋律测试音频（避免找不到素材）。

1. **算法 A：WAV 时域 LSB 隐写**
   - 在 16-bit PCM 采样点最低 `1..=2` 位嵌入载荷（严格保留 WAV 文件头），支持顺序写入与 PRNG 伪随机采样索引置乱。
   - 计算并展示音频 **SNR（信噪比，dB）** 与最大可嵌入容量。

2. **算法 B：STFT 频谱图图像/文字绘制隐写（Spectrogram Art）**
   - 将短文本（使用内置轻量化 5×7 点阵字库渲染为二值位图）或小尺寸灰度图映射到高频频段（默认 `13 kHz ~ 18 kHz`，可调避开人耳敏感区或移至 `3 kHz ~ 9 kHz` 便于教学观测）。
   - 通过累加正弦/逆短时傅里叶变换（ISTFT + Hann 窗平滑）叠加至载体音频（或生成独立携密音轨）。
   - 在 GUI 语谱图视图中立即呈现肉眼可见的清晰文字/图案！

3. **算法 C：回声隐写（Echo Hiding，教学级实现）**
   - 将音频切分为固定长度帧（如 2048 或 4096 采样点），每帧嵌入 1 bit：
     - Bit `0` 叠加延迟 `d0`（如 `0.6 ms`）、衰减系数 `alpha`（如 `0.35`）的回声；
     - Bit `1` 叠加延迟 `d1`（如 `1.4 ms`）、衰减系数 `alpha` 的回声；
     - 使用平滑窗混合帧边界防止“咔嗒”爆音。
   - 提取端通过计算每帧实倒谱（Real Cepstrum：`IFFT(log(|FFT(frame)| + eps))`），对比 `d0` 与 `d1` 位置倒谱峰值大小恢复比特流。

4. **音频分析与可视化输出**：
   - 双通道/单通道时域波形采样渲染（支持局部缩放，查看采样点级别的细微波动）。
   - 实时 **STFT 语谱图渲染器**（支持调节 FFT 窗口大小如 512/1024/2048，采用高对比度伪彩色调色盘如 Inferno/Viridis）。
   - 原音频 vs 载密音频实时试听切换（`rodio`）。

---

### 3.4 文本隐写模块（`text_steg`）

1. **算法 A：零宽字符隐写（Zero-Width Characters, ZWC）**
   - 采用 4 种零宽字符实现 2-bit/字符 编码：
     - `00` -> `U+200B` (ZWSP)
     - `01` -> `U+200C` (ZWNJ)
     - `10` -> `U+200D` (ZWJ)
     - `11` -> `U+FEFF` (ZWNBSP / BOM)
   - 支持均匀分散嵌入到正常中文/英文载体文本的词间/字间位置，提取时自动过滤普通可见字符并还原载荷。

2. **算法 B：Unicode 同形字替换（Homoglyph Substitution）**
   - 内置常用 Latin ↔ Cyrillic/Greek 同形字符双向映射表（覆盖不少于 15 组高相似度字母，如 `a/а`, `c/с`, `e/е`, `i/і`, `j/ј`, `o/о`, `p/р`, `s/ѕ`, `x/х`, `y/у`, `A/А`, `B/В`, `C/С`, `E/Е`, `H/Н`, `K/К`, `M/М`, `O/О`, `P/Р`, `T/Т`, `X/Х`）。
   - 自动统计当前载体文本中可替换字符数量以计算最大容量，并将比特流逐位映射到对应字符的同形替换与否。

3. **算法 C：行尾空白符隐写（SNOW 风格 Whitespace Encoding）**
   - 在多行文本每行末尾追加不可见的空格 `0x20`（表示 `0`）与制表符 `\t`（表示 `1`），支持自动补充空行或按每行固定 bit 分布。

4. **文本“X 光透视面板”（GUI 核心亮点）**：
   - 开启透视后，对文本进行字符级扫描并做富文本着色展示：
     - 零宽字符渲染为醒目彩色内联标签（如 `[200B]`、`[200C]`）；
     - 同形异体字用红色背景框标出，鼠标悬停 Tooltip 显示「字符视觉外观 vs 实际 Unicode 码点与脚本名称（如 `U+0430 Cyrillic`）」；
     - 行尾空格渲染为 `·`，Tab 渲染为 `→`；
   - 同步提供 **UTF-8 Hex Dump 视图** 与一键复制到剪贴板功能（验证“复制粘贴到记事本/微信依然保留隐写信息”的课堂效果）。

---

## 4. GUI 界面与交互规范（`steg-gui`）

1. **中文字体兼容性（强制要求）**：
   - `egui` 默认字体不包含中文字符。程序启动时必须在 `CreationContext` 中加载系统可用中文字体（Windows 依次尝试 `C:\Windows\Fonts\msyh.ttc`、`msyh.ttf`、`simhei.ttf`、`simsun.ttc`；Linux/macOS 回退常见 CJK 字体路径），并将其插入 `FontFamily::Proportional` 与 `FontFamily::Monospace` 的备用字体链，确保**界面中文、中文隐写载体、X 光面板零方块乱码**。
2. **异步非阻塞架构**：
   - DCT 编解码、SSIM 计算、STFT 语谱图渲染等耗时操作必须在独立工作线程运行，通过 `std::sync::mpsc` 将进度与结果传回 UI，按钮在执行期间显示进度或加载态，严禁卡死窗口消息循环。
3. **四标签页结构**：
   - **图像隐写页**：左侧参数配置 + 一键加载内置样例（如 `512x512` 彩色测试图）；右侧支持标签切换查看「原图 vs 载密图并排对比」「差分热点图」「8 位平面浏览器」「RGB 直方图」「PNG Chunk 结构树」「JPEG 压缩抗性测试」。
   - **音频隐写页**：左侧算法与参数 + 一键生成测试音；右侧支持「原音/载密音播放对比」「波形对比图」「STFT 语谱图（支持高频文字直观显示）」「Echo 倒谱峰值分析图」。
   - **文本隐写页**：上下/左右分栏对比「明文秘密信息 / 载体文本 / 载密文本」，提供「X 光透视模式开关」「UTF-8 Hex 查看器」「一键复制载密文本」。
   - **实验与验证中心页**：加载 `labs/` 目录或学生选择的实验样本文件，直接查看实验任务描述，并可输入提取出的 Flag 进行本地即时格式提示（不泄露标准答案）。
4. **课堂大屏模式（Presentation Mode）**：
   - 顶部工具栏提供「课堂大屏模式」开关，一键将全局 `egui` 缩放比例（`pixels_per_point` 或全局字体大小）提升至适合教室后排观看的清晰尺度。

---

## 5. CLI、实验样本生成与自动批改体系（`steg-cli` & `scripts/`）

### 5.1 `steg-cli` 子命令规范
- `steg-cli embed <image|audio|text> ...`：命令行执行隐写嵌入。
- `steg-cli extract <image|audio|text> ...`：命令行执行隐写提取。
- `steg-cli analyze <file>`：输出载体分析摘要（如图像尺寸/位平面异常度/PNG Chunk 列表、音频采样率/时长、文本可疑不可见字符计数）。
- `steg-cli generate-labs --out labs/`：
  - **确定性生成**全套学生实验样本至 `labs/student_pack/`，以及答案配置文件至 `labs/teacher_key.json`（包含每个实验对应的 Flag 明文与 SHA-256 哈希）。
  - 预设 4 个梯度实验：
    - **Lab 1（图像空域与文件结构）**：`lab1_a_lsb.png`（顺序 LSB + Raw 模式，难度 Easy）、`lab1_b_chunk.png`（自定义 PNG Chunk 隐藏，难度 Medium）。
    - **Lab 2（图像频域鲁棒性实验）**：`lab2_dct_watermarked.png`（8×8 DCT 盲水印，要求学生用工具或脚本对其做 80% 质量压缩后再提取对比与 LSB 的差异，难度 Medium）。
    - **Lab 3（音频隐写综合）**：`lab3_a_wav_lsb.wav`（WAV LSB + 口令 Framed 模式，附带实验提示口令，难度 Easy）、`lab3_b_spectrogram.wav`（14.5kHz 频谱图隐藏视觉 Flag，难度 Medium）、`lab3_c_echo.wav`（Echo Hiding 挑战样本，难度 Challenge）。
    - **Lab 4（文本隐写侦察）**：`lab4_a_zwc.txt`（零宽字符隐藏 Flag）、`lab4_b_homoglyph.txt`（同形字替换编码二进制信息）、`lab4_c_snow.md`（Markdown 行尾空白隐写）。
  - 同步生成 `labs/student_pack/submission_template.json`，格式清晰，便于学生填写各题提取到的 Flag 与简短实验指标（如测得的 PSNR / SNR）。
- `steg-cli grade --key labs/teacher_key.json --submissions <dir_or_file> --out report.md`：
  - 扫描指定目录下所有学生的 `*.json` 提交文件（如 `2024001_张三.json`），自动比对 Flag（忽略首尾空白）与数值指标合理区间，输出每位学生的分题得分与班级汇总 Markdown / CSV 报告。

### 5.2 构建与分发脚本（`scripts/`）
1. `scripts/build_release.ps1`：
   - 运行 `cargo test --workspace`；
   - 运行 `cargo build --release --workspace`；
   - 调用 `target/release/steg-cli.exe generate-labs --out labs`；
   - 组装并压缩生成两份交付包至 `dist/`：
     - `dist/StegLab-Student-Kit.zip`：包含 `steg-gui.exe`、`steg-cli.exe`、`start_demo.bat`、`labs/student_pack/`、`docs/LAB_MANUAL.md`（**严格不包含 `teacher_key.json`**）。
     - `dist/StegLab-Teacher-Kit.zip`：包含完整可执行程序、学生包全部内容、`labs/teacher_key.json`、`scripts/grade_submissions.ps1`、`docs/TEACHER_DEMO_GUIDE.md`。
2. `scripts/grade_submissions.ps1`：
   - 一键调用 `steg-cli.exe grade` 对指定提交目录进行批量批改并打印统计结果。

---

## 6. 教学配套文档要求（`docs/`）

1. **`docs/LAB_MANUAL.md`（学生实验指导书）**：
   - 语言通俗准确、结构清晰，包含：
     - 实验环境说明（解压即用指南）；
     - 4 个实验的原理简述、操作步骤（GUI 操作路径与对应 CLI 命令）、观测重点与思考题（如：为何 LSB 经 JPEG 压缩后会失效而 DCT 能保留？为什么零宽字符肉眼不可见但文件字节数变大了？）；
     - `submission_template.json` 填写与命名提交规范。
2. **`docs/TEACHER_DEMO_GUIDE.md`（课堂 15~20 分钟演示指南）**：
   - 按课堂节奏编排（开场 2 分钟 -> 图像 6 分钟 -> 音频 5 分钟 -> 文本 4 分钟 -> 布置实验 2 分钟）：
     - 明确每一步在 GUI 中点击哪个按钮、开启哪个视图（例如：先看 LSB 载密前后原图对比让学生找茬 -> 切到第 0 位平面“抓现行” -> 演示 JPEG 压缩直接击穿 LSB 但 DCT 依然存活 -> 播放频谱图隐藏音频并现场切出语谱图字样 -> 打开文本 X 光透视展示同形字与零宽字符）。

---

## 7. 约束与避坑清单（务必遵守）

1. **工作区边界**：所有源码、临时测试文件、构建产物与实验样本必须保存在当前项目根目录内，严禁写入工作区外路径（严禁往其他盘符写入任何文件）。
2. **音频无设备兜底**：部分机房电脑或 CI 环境可能没有可用音频输出设备，`rodio::OutputStream::try_default()` 失败时必须安全捕获错误并在 UI 显示“当前无音频输出设备，仅可进行离线分析”，禁止崩溃。
3. **文件编码与中文路径**：Windows 下读写路径及 JSON/TXT 文件全链路采用 UTF-8 处理，确保含中文目录（如桌面中文文件夹）正常运行。
4. **测试真实性**：
   - 单元测试必须覆盖全部核心算法（含边界容量溢出错误、错误口令拒绝、Raw/Framed 往返一致性、DCT 在轻度 JPEG 压缩后的正确率、Echo Hiding 倒谱还原、ZWC/Homoglyph/Whitespace 往返还原）。
   - 必须保证 `labs/student_pack/` 内的每一道实验样本都能被 `steg-gui` / `steg-cli` 实际提取还原出与 `labs/teacher_key.json` 完全一致的 Flag。

---

## 8. 交付与验收标准（Definition of Done）

OpenCode 完成全部编码后，必须在项目根目录依次运行以下验证并确保**全部通过且无阻塞警告**：

1. `cargo test --workspace` — 所有单元测试与集成测试 100% 通过。
2. `cargo clippy --workspace --all-targets` — 无编译错误与严重逻辑警告。
3. `cargo build --release --workspace` — 成功编译出 `steg-gui.exe` 与 `steg-cli.exe`。
4. 端到端实验闭环验证：
   - 执行 `scripts/build_release.ps1` 成功生成 `dist/StegLab-Student-Kit.zip` 与 `dist/StegLab-Teacher-Kit.zip`；
   - 使用 `steg-cli` 对 `labs/student_pack/` 中的所有样本逐一提取 Flag，构造一份模拟学生提交 JSON 并运行 `steg-cli grade`，验证输出为 **100% 满分通过**；
   - 启动 `steg-gui.exe` 确认窗口正常渲染中文界面无方块乱码，且无控制台异常 panic。
