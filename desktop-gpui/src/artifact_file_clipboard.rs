// 沿用主应用 CF_HDROP 文件列表格式；本机原生窗口持有剪贴板，不能交由后台服务。
use std::{ffi::c_void, io, mem::size_of, os::windows::ffi::OsStrExt, path::Path, ptr, time::Duration};

const CF_HDROP: u32 = 15;
const GMEM_MOVEABLE_ZEROINIT: u32 = 0x0042;
const OPEN_ATTEMPTS: usize = 4;
const RETRY_DELAY: Duration = Duration::from_millis(20);
#[repr(C)]
struct DropFiles {
    offset: u32,
    x: i32,
    y: i32,
    non_client: i32,
    wide: i32,
}
#[link(name = "user32")]
unsafe extern "system" {
    fn OpenClipboard(owner: *mut c_void) -> i32;
    fn EmptyClipboard() -> i32;
    fn SetClipboardData(format: u32, memory: *mut c_void) -> *mut c_void;
    fn CloseClipboard() -> i32;
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GlobalAlloc(flags: u32, size: usize) -> *mut c_void;
    fn GlobalLock(memory: *mut c_void) -> *mut c_void;
    fn GlobalUnlock(memory: *mut c_void) -> i32;
    fn GlobalFree(memory: *mut c_void) -> *mut c_void;
}
struct Memory(*mut c_void);
impl Drop for Memory {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                GlobalFree(self.0);
            }
        }
    }
}
struct Clipboard;
impl Drop for Clipboard {
    fn drop(&mut self) {
        unsafe {
            CloseClipboard();
        }
    }
}

pub(super) fn copy_file(path: &Path, owner: isize) -> io::Result<()> {
    if !path.is_absolute() || !path.exists() {
        return Err(io::Error::new(io::ErrorKind::NotFound, "文件已不存在"));
    }
    let mut memory = allocate(path)?;
    let _clipboard = open(owner)?;
    // 成功后内存归系统持有；失败路径由 RAII 回收。
    if unsafe { EmptyClipboard() } == 0 {
        return Err(io::Error::last_os_error());
    }
    if unsafe { SetClipboardData(CF_HDROP, memory.0) }.is_null() {
        return Err(io::Error::last_os_error());
    }
    memory.0 = ptr::null_mut();
    Ok(())
}

fn allocate(path: &Path) -> io::Result<Memory> {
    let mut wide = path.as_os_str().encode_wide().collect::<Vec<_>>();
    if wide.contains(&0) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "文件路径无效"));
    }
    wide.extend([0, 0]);
    let header = DropFiles {
        offset: size_of::<DropFiles>() as u32,
        x: 0,
        y: 0,
        non_client: 0,
        wide: 1,
    };
    let bytes = size_of::<DropFiles>() + wide.len() * size_of::<u16>();
    let memory = Memory(unsafe { GlobalAlloc(GMEM_MOVEABLE_ZEROINIT, bytes) });
    if memory.0.is_null() {
        return Err(io::Error::last_os_error());
    }
    let target = unsafe { GlobalLock(memory.0) };
    if target.is_null() {
        return Err(io::Error::last_os_error());
    }
    // 目标分配大小为结构头 + 双零结尾 UTF-16 路径，写入不越界。
    unsafe {
        ptr::copy_nonoverlapping(
            (&header as *const DropFiles).cast::<u8>(),
            target.cast(),
            size_of::<DropFiles>(),
        );
        ptr::copy_nonoverlapping(
            wide.as_ptr(),
            target.cast::<u8>().add(size_of::<DropFiles>()).cast(),
            wide.len(),
        );
        GlobalUnlock(memory.0);
    }
    Ok(memory)
}

fn open(owner: isize) -> io::Result<Clipboard> {
    for attempt in 0..OPEN_ATTEMPTS {
        if unsafe { OpenClipboard(owner as *mut c_void) } != 0 {
            return Ok(Clipboard);
        }
        if attempt + 1 < OPEN_ATTEMPTS {
            std::thread::sleep(RETRY_DELAY);
        }
    }
    Err(io::Error::last_os_error())
}
