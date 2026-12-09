//! StegLab 命令行：三模态隐写 + CTF 文件分析 / strings / 内嵌文件提取。

use std::path::{Path, PathBuf};

use clap::{Args, Parser, Subcommand, ValueEnum};
use steg_core::audio_steg::{
    lsb::{self as audio_lsb, AudioLsbOptions},
    read_wav, spectrogram, write_wav,
};
use steg_core::error::{Result, StegError};
use steg_core::file_forensics::{self, analyze_bytes};
use steg_core::image_steg::{
    lsb::{self as image_lsb, ChannelSelector, LsbOptions},
    png_chunk,
};
use steg_core::payload::{self, PayloadMode, PayloadOptions};
use steg_core::text_steg::{
    homoglyph::{self, HomoglyphOptions},
    whitespace::{self, SnowOptions},
    zwc::{self, ZwOptions},
};

#[derive(Parser)]
#[command(
    name = "steg-cli",
    version,
    about = "StegLab · 图像/音频/文本隐写与 CTF 文件分析",
    arg_required_else_help = true
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// 嵌入隐写载荷
    Embed {
        #[command(subcommand)]
        target: EmbedTarget,
    },
    /// 提取隐写载荷
    Extract {
        #[command(subcommand)]
        target: ExtractTarget,
    },
    /// 分析文件：魔术字节、头尾、strings、内嵌文件、PNG/JPEG 结构、LSB
    Analyze {
        file: PathBuf,
        /// 输出 JSON
        #[arg(long)]
        json: bool,
    },
    /// 提取可打印字符串
    Strings {
        file: PathBuf,
        #[arg(long, default_value_t = 4)]
        min_length: usize,
        #[arg(long, default_value_t = 200)]
        limit: usize,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// 提取文件中内嵌的 PNG/JPEG/ZIP/PDF 等文件
    Carve {
        file: PathBuf,
        #[arg(long, default_value = "carved")]
        out_dir: PathBuf,
    },
}

#[derive(Subcommand)]
enum EmbedTarget {
    Image(ImageEmbedArgs),
    Audio(AudioEmbedArgs),
    Text(TextEmbedArgs),
}

#[derive(Subcommand)]
enum ExtractTarget {
    Image(ImageExtractArgs),
    Audio(AudioExtractArgs),
    Text(TextExtractArgs),
}

