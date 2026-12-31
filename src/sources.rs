//! Readers for the general torrent sites: their JSON, RSS, or search pages.
//! Pages are read with plain text searches, so a change in a site's layout
//! loses its results instead of failing the whole search.

use crate::torrents::{Torrent, build_magnet, valid_magnet};
use serde_json::Value;

/// Text of an HTML or XML fragment with its entities decoded.
fn unescape(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        output.push_str(&rest[..start]);
        rest = &rest[start..];
        let Some(end) = rest.bytes().take(12).position(|byte| byte == b';') else {
            output.push('&');
            rest = &rest[1..];
            continue;
        };
        let entity = &rest[1..end];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            _ => entity
                .strip_prefix("#x")
                .or_else(|| entity.strip_prefix("#X"))
                .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                .or_else(|| entity.strip_prefix('#').and_then(|n| n.parse().ok()))
                .and_then(char::from_u32),
        };
        match decoded {
            Some(character) => {
                output.push(character);
                rest = &rest[end + 1..];
            }
            None => {
                output.push('&');
                rest = &rest[1..];
            }
        }
    }
    output.push_str(rest);
    output
}

/// Visible text of an HTML fragment, on one line.
fn text_of(html: &str) -> String {
    let mut output = String::new();
    let mut inside = false;
    for character in html.chars() {
        match character {
            '<' => inside = true,
            '>' => inside = false,
            _ if !inside => output.push(character),
            _ => {}
        }
    }
    unescape(&output)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// The text between `start` and the next `end` after it.
fn between<'a>(text: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let from = text.find(start)? + start.len();
    let to = text[from..].find(end)? + from;
    Some(&text[from..to])
}

/// The first 40-character info hash after `marker`.
fn hash_after(text: &str, marker: &str) -> Option<String> {
    let from = text.find(marker)? + marker.len();
    let hash = text.get(from..from + 40)?;
    hash.bytes()
        .all(|byte| byte.is_ascii_hexdigit())
        .then(|| hash.to_ascii_lowercase())
}

/// A size written as "1.4 GB", "4.25 GiB", or "138 MB".
pub fn parse_size(text: &str) -> u64 {
    let text = text.trim().replace(',', ".");
    let split = text
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(text.len());
    let amount = text[..split].parse::<f64>().unwrap_or(0.0);
    let factor = match text[split..].trim().to_ascii_lowercase().as_str() {
        "kb" | "kib" => 1024.0,
        "mb" | "mib" => 1048576.0,
        "gb" | "gib" => 1073741824.0,
        "tb" | "tib" => 1099511627776.0,
        _ => 1.0,
    };
    (amount * factor) as u64
}

fn torrent(
    hash: &str,
    name: &str,
    size: u64,
    source: &str,
    detail: Option<String>,
) -> Option<Torrent> {
    let magnet = build_magnet(hash, name);
    (valid_magnet(&magnet) && !name.is_empty()).then(|| Torrent {
        name: name.to_owned(),
        magnet,
        size,
        source: source.into(),
        estimate: None,
        links: vec![],
        other_names: vec![],
        alternate_sources: vec![],
        detail_url: detail,
    })
}

/// The tracker's own page instead of Knaben's proxy of it, which first asks
/// for a browser check.
fn original_page(url: &str) -> String {
    [
        (
            "https://knaben.xyz/thepiratebay/",
            "https://thepiratebay.org/",
        ),
        ("https://nyaa.iss.ink/", "https://nyaa.si/"),
    ]
    .iter()
    .find_map(|(proxy, original)| {
        url.strip_prefix(proxy)
            .map(|rest| format!("{original}{rest}"))
    })
    .unwrap_or_else(|| url.to_owned())
}

/// Knaben, a search over several trackers.
pub fn parse_knaben(value: &Value) -> Result<Vec<Torrent>, String> {
    let hits = value["hits"].as_array().ok_or("Invalid Knaben response")?;
    Ok(hits
        .iter()
        .filter_map(|hit| {
            torrent(
                hit["hash"].as_str()?,
                hit["title"].as_str()?,
                hit["bytes"].as_u64().unwrap_or(0),
                "Knaben",
                hit["details"].as_str().map(original_page),
            )
        })
        .collect())
}

/// Torrents-CSV, an open database of torrents.
pub fn parse_torrents_csv(value: &Value) -> Result<Vec<Torrent>, String> {
    let items = value["torrents"]
        .as_array()
        .ok_or("Invalid Torrents-CSV response")?;
    Ok(items
        .iter()
        .filter_map(|item| {
            torrent(
                item["infohash"].as_str()?,
                item["name"].as_str()?,
                item["size_bytes"].as_u64().unwrap_or(0),
                "Torrents-CSV",
                None,
            )
        })
        .collect())
}

/// Search page of TorrentGalaxy.
pub fn parse_torrentgalaxy(html: &str, base: &str) -> Vec<Torrent> {
    html.split("class=\"tgxtablerow")
        .skip(1)
        .filter_map(|row| {
            let hash = hash_after(row, "magnet:?xt=urn:btih:")?;
            let link = between(row, "href=\"/post-detail/", "\"")?;
            let name = between(row, "<b>", "</b>").map(text_of)?;
            let size = between(row, "border-radius:4px;\">", "<")
                .map(parse_size)
                .unwrap_or(0);
            torrent(
                &hash,
                &name,
                size,
                "TorrentGalaxy",
                Some(format!("{base}/post-detail/{link}")),
            )
        })
        .collect()
}

