use std::io::{Error, ErrorKind, Read, Result, Write};
use crate::bitwriter::BitWriter;
use crate::bitreader::BitReader;
use circular_buffer::CircularBuffer;

pub enum Output {
    Literal(u8),
    Reference{offset: u16, length: u8}
}

const BUFFER_SIZE: usize = 1_000_000;

pub struct LZSS;

impl LZSS {
    /// Reads in from a reader than implements `Read`
    /// and outputs to a writer than implements `Write`
    /// 
    /// Returns [`Result<()>`] if it fails to read or write
    pub fn write_output<R: Read, W: Write>(
        reader: &mut R,
        writer: &mut W
    ) -> Result<()> {
        // Heap allocated since it's large enough to overflow the stack
        let mut buffer = vec![0u8; BUFFER_SIZE];
        let mut writer = BitWriter::new(writer);

        // Read into the buffer until reader is empty - in each read 
        // encode the data and write it to the output
        loop {
            let len = match reader.read(&mut buffer) {
                Ok(0) => break,
                Ok(len) => len,
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            };

            let encoded_output = Self::encode(&buffer, len);
            for val in encoded_output.into_iter() {
                match val {
                    Output::Literal(val) => {
                        writer.write_bit(true)?;
                        writer.write_u8(val)?;
                    },
                    Output::Reference { offset, length } => {
                        writer.write_bit(false)?;
                        // Offsets by 4 since the length is 4 bits in size
                        let double_byte = offset << 4 | length as u16;
                        writer.write_u16(double_byte)?;
                    },
                }
            }

        }
        writer.flush()?;

        Ok(())
    }

    fn encode(data: &[u8], len: usize) -> Vec<Output> {
        let (max_search_size, look_ahead_size) = (4095, 15);
        let mut output: Vec<Output> = Vec::with_capacity(len);

        // Sliding window
        let mut pos = 0;
        while pos < len {
            let byte = data[pos];

            // Set search buffer bounds
            let min = pos.saturating_sub(max_search_size);
            let max = std::cmp::min(len, pos + look_ahead_size);
            // Search the search buffer for a reference
            let (offset, length) = Self::search_buffer(
                &data[min..max],
                pos - min
            );

            // Set the return value as a byte or reference
            let return_value = match (offset, length) {
                (0, 0) => {
                    pos += 1;
                    Output::Literal(byte)
                },
                (offset, length) => {
                    pos += length as usize;
                    Output::Reference{ offset, length }
                }
            };

            output.push(return_value);
        }   

        output
    }

    // Searches the buffer for a match, where `pos` is the index in `data`
    // at which the search buffer ends and the look ahead begins
    fn search_buffer(data: &[u8], pos: usize) -> (u16, u8) {
        let (mut offset, mut length) = (0, 0);

        if pos == 0 || pos >= data.len() {
            return (0, 0);
        }

        // Search the buffer
        for i in (0..=(pos - 1)).rev() {
            let temp_offset = pos - i;
            let mut temp_len = 0;

            while i + temp_len < pos &&                               // Prevent search buffer going into look_ahead
                  pos + temp_len < data.len() &&                      // Prevent look_ahead overflow
                  data[i + temp_len] == data[pos + temp_len]          // Compare bytes
            {
                temp_len += 1;
            }

            // Set the offset and length if the reference reduces the size
            if temp_len > length && temp_len > 2 {
                (offset, length) = (temp_offset, temp_len);
            }
        }

        (offset as u16, length as u8)
    }

