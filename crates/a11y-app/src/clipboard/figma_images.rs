//! Fetch images addressed by the signed asset links in Figma clipboard HTML.

use crate::{app::App, canvas::interact};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
    sync::{
        mpsc::{self, Receiver, TryRecvError},
        Mutex,
    },
    time::{Duration, Instant},
};
use url::Url;

const MAX_IMAGE_BYTES: u64 = 32 * 1024 * 1024;
const MAX_IMAGES: usize = 256;
const DOWNLOAD_WORKERS: usize = 4;
const TIME_BUDGET: Duration = Duration::from_secs(60);

#[derive(Deserialize)]
struct Metadata {
    #[serde(rename = "imageHashes")]
    image_hashes: BTreeMap<String, String>,
}

pub(crate) struct Downloads {
    results: Receiver<(String, Vec<u8>)>,
    hashes: BTreeSet<String>,
    pending: BTreeMap<String, Url>,
}

fn image_url(value: &str) -> Option<Url> {
    let url = Url::parse(value).ok()?;
    if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() || url.port().is_some() || url.fragment().is_some() {
        return None;
    }
    let prefix = match url.host_str()? {
        "blobs.figma.com" => "/blobs/",
        "s3-alpha-sig.figma.com" => "/img/",
        _ => return None,
    };
    (url.path().starts_with(prefix) && url.query().is_some()).then_some(url)
}

fn metadata(html: &str) -> Option<Metadata> {
    let (_, payload) = html.split_once("<!--(figmeta)")?;
    let (payload, _) = payload.split_once("(/figmeta)-->")?;
    let bytes = STANDARD.decode(payload.trim()).ok()?;
    serde_json::from_slice(&bytes).ok()
}

pub(super) fn start(app: &mut App, html: &str, hashes: Vec<String>) {
    if hashes.is_empty() {
        return;
    }
    let urls: BTreeMap<_, _> = metadata(html)
        .into_iter()
        .flat_map(|meta| meta.image_hashes)
        .filter(|(hash, _)| hashes.binary_search(hash).is_ok())
        .filter_map(|(hash, value)| image_url(&value).map(|url| (hash, url)))
        .collect();
    if let Some(active) = &mut app.figma_image_downloads {
        active.hashes.extend(hashes);
        active.pending.extend(urls);
        return;
    }
    if urls.is_empty() {
        app.show_toast("Some Figma images are unavailable. Open a local .fig copy to import the source images.", false);
        return;
    }
    let mut pending = urls;
    let results = start_batch(&mut pending);
    app.figma_image_downloads = Some(Downloads { results, hashes: hashes.into_iter().collect(), pending });
    app.show_toast("Downloading Figma images…", false);
}

fn start_batch(pending: &mut BTreeMap<String, Url>) -> Receiver<(String, Vec<u8>)> {
    let urls: Vec<_> = (0..MAX_IMAGES).map_while(|_| pending.pop_first()).collect();
    let (tx, results) = mpsc::sync_channel(2);
    std::thread::spawn(move || {
        let started = Instant::now();
        let workers = urls.len().min(DOWNLOAD_WORKERS);
        let urls = Mutex::new(urls.into_iter());
        std::thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| {
                    let agent = ureq::AgentBuilder::new().redirects(0).timeout(Duration::from_secs(8)).build();
                    while started.elapsed() < TIME_BUDGET {
                        let next = urls.lock().unwrap().next();
                        let Some((hash, url)) = next else { break };
                        if let Some(bytes) = download(&agent, url) {
                            if tx.send((hash, bytes)).is_err() {
                                break;
                            }
                        }
                    }
                });
            }
        });
    });
    results
}

