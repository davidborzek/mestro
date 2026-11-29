// a plugin's output is untrusted: no panicking indexing
#![deny(clippy::indexing_slicing)]

//! Bounded line reading: a plugin that never prints a newline must
//! not grow mestro's memory, so a line over [`MAX_LINE`] is skipped
//! to its end and reported as [`Line::TooLong`]. All state lives in
//! the reader, so a `next` dropped by a `select!` loses nothing.

use tokio::io::{AsyncBufRead, AsyncBufReadExt as _};

/// the longest line kept (a `state` frame is a few hundred bytes)
pub(super) const MAX_LINE: usize = 64 * 1024;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Line {
    /// without the line ending, lossily decoded
    Text(String),
    TooLong,
}

pub(super) struct LineReader<R> {
    reader: R,
    buf: Vec<u8>,
    too_long: bool,
}

impl<R: AsyncBufRead + Unpin> LineReader<R> {
    pub(super) fn new(reader: R) -> Self {
        Self {
            reader,
            buf: Vec::new(),
            too_long: false,
        }
    }

    /// the next line, or `None` at the end of the stream; a final
    /// line without a newline still counts. Cancel safe.
    pub(super) async fn next(&mut self) -> std::io::Result<Option<Line>> {
        loop {
            let chunk = self.reader.fill_buf().await?;
            if chunk.is_empty() {
                if self.buf.is_empty() && !self.too_long {
                    return Ok(None);
                }
                return Ok(Some(self.finish()));
            }
            let newline = chunk.iter().position(|byte| *byte == b'\n');
            let take = newline.unwrap_or(chunk.len());
            if !self.too_long {
                if self.buf.len() + take > MAX_LINE {
                    self.too_long = true;
                    self.buf.clear();
                } else if let Some(part) = chunk.get(..take) {
                    self.buf.extend_from_slice(part);
                }
            }
            self.reader
                .consume(if newline.is_some() { take + 1 } else { take });
            if newline.is_some() {
                return Ok(Some(self.finish()));
            }
        }
    }

    fn finish(&mut self) -> Line {
        let line = if std::mem::take(&mut self.too_long) {
            Line::TooLong
        } else {
            Line::Text(
                String::from_utf8_lossy(&self.buf)
                    .trim_end_matches('\r')
                    .to_string(),
            )
        };
        self.buf.clear();
        line
    }
}
