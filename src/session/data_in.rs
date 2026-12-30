pub fn append_data_in_frame(
    frame: &mut Vec<u8>,
    bhs: &[u8; 48],
    data: &[u8],
    pad: usize,
    resp: Option<&[u8; 48]>,
) {
    frame.extend_from_slice(bhs);
    frame.extend_from_slice(data);
    frame.resize(frame.len() + pad, 0);
    if let Some(r) = resp {
        frame.extend_from_slice(r);
    }
}

pub fn build_data_in_frame(
    bhs: &[u8; 48],
    data: &[u8],
    pad: usize,
    resp: Option<&[u8; 48]>,
) -> Vec<u8> {
    let mut frame = Vec::with_capacity(48 + data.len() + pad + resp.map_or(0, |_| 48));
    append_data_in_frame(&mut frame, bhs, data, pad, resp);
    frame
}

#[cfg(test)]
mod tests {
    use super::*;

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
