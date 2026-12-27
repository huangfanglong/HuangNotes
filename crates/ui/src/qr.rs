//! QR codes, as far as signing in needs them: up to 271 bytes in the versions 1 to 10,
//! with the lowest level of correction, which is enough for a screen.

/// All codewords of a version, those for correction in each block, and the blocks.
const VERSIONS: [(usize, usize, usize); 10] = [
    (26, 7, 1),
    (44, 10, 1),
    (70, 15, 1),
    (100, 20, 1),
    (134, 26, 1),
    (172, 18, 2),
    (196, 20, 2),
    (242, 24, 2),
    (292, 30, 2),
    (346, 18, 4),
];
/// The middles of the small squares, besides the 6 that all have.
const SQUARES: [&[usize]; 10] = [&[], &[18], &[22], &[26], &[30], &[34], &[22, 38], &[24, 42], &[26, 46], &[28, 50]];

pub struct Code {
    size: usize,
    dark: Vec<bool>,
    /// Belongs to the pattern that every code has, not to what it says.
    fixed: Vec<bool>,
}

impl Code {
    /// Nothing if that is too much for one code.
    pub fn new(bytes: &[u8]) -> Option<Self> {
        let all = (0..8).filter_map(|mask| Self::with_mask(bytes, mask));
        all.min_by_key(Self::penalty)
    }

    fn with_mask(bytes: &[u8], mask: usize) -> Option<Self> {
        let room = |(all, correction, blocks): (usize, usize, usize)| all - correction * blocks;
        // The kind of data and its length come before it.
        let head = |version: usize| if version < 10 { 12 } else { 20 };
        let version = (1..=10).find(|version| bytes.len() * 8 + head(*version) <= room(VERSIONS[version - 1]) * 8)?;
        let size = version * 4 + 17;
        let mut code = Self { size, dark: vec![false; size * size], fixed: vec![false; size * size] };
        code.draw_pattern(version);
        let data = filled(bytes, head(version) - 4, room(VERSIONS[version - 1]));
        code.draw_data(&interleaved(&data, VERSIONS[version - 1]));
        code.turn(mask);
        code.draw_format(mask);
        Some(code)
    }

    pub fn size(&self) -> usize {
        self.size
    }

    fn at(&self, x: usize, y: usize) -> bool {
        self.dark[y * self.size + x]
    }

    /// The dark squares, by column and line.
    pub fn dark(&self) -> impl Iterator<Item = (usize, usize)> {
        self.dark.iter().enumerate().filter(|(_, dark)| **dark).map(|(at, _)| (at % self.size, at / self.size))
    }

    fn fix(&mut self, x: usize, y: usize, dark: bool) {
        self.dark[y * self.size + x] = dark;
        self.fixed[y * self.size + x] = true;
    }

    fn draw_pattern(&mut self, version: usize) {
        let size = self.size;
        for at in 0..size {
            self.fix(6, at, at % 2 == 0);
            self.fix(at, 6, at % 2 == 0);
        }
        // Three corners, each with a light line around it.
        for (cx, cy) in [(3, 3), (size - 4, 3), (3, size - 4)] {
            for y in (cy as isize - 4)..=(cy as isize + 4) {
                for x in (cx as isize - 4)..=(cx as isize + 4) {
                    let far = (x - cx as isize).abs().max((y - cy as isize).abs());
                    if (0..size as isize).contains(&x) && (0..size as isize).contains(&y) {
                        self.fix(x as usize, y as usize, far != 2 && far != 4);
                    }
                }
            }
        }
        let squares: Vec<usize> = SQUARES[version - 1].to_vec();
        let last = squares.last().copied().unwrap_or(0);
        let all = || squares.iter().copied().chain((!squares.is_empty()).then_some(6));
        for cy in all() {
            for cx in all() {
                if matches!((cx, cy), (6, 6)) || (cx, cy) == (6, last) || (cx, cy) == (last, 6) {
                    continue;
                }
                for y in cy - 2..=cy + 2 {
                    for x in cx - 2..=cx + 2 {
                        self.fix(x, y, x.abs_diff(cx).max(y.abs_diff(cy)) != 1);
                    }
                }
            }
        }
        // Kept free for now. What it says depends on the mask.
        self.draw_format(0);
        if version >= 7 {
            let bits = version << 12 | rest(version, 12, 0x1F25);
            for at in 0..18 {
                let (a, b, dark) = (size - 11 + at % 3, at / 3, bits >> at & 1 == 1);
                self.fix(a, b, dark);
                self.fix(b, a, dark);
            }
        }
    }

