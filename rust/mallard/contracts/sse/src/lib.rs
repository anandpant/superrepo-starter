use std::io::{self, Error, ErrorKind};

const MAX_EVENT_BYTES: usize = 8 << 20;

#[derive(Default)]
pub struct Frames {
    line: Vec<u8>,
    name: String,
    data: String,
    after_cr: bool,
}

impl Frames {
    pub fn push(&mut self, bytes: &[u8], mut emit: impl FnMut(&str, &str)) -> io::Result<()> {
        for part in bytes.split_inclusive(|b| matches!(b, b'\r' | b'\n')) {
            if self.after_cr && part == b"\n" {
                self.after_cr = false;
                continue;
            }
            self.after_cr = part.ends_with(b"\r");
            if self.line.len() + self.name.len() + self.data.len() + part.len() > MAX_EVENT_BYTES {
                return Err(Error::new(
                    ErrorKind::InvalidData,
                    "A server event exceeded 8 MiB.",
                ));
            }
            self.line.extend_from_slice(part);
            if !self.after_cr && !part.ends_with(b"\n") {
                continue;
            }
            self.line.pop();
            let line =
                str::from_utf8(&self.line).map_err(|e| Error::new(ErrorKind::InvalidData, e))?;
            if line.is_empty() {
                if let Some(data) = self.data.strip_suffix('\n') {
                    emit(&self.name, data);
                }
                self.name.clear();
                self.data.clear();
            } else {
                let (field, value) = line.split_once(':').unwrap_or((line, ""));
                let value = value.strip_prefix(' ').unwrap_or(value);
                match field {
                    "event" => value.clone_into(&mut self.name),
                    "data" => {
                        self.data.push_str(value);
                        self.data.push('\n');
                    }
                    _ => {}
                }
            }
            self.line.clear();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunk_boundaries_do_not_change_events() {
        let stream = ": keep-alive\r\n\r\nevent: answer-recorded\r\ndata: café\r\ndata:\r\ndata: next\r\n\r\nevent: unused\n\ndata: {}\n\nevent: done\rdata: yes\r\r";
        for width in 1..=stream.len() {
            let mut frames = Frames::default();
            let mut events = Vec::new();
            for part in stream.as_bytes().chunks(width) {
                frames
                    .push(part, |name, data| {
                        events.push((name.to_owned(), data.to_owned()))
                    })
                    .unwrap();
            }
            assert_eq!(
                events,
                [
                    ("answer-recorded".into(), "café\n\nnext".into()),
                    ("".into(), "{}".into()),
                    ("done".into(), "yes".into()),
                ],
                "chunk width {width}"
            );
        }
    }

    #[test]
    fn rejects_invalid_text_and_bounds_unfinished_lines_and_events() {
        let bytes = vec![b'X'; MAX_EVENT_BYTES / 2];
        for split in [b"".as_slice(), b"\ndata: "] {
            let mut frames = Frames::default();
            for chunk in [b"data: ".as_slice(), bytes.as_slice(), split] {
                frames.push(chunk, |_, _| unreachable!()).unwrap();
            }
            assert!(frames.push(&bytes, |_, _| unreachable!()).is_err());
        }
        assert!(
            Frames::default()
                .push(b"data: \xff\n\n", |_, _| unreachable!())
                .is_err()
        );
    }
}
