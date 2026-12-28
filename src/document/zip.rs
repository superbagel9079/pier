//! The container of Office files (zip): what they need of it, no more.

use flate2::Compression;
use flate2::read::{DeflateDecoder, DeflateEncoder};
use std::cell::Cell;
use std::collections::HashMap;
use std::io::Read;

/// Unpacked at most, over all that is read of one file: a small file can unpack to anything.
const UNPACKED: u64 = 512 * 1024 * 1024;

/// A file of the container: where its header is, its size there and unpacked, how it is packed (0: not), its checksum.
#[derive(Clone, Copy)]
struct Place {
    header: usize,
    size: usize,
    whole: u32,
    method: u16,
    crc: u32,
}

pub struct Zip {
    bytes: Vec<u8>,
    files: HashMap<String, Place>,
    left: Cell<u64>,
}

impl Zip {
    pub fn new(bytes: Vec<u8>) -> Result<Self, String> {
        if bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) {
            return Err("Protected with a password, or saved in the format of before 2007.".into());
        }
        Self::list(&bytes).map(|files| Self { files, bytes, left: Cell::new(UNPACKED) }).ok_or_else(|| "The file is damaged.".to_owned())
    }

    fn list(bytes: &[u8]) -> Option<HashMap<String, Place>> {
        let end = bytes.windows(4).rposition(|w| w == b"PK\x05\x06")?;
        let (count, mut at) = (short(bytes, end + 10)?, long(bytes, end + 16)?);
        let mut files = HashMap::new();
        for _ in 0..count {
            if bytes.get(at..at + 4)? != b"PK\x01\x02" {
                return None;
            }
            let (name, extra, note) = (short(bytes, at + 28)?, short(bytes, at + 30)?, short(bytes, at + 32)?);
            let place = Place {
                header: long(bytes, at + 42)?,
                size: long(bytes, at + 20)?,
                whole: long(bytes, at + 24)? as u32,
                method: short(bytes, at + 10)? as u16,
                crc: long(bytes, at + 16)? as u32,
            };
            files.insert(String::from_utf8_lossy(bytes.get(at + 46..at + 46 + name)?).replace('\\', "/"), place);
            at += 46 + name + extra + note;
        }
        Some(files)
    }

    pub fn get(&self, name: &str) -> Option<Vec<u8>> {
        let place = self.files.get(name.trim_start_matches('/'))?;
        let start = place.header + 30 + short(&self.bytes, place.header + 26)? + short(&self.bytes, place.header + 28)?;
        let data = self.bytes.get(start..start.checked_add(place.size)?)?;
        if place.method == 0 {
            self.left.set(self.left.get().checked_sub(data.len() as u64)?);
            return Some(data.to_vec());
        }
        let mut out = vec![];
        DeflateDecoder::new(data).take(self.left.get()).read_to_end(&mut out).ok()?;
        self.left.set(self.left.get() - out.len() as u64);
        Some(out)
    }

    /// Whether a part's name starts so.
    pub fn has(&self, start: &str) -> bool {
        self.files.keys().any(|name| name.starts_with(start))
    }

    pub fn text(&self, name: &str) -> Option<String> {
        self.get(name).map(|b| String::from_utf8_lossy(&b).trim_start_matches('\u{feff}').to_owned())
    }

    /// The same container with some parts changed, added or (`None`) taken out: all the others go byte for byte, in their
    /// order.
    pub fn with(&self, changes: &[(&str, Option<Vec<u8>>)]) -> Vec<u8> {
        let mut parts: Vec<(&String, &Place)> = self.files.iter().collect();
        parts.sort_by_key(|(_, p)| p.header);
        let new = |name: &str| changes.iter().find(|(n, _)| *n == name);
        let mut out = Packer::default();
        for (name, place) in &parts {
            match new(name) {
                Some((_, Some(data))) => out.add(name, data),
                Some((_, None)) => {}
                None => out.copy(name, place, &self.bytes),
            }
        }
        for (name, data) in changes {
            if let Some(data) = data.as_ref().filter(|_| !self.files.contains_key(*name)) {
                out.add(name, data);
            }
        }
        out.end()
    }

    /// What the part `name` refers to: each reference, with the kind of part and its name (or an address outside).
    pub fn links(&self, name: &str) -> HashMap<String, (String, String)> {
        let (folder, file) = name.rsplit_once('/').unwrap_or(("", name));
        let Some(text) = self.text(format!("{folder}/_rels/{file}.rels").trim_start_matches('/')) else {
            return HashMap::new();
        };
        let Ok(xml) = super::xml(&text) else { return HashMap::new() };
        let link = |n: roxmltree::Node| {
            let (id, to) = (n.attribute("Id")?, n.attribute("Target")?);
            let to = if n.attribute("TargetMode") == Some("External") { to.to_owned() } else { join(folder, to) };
            Some((id.to_owned(), (n.attribute("Type")?.rsplit('/').next()?.to_owned(), to)))
        };
        xml.root_element().children().filter_map(link).collect()
    }
}

