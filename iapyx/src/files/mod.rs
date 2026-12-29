//! The file table of one simulation instance: the open files behind
//! `$fopen`, `$fclose`, `$fgetc`, `$ungetc`, `$fgets`, `$fscanf`, `$fread`,
//! `$fseek`, `$ftell`, `$rewind`, `$feof`, `$ferror` and `$fflush`
//! (IEEE 1364-2005 §17.2; IEEE 1800-2017 §21.3).
//!
//! A [`FileTable`] owns its descriptors, the directory its relative paths are
//! resolved against and the three standard [`Streams`] its caller gives it,
//! so the lanes of a batched run share nothing (`docs/batching.md`, §2). The
//! table never changes the working directory of the process. Nothing executes
//! a call yet: each method takes the values of the arguments and returns what
//! the call returns.
//!
//! A call that fails returns the value the standard gives it and leaves a
//! code and a description for [`FileTable::error`]. `docs/file-io.md` records
//! what the standard does not settle and where the references part.

mod stream;

use std::fmt;
use std::fs::OpenOptions;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use iapyx_value::Vec4;

use crate::format::Context;
use crate::memfile::Memory;
use crate::scan::{self, Destination, Scanned};
use stream::{Backend, Stream};

/// The bit that tells a file descriptor from a multichannel descriptor.
const FD: u32 = 1 << 31;
/// The descriptor of the standard input, which is always open.
pub const STDIN: u32 = FD;
/// The descriptor of the standard output, which is always open.
pub const STDOUT: u32 = FD | 1;
/// The descriptor of the standard error, which is always open.
pub const STDERR: u32 = FD | 2;
/// The end of file, and the failure of the calls that return a character.
pub const EOF: i32 = -1;

/// The channels of a multichannel descriptor that `$fopen` can give out:
/// bits 1 to 30. Bit 0 is the standard output and bit 31 is reserved.
const CHANNELS: usize = 30;
/// How many file descriptors, the standard three included, are open at once.
const DESCRIPTORS: usize = 1024;

/// Where the standard streams of an instance go.
pub struct Streams {
    pub input: Box<dyn Read + Send>,
    /// Also what bit 0 of a multichannel descriptor writes to.
    pub output: Box<dyn Write + Send>,
    pub error: Box<dyn Write + Send>,
}

/// Why an operation failed: what `$ferror` reports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    /// The error number of the operating system, never 0.
    pub code: i32,
    pub message: String,
}

impl Failure {
    fn new(code: i32, message: &str) -> Failure {
        Failure {
            code,
            message: message.to_owned(),
        }
    }

    // The numbers Linux and the BSDs share, for the failures the table finds
    // itself.
    fn bad_descriptor() -> Failure {
        Failure::new(9, "Bad file descriptor")
    }

    fn invalid_argument() -> Failure {
        Failure::new(22, "Invalid argument")
    }

    fn too_many_files() -> Failure {
        Failure::new(24, "Too many open files")
    }

    fn not_seekable() -> Failure {
        Failure::new(29, "Illegal seek")
    }
}

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Failure {
        let code = error.raw_os_error();
        let mut message = error.to_string();
        if let Some(code) = code {
            let suffix = format!(" (os error {code})");
            if let Some(length) = message.strip_suffix(&suffix).map(str::len) {
                message.truncate(length);
            }
        }
        // 5 is EIO, for a failure the system gave no number.
        Failure {
            code: code.filter(|&code| code != 0).unwrap_or(5),
            message,
        }
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

/// An address or a count of a `$fread` call that the memory does not allow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RangeProblem {
    /// A start that is not an address of the memory. Nothing is read.
    StartOutOfRange,
    /// A count past the highest address. The load ends there.
    CountTooLarge,
    /// A count below 0. Nothing is read.
    NegativeCount,
}

/// What a `$fread` into a memory does.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MemoryRead {
    /// How many bytes were read: what the call returns.
    pub count: i32,
    /// An address and its new value, in the order they are loaded.
    pub writes: Vec<(i64, Vec4)>,
    pub problem: Option<RangeProblem>,
}

