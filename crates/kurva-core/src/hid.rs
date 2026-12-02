//! HID report descriptor parsing (the Android bridge sends the raw descriptor) and hex helpers.

use std::collections::BTreeMap;

/// Output report sizes in bytes, per report ID.
pub fn output_sizes(bytes: &[u8]) -> BTreeMap<u8, usize> {
    let mut sizes: BTreeMap<u8, usize> = BTreeMap::new();
    let (mut i, mut rid, mut rsize, mut rcount) = (0usize, 0u32, 0u32, 0u32);
    while i < bytes.len() {
        let p = bytes[i];
        if p == 0xFE {
            i += 3 + *bytes.get(i + 1).unwrap_or(&0) as usize;
            continue;
        }
        let len = [0, 1, 2, 4][(p & 3) as usize];
        let mut v: u32 = 0;
        for k in 0..len {
            v |= (*bytes.get(i + 1 + k).unwrap_or(&0) as u32) << (8 * k);
        }
        match p & 0xFC {
            0x84 => rid = v,
            0x74 => rsize = v,
            0x94 => rcount = v,
            0x90 => *sizes.entry(rid as u8).or_default() += (rsize * rcount / 8) as usize,
            _ => {}
        }
        i += 1 + len;
    }
    sizes
}

pub fn to_hex(d: &[u8]) -> String {
    d.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn spaced_hex(d: &[u8]) -> String {
    d.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ")
}

pub fn from_hex(s: &str) -> Vec<u8> {
    s.as_bytes().chunks(2).filter_map(|c| std::str::from_utf8(c).ok().and_then(|x| u8::from_str_radix(x, 16).ok())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn descriptor_parser_finds_output_report_sizes() {
        let d = [
            0x06, 0x00, 0xFF, 0x09, 0x01, 0xA1, 0x01, 0x85, 0x07, 0x75, 0x08, 0x95, 0x3F, 0x09, 0x01, 0x91, 0x02, 0x85, 0x4B, 0x95, 0x3F, 0x09,
            0x02, 0x91, 0x02, 0xC0,
        ];
        let s = output_sizes(&d);
        assert_eq!(s.get(&7), Some(&63));
        assert_eq!(s.get(&0x4B), Some(&63));
        assert_eq!(from_hex("0aff"), vec![10, 255]);
    }
}
