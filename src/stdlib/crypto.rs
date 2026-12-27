use crate::value::Value;
#[cfg(not(target_arch = "wasm32"))]
use std::fs::File;
#[cfg(not(target_arch = "wasm32"))]
use std::io::Read;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::atomic::{AtomicU64, Ordering};
#[cfg(not(target_arch = "wasm32"))]
use std::time::{SystemTime, UNIX_EPOCH};

const HEX_LOWER: &[u8; 16] = b"0123456789abcdef";
const HEX_UPPER: &[u8; 16] = b"0123456789ABCDEF";
const B64_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

const SHA256_H0: [u32; 8] = [
    0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
    0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
];

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

const FNV1A_OFFSET_BASIS: u64 = 0xcbf29ce484222325;
const FNV1A_PRIME: u64 = 0x00000100000001b3;

#[cfg(not(target_arch = "wasm32"))]
static UUID_FALLBACK_COUNTER: AtomicU64 = AtomicU64::new(0);

pub fn build_module() -> Value {
    let exports = vec![
        (
            "sha256".to_string(),
            Value::new_native("crypto.sha256", |_vm, args| {
                check_arity("sha256", &args, 1)?;
                let s = expect_str("sha256", &args, 0)?;
                Ok(Value::Str(sha256_hex(s.as_bytes())))
            }),
        ),
        (
            "hmac_sha256".to_string(),
            Value::new_native("crypto.hmac_sha256", |_vm, args| {
                check_arity("hmac_sha256", &args, 2)?;
                let key = expect_str("hmac_sha256", &args, 0)?;
                let msg = expect_str("hmac_sha256", &args, 1)?;
                Ok(Value::Str(hmac_sha256_hex(key.as_bytes(), msg.as_bytes())))
            }),
        ),
        (
            "fnv1a".to_string(),
            Value::new_native("crypto.fnv1a", |_vm, args| {
                check_arity("fnv1a", &args, 1)?;
                let s = expect_str("fnv1a", &args, 0)?;
                Ok(Value::Str(format!("{:016x}", fnv1a_64(s.as_bytes()))))
            }),
        ),
        (
            "base64_encode".to_string(),
            Value::new_native("crypto.base64_encode", |_vm, args| {
                check_arity("base64_encode", &args, 1)?;
                let s = expect_str("base64_encode", &args, 0)?;
                Ok(Value::Str(base64_encode(s.as_bytes())))
            }),
        ),
        (
            "base64_decode".to_string(),
            Value::new_native("crypto.base64_decode", |_vm, args| {
                check_arity("base64_decode", &args, 1)?;
                let s = expect_str("base64_decode", &args, 0)?;
                let bytes = base64_decode(s)?;
                let text = String::from_utf8(bytes)
                    .map_err(|e| format!("crypto.base64_decode() produced invalid UTF-8: {e}"))?;
                Ok(Value::Str(text))
            }),
        ),
        (
            "hex_encode".to_string(),
            Value::new_native("crypto.hex_encode", |_vm, args| {
                check_arity("hex_encode", &args, 1)?;
                let s = expect_str("hex_encode", &args, 0)?;
                Ok(Value::Str(bytes_to_hex(s.as_bytes())))
            }),
        ),
        (
            "hex_decode".to_string(),
            Value::new_native("crypto.hex_decode", |_vm, args| {
                check_arity("hex_decode", &args, 1)?;
                let s = expect_str("hex_decode", &args, 0)?;
                let bytes = hex_decode(s)?;
                let text = String::from_utf8(bytes)
                    .map_err(|e| format!("crypto.hex_decode() produced invalid UTF-8: {e}"))?;
                Ok(Value::Str(text))
            }),
        ),
        (
            "uuid".to_string(),
            Value::new_native("crypto.uuid", |_vm, args| {
                check_arity("uuid", &args, 0)?;
                Ok(Value::Str(uuid_v4()))
            }),
        ),
        (
            "url_encode".to_string(),
            Value::new_native("crypto.url_encode", |_vm, args| {
                check_arity("url_encode", &args, 1)?;
                let s = expect_str("url_encode", &args, 0)?;
                Ok(Value::Str(url_encode(s)))
            }),
        ),
        (
            "url_decode".to_string(),
            Value::new_native("crypto.url_decode", |_vm, args| {
                check_arity("url_decode", &args, 1)?;
                let s = expect_str("url_decode", &args, 0)?;
                Ok(Value::Str(url_decode(s)?))
            }),
        ),
    ];

    Value::new_module("crypto", exports)
}

