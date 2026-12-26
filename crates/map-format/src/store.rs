//! Where the chunks of a map lie: one file each, as the map builder writes
//! them, or packed into a few large files for players. Tens of thousands of
//! small files take long to install.

use crate::codec::FormatError;
use crate::wire::Reader;
use crate::{FORMAT_VERSION, chunk_file_name};
use geo::ChunkId;
use std::collections::HashMap;
use std::fs::File;
use std::io::{Error, ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// Lists the chunks of a packed map.
pub const PACK_INDEX_FILE: &str = "chunks.lni";
const MAGIC: &[u8; 4] = b"LNIX";
const HEADER_BYTES: usize = 16;
const ENTRY_BYTES: usize = 20;

pub fn pack_file_name(volume: u32) -> String {
    format!("chunks-{volume:03}.lnp")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Place {
    volume: u32,
    offset: u32,
    bytes: u32,
}

/// Can be shared between threads: every read opens the file anew.
#[derive(Debug)]
pub struct ChunkStore {
    folder: PathBuf,
    packed: Option<HashMap<[i32; 2], Place>>,
}

impl ChunkStore {
    pub fn open(folder: &Path) -> Result<Self, String> {
        let index = folder.join(PACK_INDEX_FILE);
        let packed = match std::fs::read(&index) {
            Ok(bytes) => {
                let places = decode_index(&bytes);
                Some(places.map_err(|e| format!("{}: {e}", index.display()))?)
            }
            Err(e) if e.kind() == ErrorKind::NotFound => None,
            Err(e) => return Err(format!("{}: {e}", index.display())),
        };
        Ok(Self {
            folder: folder.to_owned(),
            packed,
        })
    }

    pub fn is_packed(&self) -> bool {
        self.packed.is_some()
    }

    /// The bytes of one chunk, as [`crate::decode_chunk`] takes them.
    pub fn read(&self, id: ChunkId) -> Result<Vec<u8>, String> {
        let Some(places) = &self.packed else {
            let path = self.folder.join(chunk_file_name(id));
            return std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()));
        };
        let place = places.get(&[id.x, id.y]);
        let place = place.ok_or_else(|| format!("chunk {}, {} is not in the pack", id.x, id.y))?;
        let path = self.folder.join(pack_file_name(place.volume));
        let read = || {
            let mut file = File::open(&path)?;
            file.seek(SeekFrom::Start(place.offset.into()))?;
            let mut bytes = vec![0; place.bytes as usize];
            file.read_exact(&mut bytes)?;
            Ok(bytes)
        };
        read().map_err(|e: Error| format!("{}: {e}", path.display()))
    }
}

fn decode_index(bytes: &[u8]) -> Result<HashMap<[i32; 2], Place>, FormatError> {
    if !bytes.starts_with(MAGIC) {
        return Err(FormatError::NotAMapFile);
    }
    let mut r = Reader::new(&bytes[MAGIC.len()..]);
    let version = r.u16()?;
    if version != FORMAT_VERSION {
        return Err(FormatError::WrongVersion(version));
    }
    r.u16()?; // reserved
    let count = r.u32()? as usize;
    let sum = r.u32()?;
    let entries = &bytes[HEADER_BYTES..];
    if entries.len() != count.saturating_mul(ENTRY_BYTES) {
        return Err(FormatError::Truncated);
    }
    if checksum(entries) != sum {
        return Err(FormatError::BadChecksum);
    }
    let mut places = HashMap::with_capacity(count);
    for _ in 0..count {
        let key = [r.i32()?, r.i32()?];
        let place = Place {
            volume: r.u32()?,
            offset: r.u32()?,
            bytes: r.u32()?,
        };
        places.insert(key, place);
    }
    Ok(places)
}

fn checksum(bytes: &[u8]) -> u32 {
    let mut crc = flate2::Crc::new();
    crc.update(bytes);
    crc.sum()
}

