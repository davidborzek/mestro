//! Cover loading: the fetch seam and the pixel work live in
//! `mestro_player::cover`, re-exported here under their historical
//! path; this module adds the production HTTP fetcher (ureq).

pub use mestro_player::cover::{
    cap_size, make_blur, CoverData, CoverFetcher, CoverLanded, CoverSource,
};

/// the production fetcher: a blocking HTTP GET on the runtime's blocking pool
pub struct HttpCovers;

impl CoverFetcher for HttpCovers {
    fn fetch(&self, url: String, landed: CoverLanded) {
        tokio::task::spawn_blocking(move || landed(load_cover(&url)));
    }
}

pub fn load_cover(url: &str) -> Option<CoverData> {
    let resp = crate::http::agent().get(url).call().ok()?;
    let mut buf = Vec::new();
    use std::io::Read;
    resp.into_body().into_reader().read_to_end(&mut buf).ok()?;
    let img = image::load_from_memory(&buf).ok()?.to_rgba8();
    let (width, height) = img.dimensions();
    Some(CoverData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

#[cfg(test)]
mod tests {
    use super::load_cover;
    use std::io::{Cursor, Read, Write};

    fn serve_once(status_line: &'static str, body: Vec<u8>) -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/cover", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0u8; 1024];
            let _ = stream.read(&mut request).unwrap();
            let head = format!(
                "HTTP/1.1 {status_line}\r\nContent-Type: image/png\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            stream.write_all(head.as_bytes()).unwrap();
            stream.write_all(&body).unwrap();
        });
        url
    }

    #[test]
    fn load_cover_decodes_the_fetched_image() {
        let mut png = Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(3, 2, image::Rgba([10, 20, 30, 255]))
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let cover = load_cover(&serve_once("200 OK", png.into_inner())).unwrap();
        assert_eq!((cover.width, cover.height), (3, 2));
        assert_eq!(&cover.rgba[..4], &[10, 20, 30, 255]);
    }

    #[test]
    fn load_cover_gives_none_for_an_error_status_or_a_non_image() {
        assert!(load_cover(&serve_once("404 Not Found", b"nope".to_vec())).is_none());
        assert!(load_cover(&serve_once("200 OK", b"not an image".to_vec())).is_none());
    }
}
