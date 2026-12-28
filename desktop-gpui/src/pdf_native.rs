use super::{Output, MAX_PNG_BYTES, RENDER_WIDTH};
use serde::Deserialize;
use std::{
    io::{self, BufRead, Read, Write},
    path::PathBuf,
};
use windows::{
    core::{Error, HSTRING},
    Data::Pdf::{PdfDocument, PdfPage, PdfPageRenderOptions},
    Storage::{
        StorageFile,
        Streams::{DataReader, InMemoryRandomAccessStream},
    },
    Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED},
};

pub(super) const WORKER_ARG: &str = "--pdf-renderer";
const MAX_REQUEST_BYTES: u64 = 256 * 1024;
const MAX_PAGE_PIXELS: f64 = 8_000_000.;
const PASSWORD_ERRORS: [i32; 2] = [-2147023573, -2147024810];

#[derive(Deserialize)]
struct Request {
    path: PathBuf,
    page: u32,
    password: String,
    metadata: bool,
}

struct Document {
    path: PathBuf,
    password: String,
    pdf: PdfDocument,
}

struct Reply {
    header: Output,
    png: Vec<u8>,
}

// 与普通工作台共用二进制。独立的渲染进程不启动 GUI、托盘和后台连接。
pub(crate) fn run_worker() -> bool {
    if std::env::args_os().nth(1).as_deref() != Some(std::ffi::OsStr::new(WORKER_ARG)) {
        return false;
    }
    let mut output = io::stdout().lock();
    // 安全性：在工作进程的主线程初始化，所有 WinRT 对象均在同一线程销毁后反初始化。
    match unsafe { RoInitialize(RO_INIT_MULTITHREADED) } {
        Ok(()) => {
            let _ = serve(&mut output);
            unsafe { RoUninitialize() };
        }
        Err(error) => {
            let _ = failure(&mut output, &error);
        }
    }
    true
}

fn serve(output: &mut impl Write) -> io::Result<()> {
    let mut document = None;
    let mut input = io::stdin().lock();
    loop {
        let mut line = Vec::new();
        let count = Read::by_ref(&mut input)
            .take(MAX_REQUEST_BYTES + 1)
            .read_until(b'\n', &mut line)?;
        if count == 0 || count as u64 > MAX_REQUEST_BYTES || !line.ends_with(b"\n") {
            return Ok(());
        }
        let Ok(request) = serde_json::from_slice::<Request>(&line) else {
            return Ok(());
        };
        match render(&mut document, request) {
            Ok(reply) => {
                serde_json::to_writer(&mut *output, &reply.header)?;
                output.write_all(b"\n")?;
                output.write_all(&reply.png)?;
            }
            Err(error) => failure(output, &error)?,
        }
        output.flush()?;
    }
}

fn failure(output: &mut impl Write, error: &Error) -> io::Result<()> {
    let code = error.code().0;
    let reply = serde_json::json!({
        "error": format!("无法渲染 PDF 页面（0x{code:08X}）"),
        "passwordRequired": PASSWORD_ERRORS.contains(&code),
    });
    writeln!(output, "{reply}")
}

fn render(active: &mut Option<Document>, request: Request) -> windows::core::Result<Reply> {
    if active
        .as_ref()
        .is_none_or(|d| d.path != request.path || d.password != request.password)
    {
        let file =
            StorageFile::GetFileFromPathAsync(&HSTRING::from(request.path.as_path()))?.join()?;
        let password = HSTRING::from(&request.password);
        let pdf = PdfDocument::LoadFromFileWithPasswordAsync(&file, &password)?.join()?;
        *active = Some(Document {
            path: request.path,
            password: request.password,
            pdf,
        });
    }
    let doc = &active.as_ref().expect("loaded PDF").pdf;
    let pages = doc.PageCount()?;
    let sizes = if request.metadata {
        (0..pages)
            .map(|i| page_size(doc, i))
            .collect::<windows::core::Result<Vec<_>>>()?
    } else {
        Vec::new()
    };
    let page = doc.GetPage(request.page)?;
    let result = render_page(&page, pages as usize, sizes);
    let _ = page.Close();
    result
}

fn page_size(doc: &PdfDocument, index: u32) -> windows::core::Result<[f32; 2]> {
    let page = doc.GetPage(index)?;
    let size = page.Size();
    let _ = page.Close();
    let size = size?;
    Ok([size.Width, size.Height])
}

fn render_page(page: &PdfPage, pages: usize, sizes: Vec<[f32; 2]>) -> windows::core::Result<Reply> {
    let size = page.Size()?;
    let (width, height) = (size.Width, size.Height);
    if !width.is_finite() || !height.is_finite() || width <= 0. || height <= 0. {
        return Err(Error::from(windows::Win32::Foundation::E_INVALIDARG));
    }
    let ratio = f64::from(height) / f64::from(width);
    let target = (MAX_PAGE_PIXELS / ratio)
        .sqrt()
        .clamp(1., f64::from(RENDER_WIDTH));
    let options = PdfPageRenderOptions::new()?;
    options.SetDestinationWidth(target.round() as u32)?;
    let stream = InMemoryRandomAccessStream::new()?;
    let result = raster(page, &stream, &options);
    let _ = stream.Close();
    let png = result?;
    let header = Output {
        pages,
        sizes,
        width,
        height,
        png_bytes: png.len(),
    };
    Ok(Reply { header, png })
}

fn raster(
    page: &PdfPage,
    stream: &InMemoryRandomAccessStream,
    options: &PdfPageRenderOptions,
) -> windows::core::Result<Vec<u8>> {
    page.RenderWithOptionsToStreamAsync(stream, options)?
        .join()?;
    let size = stream.Size()?;
    if !(1..=MAX_PNG_BYTES as u64).contains(&size) {
        return Err(Error::from(windows::Win32::Foundation::E_OUTOFMEMORY));
    }
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
    let result = read_png(&reader, size as u32);
    let _ = reader.Close();
    result
}

fn read_png(reader: &DataReader, size: u32) -> windows::core::Result<Vec<u8>> {
    if reader.LoadAsync(size)?.join()? != size {
        return Err(Error::from(windows::Win32::Foundation::E_FAIL));
    }
    let mut png = vec![0; size as usize];
    reader.ReadBytes(&mut png)?;
    Ok(png)
}
