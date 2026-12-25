//! `desface context … --parquet <file>`: the texts of the C2 / C3 documents straight from the FineWeb-2 parquet file, as
//! `alege_fineweb.citeste_parquet` (pyarrow) gives them to `construieste.py`, without Python and without the whole file in
//! memory: one group of rows at a time, only the columns `id` and `text`, only the rows whose `id` is asked for.
//!
//! The parquet pieces (Thrift compact, the file's metadata, the RLE / bit-packed hybrid, Snappy) are those of
//! `pachet_kronos::parquet` (e25-pachete). That reader takes the whole file and knows no zstd; the FineWeb-2 file is zstd
//! (codec 6) on every column, so the pages are walked here, after the public "File Format" and "Encodings" of Apache
//! Parquet, and zstd is undone by the OS's own `pagina/src/zstd.rs` (RFC 8878, the browser's; included by path, not copied).
//! What it refuses, with a message: another codec, repeated or nested columns, a type other than BYTE_ARRAY, a missing text
//! in a row that is asked for, a value that is not UTF-8. A missing `id` is no row asked for (pyarrow gives `None`).
//! Written by us; nothing taken from another implementation.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use pachet_kronos::parquet::{self as pq, T};

use crate::zstd::Unzstd;

/// What was read: the rows of the file, its groups, and the (id, text) of the rows asked for, in the file's order.
pub struct Read {
    pub rows: u64,
    pub groups: usize,
    pub found: Vec<(String, String)>,
}

type Res<T> = Result<T, String>;

fn int(t: &T, id: i16, what: &str) -> Res<i64> {
    t.camp(id).and_then(|x| x.int()).ok_or_else(|| format!("parquet: lipseste {}", what))
}

/// The leaf `name` right under the root of the schema (the subtrees of structures are skipped, as pyarrow does):
/// its highest definition level (0 = `required`, 1 = `optional`).
fn column(schema: &[T], name: &str) -> Res<u32> {
    let mut i = 1;
    let mut found = None;
    while i < schema.len() {
        let s = &schema[i];
        let children = s.camp(5).and_then(|x| x.int()).unwrap_or(0);
        if children > 0 {
            // skip the whole subtree
            let mut left = children;
            i += 1;
            while left > 0 && i < schema.len() {
                left += schema[i].camp(5).and_then(|x| x.int()).unwrap_or(0) - 1;
                i += 1;
            }
            continue;
        }
        if s.camp(4).and_then(|x| x.bin()) == Some(name.as_bytes()) {
            if s.camp(1).and_then(|x| x.int()) != Some(6) {
                return Err(format!("parquet: {} nu e BYTE_ARRAY", name));
            }
            found = Some(match s.camp(3).and_then(|x| x.int()).unwrap_or(0) {
                0 => 0,
                1 => 1,
                _ => return Err(format!("parquet: {} e repetata (nu stiu)", name)),
            });
        }
        i += 1;
    }
    found.ok_or_else(|| format!("parquet: nu exista coloana {}", name))
}

/// `n` PLAIN BYTE_ARRAY values (u32 LE length, bytes): where each one is in `d`.
fn plain(d: &[u8], n: usize) -> Res<Vec<(usize, usize)>> {
    let mut o = Vec::with_capacity(n);
    let mut p = 0usize;
    for _ in 0..n {
        let l = d.get(p..p + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize).ok_or("parquet: PLAIN trunchiat")?;
        p += 4;
        if d.len() - p < l {
            return Err(String::from("parquet: PLAIN trunchiat"));
        }
        o.push((p, l));
        p += l;
    }
    Ok(o)
}

/// A page undone: nothing, Snappy or zstd; it must have exactly `n` bytes.
fn undo(codec: i64, b: &[u8], n: usize) -> Res<Vec<u8>> {
    let o = match codec {
        0 => b.to_vec(),
        1 => pq::snappy(b)?,
        6 => {
            let mut u = Unzstd::new();
            let mut o = Vec::with_capacity(n);
            let (p, good) = u.add(b);
            if !good {
                return Err(String::from("parquet: zstd stricat"));
            }
            o.extend_from_slice(&p);
            while u.more && o.len() <= n {
                let (p, good) = u.add(&[]);
                if !good {
                    return Err(String::from("parquet: zstd stricat"));
                }
                o.extend_from_slice(&p);
            }
            if !u.ended() {
                return Err(String::from("parquet: zstd nu se termina in pagina"));
            }
            o
        }
        c => return Err(format!("parquet: arhivarea {} nu e cunoscuta (doar nimic / Snappy / zstd)", c)),
    };
    if o.len() != n {
        return Err(String::from("parquet: marimea paginii desfacute"));
    }
    Ok(o)
}

