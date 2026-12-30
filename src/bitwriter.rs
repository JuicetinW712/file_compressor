use std::io::{Write, Result};

pub struct BitWriter<W: Write> {
    inner: W,
    byte: u8,
    pos: u8
}

impl<W: Write> BitWriter<W> {
    /// Instantiates a new `BitWriter`
    pub fn new(inner: W) -> BitWriter<W> {
        BitWriter { 
            inner, 
            byte: 0, 
            pos: 0 
        }
    }

    /// Adds one bit to the buffer and attempts to write 
    /// one enough bits are formed to create a byte
    pub fn write_bit(&mut self, input: bool) -> Result<()> {
        if input {
            self.byte |= 1 << (7 - self.pos);
        }
        self.pos += 1;

        if self.pos == 8 {
            self.inner.write_all(&[self.byte])?;
            self.reset();
        }

        Ok(())
    }

    /// Attempts to write a byte to the writer
    pub fn write_u8(&mut self, input: u8) -> Result<()> {
        for i in (0u8..=7).rev() {
            let bit = ((input >> i) & 1) == 1;
            self.write_bit(bit)?;
        }

        Ok(())
    }

    /// Attempts to write two bytes to the writer
    pub fn write_u16(&mut self, input: u16) -> Result<()> {
        for i in (0u8..=15).rev() {
            let bit = ((input >> i) & 1) == 1;
            self.write_bit(bit)?;
        }

        Ok(())
    }

    /// Attempts to flush the writer
    pub fn flush(&mut self) -> Result<()> {
        if self.pos > 0 {
            self.inner.write_all(&[self.byte])?;
            self.reset();
        } 
        self.inner.flush()?;

        Ok(())
    }

    fn reset(&mut self) {
        self.byte = 0;
        self.pos = 0;
    }
}

impl<W: Write> Drop for BitWriter<W> {
    fn drop(&mut self) {
        // Errors can't be returned from drop; call `flush` directly to handle them
        let _ = self.flush();
    }
}
#[cfg(test)]
mod tests {
    use crate::bitreader::BitReader;
    use crate::bitwriter::BitWriter;
    use std::io::ErrorKind;

    #[test]
    fn mixed_round_trip() {
        let mut out = Vec::new();
        {
            let mut writer = BitWriter::new(&mut out);
            writer.write_bit(true).unwrap();
            writer.write_u16(0xBEEF).unwrap();
            writer.write_u8(0x5A).unwrap();
            writer.write_bit(false).unwrap();
            writer.flush().unwrap();
        }

        let mut reader = BitReader::new(&out[..]);
        assert_eq!(reader.read_bit().unwrap(), 1);
        assert_eq!(reader.read_u16().unwrap(), 0xBEEF);
        assert_eq!(reader.read_byte().unwrap(), 0x5A);
        assert_eq!(reader.read_bit().unwrap(), 0);
    }

    #[test]
    fn reading_past_the_end_is_an_eof_error() {
        let mut out = Vec::new();
        {
            let mut writer = BitWriter::new(&mut out);
            writer.write_u8(0xFF).unwrap();
            writer.flush().unwrap();
        }

        let mut reader = BitReader::new(&out[..]);
        for _ in 0..8 {
            reader.read_bit().unwrap();
        }
        let error = reader.read_bit().unwrap_err();
        assert_eq!(error.kind(), ErrorKind::UnexpectedEof);
    }

    #[test]
    fn partial_byte_is_zero_padded() {
        let mut out = Vec::new();
        {
            let mut writer = BitWriter::new(&mut out);
            writer.write_bit(true).unwrap();
            writer.write_bit(true).unwrap();
            writer.flush().unwrap();
        }
        assert_eq!(out, vec![0b1100_0000]);
    }
}