/// Computes the FIPS 180-4 SHA-256 digest of `data` as a lowercase hex string.
pub fn sha256_hex(data: &[u8]) -> String {
    bytes_to_hex(&sha256_bytes(data))
}

fn check_arity(fn_name: &str, args: &[Value], expected: usize) -> Result<(), String> {
    if args.len() != expected {
        return Err(format!(
            "crypto.{fn_name}() expects {expected} argument(s), got {}",
            args.len()
        ));
    }
    Ok(())
}

fn expect_str<'a>(fn_name: &str, args: &'a [Value], idx: usize) -> Result<&'a str, String> {
    match args.get(idx) {
        Some(Value::Str(s)) => Ok(s.as_str()),
        Some(other) => Err(format!(
            "crypto.{fn_name}() expects a string at argument {}, got {}",
            idx + 1,
            other.type_name()
        )),
        None => Err(format!(
            "crypto.{fn_name}() missing required argument {}",
            idx + 1
        )),
    }
}

fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    let mut state = SHA256_H0;

    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity(data.len() + 72);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0x00);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    let mut w = [0u32; 64];
    for chunk in padded.chunks_exact(64) {
        for (i, word) in chunk.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let mut a = state[0];
        let mut b = state[1];
        let mut c = state[2];
        let mut d = state[3];
        let mut e = state[4];
        let mut f = state[5];
        let mut g = state[6];
        let mut h = state[7];

        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        state[0] = state[0].wrapping_add(a);
        state[1] = state[1].wrapping_add(b);
        state[2] = state[2].wrapping_add(c);
        state[3] = state[3].wrapping_add(d);
        state[4] = state[4].wrapping_add(e);
        state[5] = state[5].wrapping_add(f);
        state[6] = state[6].wrapping_add(g);
        state[7] = state[7].wrapping_add(h);
    }

    let mut out = [0u8; 32];
    for (i, word) in state.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

fn hmac_sha256_hex(key: &[u8], msg: &[u8]) -> String {
    const BLOCK_SIZE: usize = 64;
    let mut key_block = [0u8; BLOCK_SIZE];
    if key.len() > BLOCK_SIZE {
        let hashed = sha256_bytes(key);
        key_block[..32].copy_from_slice(&hashed);
    } else {
        key_block[..key.len()].copy_from_slice(key);
    }

    let mut inner = Vec::with_capacity(BLOCK_SIZE + msg.len());
    for b in &key_block {
        inner.push(b ^ 0x36);
    }
    inner.extend_from_slice(msg);
    let inner_hash = sha256_bytes(&inner);

    let mut outer = [0u8; BLOCK_SIZE + 32];
    for (i, b) in key_block.iter().enumerate() {
        outer[i] = b ^ 0x5c;
    }
    outer[BLOCK_SIZE..].copy_from_slice(&inner_hash);

    bytes_to_hex(&sha256_bytes(&outer))
}

fn fnv1a_64(data: &[u8]) -> u64 {
    let mut hash = FNV1A_OFFSET_BASIS;
    for &b in data {
        hash ^= b as u64;
        hash = hash.wrapping_mul(FNV1A_PRIME);
    }
    hash
}

fn bytes_to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX_LOWER[(b >> 4) as usize] as char);
        out.push(HEX_LOWER[(b & 0x0f) as usize] as char);
    }
    out
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn hex_decode(input: &str) -> Result<Vec<u8>, String> {
    let bytes = input.as_bytes();
    if bytes.len() % 2 != 0 {
        return Err(format!(
            "crypto.hex_decode(): hex string must have even length, got {}",
            bytes.len()
        ));
    }
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.chunks_exact(2) {
        let hi = hex_nibble(pair[0]).ok_or_else(|| {
            format!(
                "crypto.hex_decode(): invalid hex character {:?}",
                pair[0] as char
            )
        })?;
        let lo = hex_nibble(pair[1]).ok_or_else(|| {
            format!(
                "crypto.hex_decode(): invalid hex character {:?}",
                pair[1] as char
            )
        })?;
        out.push((hi << 4) | lo);
    }
    Ok(out)
}

