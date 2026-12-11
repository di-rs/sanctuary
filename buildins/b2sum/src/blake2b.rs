use std::io::{self, BufRead};
const IV: [u64; 8] = [
    0x6a09_e667_f3bc_c908,
    0xbb67_ae85_84ca_a73b,
    0x3c6e_f372_fe94_f82b,
    0xa54f_f53a_5f1d_36f1,
    0x510e_527f_ade6_82d1,
    0x9b05_688c_2b3e_6c1f,
    0x1f83_d9ab_fb41_bd6b,
    0x5be0_cd19_137e_2179,
];
const SCHEDULE: [[u8; 16]; 10] = [
    [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
    [14, 10, 4, 8, 9, 15, 13, 6, 1, 12, 0, 2, 11, 7, 5, 3],
    [11, 8, 12, 0, 5, 2, 15, 13, 10, 14, 3, 6, 7, 1, 9, 4],
    [7, 9, 3, 1, 13, 12, 11, 14, 2, 6, 5, 10, 4, 0, 15, 8],
    [9, 0, 5, 7, 2, 4, 10, 15, 14, 1, 11, 12, 6, 8, 3, 13],
    [2, 12, 6, 10, 0, 11, 8, 3, 4, 13, 7, 5, 15, 14, 1, 9],
    [12, 5, 1, 15, 14, 13, 4, 10, 0, 7, 6, 3, 9, 2, 8, 11],
    [13, 11, 7, 14, 12, 1, 3, 9, 5, 0, 15, 4, 8, 6, 2, 10],
    [6, 15, 14, 9, 11, 3, 0, 8, 12, 2, 13, 7, 1, 4, 10, 5],
    [10, 2, 8, 4, 7, 6, 1, 5, 15, 11, 9, 14, 3, 12, 13, 0],
];
const fn mix(mut lanes: [u64; 4], left: u64, right: u64) -> [u64; 4] {
    let [a, b, c, d] = &mut lanes;
    *a = a.wrapping_add(*b).wrapping_add(left);
    *d = (*d ^ *a).rotate_right(32);
    *c = c.wrapping_add(*d);
    *b = (*b ^ *c).rotate_right(24);
    *a = a.wrapping_add(*b).wrapping_add(right);
    *d = (*d ^ *a).rotate_right(16);
    *c = c.wrapping_add(*d);
    *b = (*b ^ *c).rotate_right(63);
    lanes
}
fn compress(state: &mut [u64; 8], block: &[u8; 128], length: u128, last: bool) {
    let mut words = [0; 16];
    for (word, bytes) in words.iter_mut().zip(block.as_chunks::<8>().0) {
        *word = u64::from_le_bytes(*bytes);
    }
    let [
        mut v0,
        mut v1,
        mut v2,
        mut v3,
        mut v4,
        mut v5,
        mut v6,
        mut v7,
    ] = *state;
    let [
        mut v8,
        mut v9,
        mut v10,
        mut v11,
        mut v12,
        mut v13,
        mut v14,
        mut v15,
    ] = IV;
    let bytes = length.to_le_bytes();
    let [low, high] = *bytes.as_chunks::<8>().0 else {
        return;
    };
    v12 ^= u64::from_le_bytes(low);
    v13 ^= u64::from_le_bytes(high);
    if last {
        v14 = !v14;
    }
    for order in SCHEDULE.iter().chain(SCHEDULE.iter().take(2)) {
        let x = order.map(|index| words.get(usize::from(index)).copied().unwrap_or_default());
        [v0, v4, v8, v12] = mix([v0, v4, v8, v12], x[0], x[1]);
        [v1, v5, v9, v13] = mix([v1, v5, v9, v13], x[2], x[3]);
        [v2, v6, v10, v14] = mix([v2, v6, v10, v14], x[4], x[5]);
        [v3, v7, v11, v15] = mix([v3, v7, v11, v15], x[6], x[7]);
        [v0, v5, v10, v15] = mix([v0, v5, v10, v15], x[8], x[9]);
        [v1, v6, v11, v12] = mix([v1, v6, v11, v12], x[10], x[11]);
        [v2, v7, v8, v13] = mix([v2, v7, v8, v13], x[12], x[13]);
        [v3, v4, v9, v14] = mix([v3, v4, v9, v14], x[14], x[15]);
    }
    for (word, mixed) in state.iter_mut().zip([
        v0 ^ v8,
        v1 ^ v9,
        v2 ^ v10,
        v3 ^ v11,
        v4 ^ v12,
        v5 ^ v13,
        v6 ^ v14,
        v7 ^ v15,
    ]) {
        *word ^= mixed;
    }
}
pub fn hash(reader: &mut dyn BufRead, width: usize) -> io::Result<String> {
    let out_len = u8::try_from(width).map_err(io::Error::other)?;
    let mut state = IV;
    state[0] ^= 0x0101_0000 | u64::from(out_len);
    let mut length = 0_u128;
    loop {
        let mut block = [0; 128];
        let mut used = 0_usize;
        while let Some(space) = block.get_mut(used..)
            && !space.is_empty()
        {
            match reader.read(space) {
                Ok(0) => break,
                Ok(count) => used = used.saturating_add(count),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        length = length.saturating_add(u128::try_from(used).map_err(io::Error::other)?);
        let last = reader.fill_buf()?.is_empty();
        compress(&mut state, &block, length, last);
        if last {
            break;
        }
    }
    let digest: Vec<_> = state
        .into_iter()
        .flat_map(u64::to_le_bytes)
        .take(width)
        .collect();
    Ok(hex::encode(digest))
}
