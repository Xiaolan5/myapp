//! 账号密码哈希与校验（PBKDF2-HMAC-SHA256），以及更新包校验用的 SHA-256。
//!
//! 存储格式：`p2$<iterations>$<salt_hex>$<hash_hex>`。
//! 旧版本把密码明文存在 `accounts.password` / `members.password` 里，
//! 不带 `p2$` 前缀的值仍按明文校验，登录成功后由服务端或后台就地升级为哈希。
//! 同一套算法在三个地方实现，参数与编码必须一致：
//! - Rust（App 本地账号写入、校验与单测）
//! - Cloudflare Worker（`cloudflare/src/index.ts`，WebCrypto PBKDF2）
//! - 管理后台（`admin/server.mjs`，node:crypto pbkdf2Sync）
//! 默认迭代 10000 次：手机端单次校验约几毫秒，Worker 免费版 CPU 时间也够用。

/// 新密码默认迭代次数（与 Worker / 后台保持一致）。
pub const PASSWORD_ITERATIONS: u32 = 10_000;

const SALT_BYTES: usize = 16;
const HASH_BYTES: usize = 32;

/// 该值是否已经是 `p2$` 哈希格式（否则视为旧版明文）。
pub fn is_hashed(stored: &str) -> bool {
    stored.starts_with("p2$")
}

/// 用给定盐与迭代次数生成 `p2$` 格式哈希（测试与固定向量用）。
pub fn hash_password_with(password: &str, salt: &[u8], iterations: u32) -> String {
    let derived = pbkdf2_sha256(password.as_bytes(), salt, iterations, HASH_BYTES);
    format!(
        "p2${iterations}${}${}",
        hex_encode(salt),
        hex_encode(&derived)
    )
}

/// 为新密码生成随机盐并哈希。
pub fn hash_new_password(password: &str) -> String {
    let salt = random_salt();
    hash_password_with(password, &salt, PASSWORD_ITERATIONS)
}

/// 校验明文密码是否与存储值（哈希或旧版明文）相符。
pub fn verify_password(password: &str, stored: &str) -> bool {
    if let Some(rest) = stored.strip_prefix("p2$") {
        let mut parts = rest.splitn(3, '$');
        let (Some(iter), Some(salt_hex), Some(hash_hex)) =
            (parts.next(), parts.next(), parts.next())
        else {
            return false;
        };
        let Ok(iterations) = iter.parse::<u32>() else {
            return false;
        };
        if iterations == 0 || iterations > 2_000_000 {
            return false;
        }
        let (Some(salt), Some(expected)) = (hex_decode(salt_hex), hex_decode(hash_hex)) else {
            return false;
        };
        if expected.is_empty() {
            return false;
        }
        let actual = pbkdf2_sha256(password.as_bytes(), &salt, iterations, expected.len());
        constant_time_eq(&actual, &expected)
    } else {
        // 旧版明文：保持兼容，调用方校验通过后应升级存储为哈希。
        !stored.is_empty() && stored == password
    }
}

/// 把旧版明文密码升级成哈希；已经是哈希则原样返回。
pub fn upgrade_password(stored: &str) -> String {
    if is_hashed(stored) {
        stored.to_owned()
    } else {
        hash_new_password(stored)
    }
}

/// 生成 16 字节随机盐：没有引入 rand，用时间、进程号、计数器与栈地址混入 SHA-256。
fn random_salt() -> Vec<u8> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    let counter = COUNTER.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id() as u64;
    let stack = &nanos as *const u64 as u64;
    let mut seed = Vec::with_capacity(32);
    seed.extend_from_slice(&nanos.to_le_bytes());
    seed.extend_from_slice(&counter.to_le_bytes());
    seed.extend_from_slice(&pid.to_le_bytes());
    seed.extend_from_slice(&stack.to_le_bytes());
    let digest = sha256(&seed);
    digest[..SALT_BYTES].to_vec()
}

/// SHA-256 的十六进制摘要（更新包完整性校验用）。
pub fn sha256_hex(data: &[u8]) -> String {
    hex_encode(&sha256(data))
}

/* ------------------------------------------------------------------ 基础算法 */

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
    0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
    0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
    0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
    0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
    0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
    0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
    0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
    0xc67178f2,
];

const H0: [u32; 8] = [
    0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
    0x5be0cd19,
];

fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h = H0;
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut message = data.to_vec();
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in message.chunks_exact(64) {
        let mut w = [0u32; 64];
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
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    let mut block = [0u8; 64];
    if key.len() > 64 {
        block[..32].copy_from_slice(&sha256(key));
    } else {
        block[..key.len()].copy_from_slice(key);
    }
    let mut inner = Vec::with_capacity(64 + data.len());
    for byte in block {
        inner.push(byte ^ 0x36);
    }
    inner.extend_from_slice(data);
    let inner_hash = sha256(&inner);
    let mut outer = Vec::with_capacity(64 + 32);
    for byte in block {
        outer.push(byte ^ 0x5c);
    }
    outer.extend_from_slice(&inner_hash);
    sha256(&outer)
}

