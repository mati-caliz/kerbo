use super::{
    Archive, CENTRAL_SIGNATURE, DEFLATED, END_SIGNATURE, LOCAL_SIGNATURE, SATURATED_16, SATURATED_32, STORED,
    Unreadable, ZIP64_END_SIGNATURE, ZIP64_EXTRA, ZIP64_LOCATOR_SIGNATURE,
};
use crate::test_support::TempTree;

const UNKNOWN_EXTRA: u16 = 0x7875;
const BZIP2: u16 = 12;
const ZIP64_RECORD_SIZE: u64 = 44;

// Qué valores de la entrada van saturados y se leen del campo extra de zip64.
#[derive(Clone, Copy, Default)]
struct Saturated {
    sizes: bool,
    local_header: bool,
}

struct Member {
    name: &'static str,
    method: u16,
    data: Vec<u8>,
    plain_length: usize,
    saturated: Saturated,
}

impl Member {
    fn stored(name: &'static str, data: &[u8]) -> Self {
        Self {
            name,
            method: STORED,
            data: data.to_vec(),
            plain_length: data.len(),
            saturated: Saturated::default(),
        }
    }
}

fn push16(bytes: &mut Vec<u8>, value: u16) {
    bytes.extend_from_slice(&value.to_le_bytes());
}

fn push32(bytes: &mut Vec<u8>, value: u32) {
    bytes.extend_from_slice(&value.to_le_bytes());
}

fn push64(bytes: &mut Vec<u8>, value: u64) {
    bytes.extend_from_slice(&value.to_le_bytes());
}

fn small(value: usize) -> u32 {
    u32::try_from(value).expect("el valor entra en 32 bits")
}

fn short(value: usize) -> u16 {
    u16::try_from(value).expect("el valor entra en 16 bits")
}

fn wide(value: usize) -> u64 {
    u64::try_from(value).expect("el valor entra en 64 bits")
}

fn zip64_extra(member: &Member, local_header: usize) -> Vec<u8> {
    let mut values = Vec::new();
    if member.saturated.sizes {
        push64(&mut values, wide(member.plain_length));
        push64(&mut values, wide(member.data.len()));
    }
    if member.saturated.local_header {
        push64(&mut values, wide(local_header));
    }
    if values.is_empty() {
        return Vec::new();
    }
    let mut extra = Vec::new();
    push16(&mut extra, UNKNOWN_EXTRA);
    push16(&mut extra, 4);
    push32(&mut extra, 0);
    push16(&mut extra, ZIP64_EXTRA);
    push16(&mut extra, short(values.len()));
    extra.extend(values);
    extra
}

fn central_entry(member: &Member, local_header: usize) -> Vec<u8> {
    let extra = zip64_extra(member, local_header);
    let mut entry = Vec::new();
    push32(&mut entry, CENTRAL_SIGNATURE);
    entry.extend_from_slice(&[0; 6]);
    push16(&mut entry, member.method);
    entry.extend_from_slice(&[0; 8]);
    let sizes = |actual: usize| {
        if member.saturated.sizes {
            SATURATED_32
        } else {
            small(actual)
        }
    };
    push32(&mut entry, sizes(member.data.len()));
    push32(&mut entry, sizes(member.plain_length));
    push16(&mut entry, short(member.name.len()));
    push16(&mut entry, short(extra.len()));
    push16(&mut entry, 0);
    entry.extend_from_slice(&[0; 8]);
    push32(
        &mut entry,
        if member.saturated.local_header {
            SATURATED_32
        } else {
            small(local_header)
        },
    );
    entry.extend_from_slice(member.name.as_bytes());
    entry.extend(extra);
    entry
}

fn local_entry(member: &Member) -> Vec<u8> {
    let mut entry = Vec::new();
    push32(&mut entry, LOCAL_SIGNATURE);
    entry.extend_from_slice(&[0; 4]);
    push16(&mut entry, member.method);
    entry.extend_from_slice(&[0; 16]);
    push16(&mut entry, short(member.name.len()));
    push16(&mut entry, 0);
    entry.extend_from_slice(member.name.as_bytes());
    entry.extend_from_slice(&member.data);
    entry
}

// Un zip armado byte por byte; con `zip64`, el final normal va saturado y apunta al de zip64.
fn archive(members: &[Member], zip64: bool) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut directory = Vec::new();
    for member in members {
        let local_header = bytes.len();
        bytes.extend(local_entry(member));
        directory.extend(central_entry(member, local_header));
    }
    let directory_at = bytes.len();
    bytes.extend_from_slice(&directory);
    if zip64 {
        let record_at = bytes.len();
        push32(&mut bytes, ZIP64_END_SIGNATURE);
        push64(&mut bytes, ZIP64_RECORD_SIZE);
        bytes.extend_from_slice(&[0; 12]);
        push64(&mut bytes, wide(members.len()));
        push64(&mut bytes, wide(members.len()));
        push64(&mut bytes, wide(directory.len()));
        push64(&mut bytes, wide(directory_at));
        push32(&mut bytes, ZIP64_LOCATOR_SIGNATURE);
        push32(&mut bytes, 0);
        push64(&mut bytes, wide(record_at));
        push32(&mut bytes, 1);
    }
    push32(&mut bytes, END_SIGNATURE);
    bytes.extend_from_slice(&[0; 6]);
    push16(
        &mut bytes,
        if zip64 { SATURATED_16 } else { short(members.len()) },
    );
    push32(
        &mut bytes,
        if zip64 {
            SATURATED_32
        } else {
            small(directory.len())
        },
    );
    push32(&mut bytes, if zip64 { SATURATED_32 } else { small(directory_at) });
    push16(&mut bytes, 0);
    bytes
}