/// The open files of one simulation instance.
pub struct FileTable {
    base: PathBuf,
    /// The streams of the file descriptors, by the number below bit 31.
    files: Vec<Option<Stream>>,
    /// The streams of bits 1 to 30 of a multichannel descriptor.
    channels: [Option<Stream>; CHANNELS],
    /// The failure of the last operation that had no open stream to keep it.
    failure: Option<Failure>,
}

impl FileTable {
    /// A table that resolves relative paths against `base`. A relative
    /// `base` is itself relative to the working directory at each `$fopen`.
    #[must_use]
    pub fn new(base: impl Into<PathBuf>, streams: Streams) -> FileTable {
        let standard = [
            Stream::new(Backend::Input(streams.input), true, false),
            Stream::new(Backend::Output(streams.output), false, true),
            Stream::new(Backend::Output(streams.error), false, true),
        ];
        FileTable {
            base: base.into(),
            files: standard.into_iter().map(Some).collect(),
            channels: std::array::from_fn(|_| None),
            failure: None,
        }
    }

    /// The directory relative paths are resolved against.
    #[must_use]
    pub fn base(&self) -> &Path {
        &self.base
    }

    /// `$fopen` with a mode: a file descriptor, or 0 when the file cannot be
    /// opened. The leading NUL bytes of `name` and `mode`, the padding of an
    /// integral variable, are ignored.
    pub fn fopen(&mut self, name: &[u8], mode: &[u8]) -> u32 {
        let slot = self
            .files
            .iter()
            .position(Option::is_none)
            .unwrap_or(self.files.len());
        if slot >= DESCRIPTORS {
            self.failure = Some(Failure::too_many_files());
            return 0;
        }
        match self.open(name, trim(mode)) {
            Ok(stream) => {
                if slot == self.files.len() {
                    self.files.push(None);
                }
                self.files[slot] = Some(stream);
                FD | slot as u32
            }
            Err(failure) => {
                self.failure = Some(failure);
                0
            }
        }
    }

    /// `$fopen` without a mode: a multichannel descriptor of one new channel,
    /// open for writing, or 0 when the file cannot be opened.
    pub fn fopen_channel(&mut self, name: &[u8]) -> u32 {
        let Some(slot) = self.channels.iter().position(Option::is_none) else {
            self.failure = Some(Failure::too_many_files());
            return 0;
        };
        match self.open(name, b"w") {
            Ok(stream) => {
                self.channels[slot] = Some(stream);
                2 << slot
            }
            Err(failure) => {
                self.failure = Some(failure);
                0
            }
        }
    }

    fn open(&mut self, name: &[u8], mode: &[u8]) -> Result<Stream, Failure> {
        // The types of IEEE 1364-2005 §17.2.1, with `b`, which changes
        // nothing, before or after the `+`.
        let (kind, update) = match mode {
            [kind] | [kind, b'b'] => (*kind, false),
            [kind, b'+'] | [kind, b'+', b'b'] | [kind, b'b', b'+'] => (*kind, true),
            _ => return Err(Failure::invalid_argument()),
        };
        let mut options = OpenOptions::new();
        match kind {
            b'r' => options.read(true).write(update),
            b'w' => options.write(true).create(true).truncate(true).read(update),
            b'a' => options.append(true).create(true).read(update),
            _ => return Err(Failure::invalid_argument()),
        };
        let name = trim(name);
        // Joined to the base, an empty name would open the directory.
        if name.is_empty() {
            return Err(Failure::new(2, "No such file or directory"));
        }
        let mut file = options.open(self.base.join(path(name)))?;
        // Every write of an appending stream goes to the end. One that cannot
        // read starts there too, and `$ftell` says so.
        if kind == b'a' && !update {
            // A pipe has no end to seek to, and needs none.
            let _ = file.seek(SeekFrom::End(0));
        }
        self.failure = None;
        Ok(Stream::new(
            Backend::File(file),
            kind == b'r' || update,
            kind != b'r' || update,
        ))
    }