fn pbkdf2_sha256(password: &[u8], salt: &[u8], iterations: u32, dk_len: usize) -> Vec<u8> {
    let blocks = (dk_len + 31) / 32;
    let mut out = Vec::with_capacity(blocks * 32);
    for block_index in 1..=blocks {
        let mut input = Vec::with_capacity(salt.len() + 4);
        input.extend_from_slice(salt);
        input.extend_from_slice(&(block_index as u32).to_be_bytes());
        let mut u = hmac_sha256(password, &input);
        let mut t = u;
        for _ in 1..iterations {
            u = hmac_sha256(password, &u);
            for (t_byte, u_byte) in t.iter_mut().zip(u.iter()) {
                *t_byte ^= *u_byte;
            }
        }
        out.extend_from_slice(&t);
    }
    out.truncate(dk_len);
    out
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn hex_encode(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        out.push(DIGITS[(byte >> 4) as usize] as char);
        out.push(DIGITS[(byte & 0x0f) as usize] as char);
    }
    out
}

fn hex_decode(text: &str) -> Option<Vec<u8>> {
    if text.len() % 2 != 0 {
        return None;
    }
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.chunks_exact(2) {
        let hi = (pair[0] as char).to_digit(16)?;
        let lo = (pair[1] as char).to_digit(16)?;
        out.push(((hi << 4) | lo) as u8);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_known_vectors() {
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
    }

    #[test]
    fn pbkdf2_matches_rfc_vectors() {
        // RFC 7914 / 常见 PBKDF2-HMAC-SHA256 测试向量。
        let dk1 = pbkdf2_sha256(b"password", b"salt", 1, 32);
        assert_eq!(
            hex_encode(&dk1),
            "120fb6cffcf8b32c43e7225256c4f837a86548c92ccc35480805987cb70be17b"
        );
        let dk2 = pbkdf2_sha256(b"password", b"salt", 2, 32);
        assert_eq!(
            hex_encode(&dk2),
            "ae4d0c95af6b46d32d0adff928f06dd02a303f8ef3c251dfd6e2d85a95474c43"
        );
        let dk4096 = pbkdf2_sha256(b"password", b"salt", 4096, 32);
        assert_eq!(
            hex_encode(&dk4096),
            "c5e478d59288c841aa530db6845c4c8d962893a001ce4e11a4963873aa98134a"
        );
    }

    #[test]
    fn hash_format_round_trips_and_verifies() {
        let stored = hash_password_with("s3cret", &[1, 2, 3, 4], 100);
        assert!(stored.starts_with("p2$100$01020304$"));
        assert!(is_hashed(&stored));
        assert!(verify_password("s3cret", &stored));
        assert!(!verify_password("wrong", &stored));
        assert!(!verify_password("", &stored));
    }

    #[test]
    fn random_salted_hashes_differ_and_verify() {
        let a = hash_new_password("123456");
        let b = hash_new_password("123456");
        assert_ne!(a, b, "每次生成的盐不同");
        assert!(verify_password("123456", &a));
        assert!(verify_password("123456", &b));
    }

    #[test]
    fn legacy_plaintext_still_verifies_and_upgrades() {
        assert!(!is_hashed("123456"));
        assert!(verify_password("123456", "123456"));
        assert!(!verify_password("654321", "123456"));
        let upgraded = upgrade_password("123456");
        assert!(is_hashed(&upgraded));
        assert!(verify_password("123456", &upgraded));
        assert_eq!(upgrade_password(&upgraded), upgraded, "已是哈希不再重复加密");
    }

    #[test]
    fn cross_language_vector_from_node_verifies() {
        // 由 Node crypto.pbkdf2Sync('test123', salt, 10000, 32, 'sha256') 生成，
        // 保证 App、Cloudflare Worker、管理后台三端算法与编码完全一致。
        let stored = "p2$10000$0102030405060708090a0b0c0d0e0f10$c6babf551519f5a3ff68c12f0cd376e56c8fc25b99802ad29f997a4d022547dd";
        assert!(verify_password("test123", stored));
        assert!(!verify_password("test124", stored));
        let salt = [1u8, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
        assert_eq!(hash_password_with("test123", &salt, 10_000), stored);
    }

    #[test]
    fn malformed_hash_is_rejected() {
        assert!(!verify_password("x", "p2$"));
        assert!(!verify_password("x", "p2$abc$00$00"));
        assert!(!verify_password("x", "p2$0$00$00"));
        assert!(!verify_password("x", "p2$10$zz$00"));
        assert!(!verify_password("x", "p2$10$00$"));
        assert!(!verify_password("x", ""));
    }
}
