use thiserror::Error;

pub const TILE_ENTRIES: u64 = 256;

const X509_ENTRY: u16 = 0;
const PRECERT_ENTRY: u16 = 1;
const TIMESTAMP_BYTES: usize = 8;
const ISSUER_KEY_HASH_BYTES: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct TileIndex(u64);

impl TileIndex {
    pub const fn containing(entry: u64) -> Self {
        Self(entry / TILE_ENTRIES)
    }

    pub const fn first_entry(self) -> u64 {
        self.0 * TILE_ENTRIES
    }

    pub const fn next(self) -> Self {
        Self(self.0 + 1)
    }

    pub const fn is_complete(self, tree_size: u64) -> bool {
        self.next().first_entry() <= tree_size
    }

    pub fn path(self) -> String {
        let mut path = format!("{:03}", self.0 % 1000);
        let mut rest = self.0 / 1000;
        while rest > 0 {
            path = format!("x{:03}/{path}", rest % 1000);
            rest /= 1000;
        }
        format!("tile/data/{path}")
    }
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum TileError {
    #[error("the tile ends in the middle of an entry")]
    Truncated,
    #[error("the entry type {0} is unknown")]
    UnknownEntryType(u16),
    #[error("the tile holds {0} entries instead of {TILE_ENTRIES}")]
    Incomplete(usize),
}

pub fn certificates(tile: &[u8]) -> Result<Vec<&[u8]>, TileError> {
    let mut reader = Reader(tile);
    let mut certificates = Vec::with_capacity(TILE_ENTRIES as usize);
    while !reader.0.is_empty() {
        certificates.push(reader.entry()?);
    }
    if certificates.len() as u64 != TILE_ENTRIES {
        return Err(TileError::Incomplete(certificates.len()));
    }
    Ok(certificates)
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn entry(&mut self) -> Result<&'a [u8], TileError> {
        self.take(TIMESTAMP_BYTES)?;
        let certificate = match self.length(2)? as u16 {
            X509_ENTRY => {
                let certificate = self.prefixed(3)?;
                self.prefixed(2)?;
                certificate
            }
            PRECERT_ENTRY => {
                self.take(ISSUER_KEY_HASH_BYTES)?;
                self.prefixed(3)?;
                self.prefixed(2)?;
                self.prefixed(3)?
            }
            unknown => return Err(TileError::UnknownEntryType(unknown)),
        };
        self.prefixed(2)?;
        Ok(certificate)
    }

    fn take(&mut self, count: usize) -> Result<&'a [u8], TileError> {
        let (taken, rest) = self.0.split_at_checked(count).ok_or(TileError::Truncated)?;
        self.0 = rest;
        Ok(taken)
    }

    fn length(&mut self, bytes: usize) -> Result<usize, TileError> {
        let digits = self.take(bytes)?;
        Ok(digits
            .iter()
            .fold(0, |length, digit| length << 8 | usize::from(*digit)))
    }

    fn prefixed(&mut self, length_bytes: usize) -> Result<&'a [u8], TileError> {
        let length = self.length(length_bytes)?;
        self.take(length)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prefixed(length_bytes: usize, content: &[u8]) -> Vec<u8> {
        let length = (content.len() as u64).to_be_bytes();
        [&length[8 - length_bytes..], content].concat()
    }

    fn final_certificate(content: &[u8]) -> Vec<u8> {
        [
            vec![0; 8],
            vec![0, 0],
            prefixed(3, content),
            prefixed(2, &[0; 8]),
            prefixed(2, &[7; 64]),
        ]
        .concat()
    }

    fn precertificate(content: &[u8]) -> Vec<u8> {
        [
            vec![0; 8],
            vec![0, 1],
            vec![9; 32],
            prefixed(3, b"unsigned part"),
            prefixed(2, &[0; 8]),
            prefixed(3, content),
            prefixed(2, &[7; 32]),
        ]
        .concat()
    }

    #[test]
    fn both_entry_types_give_their_certificate() {
        let tile: Vec<u8> = (0..TILE_ENTRIES)
            .flat_map(|entry| match entry % 2 {
                0 => final_certificate(b"final"),
                _ => precertificate(b"pre"),
            })
            .collect();

        let certificates = certificates(&tile).unwrap();

        assert_eq!(certificates.len(), 256);
        assert_eq!(certificates[..2], [b"final".as_slice(), b"pre".as_slice()]);
    }

    #[test]
    fn a_damaged_tile_is_an_error() {
        let entry = final_certificate(b"final");
        let mut unknown = entry.clone();
        unknown[9] = 4;

        assert_eq!(
            certificates(&entry[..entry.len() - 1]),
            Err(TileError::Truncated)
        );
        assert_eq!(certificates(&unknown), Err(TileError::UnknownEntryType(4)));
        assert_eq!(certificates(&entry), Err(TileError::Incomplete(1)));
        assert_eq!(certificates(&[]), Err(TileError::Incomplete(0)));
    }

    #[test]
    fn the_path_groups_digits_by_three() {
        let path = |tile: u64| TileIndex::containing(tile * TILE_ENTRIES).path();

        assert_eq!(path(0), "tile/data/000");
        assert_eq!(path(999), "tile/data/999");
        assert_eq!(path(1000), "tile/data/x001/000");
        assert_eq!(path(1_234_067), "tile/data/x001/x234/067");
    }

    #[test]
    fn a_tile_is_complete_once_the_tree_covers_it() {
        let tile = TileIndex::containing(300);

        assert_eq!(tile.first_entry(), 256);
        assert!(!tile.is_complete(511));
        assert!(tile.is_complete(512));
    }
}