    /// Runs `operation` on the stream of the file descriptor `fd` and records
    /// whether it failed. `None` when it did, `fd` naming no open stream
    /// included.
    fn on<T>(
        &mut self,
        fd: u32,
        operation: impl FnOnce(&mut Stream) -> Result<T, Failure>,
    ) -> Option<T> {
        let stream = (fd & FD != 0)
            .then(|| self.files.get_mut((fd & !FD) as usize))
            .flatten()
            .and_then(Option::as_mut);
        let Some(stream) = stream else {
            self.failure = Some(Failure::bad_descriptor());
            return None;
        };
        let result = operation(stream);
        stream.error = result.as_ref().err().cloned();
        result.ok()
    }

    /// Runs `operation` on every stream `descriptor` names: one for a file
    /// descriptor, each channel of a multichannel one. Returns whether all of
    /// them are open and succeeded.
    fn on_each(
        &mut self,
        descriptor: u32,
        mut operation: impl FnMut(&mut Stream) -> Result<(), Failure>,
    ) -> bool {
        if descriptor & FD != 0 {
            return self.on(descriptor, operation).is_some();
        }
        let mut all = true;
        if descriptor & 1 != 0 {
            all &= self.on(STDOUT, &mut operation).is_some();
        }
        for (slot, channel) in self.channels.iter_mut().enumerate() {
            if descriptor & (2 << slot) == 0 {
                continue;
            }
            match channel {
                Some(stream) => {
                    let result = operation(stream);
                    all &= result.is_ok();
                    stream.error = result.err();
                }
                None => {
                    all = false;
                    self.failure = Some(Failure::bad_descriptor());
                }
            }
        }
        all
    }

    /// Writes the bytes of `$fwrite` and `$fdisplay` to a file descriptor, or
    /// to every open channel of a multichannel descriptor. Returns whether
    /// every stream named took them.
    pub fn write(&mut self, descriptor: u32, bytes: &[u8]) -> bool {
        self.on_each(descriptor, |stream| stream.write(bytes))
    }

    /// `$fflush` of one descriptor.
    pub fn flush(&mut self, descriptor: u32) {
        self.on_each(descriptor, Stream::flush);
    }

    /// `$fflush` without an argument: every open stream.
    pub fn flush_all(&mut self) {
        for stream in self.files.iter_mut().chain(&mut self.channels).flatten() {
            stream.error = stream.flush().err();
        }
    }

    /// `$fclose`. The standard streams stay open. A write that fails only now
    /// is left for [`FileTable::error`] of the closed descriptor.
    pub fn fclose(&mut self, descriptor: u32) {
        if descriptor & FD != 0 {
            let slot = (descriptor & !FD) as usize;
            if slot < 3 {
                self.on(descriptor, |_| Err::<(), _>(Failure::bad_descriptor()));
                return;
            }
            match self.files.get_mut(slot).and_then(Option::take) {
                Some(mut stream) => self.failure = stream.flush().err(),
                None => self.failure = Some(Failure::bad_descriptor()),
            }
            return;
        }
        // The 0 of a failed `$fopen` names no channel.
        self.failure = (descriptor == 0).then(Failure::bad_descriptor);
        for (slot, channel) in self.channels.iter_mut().enumerate() {
            if descriptor & (2 << slot) == 0 {
                continue;
            }
            match channel.take() {
                Some(mut stream) => {
                    if let Err(failure) = stream.flush() {
                        self.failure = Some(failure);
                    }
                }
                None => self.failure = Some(Failure::bad_descriptor()),
            }
        }
    }

    /// `$fgetc`: the next byte, or [`EOF`].
    pub fn fgetc(&mut self, fd: u32) -> i32 {
        self.on(fd, Stream::next_byte)
            .flatten()
            .map_or(EOF, i32::from)
    }

