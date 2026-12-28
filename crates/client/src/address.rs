use std::path::{Path, PathBuf};

#[cfg(unix)]
pub fn address(home: &Path) -> PathBuf {
    home.join("core.sock")
}

#[cfg(windows)]
pub fn address(home: &Path) -> PathBuf {
    use std::hash::{DefaultHasher, Hash, Hasher};

    let mut hash = DefaultHasher::new();
    // 화면은 상대 경로, 본체는 절대 경로로 받아도 같은 이름이 된다.
    std::path::absolute(home)
        .unwrap_or_else(|_| home.into())
        .hash(&mut hash);
    format!(r"\\.\pipe\{}-{:x}", contract::PRODUCT_NAME, hash.finish()).into()
}
