//! Writes small pictures, without packing them.

fn chunk(out: &mut Vec<u8>, name: &[u8; 4], data: &[u8]) {
    out.extend(u32::try_from(data.len()).unwrap().to_be_bytes());
    let begin = out.len();
    out.extend(name);
    out.extend(data);
    let crc = out[begin..].iter().fold(u32::MAX, |crc, byte| {
        (0..8).fold(crc ^ u32::from(*byte), |crc, _| if crc & 1 == 1 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 })
    });
    out.extend((!crc).to_be_bytes());
}

/// A picture with the colours that `at` gives for each of its points.
pub fn png(width: u16, height: u16, at: impl Fn(f32, f32) -> [u8; 3]) -> Vec<u8> {
    let mut lines = Vec::new();
    for y in 0..height {
        lines.push(0);
        lines.extend((0..width).flat_map(|x| at(f32::from(x), f32::from(y))));
    }
    let mut packed = vec![0x78, 0x01];
    let mut parts = lines.chunks(0xFFFF).peekable();
    while let Some(part) = parts.next() {
        let size = part.len() as u16;
        packed.push(u8::from(parts.peek().is_none()));
        packed.extend(size.to_le_bytes());
        packed.extend((!size).to_le_bytes());
        packed.extend(part);
    }
    let sum = lines.iter().fold((1_u32, 0_u32), |(a, b), byte| {
        let a = (a + u32::from(*byte)) % 65521;
        (a, (b + a) % 65521)
    });
    packed.extend(((sum.1 << 16) | sum.0).to_be_bytes());

    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut head = [u32::from(width).to_be_bytes(), u32::from(height).to_be_bytes()].concat();
    head.extend([8, 2, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &head);
    chunk(&mut out, b"IDAT", &packed);
    chunk(&mut out, b"IEND", &[]);
    out
}
