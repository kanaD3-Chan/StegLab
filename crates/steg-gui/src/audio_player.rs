//! rodio 封装：无音频设备时安全降级，绝不 panic。

use std::fs::File;
use std::io::BufReader;
use std::path::Path;

pub struct AudioPlayer {
    _stream: Option<rodio::OutputStream>,
    handle: Option<rodio::OutputStreamHandle>,
    sink: Option<rodio::Sink>,
    error: Option<String>,
}

impl AudioPlayer {
    pub fn new() -> Self {
        match rodio::OutputStream::try_default() {
            Ok((stream, handle)) => Self {
                _stream: Some(stream),
                handle: Some(handle),
                sink: None,
                error: None,
            },
            Err(error) => Self {
                _stream: None,
                handle: None,
                sink: None,
                error: Some(format!("当前无音频输出设备，仅可进行离线分析（{error}）")),
            },
        }
    }

    pub fn is_available(&self) -> bool {
        self.handle.is_some()
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn stop(&mut self) {
        if let Some(sink) = &self.sink {
            sink.stop();
        }
        self.sink = None;
    }

    pub fn play(&mut self, path: &Path) -> Result<(), String> {
        let error_message = self
            .error
            .clone()
            .unwrap_or_else(|| "无音频设备".to_string());
        self.stop();
        let handle = self.handle.as_ref().ok_or(error_message)?;
        let file = File::open(path).map_err(|error| format!("打开音频失败：{error}"))?;
        let decoder = rodio::Decoder::new(BufReader::new(file))
            .map_err(|error| format!("解码 WAV 失败：{error}"))?;
        let sink = rodio::Sink::try_new(handle).map_err(|error| format!("创建播放器失败：{error}"))?;
        sink.append(decoder);
        sink.play();
        self.sink = Some(sink);
        Ok(())
    }
}
