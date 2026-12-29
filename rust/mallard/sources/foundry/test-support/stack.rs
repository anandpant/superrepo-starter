use std::{
    io::{self, BufRead as _, Read as _, Write as _},
    net::{TcpListener, TcpStream},
    sync::{Arc, Mutex},
    thread,
};

use arrow_array::{ArrayRef, Int64Array, RecordBatch};
use arrow_ipc::writer::StreamWriter;

pub const TOKEN: &str = "synthetic-token";

pub type Seen = Arc<Mutex<Vec<String>>>;

pub fn serve(answer: impl Fn(&str) -> (u16, String, Vec<u8>) + Send + 'static) -> (String, Seen) {
    serve_with_token(move |request, token| {
        assert_eq!(token, TOKEN);
        answer(request)
    })
}

pub fn serve_with_token(
    answer: impl Fn(&str, &str) -> (u16, String, Vec<u8>) + Send + 'static,
) -> (String, Seen) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let seen = Seen::default();
    let log = seen.clone();
    thread::spawn(move || {
        for socket in listener.incoming() {
            let mut socket = socket.unwrap();
            let (request, token) = match read_request(&mut socket) {
                Ok(request) => request,
                Err(error)
                    if matches!(
                        error.kind(),
                        io::ErrorKind::UnexpectedEof | io::ErrorKind::ConnectionReset
                    ) =>
                {
                    continue;
                }
                Err(error) => panic!("{error}"),
            };
            log.lock().unwrap().push(request.clone());
            let (status, kind, body) = answer(&request, &token);
            let sent = write!(
                socket,
                "HTTP/1.1 {status} X\r\ncontent-type: {kind}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                body.len()
            )
            .and_then(|()| socket.write_all(&body));
            if let Err(error) = sent {
                assert!(
                    matches!(
                        error.kind(),
                        io::ErrorKind::BrokenPipe | io::ErrorKind::ConnectionReset
                    ),
                    "{error}"
                );
            }
        }
    });
    (url, seen)
}

fn read_request(socket: &mut TcpStream) -> io::Result<(String, String)> {
    let mut reader = io::BufReader::new(socket);
    let mut first = String::new();
    reader.read_line(&mut first)?;
    let (mut length, mut token) = (0, None);
    loop {
        let mut line = String::new();
        reader.read_line(&mut line)?;
        if !line.ends_with('\n') {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        if line.trim().is_empty() {
            break;
        }
        let (name, value) = line.split_once(':').unwrap();
        match name.to_ascii_lowercase().as_str() {
            "content-length" => length = value.trim().parse().unwrap(),
            "authorization" => token = value.trim().strip_prefix("Bearer ").map(str::to_owned),
            _ => {}
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    let request = format!(
        "{} {}",
        first
            .split_whitespace()
            .take(2)
            .collect::<Vec<_>>()
            .join(" "),
        String::from_utf8(body).unwrap()
    )
    .trim()
    .to_owned();
    Ok((request, token.expect("missing bearer token")))
}

pub fn json(status: u16, body: &str) -> (u16, String, Vec<u8>) {
    (status, "application/json".into(), body.as_bytes().to_vec())
}

pub fn arrow<'a, I: IntoIterator<Item = i64>>(
    columns: impl IntoIterator<Item = (&'a str, I)>,
) -> Vec<u8> {
    let batch = RecordBatch::try_from_iter(columns.into_iter().map(|(name, rows)| {
        (
            name,
            Arc::new(Int64Array::from_iter_values(rows)) as ArrayRef,
        )
    }))
    .unwrap();
    let mut writer = StreamWriter::try_new(Vec::new(), &batch.schema()).unwrap();
    let split = batch.num_rows().div_ceil(2);
    writer.write(&batch.slice(0, split)).unwrap();
    if batch.num_rows() > split {
        writer
            .write(&batch.slice(split, batch.num_rows() - split))
            .unwrap();
    }
    writer.finish().unwrap();
    let mut ipc = writer.into_inner().unwrap();
    ipc.push(b'E');
    ipc
}
