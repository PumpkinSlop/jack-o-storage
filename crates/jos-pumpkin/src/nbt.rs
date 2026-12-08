//! Java unnamed compound NBT used by `world.set-block-entity-nbt`.
//!
//! Layout matches Pumpkin `Nbt::write_unnamed`: TAG_Compound, then payload
//! (no root name), TAG_End. Strings are CESU-8; ASCII JSON is identical.

const END: u8 = 0;
const STRING: u8 = 8;
const COMPOUND: u8 = 10;

/// Unnamed compound `{ id, JosData }`.
#[must_use]
pub fn write_be(id: &str, jos_data: &str) -> Vec<u8> {
    let mut o = Vec::new();
    o.push(COMPOUND);
    write_string_tag(&mut o, "id", id);
    write_string_tag(&mut o, "JosData", jos_data);
    o.push(END);
    o
}

/// Read `JosData` from unnamed or named compound. `None` if truncated.
#[must_use]
pub fn read_jos_data(bytes: &[u8]) -> Option<String> {
    if bytes.is_empty() {
        return None;
    }
    let mut i = 0;
    if bytes[0] != COMPOUND {
        return None;
    }
    i += 1;
    // Named documents put a root name here; unnamed skip it. Peek: if the next
    // two bytes look like a short length of a name then a type tag, we still
    // parse payload tags until END. Root name is a string without a type byte
    // *before* payload... Unnamed has no name. Named has u16be len + bytes.
    // Host uses unnamed. If named, skip name after type.
    // Unnamed: next byte is a tag type (8 or 0). Named: next is u16 name length
    // which for empty name is 0,0 then payload. Pumpkin unnamed skips the name
    // entirely so next is tag type.
    if bytes.len() > 3 && bytes[1] == 0 && bytes[2] == 0 {
        // empty root name (named empty)
        i += 2;
    }
    let mut jos = None;
    loop {
        let tag = *bytes.get(i)?;
        i += 1;
        if tag == END {
            break;
        }
        let (name, n) = read_java_string(&bytes[i..])?;
        i += n;
        match tag {
            STRING => {
                let (val, n) = read_java_string(&bytes[i..])?;
                i += n;
                if name == "JosData" {
                    jos = Some(val);
                }
            }
            _ => {
                i = skip_payload(bytes, i, tag)?;
            }
        }
    }
    jos
}

fn write_string_tag(o: &mut Vec<u8>, name: &str, value: &str) {
    o.push(STRING);
    write_java_string(o, name);
    write_java_string(o, value);
}

fn write_java_string(o: &mut Vec<u8>, s: &str) {
    let b = s.as_bytes();
    let len = u16::try_from(b.len()).unwrap_or(u16::MAX);
    o.extend_from_slice(&len.to_be_bytes());
    o.extend_from_slice(&b[..len as usize]);
}

fn read_java_string(data: &[u8]) -> Option<(String, usize)> {
    if data.len() < 2 {
        return None;
    }
    let len = u16::from_be_bytes([data[0], data[1]]) as usize;
    if data.len() < 2 + len {
        return None;
    }
    let s = std::str::from_utf8(&data[2..2 + len]).ok()?;
    Some((s.to_string(), 2 + len))
}

fn skip_compound(bytes: &[u8], mut i: usize) -> Option<usize> {
    loop {
        let tag = *bytes.get(i)?;
        i += 1;
        if tag == END {
            return Some(i);
        }
        let (_, n) = read_java_string(&bytes[i..])?;
        i += n;
        i = skip_payload(bytes, i, tag)?;
    }
}

fn read_len(bytes: &[u8], i: usize) -> Option<usize> {
    let b = bytes.get(i..i + 4)?;
    usize::try_from(i32::from_be_bytes([b[0], b[1], b[2], b[3]]).max(0)).ok()
}

/// Skips one tag payload of any NBT type (the host adds int x/y/z and may add more).
fn skip_payload(bytes: &[u8], i: usize, tag: u8) -> Option<usize> {
    let end = match tag {
        1 => i + 1,
        2 => i + 2,
        3 | 5 => i + 4,
        4 | 6 => i + 8,
        7 => i + 4 + read_len(bytes, i)?,
        11 => i + 4 + read_len(bytes, i)?.checked_mul(4)?,
        12 => i + 4 + read_len(bytes, i)?.checked_mul(8)?,
        STRING => {
            let (_, n) = read_java_string(&bytes[i..])?;
            i + n
        }
        9 => {
            let elem = *bytes.get(i)?;
            let count = read_len(bytes, i + 1)?;
            let mut j = i + 5;
            for _ in 0..count {
                j = skip_payload(bytes, j, elem)?;
            }
            j
        }
        COMPOUND => skip_compound(bytes, i)?,
        _ => return None,
    };
    (end <= bytes.len()).then_some(end)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_disk_json() {
        let json = r#"{"kind":"disk_drive","disks":[null]}"#;
        let bytes = write_be("jos:disk_drive", json);
        assert_eq!(bytes[0], COMPOUND);
        assert_eq!(read_jos_data(&bytes).as_deref(), Some(json));
    }

    #[test]
    fn reads_host_nbt_with_int_position_tags() {
        // Host get-block-entity-nbt: { id, x, y, z (TAG_Int), JosData }.
        let json = r#"{"kind":"disk_drive","disks":[{"variant":"1k"}]}"#;
        let mut o = vec![COMPOUND];
        write_string_tag(&mut o, "id", "jos:disk_drive");
        for (name, v) in [("x", -2i32), ("y", 67), ("z", 54)] {
            o.push(3);
            write_java_string(&mut o, name);
            o.extend_from_slice(&v.to_be_bytes());
        }
        o.push(4);
        write_java_string(&mut o, "l");
        o.extend_from_slice(&7i64.to_be_bytes());
        write_string_tag(&mut o, "JosData", json);
        o.push(END);
        assert_eq!(read_jos_data(&o).as_deref(), Some(json));
    }
}
