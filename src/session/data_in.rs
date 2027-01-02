use std::io::{self, IoSlice};

use tokio::io::{AsyncWrite, AsyncWriteExt};

pub async fn write_data_in_frame<W: AsyncWrite + Unpin>(
    writer: &mut W,
    bhs: &[u8; 48],
    data: &[u8],
    pad: usize,
    resp: Option<&[u8; 48]>,
) -> io::Result<()> {
    let pad_bytes = [0u8; 3];
    let empty: &[u8] = &[];
    let parts: [&[u8]; 4] = [
        bhs,
        data,
        &pad_bytes[..pad],
        match resp {
            Some(r) => &r[..],
            None => empty,
        },
    ];
    let mut offsets = [0usize; 4];
    loop {
        let mut bufs: [IoSlice; 4] = [
            IoSlice::new(empty),
            IoSlice::new(empty),
            IoSlice::new(empty),
            IoSlice::new(empty),
        ];
        let mut count = 0usize;
        for i in 0..4 {
            if offsets[i] < parts[i].len() {
                bufs[count] = IoSlice::new(&parts[i][offsets[i]..]);
                count += 1;
            }
        }
        if count == 0 {
            return Ok(());
        }
        let written = writer.write_vectored(&bufs[..count]).await?;
        if written == 0 {
            return Err(io::Error::new(io::ErrorKind::WriteZero, "gagal menulis Data-In"));
        }
        let mut remaining = written;
        for i in 0..4 {
            if remaining == 0 {
                break;
            }
            let left = parts[i].len() - offsets[i];
            let take = left.min(remaining);
            offsets[i] += take;
            remaining -= take;
        }
    }
}

pub fn build_data_in_frame(
    bhs: &[u8; 48],
    data: &[u8],
    pad: usize,
    resp: Option<&[u8; 48]>,
) -> Vec<u8> {
    let mut frame = Vec::with_capacity(48 + data.len() + pad + resp.map_or(0, |_| 48));
    frame.extend_from_slice(bhs);
    frame.extend_from_slice(data);
    frame.resize(frame.len() + pad, 0);
    if let Some(r) = resp {
        frame.extend_from_slice(r);
    }
    frame
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vectored_writer_matches_frame_without_response() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime.block_on(async {
            let (mut writer, mut reader) = tokio::io::duplex(256);
            let bhs = [1u8; 48];
            let data = [2u8; 4];
            let task = tokio::spawn(async move {
                write_data_in_frame(&mut writer, &bhs, &data, 2, None).await.unwrap();
            });
            let mut out = Vec::new();
            tokio::io::AsyncReadExt::read_to_end(&mut reader, &mut out).await.unwrap();
            task.await.unwrap();
            assert_eq!(out, build_data_in_frame(&bhs, &data, 2, None));
        });
    }

    #[test]
    fn vectored_writer_matches_frame_with_response() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime.block_on(async {
            let (mut writer, mut reader) = tokio::io::duplex(256);
            let bhs = [1u8; 48];
            let resp = [3u8; 48];
            let data = [2u8; 5];
            let task = tokio::spawn(async move {
                write_data_in_frame(&mut writer, &bhs, &data, 3, Some(&resp)).await.unwrap();
            });
            let mut out = Vec::new();
            tokio::io::AsyncReadExt::read_to_end(&mut reader, &mut out).await.unwrap();
            task.await.unwrap();
            assert_eq!(out, build_data_in_frame(&bhs, &data, 3, Some(&resp)));
        });
    }

    #[test]
    fn frame_without_response_and_padding() {
        let bhs = [1u8; 48];
        let frame = build_data_in_frame(&bhs, &[2u8; 4], 2, None);
        assert_eq!(frame.len(), 54);
        assert_eq!(&frame[..48], &bhs);
        assert_eq!(&frame[48..52], &[2u8; 4]);
        assert_eq!(&frame[52..54], &[0, 0]);
    }

    #[test]
    fn frame_with_final_response() {
        let bhs = [1u8; 48];
        let resp = [3u8; 48];
        let frame = build_data_in_frame(&bhs, &[2u8; 4], 1, Some(&resp));
        assert_eq!(frame.len(), 48 + 4 + 1 + 48);
        assert_eq!(&frame[52..53], &[0]);
        assert_eq!(&frame[53..101], &resp);
    }
}