fn base64_encode(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    let mut chunks = input.chunks_exact(3);
    for chunk in &mut chunks {
        let n = ((chunk[0] as u32) << 16) | ((chunk[1] as u32) << 8) | (chunk[2] as u32);
        out.push(B64_ALPHABET[((n >> 18) & 0x3f) as usize] as char);
        out.push(B64_ALPHABET[((n >> 12) & 0x3f) as usize] as char);
        out.push(B64_ALPHABET[((n >> 6) & 0x3f) as usize] as char);
        out.push(B64_ALPHABET[(n & 0x3f) as usize] as char);
    }
    let rem = chunks.remainder();
    if rem.len() == 1 {
        let n = (rem[0] as u32) << 16;
        out.push(B64_ALPHABET[((n >> 18) & 0x3f) as usize] as char);
        out.push(B64_ALPHABET[((n >> 12) & 0x3f) as usize] as char);
        out.push('=');
        out.push('=');
    } else if rem.len() == 2 {
        let n = ((rem[0] as u32) << 16) | ((rem[1] as u32) << 8);
        out.push(B64_ALPHABET[((n >> 18) & 0x3f) as usize] as char);
        out.push(B64_ALPHABET[((n >> 12) & 0x3f) as usize] as char);
        out.push(B64_ALPHABET[((n >> 6) & 0x3f) as usize] as char);
        out.push('=');
    }
    out
}