fn opened(bytes: &[u8]) -> (TempTree, Result<Archive, Unreadable>) {
    let tree = TempTree::new("zip");
    let path = tree.path().join("archive.jar");
    std::fs::write(&path, bytes).expect("se escribe el zip");
    let archive = Archive::open(&path);
    (tree, archive)
}

fn find(haystack: &[u8], needle: u32) -> usize {
    haystack
        .windows(4)
        .rposition(|window| window == needle.to_le_bytes())
        .expect("la firma está en el zip")
}

#[test]
fn reads_stored_and_deflated_entries() {
    let text = b"hola hola hola hola".repeat(8);
    let deflated = Member {
        name: "deflated.txt",
        method: DEFLATED,
        data: miniz_oxide::deflate::compress_to_vec(&text, 6),
        plain_length: text.len(),
        saturated: Saturated::default(),
    };
    let (_tree, opened_archive) = opened(&archive(
        &[Member::stored("stored.txt", b"plano"), deflated],
        false,
    ));
    let archive = opened_archive.expect("el zip se abre");
    assert_eq!(archive.read("stored.txt").as_deref(), Some(&b"plano"[..]));
    assert_eq!(archive.read("deflated.txt"), Some(text));
}

#[test]
fn follows_zip64_sizes_and_offsets() {
    let members = [
        Member {
            saturated: Saturated {
                sizes: true,
                local_header: true,
            },
            ..Member::stored("everything.txt", b"todo")
        },
        Member {
            saturated: Saturated {
                sizes: false,
                local_header: true,
            },
            ..Member::stored("offset.txt", b"lejos")
        },
    ];
    let (_tree, opened_archive) = opened(&archive(&members, true));
    let archive = opened_archive.expect("el zip64 se abre");
    assert_eq!(archive.read("everything.txt").as_deref(), Some(&b"todo"[..]));
    assert_eq!(archive.read("offset.txt").as_deref(), Some(&b"lejos"[..]));
}

#[test]
fn an_unknown_method_or_a_broken_local_header_reads_nothing() {
    let unknown = Member {
        method: BZIP2,
        ..Member::stored("bzip2.bin", b"datos")
    };
    let mut bytes = archive(&[Member::stored("plain.txt", b"x"), unknown], false);
    let (_tree, intact) = opened(&bytes);
    let intact = intact.expect("el zip se abre");
    assert_eq!(intact.read("bzip2.bin"), None);
    assert_eq!(intact.read("plain.txt").as_deref(), Some(&b"x"[..]));
    bytes.splice(0..4, [0; 4]);
    let (_broken_tree, broken) = opened(&bytes);
    assert_eq!(broken.expect("el índice sigue bien").read("plain.txt"), None);
}

#[test]
fn a_broken_index_is_unreadable() {
    let zip64 = archive(&[Member::stored("a.txt", b"a")], true);
    let mut without_locator = zip64.clone();
    let locator = find(&without_locator, ZIP64_LOCATOR_SIGNATURE);
    without_locator.splice(locator..locator.saturating_add(4), [0; 4]);
    assert_eq!(opened(&without_locator).1.err(), Some(Unreadable));

    let mut without_record = zip64;
    let record = find(&without_record, ZIP64_END_SIGNATURE);
    without_record.splice(record..record.saturating_add(4), [0; 4]);
    assert_eq!(opened(&without_record).1.err(), Some(Unreadable));

    let mut without_central = archive(&[Member::stored("a.txt", b"a")], false);
    let central = find(&without_central, CENTRAL_SIGNATURE);
    without_central.splice(central..central.saturating_add(4), [0; 4]);
    assert_eq!(opened(&without_central).1.err(), Some(Unreadable));

    let missing_values = Member {
        saturated: Saturated {
            sizes: true,
            local_header: false,
        },
        ..Member::stored("a.txt", b"a")
    };
    let mut truncated_extra = archive(&[missing_values], false);
    let extra_id = truncated_extra
        .windows(4)
        .rposition(|window| window == [0x01, 0x00, 0x10, 0x00])
        .expect("el extra de zip64 está");
    truncated_extra.splice(extra_id..extra_id.saturating_add(2), [0x99, 0x99]);
    assert_eq!(opened(&truncated_extra).1.err(), Some(Unreadable));
}
