//! One open stream: a file of the table, or a standard stream of the caller.
//!
//! The buffering follows C's `stdio`, which the references are built on: a
//! read sees what the same stream wrote, a write lands where the reads
//! stopped, and the position counts neither the bytes read ahead nor, after
//! `$ungetc`, the bytes pushed back.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};

use super::Failure;

/// How many bytes a read asks for at least, and how many written bytes are
/// held before they go to the file.
const BLOCK: usize = 8192;

pub(super) enum Backend {
    File(File),
    Input(Box<dyn Read + Send>),
    Output(Box<dyn Write + Send>),
}

pub(super) struct Stream {
    backend: Backend,
    readable: bool,
    writable: bool,
    /// Bytes read from the backend; those from `at` on are still unread.
    ahead: Vec<u8>,
    at: usize,
    /// Bytes written to the stream and not yet to the file.
    pending: Vec<u8>,
    /// The bytes of `$ungetc`, the next to be read last.
    pushed: Vec<u8>,
    /// Whether a read has asked for a byte past the end.
    pub(super) eof: bool,
    /// What the most recent operation failed on.
    pub(super) error: Option<Failure>,
}

impl Stream {
    pub(super) fn new(backend: Backend, readable: bool, writable: bool) -> Stream {
        Stream {
            backend,
            readable,
            writable,
            ahead: Vec::new(),
            at: 0,
            pending: Vec::new(),
            pushed: Vec::new(),
            eof: false,
            error: None,
        }
    }

    /// Fails unless the stream is open for reading.
    pub(super) fn check_read(&self) -> Result<(), Failure> {
        if self.readable {
            Ok(())
        } else {
            Err(Failure::bad_descriptor())
        }
    }

    fn unread(&self) -> usize {
        self.ahead.len() - self.at
    }

    /// Reads once from the backend, which gives what it has, and returns
    /// whether that was anything. The size asked for grows with what is held,
    /// so a long look ahead takes few reads.
    fn read_more(&mut self) -> Result<bool, Failure> {
        self.ahead.drain(..self.at);
        self.at = 0;
        let held = self.ahead.len();
        self.ahead.resize(held + held.max(BLOCK), 0);
        let read = loop {
            let buffer = &mut self.ahead[held..];
            let read = match &mut self.backend {
                Backend::File(file) => file.read(buffer),
                Backend::Input(input) => input.read(buffer),
                Backend::Output(_) => Ok(0),
            };
            match read {
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                read => break read,
            }
        };
        self.ahead
            .truncate(held + read.as_ref().map_or(0, |&read| read));
        Ok(read? > 0)
    }

    /// Reads until `want` bytes are unread or the backend has no more, and
    /// returns whether it has no more.
    fn fill(&mut self, want: usize) -> Result<bool, Failure> {
        self.flush()?;
        while self.unread() < want {
            if !self.read_more()? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// The next byte, `None` at the end of the input.
    pub(super) fn next_byte(&mut self) -> Result<Option<u8>, Failure> {
        self.check_read()?;
        if let Some(byte) = self.pushed.pop() {
            return Ok(Some(byte));
        }
        if self.unread() == 0 {
            self.fill(1)?;
        }
        let byte = self.ahead.get(self.at).copied();
        match byte {
            Some(_) => self.at += 1,
            None => self.eof = true,
        }
        Ok(byte)
    }

    /// The bytes ahead of the cursor, at least `want` of them unless the
    /// input ends first, and whether these are all that are left. Nothing is
    /// consumed.
    pub(super) fn peek(&mut self, want: usize) -> Result<(Vec<u8>, bool), Failure> {
        self.check_read()?;
        let from_file = want.saturating_sub(self.pushed.len());
        let ended = self.fill(from_file)?;
        let mut window: Vec<u8> = self.pushed.iter().rev().copied().collect();
        window.extend_from_slice(&self.ahead[self.at..]);
        Ok((window, ended))
    }

    /// Passes over `count` bytes of what [`Stream::peek`] returned.
    pub(super) fn consume(&mut self, count: usize) {
        let pushed = count.min(self.pushed.len());
        self.pushed.truncate(self.pushed.len() - pushed);
        self.at += (count - pushed).min(self.unread());
    }

    pub(super) fn push_back(&mut self, byte: u8) -> Result<(), Failure> {
        self.check_read()?;
        self.pushed.push(byte);
        self.eof = false;
        Ok(())
    }

    /// Gives up the bytes read ahead and pushed back, leaving the file where
    /// the next read would have been.
    fn settle(&mut self) -> Result<(), Failure> {
        let back = self.unread() + self.pushed.len();
        if back == 0 {
            return Ok(());
        }
        // A backend that cannot seek keeps its input for the next read.
        if let Backend::File(file) = &mut self.backend {
            let position = file.stream_position()?.saturating_sub(back as u64);
            file.seek(SeekFrom::Start(position))?;
            self.ahead.clear();
            self.at = 0;
            self.pushed.clear();
        }
        Ok(())
    }

    pub(super) fn write(&mut self, bytes: &[u8]) -> Result<(), Failure> {
        if !self.writable {
            return Err(Failure::bad_descriptor());
        }
        if let Backend::Output(output) = &mut self.backend {
            return Ok(output.write_all(bytes)?);
        }
        self.settle()?;
        self.pending.extend_from_slice(bytes);
        if self.pending.len() >= BLOCK {
            self.flush()?;
        }
        Ok(())
    }

    pub(super) fn flush(&mut self) -> Result<(), Failure> {
        match &mut self.backend {
            Backend::File(file) if !self.pending.is_empty() => {
                let written = file.write_all(&self.pending);
                self.pending.clear();
                Ok(written?)
            }
            Backend::Output(output) => Ok(output.flush()?),
            _ => Ok(()),
        }
    }

    fn file(&mut self) -> Result<&mut File, Failure> {
        match &mut self.backend {
            Backend::File(file) => Ok(file),
            _ => Err(Failure::not_seekable()),
        }
    }

    /// The offset of the next byte from the start of the file.
    pub(super) fn position(&mut self) -> Result<u64, Failure> {
        self.flush()?;
        let back = (self.unread() + self.pushed.len()) as u64;
        self.file()?
            .stream_position()?
            .checked_sub(back)
            .ok_or_else(Failure::invalid_argument)
    }

    /// Moves to `offset` from the start (0), the position (1) or the end (2),
    /// the operations of `$fseek`. A move that fails leaves the stream as it
    /// was.
    pub(super) fn seek(&mut self, offset: i64, operation: i32) -> Result<(), Failure> {
        self.flush()?;
        let base = match operation {
            0 => 0,
            1 => self.position()?,
            2 => self.file()?.metadata()?.len(),
            _ => return Err(Failure::invalid_argument()),
        };
        let target = base
            .checked_add_signed(offset)
            .ok_or_else(Failure::invalid_argument)?;
        self.file()?.seek(SeekFrom::Start(target))?;
        self.ahead.clear();
        self.at = 0;
        self.pushed.clear();
        self.eof = false;
        Ok(())
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        // Nothing is left to report a failure to; `$fclose` flushes first.
        let _ = self.flush();
    }
}