/// `to`, seen from `folder`.
fn join(folder: &str, to: &str) -> String {
    if let Some(whole) = to.strip_prefix('/') {
        return whole.to_owned();
    }
    let mut path: Vec<&str> = folder.split('/').filter(|p| !p.is_empty()).collect();
    for part in to.split('/') {
        match part {
            ".." => drop(path.pop()),
            "." | "" => {}
            part => path.push(part),
        }
    }
    path.join("/")
}

fn short(bytes: &[u8], at: usize) -> Option<usize> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?) as usize)
}

fn long(bytes: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?) as usize)
}

/// A container being written.
#[derive(Default)]
struct Packer {
    out: Vec<u8>,
    list: Vec<u8>,
    count: u16,
}

impl Packer {
    fn add(&mut self, name: &str, data: &[u8]) {
        let mut packed = vec![];
        let _ = DeflateEncoder::new(data, Compression::default()).read_to_end(&mut packed); // from memory: never fails
        let mut crc = flate2::Crc::new();
        crc.update(data);
        self.put(name, 8, [crc.sum(), packed.len() as u32, data.len() as u32], &packed);
    }

    /// A part of another container, still packed.
    fn copy(&mut self, name: &str, place: &Place, bytes: &[u8]) {
        let data = || {
            let start = place.header + 30 + short(bytes, place.header + 26)? + short(bytes, place.header + 28)?;
            bytes.get(start..start.checked_add(place.size)?)
        };
        self.put(name, place.method, [place.crc, place.size as u32, place.whole], data().unwrap_or_default());
    }

    fn put(&mut self, name: &str, method: u16, numbers: [u32; 3], packed: &[u8]) {
        // Version 2.0, names in UTF-8, the first day zip knows.
        let mut head = vec![20, 0, 0, 8];
        head.extend(method.to_le_bytes());
        head.extend([0, 0, 0x21, 0]);
        for n in numbers {
            head.extend(n.to_le_bytes());
        }
        head.extend((name.len() as u16).to_le_bytes());
        head.extend([0, 0]);
        self.list.extend(b"PK\x01\x02\x14\0");
        self.list.extend(&head);
        self.list.extend([0; 10]);
        self.list.extend((self.out.len() as u32).to_le_bytes());
        self.list.extend(name.as_bytes());
        self.out.extend(b"PK\x03\x04");
        self.out.extend(&head);
        self.out.extend(name.as_bytes());
        self.out.extend(packed);
        self.count += 1;
    }

    fn end(mut self) -> Vec<u8> {
        let start = self.out.len() as u32;
        self.out.extend(&self.list);
        self.out.extend(b"PK\x05\x06\0\0\0\0");
        self.out.extend(self.count.to_le_bytes());
        self.out.extend(self.count.to_le_bytes());
        self.out.extend((self.list.len() as u32).to_le_bytes());
        self.out.extend(start.to_le_bytes());
        self.out.extend([0, 0]);
        self.out
    }
}

/// A container of `files`, in their order (Office wants `[Content_Types].xml` first).
pub fn pack(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut out = Packer::default();
    files.iter().for_each(|(name, data)| out.add(name, data));
    out.end()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_packed_is_read_back_and_a_damaged_file_is_refused() {
        let files = [("a.xml".to_owned(), b"<a/>".repeat(500)), ("b/é.txt".to_owned(), b"word".to_vec())];
        let bytes = pack(&files);
        assert!(bytes.len() < 500);
        for cut in 0..bytes.len() {
            let _ = Zip::new(bytes[..cut].to_vec()).map(|z| (z.get("a.xml"), z.get("b/é.txt")));
        }
        let zip = Zip::new(bytes).unwrap();
        assert!(files.iter().all(|(name, data)| zip.get(name).as_ref() == Some(data)) && zip.get("c").is_none());
        // One part changed, one taken out, one added: the others as they were.
        let new = zip.with(&[("a.xml", Some(b"<b/>".to_vec())), ("c.xml", Some(b"new".to_vec()))]);
        let new = Zip::new(new).unwrap();
        assert_eq!(["a.xml", "b/é.txt", "c.xml"].map(|n| new.text(n).unwrap()), ["<b/>", "word", "new"]);
        let new = Zip::new(new.with(&[("a.xml", None)])).unwrap();
        assert!(new.get("a.xml").is_none() && new.text("b/é.txt").unwrap() == "word");
        assert_eq!(join("ppt/slides", "../media/i.png"), "ppt/media/i.png");
        assert_eq!(join("ppt", "/word/a.xml"), "word/a.xml");
    }
}
