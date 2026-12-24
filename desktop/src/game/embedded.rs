//! Read the zip directory and boot.json directly from base64 spans in the game file.
//! Never materialize the HTML, the encoded pack, or the entire decoded zip.
use super::*;
use std::io::{self, SeekFrom};

const BLOCK: usize = 64 * 1024;
const LIMIT: u64 = 512 << 20;

struct Archive<'a> {
    file: &'a mut File,
    start: u64,
    size: u64,
    pos: u64,
    cached: Option<u64>,
    buf: Vec<u8>,
}

impl Seek for Archive<'_> {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        self.pos = match to {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::Current(n) => self.pos.checked_add_signed(n),
            SeekFrom::End(n) => self.size.checked_add_signed(n),
        }.ok_or(io::ErrorKind::InvalidInput)?;
        Ok(self.pos)
    }
}

impl Read for Archive<'_> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        const PAGE: u64 = (BLOCK / 4 * 3) as u64;
        if self.pos >= self.size || out.is_empty() { return Ok(0); }
        // zip seeks between adjacent directory entries. Retain the decoded page across seeks.
        let base = self.pos / PAGE * PAGE;
        let len = (self.size - base).min(PAGE) as usize;
        let (input, decoded) = self.buf.split_at_mut(BLOCK);
        if self.cached != Some(base) {
            self.cached = None;
            let encoded = len.div_ceil(3) * 4;
            self.file.seek(SeekFrom::Start(self.start + base / 3 * 4))?;
            self.file.read_exact(&mut input[..encoded])?;
            let count = STANDARD.decode_slice(&input[..encoded], decoded)
                .map_err(|_| io::ErrorKind::InvalidData)?;
            if count != len { return Err(io::ErrorKind::InvalidData.into()); }
            self.cached = Some(base);
        }
        let skip = (self.pos - base) as usize;
        let n = out.len().min(len - skip);
        out[..n].copy_from_slice(&decoded[skip..skip+n]);
        self.pos += n as u64;
        Ok(n)
    }
}

fn package(file: &mut File, start: u64, end: u64) -> Result<V> {
    let len = end - start;
    ensure!(len >= 4 && len % 4 == 0, "内嵌包长度异常");
    file.seek(SeekFrom::Start(end - 2))?;
    let mut tail = [0; 2];
    file.read_exact(&mut tail)?;
    let pad = tail.iter().filter(|&&b| b == b'=').count() as u64;
    let archive = Archive { file, start, size: len / 4 * 3 - pad, pos: 0, cached: None,
        buf: vec![0; BLOCK + BLOCK * 3 / 4] };
    boot(archive)
}

pub(super) fn scan(path: &Path) -> Result<Vec<V>> {
    ensure!(!linked(path), "不是普通文件");
    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    ensure!(size <= LIMIT, "文件超过大小限制");
    let pat = regex::bytes::Regex::new(r"window\.modDataValueZipList\s*=\s*\[")?;
    let mut buf = vec![0; BLOCK + 256];
    let (mut offset, mut keep) = (0u64, 0usize);
    let mut found = false;
    let mut start = None;
    let mut spans = Vec::new();
    // Capture offsets first so seeking through a zip never disturbs the scanner.
    'scan: while offset < size {
        let n = (size - offset).min(BLOCK as u64) as usize;
        let end = keep + n;
        file.read_exact(&mut buf[keep..end])?;
        let base = offset - keep as u64;
        offset += n as u64;
        let mut i = keep;
        if !found {
            if let Some(m) = pat.find(&buf[..end]) {
                i = m.end();
                found = true;
            } else {
                keep = end.min(256);
                buf.copy_within(end-keep..end, 0);
                continue;
            }
        }
        while i < end {
            if let Some(pos) = buf[i..end].iter().position(|b| matches!(b, b'"' | b'\'' | b']')) {
                i += pos;
                if buf[i] == b']' { break 'scan; }
                if let Some(from) = start.take() {
                    if base + i as u64 >= from + 4 {
                        spans.push((from, base + i as u64));
                        if spans.len() == 512 { break 'scan; }
                    }
                } else { start = Some(base + i as u64 + 1); }
                i += 1;
            } else { break; }
        }
        keep = 0;
    }
    Ok(spans.into_iter().filter_map(|(a,b)| package(&mut file, a, b).ok())
        .map(|b| info(&b,"")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn random_access_and_padding() -> Result<()> {
        for extra in 0..3 {
            let bytes: Vec<_> = (0..(BLOCK * 3 + extra)).map(|i| i as u8).collect();
            let mut f = tempfile::tempfile()?;
            write!(f, "prefix{}suffix", STANDARD.encode(&bytes))?;
            let mut zip = Archive { file: &mut f, start: 6, size: bytes.len() as u64,
                pos: 0, cached: None, buf: vec![0; BLOCK + BLOCK * 3 / 4] };
            for &pos in &[BLOCK * 3 / 4 - 1, BLOCK * 3 / 4 + 1, 0, bytes.len()-3, 2] {
                zip.seek(SeekFrom::Start(pos as u64))?;
                let mut part = [0; 3];
                zip.read_exact(&mut part)?;
                assert_eq!(part, bytes[pos..pos+3]);
            }
            assert!(zip.seek(SeekFrom::Start(0)).is_ok());
            assert!(zip.seek(SeekFrom::Current(-1)).is_err());
            zip.seek(SeekFrom::End(0))?;
            assert_eq!(zip.read(&mut [0; 1])?, 0);
        }
        Ok(())
    }

    #[test]
    fn spans_cross_blocks_and_skip_invalid_archives() -> Result<()> {
        let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        z.start_file("dummy", opts)?;
        z.write_all(&vec![1; BLOCK * 3])?;
        z.start_file("boot.json", opts)?;
        z.write_all(br#"{"name":"demo","version":"1"}"#)?;
        let encoded = STANDARD.encode(z.finish()?.into_inner());
        let mut f = tempfile::NamedTempFile::new()?;
        write!(f, "{}window.modDataValueZipList = ['bad!', \"{encoded}\",'{encoded}'];", " ".repeat(BLOCK-9))?;
        let result = scan(f.path())?;
        assert_eq!(result.len(), 2);
        assert_eq!(result[1]["name"], "demo");
        Ok(())
    }

    #[test]
    #[ignore = "read-only check against a supplied HTML fixture"]
    fn fixture() -> Result<()> {
        let file = std::env::var_os("DOL_TEST_HTML").context("missing fixture")?;
        let expected: usize = std::env::var("DOL_TEST_PACKS")?.parse()?;
        assert_eq!(scan(Path::new(&file))?.len(), expected);
        Ok(())
    }
}
