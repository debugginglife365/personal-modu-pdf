#![allow(dead_code)]
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone)]
pub struct Req {
    pub line: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}
impl Req {
    pub fn header(&self, k: &str) -> Option<&str> {
        self.headers.iter().find(|(a, _)| a.eq_ignore_ascii_case(k)).map(|(_, v)| v.as_str())
    }
    pub fn json(&self) -> serde_json::Value {
        serde_json::from_slice(&self.body).unwrap()
    }
}

pub struct Fake {
    pub url: String,
    pub reqs: Arc<Mutex<Vec<Req>>>,
}

/// 응답을 매번 같게 돌려주는 가짜 서버(스레드는 시험 프로세스와 함께 끝남). 실제 외부 호출은 하지 않는다.
pub fn fake_server(status: u16, response_body: &str) -> Fake {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    let reqs: Arc<Mutex<Vec<Req>>> = Arc::new(Mutex::new(vec![]));
    let r2 = reqs.clone();
    let resp_body = response_body.to_string();
    std::thread::spawn(move || {
        for s in l.incoming() {
            let Ok(mut s) = s else { continue };
            let mut br = BufReader::new(s.try_clone().unwrap());
            let mut line = String::new();
            if br.read_line(&mut line).unwrap_or(0) == 0 {
                continue;
            }
            let mut headers = vec![];
            let mut len = 0usize;
            loop {
                let mut h = String::new();
                if br.read_line(&mut h).unwrap_or(0) == 0 {
                    break;
                }
                let h = h.trim_end().to_string();
                if h.is_empty() {
                    break;
                }
                if let Some((k, v)) = h.split_once(':') {
                    if k.eq_ignore_ascii_case("content-length") {
                        len = v.trim().parse().unwrap_or(0);
                    }
                    headers.push((k.trim().to_string(), v.trim().to_string()));
                }
            }
            let mut body = vec![0u8; len];
            let _ = br.read_exact(&mut body);
            r2.lock().unwrap().push(Req { line: line.trim_end().to_string(), headers, body });
            let msg = format!("HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", resp_body.len(), resp_body);
            let _ = s.write_all(msg.as_bytes());
        }
    });
    Fake { url, reqs }
}