/// Search page of BitSearch.
pub fn parse_bitsearch(html: &str, base: &str) -> Vec<Torrent> {
    html.split("torrent-result-card")
        .skip(1)
        .filter_map(|card| {
            let hash = hash_after(card, "urn:btih:")?;
            let id = between(card, "href=\"/torrent/", "\"")?;
            let name = between(card, "data-listed-torrent=", "</a>")
                .and_then(|anchor| anchor.split_once('>'))
                .map(|(_, title)| text_of(title))?;
            // The first download icon marks the size, the second the downloads.
            let size = card
                .find("fa-download\"></i>")
                .and_then(|at| between(&card[at..], "<span>", "</span>"))
                .map(parse_size)
                .unwrap_or(0);
            torrent(
                &hash,
                &name,
                size,
                "BitSearch",
                Some(format!("{base}/torrent/{id}")),
            )
        })
        .collect()
}

/// Search page of BTDigg, a search of the BitTorrent network itself.
pub fn parse_btdigg(html: &str) -> Vec<Torrent> {
    html.split("class=\"one_result\"")
        .skip(1)
        .filter_map(|result| {
            let hash = hash_after(result, "magnet:?xt=urn:btih:")?;
            let name_cell = between(result, "class=\"torrent_name\"", "</a>")?;
            let detail = between(name_cell, "href=\"", "\"").map(str::to_owned);
            let name = name_cell.split_once('>').map(|(_, rest)| rest)?;
            let name = name.split_once('>').map_or(name, |(_, rest)| rest);
            let size = between(result, "class=\"torrent_size\"", "</span>")
                .and_then(|cell| cell.split_once('>'))
                .map(|(_, text)| parse_size(text))
                .unwrap_or(0);
            torrent(&hash, &text_of(name), size, "BTDigg", detail)
        })
        .collect()
}

/// Text of an RSS field, with or without CDATA.
fn field(item: &str, name: &str) -> String {
    let value = between(item, &format!("<{name}>"), &format!("</{name}>")).unwrap_or("");
    let value = value
        .trim()
        .strip_prefix("<![CDATA[")
        .and_then(|inner| inner.strip_suffix("]]>"))
        .unwrap_or(value);
    unescape(value.trim())
}

/// Search page of Nyaa, which unlike its feed goes past the first results.
pub fn parse_nyaa_page(html: &str, base: &str) -> Vec<Torrent> {
    html.split("<tr class=")
        .skip(1)
        .filter_map(|row| {
            let hash = hash_after(row, "urn:btih:")?;
            // The link to the comments comes before the one with the name.
            let link = row
                .split("<a href=\"/view/")
                .skip(1)
                .find(|link| !between(link, "", "\"").is_some_and(|id| id.contains('#')))?;
            let id = between(link, "", "\"")?;
            let name = unescape(between(link, "title=\"", "\"")?);
            let size = row
                .split("<td class=\"text-center\">")
                .skip(1)
                .filter_map(|cell| cell.split("</td>").next())
                .map(|cell| parse_size(&text_of(cell)))
                .find(|size| *size > 0)
                .unwrap_or(0);
            torrent(
                &hash,
                &name,
                size,
                "Nyaa",
                Some(format!("{base}/view/{id}")),
            )
        })
        .collect()
}

/// Search feed of TorrentDownloads.
pub fn parse_torrentdownloads(xml: &str, base: &str) -> Vec<Torrent> {
    xml.split("<item>")
        .skip(1)
        .filter_map(|item| {
            let hash = field(item, "info_hash");
            let link = field(item, "link");
            let detail = (!link.is_empty()).then(|| {
                if link.starts_with("http") {
                    link
                } else {
                    format!("{base}{link}")
                }
            });
            torrent(
                &hash,
                &field(item, "title"),
                field(item, "size").parse().unwrap_or(0),
                "TorrentDownloads",
                detail,
            )
        })
        .collect()
}

/// Search feed of LimeTorrents; the info hash is in the torrent file link.
pub fn parse_limetorrents(xml: &str) -> Vec<Torrent> {
    xml.split("<item>")
        .skip(1)
        .filter_map(|item| {
            let hash = hash_after(item, "/torrent/")?;
            let link = field(item, "link");
            torrent(
                &hash,
                &field(item, "title"),
                field(item, "size").parse().unwrap_or(0),
                "LimeTorrents",
                Some(link.replace(' ', "%20")).filter(|link| !link.is_empty()),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::unescape;

    #[test]
    fn entities_next_to_wide_characters_are_read() {
        assert_eq!(unescape("A &amp; B"), "A & B");
        // The twelfth byte after the ampersand is inside a character.
        assert_eq!(unescape("Q&A Frieren\u{fe31}x"), "Q&A Frieren\u{fe31}x");
        for lead in 0..14 {
            let text = format!("&{}\u{fe31}\u{fe31}\u{fe31}\u{fe31}", "a".repeat(lead));
            assert_eq!(unescape(&text), text);
        }
    }
}
