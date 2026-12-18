//! Windows 내장 OCR(Windows.Media.Ocr). Windows 전용이며 한국어 인식은 "한국어 언어 팩(OCR 포함)"이 설치돼 있어야 한다.
//! 단어마다 위치를 돌려주므로 "검색 가능한 PDF"를 만들 수 있다.
use crate::error::{Error, Result};
use crate::ocr::{OcrEngine, Recognized};
use crate::types::{Rect, Word};
use windows::core::HSTRING;
use windows::Globalization::Language;
use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat};
use windows::Media::Ocr::OcrEngine as WinOcrEngine;
use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};

pub struct WindowsOcr {
    engine: WinOcrEngine,
}

fn lang_missing(lang: &str) -> Error {
    Error::new(
        "OCR_LANG_MISSING",
        format!("Windows에 '{lang}' OCR 언어 팩이 없습니다. 설정 > 시간 및 언어 > 언어 및 지역에서 해당 언어를 추가하고 '언어 옵션'의 선택적 기능에서 OCR를 설치하세요."),
    )
}

impl WindowsOcr {
    pub fn probe(lang: &str) -> Result<()> {
        Self::new(lang.to_string()).map(|_| ())
    }

    pub fn new(lang: String) -> Result<Self> {
        let language = Language::CreateLanguage(&HSTRING::from(lang.as_str())).map_err(|_| lang_missing(&lang))?;
        if !WinOcrEngine::IsLanguageSupported(&language).unwrap_or(false) {
            return Err(lang_missing(&lang));
        }
        let engine = WinOcrEngine::TryCreateFromLanguage(&language).map_err(|_| lang_missing(&lang))?;
        Ok(WindowsOcr { engine })
    }
}

fn werr(e: windows::core::Error) -> Error {
    Error::new("OCR_UNAVAILABLE", format!("Windows OCR 오류: {e}"))
}

impl OcrEngine for WindowsOcr {
    fn name(&self) -> &'static str {
        "windows"
    }

    fn recognize(&self, jpeg: &[u8], w: u32, h: u32) -> Result<Recognized> {
        let max = WinOcrEngine::MaxImageDimension().unwrap_or(10000);
        if w > max || h > max {
            return Err(Error::new("TOO_LARGE", "이 쪽은 Windows OCR이 처리하기에 너무 큽니다. 해상도를 낮춰 다시 시도하세요."));
        }
        let stream = InMemoryRandomAccessStream::new().map_err(werr)?;
        let writer = DataWriter::CreateDataWriter(&stream).map_err(werr)?;
        writer.WriteBytes(jpeg).map_err(werr)?;
        writer.StoreAsync().map_err(werr)?.join().map_err(werr)?;
        writer.FlushAsync().map_err(werr)?.join().map_err(werr)?;
        writer.DetachStream().map_err(werr)?;
        stream.Seek(0).map_err(werr)?;
        let decoder = BitmapDecoder::CreateAsync(&stream).map_err(werr)?.join().map_err(werr)?;
        let bmp = decoder.GetSoftwareBitmapConvertedAsync(BitmapPixelFormat::Bgra8, BitmapAlphaMode::Premultiplied).map_err(werr)?.join().map_err(werr)?;
        let (bw, bh) = (bmp.PixelWidth().map_err(werr)? as f32, bmp.PixelHeight().map_err(werr)? as f32);
        let result = self.engine.RecognizeAsync(&bmp).map_err(werr)?.join().map_err(werr)?;
        let mut text = String::new();
        let mut words = vec![];
        for line in result.Lines().map_err(werr)? {
            let t = line.Text().map_err(werr)?.to_string();
            text.push_str(&t);
            text.push('\n');
            for wd in line.Words().map_err(werr)? {
                let r = wd.BoundingRect().map_err(werr)?;
                words.push(Word { t: wd.Text().map_err(werr)?.to_string(), rect: Rect { x: r.X / bw, y: r.Y / bh, w: r.Width / bw, h: r.Height / bh }.clamp01() });
            }
        }
        Ok(Recognized { text: text.trim_end().to_string(), words: Some(words) })
    }
}
