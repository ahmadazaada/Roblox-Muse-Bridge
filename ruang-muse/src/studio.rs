use crate::store::Result;
use quick_xml::{Reader, events::Event};
use std::time::Duration;

const ERROR: &str = "Google Trends tidak tersedia. Coba lagi nanti.";

fn parse(feed: &str) -> Result<Vec<String>> {
    let mut reader = Reader::from_str(feed);
    let mut in_item = false;
    let mut result = Vec::new();
    loop {
        match reader.read_event().map_err(|_| ERROR)? {
            Event::Start(element) if element.name().as_ref() == "item" => in_item = true,
            Event::End(element) if element.name().as_ref() == "item" => in_item = false,
            Event::Start(element) if in_item && element.name().as_ref() == "title" => {
                let raw = reader.read_text(element.name()).map_err(|_| ERROR)?;
                let title = quick_xml::escape::unescape(&raw).map_err(|_| ERROR)?;
                if !title.trim().is_empty() && title.chars().count() <= 180 {
                    result.push(title.trim().to_owned());
                }
                if result.len() == 40 {
                    break;
                }
            }
            Event::DocType(_) => return Err(ERROR),
            Event::Eof => break,
            _ => {}
        }
    }
    if result.is_empty() {
        return Err(ERROR);
    }
    Ok(result)
}

pub async fn trends() -> Result<Vec<String>> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(12))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|_| ERROR)?;
    let mut response = client
        .get("https://trends.google.com/trending/rss?geo=ID")
        .send()
        .await
        .map_err(|_| ERROR)?;
    if !response.status().is_success() {
        return Err(ERROR);
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| ERROR)? {
        if bytes.len() + chunk.len() > 1_048_576 {
            return Err(ERROR);
        }
        bytes.extend_from_slice(&chunk);
    }
    parse(std::str::from_utf8(&bytes).map_err(|_| ERROR)?)
}

#[test]
fn extracts_only_topic_titles() {
    let items=parse("<rss><channel><title>feed</title><item><title>Riset &amp; data</title><news><ht:title>Headline</ht:title></news></item></channel></rss>").unwrap();
    assert_eq!(items, ["Riset & data"]);
    assert!(parse("<html/>").is_err());
}
