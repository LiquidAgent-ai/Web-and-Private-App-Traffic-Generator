use persona_traffic_generator::browser::BrowserManager;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread;
use std::time::Duration;

fn serve_once() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let mut buf = [0u8; 1024];
            let _ = stream.read(&mut buf);
            let body = "<html><head><title>Lab Smoke</title></head><body><h1>ok</h1><a href=\"http://127.0.0.1\">link</a></body></html>";
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = stream.write_all(response.as_bytes());
        }
    });
    format!("http://{addr}/")
}

#[tokio::test]
#[ignore]
async fn headed_chromium_can_open_local_page() {
    let url = serve_once();
    tokio::time::sleep(Duration::from_millis(50)).await;
    let mut browser = BrowserManager::new(15000);
    browser.launch().await.expect("launch chromium");
    let nav = browser.goto(&url).await;
    assert!(nav.error.is_none(), "{nav:?}");
    let title = nav.title.to_lowercase();
    assert!(title.contains("lab smoke") || title.contains("lab"), "{nav:?}");
    let text = browser.page_text_sample(200).await;
    assert!(text.to_lowercase().contains("ok"), "{text}");
    browser.close().await;
}