/// Every value of one column chunk, in the order of the rows: `each(row, Some(bytes))`, or `None` for a missing value.
/// Returns how many values there were.
fn values(chunk: &[u8], codec: i64, total: usize, max_def: u32, each: &mut dyn FnMut(usize, Option<&[u8]>) -> Res<()>) -> Res<usize> {
    let mut at = 0usize;
    let mut dict: Option<(Vec<u8>, Vec<(usize, usize)>)> = None;
    let mut row = 0usize;
    while row < total {
        let (ph, l) = pq::thrift(chunk.get(at..).ok_or("parquet: pagina in afara bucatii")?)?;
        at += l;
        let kind = int(&ph, 1, "tipul paginii")?;
        let plain_size = int(&ph, 2, "uncompressed_page_size")?.max(0) as usize;
        let size = int(&ph, 3, "compressed_page_size")?.max(0) as usize;
        let raw = chunk.get(at..at.checked_add(size).ok_or("parquet: pagina")?).ok_or("parquet: pagina trunchiata")?;
        at += size;
        // (values, their encoding, the definition levels: None = all there)
        let (n, enc, defs, vals): (usize, i64, Option<Vec<u32>>, Vec<u8>) = match kind {
            2 => {
                let dh = ph.camp(7).ok_or("parquet: pagina de dictionar fara antet")?;
                let n = int(dh, 1, "num_values (dictionar)")?.max(0) as usize;
                let enc = dh.camp(2).and_then(|x| x.int()).unwrap_or(0);
                if enc != 0 && enc != 2 {
                    return Err(format!("parquet: dictionar codat {}", enc));
                }
                let d = undo(codec, raw, plain_size)?;
                let at = plain(&d, n)?;
                dict = Some((d, at));
                continue;
            }
            0 => {
                let dh = ph.camp(5).ok_or("parquet: pagina de date fara antet")?;
                let n = int(dh, 1, "num_values")?.max(0) as usize;
                let enc = int(dh, 2, "encoding")?;
                let d = undo(codec, raw, plain_size)?;
                if max_def == 0 {
                    (n, enc, None, d)
                } else {
                    let levels = int(dh, 3, "definition_level_encoding")?;
                    if levels != 3 {
                        return Err(format!("parquet: niveluri codate {} (stiu doar RLE, 3)", levels));
                    }
                    let dl = d.get(..4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize).ok_or("parquet: nivelurile")?;
                    let lv = pq::rle_hibrid(d.get(4..4usize.saturating_add(dl)).ok_or("parquet: nivelurile")?, 1, n)?;
                    (n, enc, Some(lv), d[4 + dl..].to_vec())
                }
            }
            3 => {
                let dh = ph.camp(8).ok_or("parquet: pagina v2 fara antet")?;
                let n = int(dh, 1, "num_values")?.max(0) as usize;
                let enc = int(dh, 4, "encoding")?;
                let dl = int(dh, 5, "definition_levels_byte_length")?.max(0) as usize;
                if int(dh, 6, "repetition_levels_byte_length")? != 0 {
                    return Err(String::from("parquet: niveluri de repetare (nu stiu)"));
                }
                let packed = !matches!(dh.camp(7), Some(T::Bool(false)));
                let lv = if max_def == 0 { None } else { Some(pq::rle_hibrid(raw.get(..dl).ok_or("parquet: nivelurile")?, 1, n)?) };
                let rest = raw.get(dl..).ok_or("parquet: nivelurile")?;
                let v = if packed { undo(codec, rest, plain_size.checked_sub(dl).ok_or("parquet: nivelurile")?)? } else { rest.to_vec() };
                (n, enc, lv, v)
            }
            _ => continue, // index pages
        };
        if n > total - row {
            return Err(String::from("parquet: mai multe valori decat randuri"));
        }
        let there = defs.as_ref().map_or(n, |d| d.iter().filter(|&&x| x == max_def).count());
        // where each value that is there lies: in `vals` (PLAIN) or in the dictionary
        let (from, places): (&[u8], Vec<(usize, usize)>) = match enc {
            0 => (&vals, plain(&vals, there)?),
            2 | 8 if there == 0 => (&vals, Vec::new()),
            2 | 8 => {
                let (d, at) = dict.as_ref().ok_or("parquet: valori din dictionar fara dictionar")?;
                let bw = *vals.first().ok_or("parquet: latimea indicilor")? as u32;
                let mut p = Vec::with_capacity(there);
                for i in pq::rle_hibrid(&vals[1..], bw, there)? {
                    p.push(*at.get(i as usize).ok_or("parquet: index in afara dictionarului")?);
                }
                (d.as_slice(), p)
            }
            e => return Err(format!("parquet: codarea valorilor {} nu e cunoscuta", e)),
        };
        let mut next = places.iter();
        for i in 0..n {
            let here = defs.as_ref().is_none_or(|d| d[i] == max_def);
            let v = if here {
                let &(p, l) = next.next().ok_or("parquet: valori")?;
                Some(&from[p..p + l])
            } else {
                None
            };
            each(row + i, v)?;
        }
        row += n;
    }
    Ok(row)
}

