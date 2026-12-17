//! Parts of a file that several connections download at the same time, and the
//! note about them that is kept at the end of the unfinished file.

use std::fs::File;

/// Smallest part that gets a connection of its own.
pub const LEAST: u64 = 4 * 1024 * 1024;

#[derive(Clone, Copy, Debug)]
struct Part {
    position: u64,
    end: u64,
    busy: bool,
}

/// Every part of one transfer. A part is identified by its index.
#[derive(Debug, Default)]
pub struct Parts(Vec<Part>);

impl Parts {
    pub fn new(ranges: &[(u64, u64)]) -> Self {
        Self(
            ranges
                .iter()
                .map(|(position, end)| Part {
                    position: *position,
                    end: *end,
                    busy: false,
                })
                .collect(),
        )
    }

    /// The largest part someone works on, when it is worth dividing.
    fn divisible(&self) -> Option<usize> {
        self.0
            .iter()
            .enumerate()
            .filter(|(_, part)| part.busy && part.end - part.position >= LEAST * 2)
            .max_by_key(|(_, part)| part.end - part.position)
            .map(|(index, _)| index)
    }

    fn free(&self) -> Option<usize> {
        self.0
            .iter()
            .position(|part| !part.busy && part.position < part.end)
    }

    pub fn has_work(&self) -> bool {
        self.free().is_some() || self.divisible().is_some()
    }

    /// Take a part nobody works on, or the second half of the largest one.
    pub fn claim(&mut self) -> Option<usize> {
        if let Some(index) = self.free() {
            self.0[index].busy = true;
            return Some(index);
        }
        let index = self.divisible()?;
        let part = &mut self.0[index];
        let middle = part.position + (part.end - part.position) / 2;
        let second = Part {
            position: middle,
            end: part.end,
            busy: true,
        };
        part.end = middle;
        self.0.push(second);
        Some(self.0.len() - 1)
    }

    pub fn release(&mut self, index: usize) {
        self.0[index].busy = false;
    }

    pub fn range(&self, index: usize) -> (u64, u64) {
        (self.0[index].position, self.0[index].end)
    }

    pub fn advance(&mut self, index: usize, bytes: u64) {
        self.0[index].position += bytes;
    }

    /// The size was unknown and the file ended here.
    pub fn finish(&mut self, index: usize) {
        self.0[index].end = self.0[index].position;
    }

    /// Everything that is still missing.
    pub fn missing(&self) -> Vec<(u64, u64)> {
        self.0
            .iter()
            .filter(|part| part.position < part.end)
            .map(|part| (part.position, part.end))
            .collect()
    }
}

// Kept from the earlier name, so partial files of then still resume.
const MARK: &[u8; 8] = b"BOXARR01";
/// The note is written in two places by turns, so one of them is always whole.
const NOTE: u64 = 64 * 1024;
const MOST: usize = 4000;

fn checksum(data: &[u8]) -> u64 {
    data.iter().fold(0xcbf2_9ce4_8422_2325, |sum, byte| {
        (sum ^ u64::from(*byte)).wrapping_mul(0x100_0000_01b3)
    })
}

/// Note the missing ranges behind the end of the data.
pub fn write_note(
    file: &File,
    total: u64,
    turn: u64,
    missing: &[(u64, u64)],
) -> std::io::Result<()> {
    if missing.len() > MOST {
        return Ok(());
    }
    let mut note = MARK.to_vec();
    for value in [total, turn, missing.len() as u64] {
        note.extend(value.to_le_bytes());
    }
    for (position, end) in missing {
        note.extend(position.to_le_bytes());
        note.extend(end.to_le_bytes());
    }
    note.extend(checksum(&note).to_le_bytes());
    write_at(file, &note, total + turn % 2 * NOTE)
}

/// Read the newest whole note. Returns the missing ranges and its turn.
pub fn read_note(file: &File, total: u64) -> Option<(Vec<(u64, u64)>, u64)> {
    (0..2)
        .filter_map(|place| {
            let mut data = vec![0; NOTE as usize];
            let mut length = 0;
            while length < data.len() {
                match read_at(
                    file,
                    &mut data[length..],
                    total + place * NOTE + length as u64,
                ) {
                    Ok(0) | Err(_) => break,
                    Ok(count) => length += count,
                }
            }
            parse_note(&data[..length], total)
        })
        .max_by_key(|(_, turn)| *turn)
}

fn parse_note(data: &[u8], total: u64) -> Option<(Vec<(u64, u64)>, u64)> {
    let number = |index: usize| {
        data.get(8 + index * 8..16 + index * 8)
            .map(|bytes| u64::from_le_bytes(bytes.try_into().unwrap()))
    };
    if !data.starts_with(MARK) || number(0)? != total {
        return None;
    }
    let count = usize::try_from(number(2)?)
        .ok()
        .filter(|count| *count <= MOST)?;
    if checksum(data.get(..32 + count * 16)?) != number(3 + count * 2)? {
        return None;
    }
    let ranges = (0..count)
        .map(|index| Some((number(3 + index * 2)?, number(4 + index * 2)?)))
        .collect::<Option<Vec<_>>>()?;
    ranges
        .iter()
        .all(|(position, end)| position < end && *end <= total)
        .then_some((ranges, number(1)?))
}

#[cfg(windows)]
fn read_at(file: &File, data: &mut [u8], position: u64) -> std::io::Result<usize> {
    std::os::windows::fs::FileExt::seek_read(file, data, position)
}

#[cfg(windows)]
pub fn write_at(file: &File, mut data: &[u8], mut position: u64) -> std::io::Result<()> {
    while !data.is_empty() {
        let count = std::os::windows::fs::FileExt::seek_write(file, data, position)?;
        if count == 0 {
            return Err(std::io::ErrorKind::WriteZero.into());
        }
        data = &data[count..];
        position += count as u64;
    }
    Ok(())
}

/// Let parts of the file stay empty. Without it Windows first fills everything
/// before a distant part with zeros. Some file systems cannot do this.
#[cfg(windows)]
pub fn set_sparse(file: &File, sparse: bool) -> bool {
    use std::os::windows::io::AsRawHandle;
    const SET_SPARSE: u32 = 0x0009_00C4;
    let value = u8::from(sparse);
    let mut returned = 0;
    unsafe {
        windows_sys::Win32::System::IO::DeviceIoControl(
            file.as_raw_handle(),
            SET_SPARSE,
            (&raw const value).cast(),
            1,
            std::ptr::null_mut(),
            0,
            &mut returned,
            std::ptr::null_mut(),
        ) != 0
    }
}