    /// Says twice which mask was used, and how much correction there is.
    fn draw_format(&mut self, mask: usize) {
        let what = 1 << 3 | mask;
        let bits = (what << 10 | rest(what, 10, 0x537)) ^ 0x5412;
        let (size, bit) = (self.size, |at: usize| bits >> at & 1 == 1);
        for at in 0..6 {
            self.fix(8, at, bit(at));
        }
        self.fix(8, 7, bit(6));
        self.fix(8, 8, bit(7));
        self.fix(7, 8, bit(8));
        for at in 9..15 {
            self.fix(14 - at, 8, bit(at));
        }
        for at in 0..8 {
            self.fix(size - 1 - at, 8, bit(at));
        }
        for at in 8..15 {
            self.fix(8, size - 15 + at, bit(at));
        }
        self.fix(8, size - 8, true);
    }

    /// Fills pairs of columns from the right, up and down in turn.
    fn draw_data(&mut self, data: &[u8]) {
        let size = self.size;
        let mut bits = data.iter().flat_map(|byte| (0..8).rev().map(move |at| byte >> at & 1 == 1));
        let columns = (7..size).rev().step_by(2).chain([5, 3, 1]);
        for right in columns {
            let up = (right + 1) & 2 == 0;
            for line in 0..size {
                let y = if up { size - 1 - line } else { line };
                for x in [right, right - 1] {
                    if !self.fixed[y * size + x] {
                        self.dark[y * size + x] = bits.next().unwrap_or(false);
                    }
                }
            }
        }
    }

    /// Turns squares over, so that no large area has one colour.
    fn turn(&mut self, mask: usize) {
        for y in 0..self.size {
            for x in 0..self.size {
                let turns = match mask {
                    0 => (x + y) % 2 == 0,
                    1 => y % 2 == 0,
                    2 => x % 3 == 0,
                    3 => (x + y) % 3 == 0,
                    4 => (x / 3 + y / 2) % 2 == 0,
                    5 => x * y % 2 + x * y % 3 == 0,
                    6 => (x * y % 2 + x * y % 3) % 2 == 0,
                    _ => ((x + y) % 2 + x * y % 3) % 2 == 0,
                };
                self.dark[y * self.size + x] ^= turns && !self.fixed[y * self.size + x];
            }
        }
    }

    /// How hard it is to read for a camera.
    fn penalty(&self) -> usize {
        const LIKE_A_CORNER: [bool; 11] = [true, false, true, true, true, false, true, false, false, false, false];
        let size = self.size;
        let mut sum = 0;
        let mut line = Vec::with_capacity(size);
        for (at, down) in (0..size).flat_map(|at| [(at, false), (at, true)]) {
            line.clear();
            line.extend((0..size).map(|along| if down { self.at(at, along) } else { self.at(along, at) }));
            sum += line.chunk_by(|a, b| a == b).filter(|run| run.len() >= 5).map(|run| run.len() - 2).sum::<usize>();
            let corner = |part: &&[bool]| part.iter().eq(&LIKE_A_CORNER) || part.iter().rev().eq(&LIKE_A_CORNER);
            sum += 40 * line.windows(11).filter(corner).count();
        }
        for y in 1..size {
            for x in 1..size {
                let here = self.at(x, y);
                let same =
                    [self.at(x - 1, y), self.at(x, y - 1), self.at(x - 1, y - 1)].iter().all(|other| *other == here);
                sum += if same { 3 } else { 0 };
            }
        }
        let dark = self.dark().count() * 20;
        sum + 10 * (dark.abs_diff(size * size * 10) / (size * size))
    }
}