    /// `$ungetc`: makes the low byte of `character` the next one read, leaving
    /// the file as it is. Returns 0, or [`EOF`] when `character` is [`EOF`] or
    /// the stream is not open for reading.
    pub fn ungetc(&mut self, character: i32, fd: u32) -> i32 {
        if character == EOF {
            return EOF;
        }
        self.on(fd, |stream| stream.push_back(character as u8))
            .map_or(EOF, |()| 0)
    }

    /// `$fgets` into a variable that holds `most` bytes: the bytes up to and
    /// including a newline, `most` of them at most. The call returns their
    /// number, and leaves its variable alone when that is 0.
    pub fn fgets(&mut self, fd: u32, most: usize) -> Vec<u8> {
        self.on(fd, |stream| {
            let mut line = Vec::new();
            while line.len() < most {
                let Some(byte) = stream.next_byte()? else {
                    break;
                };
                line.push(byte);
                if byte == b'\n' {
                    break;
                }
            }
            Ok(line)
        })
        .unwrap_or_default()
    }

    /// `$fscanf`: [`scan::read`] over the stream from its position, which
    /// moves past what the scan consumed. A stream that cannot be read gives
    /// the [`EOF`] of the call, a `count` of `None`.
    pub fn fscanf(
        &mut self,
        fd: u32,
        format: &[u8],
        destinations: &[Destination],
        context: &Context<'_>,
    ) -> Scanned {
        self.on(fd, |stream| {
            // More is read only when the scan asks past what is held, so an
            // interactive input is not waited on for longer than that.
            let mut want = 1;
            loop {
                let (window, ended) = stream.peek(want)?;
                let out = scan::read(&window, format, destinations, context);
                if out.reached_end && !ended {
                    want = window.len() + 1;
                    continue;
                }
                stream.consume(out.consumed);
                stream.eof |= out.reached_end;
                return Ok(out);
            }
        })
        .unwrap_or_else(|| Scanned {
            assignments: Vec::new(),
            count: None,
            consumed: 0,
            reached_end: false,
            diagnostics: Vec::new(),
        })
    }

    /// `$fread` into an integral variable, which `value` holds. The bytes
    /// fill it from its most significant end, as many of them as its width
    /// takes; the bits no byte reaches keep their value. Returns the number
    /// of bytes read (IEEE 1364-2005 §17.2.4.4).
    pub fn fread(&mut self, fd: u32, value: &mut Vec4) -> i32 {
        self.on(fd, |stream| {
            stream.check_read()?;
            read_element(stream, value)
        })
        .map_or(0, saturate)
    }

    /// `$fread` into a memory, from `start`, or its lowest address, towards
    /// its highest, over `count` elements, or to the end. `current` gives the
    /// value of an element that the file fills only in part.
    pub fn fread_memory(
        &mut self,
        fd: u32,
        memory: &Memory,
        start: Option<i64>,
        count: Option<i64>,
        mut current: impl FnMut(i64) -> Vec4,
    ) -> MemoryRead {
        let mut out = MemoryRead::default();
        let first = start.unwrap_or_else(|| memory.low());
        if first < memory.low() || first > memory.high() {
            out.problem = Some(RangeProblem::StartOutOfRange);
            return out;
        }
        let room = i128::from(memory.high()) - i128::from(first) + 1;
        let mut elements = room;
        if let Some(count) = count {
            if count < 0 {
                out.problem = Some(RangeProblem::NegativeCount);
                return out;
            }
            if i128::from(count) > room {
                out.problem = Some(RangeProblem::CountTooLarge);
            }
            elements = room.min(i128::from(count));
        }
        let bytes = memory.width.div_ceil(8) as usize;
        let mut total = 0;
        self.on(fd, |stream| {
            stream.check_read()?;
            for offset in 0..elements {
                // Within the range of the memory, so within `i64`.
                let address = (i128::from(first) + offset) as i64;
                let (window, _) = stream.peek(bytes)?;
                if window.is_empty() {
                    stream.eof |= bytes > 0;
                    break;
                }
                let mut value = if window.len() < bytes {
                    current(address)
                } else {
                    Vec4::zero(memory.width)
                };
                total += read_element(stream, &mut value)?;
                out.writes.push((address, value));
            }
            Ok(())
        });
        out.count = saturate(total);
        out
    }

