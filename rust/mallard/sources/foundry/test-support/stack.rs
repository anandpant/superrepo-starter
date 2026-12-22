use std::{
    io::{self, BufRead as _, Read as _, Write as _},
    net::{TcpListener, TcpStream},
    sync::{Arc, Mutex},
    thread,
};

use arrow_array::{Int64Array, RecordBatch};
use arrow_ipc::writer::StreamWriter;
use arrow_schema::{DataType, Field, Schema};

pub const TOKEN: &str = "synthetic-token";

pub type Seen = Arc<Mutex<Vec<String>>>;

pub fn serve(answer: impl Fn(&str) -> (u16, String, Vec<u8>) + Send + 'static) -> (String, Seen) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let seen = Seen::default();
    let log = seen.clone();
    thread::spawn(move || {
        for socket in listener.incoming() {
            let mut socket = socket.unwrap();
            let request = read_request(&mut socket);
            log.lock().unwrap().push(request.clone());
            let (status, kind, body) = answer(&request);
            write!(
                socket,
                "HTTP/1.1 {status} X\r\ncontent-type: {kind}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                body.len()
            )
            .unwrap();
            socket.write_all(&body).unwrap();
        }
    });
    (url, seen)
}

fn read_request(socket: &mut TcpStream) -> String {
    let mut reader = io::BufReader::new(socket);
    let mut first = String::new();
    reader.read_line(&mut first).unwrap();
    let (mut length, mut authorized) = (0, false);
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        if line.trim().is_empty() {
            break;
        }
        let (name, value) = line.split_once(':').unwrap();
        match name.to_ascii_lowercase().as_str() {
            "content-length" => length = value.trim().parse().unwrap(),
            "authorization" => authorized = value.trim() == format!("Bearer {TOKEN}"),
            _ => {}
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).unwrap();
    assert!(authorized, "{first}");
    format!(
        "{} {}",
        first
            .split_whitespace()
            .take(2)
            .collect::<Vec<_>>()
            .join(" "),
        String::from_utf8(body).unwrap()
    )
    .trim()
    .to_owned()
}

pub fn json(status: u16, body: &str) -> (u16, String, Vec<u8>) {
    (status, "application/json".into(), body.as_bytes().to_vec())
}

pub fn arrow(rows: i64) -> Vec<u8> {
    let schema = Arc::new(Schema::new(vec![Field::new("n", DataType::Int64, false)]));
    let mut writer = StreamWriter::try_new(Vec::new(), &schema).unwrap();
    for start in [0, rows / 2] {
        let values: Vec<i64> = (start..start + rows / 2).collect();
        let batch =
            RecordBatch::try_new(schema.clone(), vec![Arc::new(Int64Array::from(values))]).unwrap();
        writer.write(&batch).unwrap();
    }
    writer.finish().unwrap();
    let mut ipc = writer.into_inner().unwrap();
    ipc.push(b'E');
    ipc
}