#[derive(Clone, Copy, Debug, ValueEnum)]
enum ImageMethodArg {
    Lsb,
    Chunk,
    Eof,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
enum AudioMethodArg {
    Lsb,
    Spectrogram,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
enum TextMethodArg {
    Zwc,
    Homoglyph,
    Whitespace,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
enum ChannelArg {
    Rgb,
    R,
    G,
    B,
    Rgba,
}

impl From<ChannelArg> for ChannelSelector {
    fn from(value: ChannelArg) -> Self {
        match value {
            ChannelArg::Rgb => ChannelSelector::Rgb,
            ChannelArg::R => ChannelSelector::R,
            ChannelArg::G => ChannelSelector::G,
            ChannelArg::B => ChannelSelector::B,
            ChannelArg::Rgba => ChannelSelector::Rgba,
        }
    }
}

#[derive(Clone, Copy, Debug, ValueEnum)]
enum ModeArg {
    Raw,
    Framed,
}

impl From<ModeArg> for PayloadMode {
    fn from(value: ModeArg) -> Self {
        match value {
            ModeArg::Raw => PayloadMode::Raw,
            ModeArg::Framed => PayloadMode::Framed,
        }
    }
}

#[derive(Args)]
struct ImageEmbedArgs {
    #[arg(long)]
    carrier: PathBuf,
    #[arg(long)]
    out: PathBuf,
    #[arg(long)]
    secret: Option<String>,
    #[arg(long)]
    secret_file: Option<PathBuf>,
    #[arg(long, value_enum, default_value_t = ImageMethodArg::Lsb)]
    method: ImageMethodArg,
    #[arg(long, default_value_t = 1)]
    bits: u8,
    #[arg(long, value_enum, default_value_t = ChannelArg::Rgb)]
    channels: ChannelArg,
    #[arg(long)]
    seed: Option<u64>,
    #[arg(long, value_enum, default_value_t = ModeArg::Framed)]
    mode: ModeArg,
    #[arg(long)]
    passphrase: Option<String>,
    #[arg(long, default_value = "stEg")]
    chunk_type: String,
    /// tEXt / zTXt / iTXt 的关键字（自定义块忽略）
    #[arg(long, default_value = "Comment")]
    chunk_keyword: String,
}

#[derive(Args)]
struct ImageExtractArgs {
    #[arg(long = "in")]
    input: PathBuf,
    #[arg(long, value_enum, default_value_t = ImageMethodArg::Lsb)]
    method: ImageMethodArg,
    #[arg(long, default_value_t = 1)]
    bits: u8,
    #[arg(long, value_enum, default_value_t = ChannelArg::Rgb)]
    channels: ChannelArg,
    #[arg(long)]
    seed: Option<u64>,
    #[arg(long, value_enum)]
    mode: Option<ModeArg>,
    #[arg(long)]
    passphrase: Option<String>,
    #[arg(long)]
    chunk_type: Option<String>,
    #[arg(long, default_value = "Comment")]
    chunk_keyword: String,
    #[arg(long)]
    out: Option<PathBuf>,
}

#[derive(Args)]
struct AudioEmbedArgs {
    #[arg(long = "in")]
    input: PathBuf,
    #[arg(long)]
    out: PathBuf,
    #[arg(long)]
    secret: Option<String>,
    #[arg(long)]
    secret_file: Option<PathBuf>,
    #[arg(long, value_enum, default_value_t = AudioMethodArg::Lsb)]
    method: AudioMethodArg,
    #[arg(long, default_value_t = 1)]
    bits: u8,
    #[arg(long)]
    seed: Option<u64>,
    #[arg(long, value_enum, default_value_t = ModeArg::Framed)]
    mode: ModeArg,
    #[arg(long)]
    passphrase: Option<String>,
    #[arg(long, default_value_t = 13_000.0)]
    band_low: f32,
    #[arg(long, default_value_t = 18_000.0)]
    band_high: f32,
    #[arg(long, default_value_t = 20.0)]
    char_ms: f32,
}

#[derive(Args)]
struct AudioExtractArgs {
    #[arg(long = "in")]
    input: PathBuf,
    #[arg(long, value_enum, default_value_t = AudioMethodArg::Lsb)]
    method: AudioMethodArg,
    #[arg(long, default_value_t = 1)]
    bits: u8,
    #[arg(long)]
    seed: Option<u64>,
    #[arg(long, value_enum)]
    mode: Option<ModeArg>,
    #[arg(long)]
    passphrase: Option<String>,
    #[arg(long, default_value_t = 12_000.0)]
    band_low: f32,
    #[arg(long, default_value_t = 17_000.0)]
    band_high: f32,
    #[arg(long, default_value_t = 20.0)]
    char_ms: f32,
    #[arg(long, default_value_t = 0.5)]
    offset: f32,
    #[arg(long)]
    out: Option<PathBuf>,
}

#[derive(Args)]
struct TextEmbedArgs {
    #[arg(long = "in")]
    input: PathBuf,
    #[arg(long)]
    out: PathBuf,
    #[arg(long)]
    secret: Option<String>,
    #[arg(long)]
    secret_file: Option<PathBuf>,
    #[arg(long, value_enum, default_value_t = TextMethodArg::Zwc)]
    method: TextMethodArg,
    #[arg(long, default_value_t = 8)]
    bits_per_line: u8,
    #[arg(long)]
    pad_lines: bool,
    #[arg(long, value_enum, default_value_t = ModeArg::Framed)]
    mode: ModeArg,
    #[arg(long)]
    passphrase: Option<String>,
}

#[derive(Args)]
struct TextExtractArgs {
    #[arg(long = "in")]
    input: PathBuf,
    #[arg(long, value_enum, default_value_t = TextMethodArg::Zwc)]
    method: TextMethodArg,
    #[arg(long, value_enum)]
    mode: Option<ModeArg>,
    #[arg(long)]
    passphrase: Option<String>,
    #[arg(long, default_value_t = 8)]
    bits_per_line: u8,
    #[arg(long)]
    out: Option<PathBuf>,
}

fn main() {
    if let Err(error) = run() {
        eprintln!("错误：{error}");
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Commands::Embed { target } => match target {
            EmbedTarget::Image(args) => embed_image(args),
            EmbedTarget::Audio(args) => embed_audio(args),
            EmbedTarget::Text(args) => embed_text(args),
        },
        Commands::Extract { target } => match target {
            ExtractTarget::Image(args) => extract_image(args),
            ExtractTarget::Audio(args) => extract_audio(args),
            ExtractTarget::Text(args) => extract_text(args),
        },
        Commands::Analyze { file, json } => analyze(&file, json),
        Commands::Strings {
            file,
            min_length,
            limit,
            out,
        } => strings(&file, min_length, limit, out.as_deref()),
        Commands::Carve { file, out_dir } => carve(&file, &out_dir),
    }
}

fn embed_image(args: ImageEmbedArgs) -> Result<()> {
    let secret = resolve_secret(args.secret, args.secret_file)?;
    let payload_options = PayloadOptions {
        mode: args.mode.into(),
        passphrase: args.passphrase,
    };
    match args.method {
        ImageMethodArg::Lsb => {
            let carrier = steg_core::image_steg::load_image(&args.carrier)?;
            let options = LsbOptions {
                bits_per_channel: args.bits,
                channels: args.channels.into(),
                seed: args.seed,
                payload: payload_options,
            };
            let capacity = options.capacity_bytes(carrier.width(), carrier.height());
            let stego = image_lsb::embed(&carrier, &secret, &options)?;
            image::DynamicImage::ImageRgba8(stego)
                .save(&args.out)
                .map_err(|error| {
                    StegError::Image(format!("保存 {} 失败：{error}", args.out.display()))
                })?;
            println!(
                "已嵌入 LSB → {}（容量 {} 字节）",
                args.out.display(),
                capacity
            );
        }
        ImageMethodArg::Chunk | ImageMethodArg::Eof => {
            let carrier = steg_core::image_steg::load_image(&args.carrier)?.to_rgba8();
            let png = steg_core::image_steg::encode_png_bytes(&carrier)?;
            let encoded = payload::encode(&secret, &payload_options);
            let output = if matches!(args.method, ImageMethodArg::Chunk) {
                let data =
                    png_chunk::wrap_chunk_payload(&args.chunk_type, &args.chunk_keyword, &encoded)?;
                png_chunk::inject_chunk(&png, &args.chunk_type, &data)?
            } else {
                png_chunk::append_eof(&png, &encoded)?
            };
            std::fs::write(&args.out, &output)
                .map_err(|error| StegError::io(&args.out, error))?;
            println!(
                "已写入 PNG {} → {}（{} 字节载荷）",
                if matches!(args.method, ImageMethodArg::Chunk) {
                    "Chunk"
                } else {
                    "EOF"
                },
                args.out.display(),
                encoded.len()
            );
        }
    }
    Ok(())
}

fn extract_image(args: ImageExtractArgs) -> Result<()> {
    let modes = modes_for(args.mode);
    match args.method {
        ImageMethodArg::Lsb => {
            let carrier = steg_core::image_steg::load_image(&args.input)?;
            let mut last_error = None;
            for mode in modes {
                let options = LsbOptions {
                    bits_per_channel: args.bits,
                    channels: args.channels.into(),
                    seed: args.seed,
                    payload: PayloadOptions {
                        mode,
                        passphrase: args.passphrase.clone(),
                    },
                };
                match image_lsb::extract(&carrier, &options) {
                    Ok(payload) => return finish_payload(&args.out, payload),
                    Err(error) => last_error = Some(error),
                }
            }
            Err(last_error.unwrap_or(StegError::NoPayload))
        }
        ImageMethodArg::Chunk | ImageMethodArg::Eof => {
            let bytes = std::fs::read(&args.input)
                .map_err(|error| StegError::io(&args.input, error))?;
            let encoded = if matches!(args.method, ImageMethodArg::Chunk) {
                let chunk_type = args.chunk_type.as_deref().unwrap_or("stEg");
                let raw = png_chunk::extract_chunk(&bytes, chunk_type)?;
                png_chunk::unwrap_chunk_payload(chunk_type, &raw)?
            } else {
                png_chunk::extract_eof(&bytes)?
            };
            let mut last_error = None;
            for mode in modes {
                match payload::decode_with_mode(&encoded, mode, args.passphrase.as_deref()) {
                    Ok(payload) => return finish_payload(&args.out, payload),
                    Err(error) => last_error = Some(error),
                }
            }
            Err(last_error.unwrap_or(StegError::NoPayload))
        }
    }
}

fn embed_audio(args: AudioEmbedArgs) -> Result<()> {
    let secret = resolve_secret(args.secret, args.secret_file)?;
    let payload_options = PayloadOptions {
        mode: args.mode.into(),
        passphrase: args.passphrase,
    };
    let audio = read_wav(&args.input)?;
    match args.method {
        AudioMethodArg::Lsb => {
            let options = AudioLsbOptions {
                bits_per_sample: args.bits,
                seed: args.seed,
                payload: payload_options,
            };
            let capacity = options.capacity_bytes(audio.samples.len());
            let stego = audio_lsb::embed(&audio, &secret, &options)?;
            write_wav(&args.out, &stego)?;
            println!(
                "已嵌入 WAV LSB → {}（容量 {} 字节）",
                args.out.display(),
                capacity
            );
        }
        AudioMethodArg::Spectrogram => {
            let text = String::from_utf8(secret)
                .map_err(|_| StegError::InvalidParameter("频谱图文字必须是 UTF-8".into()))?;
            let options = spectrogram::SpectrogramArtOptions {
                band_low_hz: args.band_low,
                band_high_hz: args.band_high,
                char_ms: args.char_ms,
                ..Default::default()
            };
            let mut stego = audio.clone();
            spectrogram::embed_text(&mut stego, &text, &options)?;
            write_wav(&args.out, &stego)?;
            println!("已写入频谱图文字 → {}", args.out.display());
        }
    }
    Ok(())
}

fn extract_audio(args: AudioExtractArgs) -> Result<()> {
    let audio = read_wav(&args.input)?;
    match args.method {
        AudioMethodArg::Lsb => {
            let mut last_error = None;
            for mode in modes_for(args.mode) {
                let options = AudioLsbOptions {
                    bits_per_sample: args.bits,
                    seed: args.seed,
                    payload: PayloadOptions {
                        mode,
                        passphrase: args.passphrase.clone(),
                    },
                };
                match audio_lsb::extract(&audio, &options) {
                    Ok(payload) => return finish_payload(&args.out, payload),
                    Err(error) => last_error = Some(error),
                }
            }
            Err(last_error.unwrap_or(StegError::NoPayload))
        }
        AudioMethodArg::Spectrogram => {
            let options = spectrogram::SpectrogramArtOptions {
                band_low_hz: args.band_low,
                band_high_hz: args.band_high,
                char_ms: args.char_ms,
                offset_secs: args.offset,
                ..Default::default()
            };
            let text = spectrogram::extract_text(&audio, &options)?;
            if let Some(path) = args.out {
                std::fs::write(&path, text.as_bytes())
                    .map_err(|error| StegError::io(&path, error))?;
            }
            println!("{text}");
            Ok(())
        }
    }
}

fn embed_text(args: TextEmbedArgs) -> Result<()> {
    let secret = resolve_secret(args.secret, args.secret_file)?;
    let carrier = read_text(&args.input)?;
    let payload_options = PayloadOptions {
        mode: args.mode.into(),
        passphrase: args.passphrase,
    };
    let (stego, detail) = match args.method {
        TextMethodArg::Zwc => {
            let options = ZwOptions {
                payload: payload_options,
            };
            let capacity = zwc::capacity_bytes(&carrier);
            (
                zwc::embed(&carrier, &secret, &options)?,
                format!("零宽字符容量 {capacity} 字节"),
            )
        }
        TextMethodArg::Homoglyph => {
            let options = HomoglyphOptions {
                payload: payload_options,
            };
            let capacity = homoglyph::capacity_bytes(&carrier);
            (
                homoglyph::embed(&carrier, &secret, &options)?,
                format!("同形字容量 {capacity} 字节"),
            )
        }
        TextMethodArg::Whitespace => {
            let options = SnowOptions {
                bits_per_line: args.bits_per_line,
                pad_lines: args.pad_lines,
                payload: payload_options,
            };
            let capacity = options.capacity_bytes(carrier.split('\n').count());
            (
                whitespace::embed(&carrier, &secret, &options)?,
                format!("行尾空白容量 {capacity} 字节"),
            )
        }
    };
    std::fs::write(&args.out, stego.as_bytes())
        .map_err(|error| StegError::io(&args.out, error))?;
    println!("已嵌入文本隐写 → {}（{detail}）", args.out.display());
    Ok(())
}

fn extract_text(args: TextExtractArgs) -> Result<()> {
    let text = read_text(&args.input)?;
    let mut last_error = None;
    for mode in modes_for(args.mode) {
        let payload_options = PayloadOptions {
            mode,
            passphrase: args.passphrase.clone(),
        };
        let result = match args.method {
            TextMethodArg::Zwc => zwc::extract_with_options(
                &text,
                &ZwOptions {
                    payload: payload_options,
                },
            ),
            TextMethodArg::Homoglyph => homoglyph::extract_with_options(
                &text,
                &HomoglyphOptions {
                    payload: payload_options,
                },
            ),
            TextMethodArg::Whitespace => whitespace::extract_with_options(
                &text,
                &SnowOptions {
                    bits_per_line: args.bits_per_line,
                    pad_lines: false,
                    payload: payload_options,
                },
            ),
        };
        match result {
            Ok(payload) => return finish_payload(&args.out, payload),
            Err(error) => last_error = Some(error),
        }
    }
    Err(last_error.unwrap_or(StegError::NoPayload))
}

fn analyze(file: &Path, json: bool) -> Result<()> {
    let bytes = std::fs::read(file).map_err(|error| StegError::io(file, error))?;
    let report = analyze_bytes(&file.display().to_string(), &bytes);
    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
        return Ok(());
    }
    println!("文件：{}", report.name);
    println!("大小：{} 字节", report.size);
    println!("类型：{}", report.kind);
    println!("SHA-256：{}", report.sha256);
    println!("{}", report.header_hex);
    println!("{}", report.tail_hex);
    if !report.embedded.is_empty() {
        println!("内嵌文件：{} 个", report.embedded.len());
        for entry in &report.embedded {
            println!(
                "  @0x{:08x}  {:<4}  签名 {}  长度 {}",
                entry.offset,
                entry.kind,
                entry.signature,
                entry
                    .length
                    .map(|value| value.to_string())
                    .unwrap_or_else(|| "未知".to_string())
            );
        }
    }
    if !report.png_chunks.is_empty() {
        println!("PNG Chunk：{} 个", report.png_chunks.len());
        for chunk in &report.png_chunks {
            println!(
                "  @0x{:08x} {:>4} len={:<6} CRC={} {}",
                chunk.offset,
                chunk.chunk_type,
                chunk.length,
                if chunk.crc_ok { "OK" } else { "BAD" },
                if chunk.suspicious { "可疑" } else { "" }
            );
        }
    }
    if !report.png_text.is_empty() {
        println!("PNG 文本块：");
        for text in &report.png_text {
            println!("  [{}] {}", text.keyword, text.text);
        }
    }
    if !report.jpeg_comments.is_empty() {
        println!("JPEG 注释：");
        for comment in &report.jpeg_comments {
            println!("  {comment}");
        }
    }
    if !report.lsb_hits.is_empty() {
        println!("LSB 快速扫描命中 {} 条：", report.lsb_hits.len());
        for hit in report.lsb_hits.iter().take(10) {
            println!("  {}  {:?}", hit.label(), hit.preview);
        }
    }
    if !report.strings.is_empty() {
        println!("Strings（前 20 条，共 {} 条）：", report.strings.len());
        for text in report.strings.iter().take(20) {
            println!("  @0x{:08x}  {}", text.offset, text.text);
        }
    }
    Ok(())
}

fn strings(file: &Path, min_length: usize, limit: usize, out: Option<&Path>) -> Result<()> {
    let bytes = std::fs::read(file).map_err(|error| StegError::io(file, error))?;
    let found = file_forensics::extract_strings(&bytes, min_length, limit);
    let mut text = String::new();
    for entry in &found {
        let line = format!("@0x{:08x}  {}\n", entry.offset, entry.text);
        print!("{line}");
        text.push_str(&line);
    }
    if let Some(path) = out {
        std::fs::write(path, text.as_bytes())
            .map_err(|error| StegError::io(path, error))?;
        println!("已写入 {}", path.display());
    }
    println!("共 {} 条 strings", found.len());
    Ok(())
}

fn carve(file: &Path, out_dir: &Path) -> Result<()> {
    let bytes = std::fs::read(file).map_err(|error| StegError::io(file, error))?;
    let embedded = file_forensics::find_embedded(&bytes);
    if embedded.is_empty() {
        println!("未发现内嵌文件");
        return Ok(());
    }
    std::fs::create_dir_all(out_dir).map_err(|error| StegError::io(out_dir, error))?;
    for (index, entry) in embedded.iter().enumerate() {
        let data = file_forensics::carve_embedded(&bytes, entry);
        let extension = match entry.kind.as_str() {
            "PNG" => "png",
            "JPEG" => "jpg",
            "GIF" => "gif",
            "ZIP" => "zip",
            "PDF" => "pdf",
            "RAR" => "rar",
            "7Z" => "7z",
            "BMP" => "bmp",
            "WAV" => "wav",
            _ => "bin",
        };
        let name = format!("{:02}_{:08x}.{}", index + 1, entry.offset, extension);
        let path = out_dir.join(name);
        std::fs::write(&path, &data).map_err(|error| StegError::io(&path, error))?;
        println!(
            "@0x{:08x}  {:<4} → {}（{} 字节）",
            entry.offset,
            entry.kind,
            path.display(),
            data.len()
        );
    }
    Ok(())
}

fn modes_for(mode: Option<ModeArg>) -> Vec<PayloadMode> {
    match mode {
        Some(mode) => vec![mode.into()],
        None => vec![PayloadMode::Framed, PayloadMode::Raw],
    }
}

fn resolve_secret(secret: Option<String>, file: Option<PathBuf>) -> Result<Vec<u8>> {
    match (secret, file) {
        (Some(value), None) => Ok(value.into_bytes()),
        (None, Some(path)) => std::fs::read(&path).map_err(|error| StegError::io(&path, error)),
        (Some(_), Some(_)) => Err(StegError::InvalidParameter(
            "--secret 与 --secret-file 只能指定一个".into(),
        )),
        (None, None) => Err(StegError::InvalidParameter(
            "请通过 --secret 或 --secret-file 提供载荷".into(),
        )),
    }
}

fn read_text(path: &Path) -> Result<String> {
    std::fs::read_to_string(path).map_err(|error| StegError::io(path, error))
}

fn finish_payload(
    out: &Option<PathBuf>,
    payload: steg_core::payload::ExtractedPayload,
) -> Result<()> {
    if let Some(path) = out {
        std::fs::write(path, &payload.data).map_err(|error| StegError::io(path, error))?;
    }
    println!("{}", payload.text_lossy());
    Ok(())
}