    /// `$ftell`: the offset of the next byte from the start of the file, or
    /// -1.
    pub fn ftell(&mut self, fd: u32) -> i32 {
        self.on(fd, |stream| {
            // 75 is EOVERFLOW: the offset does not fit the 32 bits returned.
            i32::try_from(stream.position()?)
                .map_err(|_| Failure::new(75, "Value too large for defined data type"))
        })
        .unwrap_or(-1)
    }

    /// `$fseek` to `offset` from the start (`operation` 0), the current
    /// position (1) or the end (2). Returns 0, or -1.
    pub fn fseek(&mut self, fd: u32, offset: i64, operation: i32) -> i32 {
        self.on(fd, |stream| stream.seek(offset, operation))
            .map_or(-1, |()| 0)
    }

    /// `$rewind`: `$fseek` to the start.
    pub fn rewind(&mut self, fd: u32) -> i32 {
        self.fseek(fd, 0, 0)
    }

    /// `$feof`: 1 after a read has met the end of the file, else 0, and -1
    /// when `fd` names no open stream.
    pub fn feof(&mut self, fd: u32) -> i32 {
        self.on(fd, |stream| Ok(i32::from(stream.eof)))
            .unwrap_or(EOF)
    }

    /// `$ferror`: what the most recent operation on `descriptor` failed on,
    /// `None`, the 0 of the call, when it did not. A descriptor that is not
    /// open, the 0 of a failed `$fopen` included, gives the last failure that
    /// had no open stream. A multichannel descriptor gives that of its lowest
    /// channel. The call changes nothing.
    #[must_use]
    pub fn error(&self, descriptor: u32) -> Option<&Failure> {
        let stream = if descriptor & FD != 0 {
            self.files.get((descriptor & !FD) as usize)
        } else {
            match descriptor.trailing_zeros() {
                0 => self.files.get(1),
                bit => self.channels.get(bit as usize - 1),
            }
        };
        match stream.and_then(Option::as_ref) {
            Some(stream) => stream.error.as_ref(),
            None => self.failure.as_ref(),
        }
    }
}

/// Fills `value` with the next bytes of `stream`, the most significant first,
/// and returns how many there were.
fn read_element(stream: &mut Stream, value: &mut Vec4) -> Result<usize, Failure> {
    let width = value.width();
    let bytes = width.div_ceil(8);
    let mut read = 0;
    for place in (0..bytes).rev() {
        let Some(byte) = stream.next_byte()? else {
            break;
        };
        for bit in 0..8 {
            // The high bits of the first byte are dropped when the width is
            // not a multiple of 8.
            let index = place * 8 + bit;
            if index < width {
                value.set_bit(index, iapyx_value::Bit::from_bool(byte >> bit & 1 == 1));
            }
        }
        read += 1;
    }
    Ok(read)
}

fn saturate(count: usize) -> i32 {
    i32::try_from(count).unwrap_or(i32::MAX)
}

/// `bytes` without the leading NUL bytes that pad a string held in an
/// integral variable.
fn trim(bytes: &[u8]) -> &[u8] {
    let start = bytes.iter().position(|&byte| byte != 0);
    &bytes[start.unwrap_or(bytes.len())..]
}

#[cfg(unix)]
fn path(name: &[u8]) -> PathBuf {
    use std::os::unix::ffi::OsStrExt;
    PathBuf::from(std::ffi::OsStr::from_bytes(name))
}

#[cfg(not(unix))]
fn path(name: &[u8]) -> PathBuf {
    PathBuf::from(String::from_utf8_lossy(name).into_owned())
}
