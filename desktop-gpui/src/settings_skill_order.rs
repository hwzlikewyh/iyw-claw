use std::cmp::Ordering;

pub(super) fn compare(left: &str, right: &str) -> Ordering {
    #[cfg(windows)]
    {
        // 对齐原页面 localeCompare 的本机语言排序，避免中文名称按码点排到英文后面。
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn CompareStringEx(
                locale: *const u16,
                flags: u32,
                left: *const u16,
                left_len: i32,
                right: *const u16,
                right_len: i32,
                version: *const std::ffi::c_void,
                reserved: *const std::ffi::c_void,
                parameter: isize,
            ) -> i32;
        }
        let a: Vec<_> = left.encode_utf16().collect();
        let b: Vec<_> = right.encode_utf16().collect();
        let result = unsafe {
            CompareStringEx(
                std::ptr::null(),
                0,
                a.as_ptr(),
                a.len() as i32,
                b.as_ptr(),
                b.len() as i32,
                std::ptr::null(),
                std::ptr::null(),
                0,
            )
        };
        match result {
            1 => return Ordering::Less,
            2 => return Ordering::Equal,
            3 => return Ordering::Greater,
            _ => {}
        }
    }
    left.cmp(right)
}