/// The chunk of column `name` in a group of rows: (where it begins, how long, codec, values).
fn chunk_of(group: &T, name: &str) -> Res<(u64, usize, i64, usize)> {
    let cols = group.camp(1).and_then(|x| x.lista()).ok_or("parquet: grup fara coloane")?;
    let md = cols
        .iter()
        .filter_map(|c| c.camp(3))
        .find(|md| md.camp(3).and_then(|x| x.lista()).is_some_and(|p| p.len() == 1 && p[0].bin() == Some(name.as_bytes())))
        .ok_or_else(|| format!("parquet: grup fara coloana {}", name))?;
    let codec = int(md, 4, "codec")?;
    let total = int(md, 5, "num_values")?.max(0) as usize;
    let mut begin = int(md, 9, "data_page_offset")?;
    if let Some(d) = md.camp(11).and_then(|x| x.int()).filter(|&d| d > 0) {
        begin = begin.min(d);
    }
    let size = int(md, 7, "total_compressed_size")?;
    if begin < 4 || size < 0 {
        return Err(format!("parquet: bucata coloanei {}", name));
    }
    Ok((begin as u64, size as usize, codec, total))
}

/// Reads the file (of `len` bytes; `read_at(where, buffer)` fills the whole buffer) and gives the texts of the rows whose
/// `id` is in `wanted`.
pub fn documents(len: u64, read_at: &mut dyn FnMut(u64, &mut [u8]) -> Res<()>, wanted: &[String]) -> Res<Read> {
    let mut tail = [0u8; 8];
    let mut head = [0u8; 4];
    if len < 12 {
        return Err(String::from("nu e un fisier parquet (PAR1)"));
    }
    read_at(0, &mut head)?;
    read_at(len - 8, &mut tail)?;
    if &head != b"PAR1" || &tail[4..] != b"PAR1" {
        return Err(String::from("nu e un fisier parquet (PAR1)"));
    }
    let meta_len = u32::from_le_bytes([tail[0], tail[1], tail[2], tail[3]]) as u64;
    if meta_len + 12 > len {
        return Err(String::from("parquet: lungimea metadatelor"));
    }
    let mut meta = alloc::vec![0u8; meta_len as usize];
    read_at(len - 8 - meta_len, &mut meta)?;
    let m = pq::thrift(&meta)?.0;
    let schema = m.camp(2).and_then(|x| x.lista()).ok_or("parquet: lipseste schema")?;
    let (id_def, text_def) = (column(schema, "id")?, column(schema, "text")?);
    let rows = int(&m, 3, "num_rows")?.max(0) as u64;
    let groups = m.camp(4).and_then(|x| x.lista()).ok_or("parquet: lipsesc grupurile de randuri")?;
    let mut read = Read { rows, groups: groups.len(), found: Vec::new() };
    let mut counted = 0u64;
    let mut load = |at: u64, n: usize| -> Res<Vec<u8>> {
        if at.checked_add(n as u64).is_none_or(|e| e > len - 8 - meta_len) {
            return Err(String::from("parquet: bucata in afara fisierului"));
        }
        let mut b = alloc::vec![0u8; n];
        read_at(at, &mut b)?;
        Ok(b)
    };
    for g in groups {
        let in_group = int(g, 3, "num_rows (grup)")?.max(0) as usize;
        // the ids first: the texts are read only when the group has a row asked for
        let (at, n, codec, total) = chunk_of(g, "id")?;
        if total != in_group {
            return Err(String::from("parquet: coloana id nu are cate valori are grupul"));
        }
        let mut asked: Vec<(usize, String)> = Vec::new();
        let got = values(&load(at, n)?, codec, total, id_def, &mut |row, v| {
            if let Some(v) = v {
                let id = core::str::from_utf8(v).map_err(|_| String::from("parquet: un id nu e UTF-8"))?;
                if wanted.iter().any(|w| w == id) {
                    asked.push((row, String::from(id)));
                }
            }
            Ok(())
        })?;
        if got != in_group {
            return Err(String::from("parquet: coloana id e scurta"));
        }
        counted += in_group as u64;
        if asked.is_empty() {
            continue;
        }
        let (at, n, codec, total) = chunk_of(g, "text")?;
        if total != in_group {
            return Err(String::from("parquet: coloana text nu are cate valori are grupul"));
        }
        let mut next = 0usize;
        let found = &mut read.found;
        values(&load(at, n)?, codec, total, text_def, &mut |row, v| {
            if next < asked.len() && asked[next].0 == row {
                let v = v.ok_or_else(|| format!("parquet: documentul {} nu are text", asked[next].1))?;
                let t = core::str::from_utf8(v).map_err(|_| format!("parquet: textul documentului {} nu e UTF-8", asked[next].1))?;
                found.push((core::mem::take(&mut asked[next].1), String::from(t)));
                next += 1;
            }
            Ok(())
        })?;
        if next != asked.len() {
            return Err(String::from("parquet: coloana text e scurta"));
        }
    }
    if counted != rows {
        return Err(format!("parquet: grupurile au {} randuri, metadatele spun {}", counted, rows));
    }
    Ok(read)
}
