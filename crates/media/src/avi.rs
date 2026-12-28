//! AVI 끝의 색인(idx1)이 온전한지 본다. 잘렸거나 한 군데라도 깨진 색인을 따라가면
//! 멀쩡한 소리를 잃으므로, 그때는 차례로 읽는 편이 낫다.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

pub(crate) fn index_is_whole(path: &Path) -> bool {
    index(path).is_ok_and(|index| {
        !index.is_empty()
            && index
                .as_chunks::<16>()
                .0
                .iter()
                .all(|entry| entry[..4].iter().all(|b| (b' '..=b'~').contains(b)))
    })
}

/// 색인의 내용. 끝까지 읽히지 않으면 실패다.
fn index(path: &Path) -> io::Result<Vec<u8>> {
    let mut file = File::open(path)?;
    file.seek(SeekFrom::Start(12))?;
    loop {
        let mut head = [0; 8];
        file.read_exact(&mut head)?;
        let size = u32::from_le_bytes([head[4], head[5], head[6], head[7]]);
        if &head[..4] == b"idx1" {
            let mut index = Vec::new();
            let read = file.take(size.into()).read_to_end(&mut index)?;
            return if read == size as usize {
                Ok(index)
            } else {
                Err(io::ErrorKind::UnexpectedEof.into())
            };
        }
        file.seek_relative(i64::from(size) + i64::from(size % 2))?;
    }
}