    /// Decodes the output of [`LZSS::write_output`] from a reader that
    /// implements `Read` to a writer that implements `Write`
    ///
    /// Fails if it can't read or write, or if the input is invalid
    pub fn read_input<R: Read, W: Write>(
        reader: &mut R,
        writer: &mut W
    ) -> Result<()> {
        let mut reader = BitReader::new(reader);
        let mut sliding_window = CircularBuffer::<4095, u8>::new();

        loop {
            // The input ends when there isn't a full token left, since the
            // last byte may be padded with zeros
            let flag = match reader.read_bit() {
                Err(e) if e.kind() == ErrorKind::UnexpectedEof => break,
                flag => flag?,
            };

            if flag == 1 {
                let literal = match reader.read_byte() {
                    Err(e) if e.kind() == ErrorKind::UnexpectedEof => break,
                    literal => literal?,
                };
                writer.write_all(&[literal])?;
                sliding_window.push_front(literal);
            } else {
                let reference = match reader.read_u16() {
                    Err(e) if e.kind() == ErrorKind::UnexpectedEof => break,
                    reference => reference?,
                };
                let offset = (reference >> 4) as usize;
                let length = (reference & 0b1111) as usize;

                if offset == 0 || offset > sliding_window.len() {
                    return Err(Error::new(ErrorKind::InvalidData, "Invalid reference in input"));
                }

                // The front of the window is the most recent byte, so each push
                // moves the next byte to copy to the same index. Avoids `range`,
                // which returns the wrong bytes in circular-buffer 0.1.3 once
                // the buffer wraps around
                for _ in 0..length {
                    let byte = *sliding_window.get(offset - 1).unwrap();
                    writer.write_all(&[byte])?;
                    sliding_window.push_front(byte);
                }
            }
        }

        writer.flush()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip(data: &[u8]) -> Vec<u8> {
        let (mut encoded, mut decoded) = (Vec::new(), Vec::new());
        LZSS::write_output(&mut &data[..], &mut encoded).unwrap();
        LZSS::read_input(&mut &encoded[..], &mut decoded).unwrap();
        assert!(decoded == data);
        encoded
    }

    // Deterministic noise
    fn noise(len: usize, modulus: u32) -> Vec<u8> {
        let mut state = 1u32;
        (0..len).map(|_| {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            ((state >> 16) % modulus) as u8
        }).collect()
    }

    #[test]
    fn round_trips_small_inputs() {
        round_trip(b"");
        round_trip(b"a");
        round_trip(&[0; 100]);
        round_trip(include_bytes!("../green.txt"));
    }

    #[test]
    fn round_trips_past_the_search_window() {
        round_trip(&noise(20_000, 4));
        round_trip(&noise(20_000, 256));
    }

    #[test]
    fn uses_the_maximum_offset() {
        // The only repeat is exactly 4095 bytes back
        let mut data = b"xyzxyzuvwuvw".to_vec();
        data.extend(noise(4095 - data.len(), 100));
        data.extend(b"xyzxyzuvwuvw");
        round_trip(&data);
    }

    #[test]
    fn compresses_past_the_search_window() {
        let data = b"the quick brown fox ".repeat(1000);
        assert!(round_trip(&data).len() < data.len() / 4);
    }

    #[test]
    fn rejects_invalid_references() {
        // A reference with nothing before it
        let input = [0b0000_0000, 0b1001_1001, 0b1000_0000];
        let error = LZSS::read_input(&mut &input[..], &mut Vec::new()).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::InvalidData);
    }
}

#[cfg(test)]
mod more_tests {
    use super::*;

    fn encode(data: &[u8]) -> Vec<u8> {
        let mut encoded = Vec::new();
        LZSS::write_output(&mut &data[..], &mut encoded).unwrap();
        encoded
    }

    fn decode(encoded: &[u8]) -> std::io::Result<Vec<u8>> {
        let mut decoded = Vec::new();
        LZSS::read_input(&mut &encoded[..], &mut decoded)?;
        Ok(decoded)
    }

    fn noise(len: usize, modulus: u32) -> Vec<u8> {
        let mut state = 99u32;
        (0..len).map(|_| {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            ((state >> 16) % modulus) as u8
        }).collect()
    }

    #[test]
    fn round_trips_boundary_sizes() {
        for len in [1, 2, 3, 14, 15, 16, 17, 4094, 4095, 4096, 4097, 8191, 8192, 8193] {
            let data = noise(len, 3);
            assert!(decode(&encode(&data)).unwrap() == data, "len {len}");
        }
    }

    #[test]
    fn round_trips_maximum_length_matches() {
        let data = vec![7u8; 1000];
        assert!(decode(&encode(&data)).unwrap() == data);
    }

    // Slow in debug builds: run with `cargo test --release -- --ignored`
    #[test]
    #[ignore]
    fn round_trips_across_encoder_chunks() {
        let data = noise(BUFFER_SIZE * 2 + 17, 5);
        assert!(decode(&encode(&data)).unwrap() == data);
    }

    #[test]
    fn truncated_input_yields_a_prefix() {
        let data = noise(5000, 4);
        let encoded = encode(&data);
        for cut in 0..encoded.len() {
            // Truncation may end mid-token; it must never panic or invent bytes
            let mut decoded = Vec::new();
            let _ = LZSS::read_input(&mut &encoded[..cut], &mut decoded);
            assert!(data.starts_with(&decoded), "cut {cut}");
        }
    }

    #[test]
    fn corrupted_input_does_not_panic() {
        let data = noise(3000, 4);
        let encoded = encode(&data);
        for i in 0..encoded.len() {
            let mut corrupted = encoded.clone();
            corrupted[i] ^= 0xA5;
            let mut decoded = Vec::new();
            let _ = LZSS::read_input(&mut &corrupted[..], &mut decoded);
        }
    }
}
