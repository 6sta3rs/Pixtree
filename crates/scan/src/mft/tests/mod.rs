//! Testy na sztucznych rekordach i woluminie w pamięci.
mod records;
mod stress;
mod volume;

use super::*;
use crate::{flags, unix};
use px_core::{Id, DIR, ROOT};
const DAY: u64 = 133_000_000_000_000_000; // FILETIME, rok 2022

fn pad8(mut v: Vec<u8>) -> Vec<u8> {
    v.resize(v.len().next_multiple_of(8), 0);
    v
}
fn res(t: u32, name: &str, val: &[u8]) -> Vec<u8> {
    let n: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let off = (24 + n.len()).next_multiple_of(8);
    let mut a = vec![0; off];
    a[0..4].copy_from_slice(&t.to_le_bytes());
    a[9] = (n.len() / 2) as u8;
    a[10] = 24;
    a[16..20].copy_from_slice(&(val.len() as u32).to_le_bytes());
    a[20..22].copy_from_slice(&(off as u16).to_le_bytes());
    a[24..24 + n.len()].copy_from_slice(&n);
    a.extend(val);
    let mut a = pad8(a);
    let l = a.len() as u32;
    a[4..8].copy_from_slice(&l.to_le_bytes());
    a
}
/// total: Some = plik z dziurami/skompresowany (nagłówek 72 bajty)
fn nonres(t: u32, name: &str, vcn: u64, real: u64, alloc: u64, total: Option<u64>, runs: &[u8]) -> Vec<u8> {
    let n: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let h = if total.is_some() { 72 } else { 64 };
    let off = (h + n.len()).next_multiple_of(8);
    let mut a = vec![0; off];
    a[0..4].copy_from_slice(&t.to_le_bytes());
    (a[8], a[9], a[10], a[32]) = (1, (n.len() / 2) as u8, h as u8, off as u8);
    a[16..24].copy_from_slice(&vcn.to_le_bytes());
    a[40..48].copy_from_slice(&alloc.to_le_bytes());
    a[48..56].copy_from_slice(&real.to_le_bytes());
    if let Some(x) = total {
        a[13] = 0x80;
        a[64..72].copy_from_slice(&x.to_le_bytes())
    }
    a[h..h + n.len()].copy_from_slice(&n);
    a.extend(runs);
    a.push(0);
    let mut a = pad8(a);
    let l = a.len() as u32;
    a[4..8].copy_from_slice(&l.to_le_bytes());
    a
}
fn std_info(attr: u32) -> Vec<u8> {
    let mut v = vec![0; 72];
    v[8..16].copy_from_slice(&DAY.to_le_bytes());
    v[32..36].copy_from_slice(&attr.to_le_bytes());
    res(0x10, "", &v)
}
fn mref(no: u64, seq: u64) -> u64 {
    no | seq << 48
}
fn fname(parent: u64, ns: u8, name: &str) -> Vec<u8> {
    let u: Vec<u16> = name.encode_utf16().collect();
    let mut v = vec![0; 66];
    v[..8].copy_from_slice(&parent.to_le_bytes());
    (v[64], v[65]) = (u.len() as u8, ns);
    v.extend(u.iter().flat_map(|c| c.to_le_bytes()));
    res(0x30, "", &v)
}
/// rekord 1024 B z poprawnymi końcówkami sektorów
fn rec(seq: u16, fl: u16, base: u64, attrs: &[Vec<u8>]) -> Vec<u8> {
    let mut r = vec![0u8; 1024];
    r[..4].copy_from_slice(b"FILE");
    (r[4], r[6], r[20]) = (48, 3, 56);
    r[16..18].copy_from_slice(&seq.to_le_bytes());
    r[22..24].copy_from_slice(&fl.to_le_bytes());
    r[32..40].copy_from_slice(&base.to_le_bytes());
    let mut b: Vec<u8> = attrs.concat();
    b.extend([0xFF; 4]);
    b.extend([0; 4]);
    assert!(56 + b.len() <= 1024);
    r[56..56 + b.len()].copy_from_slice(&b);
    r[24..28].copy_from_slice(&(56 + b.len() as u32).to_le_bytes());
    r[48..50].copy_from_slice(&[0xAB, 0xCD]);
    for i in 1..3 {
        let e = i * 512 - 2;
        let x = [r[e], r[e + 1]];
        r[48 + i * 2..50 + i * 2].copy_from_slice(&x);
        r[e..e + 2].copy_from_slice(&[0xAB, 0xCD]);
    }
    r
}
fn list_entry(t: u32, vcn: u64, r: u64) -> Vec<u8> {
    let mut e = vec![0; 32];
    e[..4].copy_from_slice(&t.to_le_bytes());
    (e[4], e[7]) = (32, 26);
    e[8..16].copy_from_slice(&vcn.to_le_bytes());
    e[16..24].copy_from_slice(&r.to_le_bytes());
    e
}