/// What is left of a number after dividing it, for checking what a camera has read.
fn rest(number: usize, digits: usize, by: usize) -> usize {
    (0..digits).fold(number, |rest, _| (rest << 1) ^ ((rest >> (digits - 1)) * by))
}

/// The data with its length before it and something that means nothing after it.
fn filled(bytes: &[u8], length: usize, room: usize) -> Vec<u8> {
    let mut bits: Vec<bool> = Vec::with_capacity(room * 8);
    let mut push = |number: usize, count: usize| bits.extend((0..count).rev().map(|at| number >> at & 1 == 1));
    push(0b0100, 4);
    push(bytes.len(), length);
    bytes.iter().for_each(|byte| push(usize::from(*byte), 8));
    let end = (bits.len() + 4).min(room * 8).next_multiple_of(8);
    bits.resize(end, false);
    let byte = |bits: &[bool]| bits.iter().fold(0, |byte, bit| byte << 1 | u8::from(*bit));
    let mut out: Vec<u8> = bits.chunks(8).map(byte).collect();
    out.extend([0xEC, 0x11].iter().cycle().take(room - out.len()));
    out
}

fn times(a: u8, b: u8) -> u8 {
    (0..8).rev().fold(0u8, |out, at| {
        let doubled = (out << 1) ^ ((out >> 7) * 0x1D);
        doubled ^ ((b >> at & 1) * a)
    })
}

/// The codewords from which a camera can restore what it couldn't read.
fn correction(data: &[u8], count: usize) -> Vec<u8> {
    let mut divisor = vec![0; count];
    divisor[count - 1] = 1;
    let mut root = 1;
    for _ in 0..count {
        for at in 0..count {
            divisor[at] = times(divisor[at], root) ^ divisor.get(at + 1).copied().unwrap_or(0);
        }
        root = times(root, 2);
    }
    let mut out = vec![0; count];
    for byte in data {
        let factor = byte ^ out.remove(0);
        out.push(0);
        out.iter_mut().zip(&divisor).for_each(|(out, by)| *out ^= times(*by, factor));
    }
    out
}

/// Data and correction, a codeword of each block in turn.
fn interleaved(data: &[u8], (all, correct, count): (usize, usize, usize)) -> Vec<u8> {
    let short = all / count - correct;
    let short_blocks = count - all % count;
    let mut rest = data;
    let blocks: Vec<(&[u8], Vec<u8>)> = (0..count)
        .map(|at| {
            let (block, others) = rest.split_at(short + usize::from(at >= short_blocks));
            rest = others;
            (block, correction(block, correct))
        })
        .collect();
    let data = (0..=short).flat_map(|at| blocks.iter().filter_map(move |(block, _)| block.get(at)));
    let correction = (0..correct).flat_map(|at| blocks.iter().map(move |(_, correction)| &correction[at]));
    data.chain(correction).copied().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Of all squares, as another program for QR codes gives them.
    fn fingerprint(code: &Code) -> (usize, u64) {
        let hash = code
            .dark
            .iter()
            .fold(0xcbf2_9ce4_8422_2325u64, |hash, dark| (hash ^ u64::from(*dark)).wrapping_mul(0x0000_0100_0000_01b3));
        (code.size, hash)
    }

    #[test]
    fn codes_are_those_of_another_program() {
        let code = |text: &str, mask| fingerprint(&Code::with_mask(text.as_bytes(), mask).unwrap());
        assert_eq!(code("tg", 0), (21, 0x9ddb_18d6_2b7c_da23));
        assert_eq!(code(&format!("tg://login?token={}", "aB3_".repeat(16)), 3), (37, 0x59f8_72b7_2d79_4265));
        assert_eq!(code(&"HuangNotes ".repeat(14), 6), (45, 0xaa6e_4102_d149_cde7));
        assert_eq!(code(&"HuangNotes ".repeat(24), 5), (57, 0xf902_1df5_4bf9_c4a9));
    }

    #[test]
    fn what_is_too_long_is_refused() {
        assert_eq!(Code::new(&[b'a'; 271]).map(|code| code.size()), Some(57));
        assert!(Code::new(&[b'a'; 272]).is_none());
    }
}