/// Packs chunks into files of at most `limit` bytes in `folder`, in the given
/// order, and writes the index last. Neighbours are best given together.
pub fn pack_chunks(
    folder: &Path,
    limit: u32,
    chunks: impl IntoIterator<Item = (ChunkId, Result<Vec<u8>, String>)>,
) -> Result<u32, String> {
    let at = |path: &Path, e: Error| format!("{}: {e}", path.display());
    let mut volumes = 0;
    let mut open: Option<(PathBuf, std::io::BufWriter<File>, u32)> = None;
    let (mut entries, mut count) = (Vec::new(), 0u32);
    for (id, bytes) in chunks {
        let bytes = bytes?;
        let size = u32::try_from(bytes.len()).map_err(|_| "a chunk is too large")?;
        if let Some((path, mut file, _)) =
            open.take_if(|(_, _, used)| used.saturating_add(size) > limit)
        {
            file.flush().map_err(|e| at(&path, e))?;
        }
        let (path, file, used) = match &mut open {
            Some(volume) => volume,
            None => {
                let path = folder.join(pack_file_name(volumes));
                let file = File::create(&path).map_err(|e| at(&path, e))?;
                volumes += 1;
                open.insert((path, std::io::BufWriter::new(file), 0))
            }
        };
        file.write_all(&bytes).map_err(|e| at(path, e))?;
        for v in [id.x, id.y] {
            entries.extend(v.to_le_bytes());
        }
        for v in [volumes - 1, *used, size] {
            entries.extend(v.to_le_bytes());
        }
        *used += size;
        count += 1;
    }
    if let Some((path, mut file, _)) = open {
        file.flush().map_err(|e| at(&path, e))?;
    }
    let mut index = MAGIC.to_vec();
    index.extend(FORMAT_VERSION.to_le_bytes());
    index.extend([0; 2]);
    index.extend(count.to_le_bytes());
    index.extend(checksum(&entries).to_le_bytes());
    index.extend(entries);
    let path = folder.join(PACK_INDEX_FILE);
    std::fs::write(&path, index).map_err(|e| at(&path, e))?;
    Ok(volumes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use geo::Island;

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("lnp-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn sample() -> Vec<(ChunkId, Vec<u8>)> {
        (0..40i32)
            .map(|i| {
                let id = ChunkId::new(Island::Java, i - 20, 7 * i);
                (id, vec![i as u8; 10 + i as usize])
            })
            .collect()
    }

    #[test]
    fn packed_chunks_come_back_as_they_were() {
        let folder = folder("whole");
        let chunks = sample();
        let given = chunks.iter().map(|(id, b)| (*id, Ok(b.clone())));
        let volumes = pack_chunks(&folder, 200, given).unwrap();
        assert!(volumes > 5, "{volumes}");
        for v in 0..volumes {
            let size = std::fs::metadata(folder.join(pack_file_name(v))).unwrap();
            assert!(size.len() <= 200);
        }
        let store = ChunkStore::open(&folder).unwrap();
        assert!(store.is_packed());
        for (id, bytes) in &chunks {
            assert_eq!(&store.read(*id).unwrap(), bytes);
        }
        let missing = store.read(ChunkId::new(Island::Java, 500, 0));
        assert!(missing.unwrap_err().contains("not in the pack"));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_damaged_index_or_a_cut_volume_is_noticed() {
        let folder = folder("damaged");
        let given = sample().into_iter().map(|(id, b)| (id, Ok(b)));
        pack_chunks(&folder, 1 << 20, given).unwrap();
        let volume = folder.join(pack_file_name(0));
        std::fs::write(&volume, [0; 30]).unwrap();
        let store = ChunkStore::open(&folder).unwrap();
        assert!(store.read(ChunkId::new(Island::Java, -20, 0)).is_ok());
        assert!(store.read(ChunkId::new(Island::Java, 19, 273)).is_err());

        let index = folder.join(PACK_INDEX_FILE);
        let good = std::fs::read(&index).unwrap();
        let mut bad = good.clone();
        *bad.last_mut().unwrap() ^= 1;
        for (bytes, why) in [
            (bad, "checksum"),
            (good[..good.len() - 1].to_vec(), "truncated"),
            (vec![1; 50], "not a Lintas Nusa"),
        ] {
            std::fs::write(&index, bytes).unwrap();
            let error = ChunkStore::open(&folder).unwrap_err();
            assert!(error.contains(why), "{error}");
        }
        std::fs::remove_dir_all(folder).unwrap();
    }
}