fn download(agent: &ureq::Agent, url: Url) -> Option<Vec<u8>> {
    let response = agent.get(url.as_str()).call().ok()?;
    if response.status() != 200 {
        return None;
    }
    let mut bytes = Vec::new();
    response.into_reader().take(MAX_IMAGE_BYTES + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > MAX_IMAGE_BYTES {
        return None;
    }
    interact::prepare_image(bytes).ok().map(|(bytes, _, _)| bytes)
}

pub(crate) fn poll(app: &mut App, ctx: &egui::Context) {
    let Some(mut downloads) = app.figma_image_downloads.take() else { return };
    if app.read_only() {
        return;
    }
    let mut changed = false;
    loop {
        match downloads.results.try_recv() {
            Ok((hash, bytes)) => {
                if let std::collections::btree_map::Entry::Vacant(entry) = app.doc.images.entry(hash) {
                    entry.insert(bytes);
                    changed = true;
                }
            }
            Err(TryRecvError::Disconnected) => {
                downloads.pending.retain(|hash, _| !app.doc.images.contains_key(hash));
                if !downloads.pending.is_empty() {
                    downloads.results = start_batch(&mut downloads.pending);
                    app.figma_image_downloads = Some(downloads);
                    ctx.request_repaint_after(Duration::from_millis(100));
                    break;
                }
                let missing = downloads.hashes.iter().filter(|hash| !app.doc.images.contains_key(*hash)).count();
                if missing > 0 {
                    app.show_toast(format!("{missing} Figma image(s) unavailable. Open a local .fig copy to import them."), false);
                } else {
                    app.show_toast("Figma images loaded", false);
                }
                break;
            }
            Err(TryRecvError::Empty) => {
                app.figma_image_downloads = Some(downloads);
                ctx.request_repaint_after(Duration::from_millis(100));
                break;
            }
        }
    }
    if changed {
        app.changed();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn figma_paste_queues_images_from_a_second_copy() {
        let mut doc = a11y_doc::Document::new("Target");
        doc.add_page("Canvas");
        let mut app = App::new(doc);
        let (_sender, results) = mpsc::sync_channel(1);
        app.figma_image_downloads = Some(Downloads { results, hashes: BTreeSet::from(["first".into()]), pending: BTreeMap::new() });
        let payload = STANDARD.encode(r#"{"imageHashes":{"next":"https://blobs.figma.com/blobs/next?signature=test"}}"#);
        start(&mut app, &format!("<!--(figmeta){payload}(/figmeta)-->"), vec!["next".into()]);
        let active = app.figma_image_downloads.as_ref().unwrap();
        assert!(active.hashes.contains("first") && active.hashes.contains("next"));
        assert!(active.pending.contains_key("next"));
    }

    #[test]
    fn reads_image_links_from_clipboard_metadata() {
        let hash = "0123456789abcdef0123456789abcdef01234567";
        let url = "https://blobs.figma.com/blobs/example?signature=test";
        let payload = STANDARD.encode(format!(r#"{{"imageHashes":{{"{hash}":"{url}"}}}}"#));
        let html = format!(r#"<span data-metadata="<!--(figmeta){payload}(/figmeta)-->"></span>"#);
        let meta = metadata(&html).unwrap();
        assert_eq!(meta.image_hashes.get(hash).map(String::as_str), Some(url));
        assert!(metadata("<!--(figmeta)%%%(/figmeta)-->").is_none());
    }

    #[test]
    fn only_accepts_signed_https_figma_image_endpoints() {
        assert!(image_url("https://blobs.figma.com/blobs/example?signature=test").is_some());
        assert!(image_url("https://s3-alpha-sig.figma.com/img/example?signature=test").is_some());
        for url in [
            "http://blobs.figma.com/blobs/example?signature=test",
            "https://blobs.figma.com.example.net/blobs/example?signature=test",
            "https://blobs.figma.com:8080/blobs/example?signature=test",
            "https://user@blobs.figma.com/blobs/example?signature=test",
            "https://blobs.figma.com/other/example?signature=test",
            "https://blobs.figma.com/blobs/example",
        ] {
            assert!(image_url(url).is_none(), "{url}");
        }
    }
}
