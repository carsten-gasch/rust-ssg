use std::fs;
use std::path::Path;
use tiny_http::{Header, Response, Server};

pub fn start_server(root: &Path, addr: &str) {
    let server = Server::http(addr).expect("Konnte Webserver nicht starten");
    println!(
        "Lokaler Server läuft unter http://{}/ (Beenden mit Strg+C)",
        addr
    );

    for request in server.incoming_requests() {
        let url_path = request.url().split('?').next().unwrap_or("/");
        let rel_path = url_path.trim_start_matches('/');

        if rel_path.contains("..") {
            let _ = request.respond(Response::from_string("403 Forbidden").with_status_code(403));
            continue;
        }

        let mut file_path = root.join(rel_path);
        if file_path.is_dir() {
            file_path = file_path.join("index.html");
        }

        if file_path.exists() && file_path.is_file() {
            match fs::read(&file_path) {
                Ok(content) => {
                    let mime = get_mime_type(&file_path);
                    let header = Header::from_bytes(&b"Content-Type"[..], mime.as_bytes()).unwrap();
                    let response = Response::from_data(content).with_header(header);
                    let _ = request.respond(response);
                }
                Err(_) => {
                    let _ = request.respond(
                        Response::from_string("500 Internal Server Error").with_status_code(500),
                    );
                }
            }
        } else {
            let _ = request.respond(
                Response::from_string("<h1>404 – Nicht gefunden</h1>")
                    .with_header(
                        Header::from_bytes(&b"Content-Type"[..], &b"text/html; charset=utf-8"[..])
                            .unwrap(),
                    )
                    .with_status_code(404),
            );
        }
    }
}

fn get_mime_type(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "application/javascript; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "xml" => "application/xml; charset=utf-8",
        _ => "application/octet-stream",
    }
}
