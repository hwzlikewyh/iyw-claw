use super::*;
pub(super) fn generate() -> Result<Secrets, String> {
    Ok(Secrets {
        path: random(32, b"0123456789abcdef")?,
        token: random(32, ALPHABET)?,
        aes: random(43, ALPHABET)?,
    })
}
const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
fn random(length: usize, alphabet: &[u8]) -> Result<String, String> {
    let mut result = String::with_capacity(length);
    let cutoff = 256 - (256 % alphabet.len());
    while result.len() < length {
        let mut bytes = [0u8; 64];
        fill(&mut bytes)?;
        for byte in bytes {
            if (byte as usize) < cutoff {
                result.push(alphabet[byte as usize % alphabet.len()] as char);
            }
            if result.len() == length {
                break;
            }
        }
    }
    Ok(result)
}
#[cfg(windows)]
fn fill(bytes: &mut [u8]) -> Result<(), String> {
    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn SystemFunction036(buffer: *mut std::ffi::c_void, length: u32) -> u8;
    }
    if unsafe { SystemFunction036(bytes.as_mut_ptr().cast(), bytes.len() as u32) } == 0 {
        Err("无法生成安全随机凭据".into())
    } else {
        Ok(())
    }
}
#[cfg(not(windows))]
fn fill(bytes: &mut [u8]) -> Result<(), String> {
    use std::io::Read;
    std::fs::File::open("/dev/urandom")
        .and_then(|mut file| file.read_exact(bytes))
        .map_err(|_| "无法生成安全随机凭据".into())
}