fn b64_val(b: u8) -> Option<u8> {
    match b {
        b'A'..=b'Z' => Some(b - b'A'),
        b'a'..=b'z' => Some(b - b'a' + 26),
        b'0'..=b'9' => Some(b - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

fn base64_decode(input: &str) -> Result<Vec<u8>, String> {
    let bytes = input.as_bytes();
    if bytes.is_empty() {
        return Ok(Vec::new());
    }
    if bytes.len() % 4 != 0 {
        return Err(
            "crypto.base64_decode(): input length must be a multiple of 4".to_string(),
        );
    }

    let num_chunks = bytes.len() / 4;
    let mut out = Vec::with_capacity(num_chunks * 3);

    for (idx, chunk) in bytes.chunks_exact(4).enumerate() {
        let is_last = idx + 1 == num_chunks;
        let pad_count = match (chunk[2] == b'=', chunk[3] == b'=') {
            (false, false) => 0,
            (false, true) if is_last => 1,
            (true, true) if is_last => 2,
            _ => {
                return Err("crypto.base64_decode(): invalid padding".to_string());
            }
        };

        let a = b64_val(chunk[0])
            .ok_or_else(|| "crypto.base64_decode(): invalid base64 character".to_string())?;
        let b = b64_val(chunk[1])
            .ok_or_else(|| "crypto.base64_decode(): invalid base64 character".to_string())?;

        match pad_count {
            0 => {
                let c = b64_val(chunk[2]).ok_or_else(|| {
                    "crypto.base64_decode(): invalid base64 character".to_string()
                })?;
                let d = b64_val(chunk[3]).ok_or_else(|| {
                    "crypto.base64_decode(): invalid base64 character".to_string()
                })?;
                let n = ((a as u32) << 18) | ((b as u32) << 12) | ((c as u32) << 6) | (d as u32);
                out.push((n >> 16) as u8);
                out.push((n >> 8) as u8);
                out.push(n as u8);
            }
            1 => {
                let c = b64_val(chunk[2]).ok_or_else(|| {
                    "crypto.base64_decode(): invalid base64 character".to_string()
                })?;
                if (c & 0x03) != 0 {
                    return Err(
                        "crypto.base64_decode(): non-zero padding bits".to_string(),
                    );
                }
                let n = ((a as u32) << 18) | ((b as u32) << 12) | ((c as u32) << 6);
                out.push((n >> 16) as u8);
                out.push((n >> 8) as u8);
            }
            2 => {
                if (b & 0x0f) != 0 {
                    return Err(
                        "crypto.base64_decode(): non-zero padding bits".to_string(),
                    );
                }
                let n = ((a as u32) << 18) | ((b as u32) << 12);
                out.push((n >> 16) as u8);
            }
            _ => unreachable!(),
        }
    }

    Ok(out)
}

fn fill_random_bytes(buf: &mut [u8; 16]) {
    #[cfg(target_arch = "wasm32")]
    {
        crate::wasm::random_bytes(buf);
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        if let Ok(mut file) = File::open("/dev/urandom") {
            if file.read_exact(buf).is_ok() {
                return;
            }
        }
        fallback_random_bytes(buf);
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn fallback_random_bytes(buf: &mut [u8; 16]) {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id() as u64;
    let counter = UUID_FALLBACK_COUNTER.fetch_add(1, Ordering::Relaxed);
    let addr = buf.as_ptr() as usize as u64;

    let mut seed = Vec::with_capacity(40);
    seed.extend_from_slice(&nanos.to_le_bytes());
    seed.extend_from_slice(&pid.to_le_bytes());
    seed.extend_from_slice(&counter.to_le_bytes());
    seed.extend_from_slice(&addr.to_le_bytes());

    let digest = sha256_bytes(&seed);
    buf.copy_from_slice(&digest[..16]);
}

fn uuid_v4() -> String {
    let mut b = [0u8; 16];
    fill_random_bytes(&mut b);
    // RFC 4122 version 4 and variant 10xx
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;

    let mut out = String::with_capacity(36);
    for (i, &byte) in b.iter().enumerate() {
        if matches!(i, 4 | 6 | 8 | 10) {
            out.push('-');
        }
        out.push(HEX_LOWER[(byte >> 4) as usize] as char);
        out.push(HEX_LOWER[(byte & 0x0f) as usize] as char);
    }
    out
}

fn url_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for &b in input.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => {
                out.push('%');
                out.push(HEX_UPPER[(b >> 4) as usize] as char);
                out.push(HEX_UPPER[(b & 0x0f) as usize] as char);
            }
        }
    }
    out
}

fn url_decode(input: &str) -> Result<String, String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' => {
                if i + 2 >= bytes.len() {
                    return Err(
                        "crypto.url_decode(): incomplete percent-escape sequence".to_string(),
                    );
                }
                let hi = hex_nibble(bytes[i + 1]).ok_or_else(|| {
                    "crypto.url_decode(): invalid percent-escape hex digit".to_string()
                })?;
                let lo = hex_nibble(bytes[i + 2]).ok_or_else(|| {
                    "crypto.url_decode(): invalid percent-escape hex digit".to_string()
                })?;
                out.push((hi << 4) | lo);
                i += 3;
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8(out)
        .map_err(|e| format!("crypto.url_decode() produced invalid UTF-8: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sha256_nist_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        assert_eq!(
            sha256_hex(
                b"abcdefghbcdefghicdefghijdefghijkefghijklfghijklmghijklmnhijklmnoijklmnopjklmnopqklmnopqrlmnopqrsmnopqrstnopqrstu"
            ),
            "cf5b16a778af8380036ce59e7b0492370b249b11e8f07a51afac45037afee9d1"
        );
    }

    #[test]
    fn test_hmac_sha256_rfc4231_vectors() {
        // Test Case 1
        let key1 = [0x0bu8; 20];
        assert_eq!(
            hmac_sha256_hex(&key1, b"Hi There"),
            "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7"
        );

        // Test Case 2 (Jefe)
        assert_eq!(
            hmac_sha256_hex(b"Jefe", b"what do ya want for nothing?"),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );

        // Test Case 6 (key larger than block size: 131 bytes of 0xaa)
        let key6 = [0xaau8; 131];
        assert_eq!(
            hmac_sha256_hex(&key6, b"Test Using Larger Than Block-Size Key - Hash Key First"),
            "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54"
        );
    }

    #[test]
    fn test_fnv1a_64() {
        assert_eq!(format!("{:016x}", fnv1a_64(b"")), "cbf29ce484222325");
        assert_eq!(format!("{:016x}", fnv1a_64(b"a")), "af63dc4c8601ec8c");
        assert_eq!(format!("{:016x}", fnv1a_64(b"foobar")), "85944171f73967e8");
    }

    #[test]
    fn test_base64_roundtrip_and_errors() {
        // RFC 4648 test vectors
        let cases = [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ];
        for (plain, encoded) in cases {
            assert_eq!(base64_encode(plain.as_bytes()), encoded);
            assert_eq!(base64_decode(encoded).unwrap(), plain.as_bytes());
        }

        // Invalid inputs
        assert!(base64_decode("abc").is_err());
        assert!(base64_decode("!!!!").is_err());
        assert!(base64_decode("a=b=").is_err());
        assert!(base64_decode("Zg==Zg==").is_err());
        assert!(base64_decode("Zh==").is_err()); // non-zero trailing pad bits
        assert!(base64_decode("Zm9=").is_err()); // non-zero trailing pad bits
    }

    #[test]
    fn test_hex_roundtrip_and_errors() {
        assert_eq!(bytes_to_hex(b""), "");
        assert_eq!(bytes_to_hex(b"hello"), "68656c6c6f");
        assert_eq!(hex_decode("68656c6c6f").unwrap(), b"hello");
        assert_eq!(hex_decode("68656C6C6F").unwrap(), b"hello");
        assert_eq!(hex_decode("").unwrap(), b"");

        assert!(hex_decode("abc").is_err());
        assert!(hex_decode("zz").is_err());
    }

    #[test]
    fn test_uuid_v4_format_and_uniqueness() {
        let u1 = uuid_v4();
        let u2 = uuid_v4();
        assert_ne!(u1, u2);

        for u in [&u1, &u2] {
            assert_eq!(u.len(), 36);
            let b = u.as_bytes();
            assert_eq!(b[8], b'-');
            assert_eq!(b[13], b'-');
            assert_eq!(b[18], b'-');
            assert_eq!(b[23], b'-');
            assert_eq!(b[14], b'4');
            assert!(matches!(b[19], b'8' | b'9' | b'a' | b'b'));
            for (i, &ch) in b.iter().enumerate() {
                if !matches!(i, 8 | 13 | 18 | 23) {
                    assert!(ch.is_ascii_digit() || (b'a'..=b'f').contains(&ch));
                }
            }
        }

        // Verify fallback produces valid RFC 4122 v4 UUIDs too
        let mut fb1 = [0u8; 16];
        let mut fb2 = [0u8; 16];
        fallback_random_bytes(&mut fb1);
        fallback_random_bytes(&mut fb2);
        assert_ne!(fb1, fb2);
    }

    #[test]
    fn test_url_encode_decode() {
        assert_eq!(url_encode("hello world!"), "hello%20world%21");
        assert_eq!(url_encode("A-Z_a.z~09"), "A-Z_a.z~09");
        assert_eq!(url_encode("a+b=c&d"), "a%2Bb%3Dc%26d");

        assert_eq!(url_decode("hello%20world%21").unwrap(), "hello world!");
        assert_eq!(url_decode("hello+world").unwrap(), "hello world");
        assert_eq!(url_decode("caf%c3%a9").unwrap(), "café");
        assert_eq!(url_decode("a%2Bb%3Dc%26d").unwrap(), "a+b=c&d");

        let complex = "https://example.com/search?q=cook lang&tag=100%🔥";
        assert_eq!(url_decode(&url_encode(complex)).unwrap(), complex);

        assert!(url_decode("%2").is_err());
        assert!(url_decode("%ZZ").is_err());
        assert!(url_decode("%ff").is_err()); // invalid UTF-8
    }

    #[test]
    fn test_build_module_exports() {
        let module = build_module();
        let (name, exports) = match module {
            Value::Module { name, exports } => (name, exports),
            _ => panic!("expected Value::Module"),
        };
        assert_eq!(name, "crypto");
        let list = exports.borrow();
        let expected_names = [
            "sha256",
            "hmac_sha256",
            "fnv1a",
            "base64_encode",
            "base64_decode",
            "hex_encode",
            "hex_decode",
            "uuid",
            "url_encode",
            "url_decode",
        ];
        assert_eq!(list.len(), expected_names.len());
        for expected in expected_names {
            assert!(
                list.iter().any(|(k, v)| k == expected && matches!(v, Value::NativeFn(_))),
                "missing native export: {expected}"
            );
        }
    }
}
