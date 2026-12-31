use serde_json::Value;

#[derive(Clone, Debug)]
pub struct Torrent {
    pub name: String,
    pub magnet: String,
    pub size: u64,
    pub source: String,
    pub alternate_sources: Vec<String>,
    pub detail_url: Option<String>,
    /// Size of one episode and number of episodes, when `size` is only their
    /// product because the source gave the size of one file of a pack.
    pub estimate: Option<(u64, u32)>,
    /// Page of the release on each source that has one: source and address.
    pub links: Vec<(String, String)>,
    /// Names of the same torrent on other sources. They may tell more, such
    /// as its languages, so filters read them too.
    pub other_names: Vec<String>,
}

impl Torrent {
    /// Every known name of the torrent, for filters.
    pub fn all_names(&self) -> String {
        if shortened(&self.name).is_some() {
            return self.name.clone();
        }
        std::iter::once(&self.name)
            .chain(
                self.other_names
                    .iter()
                    .filter(|name| shortened(name).is_none()),
            )
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(" | ")
    }

    /// Take over the name another source gives this torrent: the one that
    /// tells most is shown, whichever source answered first.
    fn add_name(&mut self, name: String, source: &str) {
        if name == self.name || self.other_names.contains(&name) {
            return;
        }
        let told = |name: &str| Tags::of(name).0.count_ones();
        let better = shortened(&name).is_none()
            && (completes(&self.name, &name)
                || told(&name) > told(&self.name)
                || (told(&name) == told(&self.name) && source == "Nyaa"));
        if better {
            let old = std::mem::replace(&mut self.name, name);
            self.other_names.push(old);
        } else {
            self.other_names.push(name);
        }
    }
}

#[derive(Clone)]
pub struct SourceOutcome {
    pub id: String,
    pub result: Result<Vec<Torrent>, String>,
}
#[derive(Clone)]
pub struct SearchBatch {
    pub results: Vec<Torrent>,
    pub health: std::collections::BTreeMap<String, Option<String>>,
}
/// The part before the ellipsis of a name that a site shortened: a "…" or
/// three or more dots at the end.
pub fn shortened(name: &str) -> Option<&str> {
    let name = name.trim_end();
    if let Some(start) = name.strip_suffix('…') {
        return Some(start.trim_end());
    }
    let start = name.trim_end_matches('.');
    (name.len() - start.len() >= 3).then(|| start.trim_end())
}

/// `other` is the whole of a name that `name` shows only in part.
fn completes(name: &str, other: &str) -> bool {
    match shortened(name) {
        Some(start) => {
            shortened(other).is_none()
                && other.len() > start.len()
                && other
                    .get(..start.len())
                    .is_some_and(|head| head.eq_ignore_ascii_case(start))
        }
        None => false,
    }
}

/// The name in the magnet link, which some sites keep whole when they
/// shorten the shown one.
fn magnet_name(magnet: &str) -> Option<String> {
    let query = magnet.split_once('?')?.1;
    url::form_urlencoded::parse(query.as_bytes())
        .find(|(key, _)| key == "dn")
        .map(|(_, value)| value.trim().to_owned())
}

/// Give a shortened name its whole form from the magnet link, when the link
/// has it.
pub fn complete_name(item: &mut Torrent) {
    if let Some(whole) = magnet_name(&item.magnet)
        && completes(&item.name, &whole)
    {
        item.name = whole;
    }
}

/// Torbox shows the info hash as the name of a magnet without one.
fn name_magnet(item: &mut Torrent) {
    if magnet_name(&item.magnet).is_none_or(|name| name.is_empty())
        && shortened(&item.name).is_none()
    {
        push_name(&mut item.magnet, &item.name);
    }
}

/// The words a name shows for sure: for a shortened one, the last word may be
/// cut, so it does not count.
fn sure_words(name: &str) -> Vec<String> {
    let visible = shortened(name).unwrap_or(name);
    let mut words = visible
        .to_lowercase()
        .split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect::<Vec<_>>();
    if shortened(name).is_some() && visible.ends_with(char::is_alphanumeric) {
        words.pop();
    }
    words
}

pub fn merge_outcomes(outcomes: Vec<SourceOutcome>) -> SearchBatch {
    let mut results: Vec<Torrent> = Vec::new();
    let mut health = std::collections::BTreeMap::new();
    let mut seen = std::collections::HashMap::<String, usize>::new();
    for outcome in outcomes {
        match outcome.result {
            Ok(items) => {
                health.insert(outcome.id, None);
                for mut item in items {
                    let Some(key) = magnet_info_hash(&item.magnet) else {
                        continue;
                    };
                    // Filters read the name, so a shortened one is completed.
                    complete_name(&mut item);
                    name_magnet(&mut item);
                    let link = item
                        .detail_url
                        .clone()
                        .map(|url| (item.source.clone(), url));
                    if let Some(&index) = seen.get(&key) {
                        let existing = &mut results[index];
                        existing.add_name(item.name, &item.source);
                        // Every source keeps its page, whichever answered first.
                        if let Some(link) = link
                            && !existing.links.iter().any(|(source, _)| *source == link.0)
                        {
                            if existing.detail_url.is_none() {
                                existing.detail_url = Some(link.1.clone());
                            }
                            existing.links.push(link);
                        }
                        for source in std::iter::once(item.source).chain(item.alternate_sources) {
                            if source != existing.source
                                && !existing.alternate_sources.contains(&source)
                            {
                                existing.alternate_sources.push(source);
                            }
                        }
                        // A real size replaces an estimate.
                        if existing.size == 0
                            || (existing.estimate.is_some()
                                && item.estimate.is_none()
                                && item.size > 0)
                        {
                            existing.size = item.size;
                            existing.estimate = item.estimate;
                        }
                    } else {
                        seen.insert(key, results.len());
                        item.links.extend(link);
                        results.push(item);
                    }
                }
            }
            Err(error) => {
                health.insert(outcome.id, Some(error));
            }
        }
    }
    SearchBatch { results, health }
}

pub fn format_size(bytes: u64) -> String {
    if bytes == 0 {
        return "—".into();
    }
    let mut value = bytes as f64;
    for unit in ["B", "KB", "MB", "GB", "TB"] {
        if value < 1024.0 || unit == "TB" {
            return format!("{value:.2} {unit}");
        }
        value /= 1024.0;
    }
    unreachable!()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tag {
    Eng,
    Ita,
    Dub,
    Dual,
    /// Not in the name: Torbox already has the torrent.
    Cached,
}

/// Languages found in release names: tag, label, and explanation.
pub const TAGS: [(Tag, &str, &str); 5] = [
    (Tag::Eng, "ENG", "English audio or subtitles"),
    (Tag::Ita, "ITA", "Italian audio or subtitles"),
    (Tag::Dub, "DUB", "Dubbed"),
    (Tag::Dual, "DUAL", "Two audio languages"),
    (Tag::Cached, "CACHED", "Already cached on Torbox"),
];

impl Tag {
    fn bit(self) -> u16 {
        1 << self as u16
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct Tags(u16);

impl Tags {
    pub fn contains(self, tag: Tag) -> bool {
        self.0 & tag.bit() != 0
    }
    pub fn toggle(&mut self, tag: Tag) {
        self.0 ^= tag.bit();
    }
    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Read the tags from a release name. Only whole words count, so "ita" is
    /// not found in "Digital".
    pub fn of(name: &str) -> Self {
        let name = name.to_lowercase();
        let words = name
            .split(|character: char| !character.is_alphanumeric())
            .filter(|word| !word.is_empty());
        let mut tags = Self::default();
        for word in words {
            let found: &[Tag] = match word {
                "eng" | "english" | "engsub" | "engsubs" => &[Tag::Eng],
                "engdub" => &[Tag::Eng, Tag::Dub],
                "ita" | "italian" | "italiano" | "subita" => &[Tag::Ita],
                "dub" | "dubs" | "dubbed" => &[Tag::Dub],
                "dual" | "dualaudio" => &[Tag::Dual],
                _ => &[],
            };
            for tag in found {
                tags.0 |= tag.bit();
            }
        }
        tags
    }
}

/// Narrows the results that are already loaded.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TorrentFilter {
    pub text: String,
    pub tags: Tags,
}

impl TorrentFilter {
    pub fn is_active(&self) -> bool {
        !self.text.trim().is_empty() || !self.tags.is_empty()
    }

    /// Every word and every chosen language tag must be present. `Cached` is
    /// checked by the caller, which knows what Torbox has.
    pub fn matches(&self, name: &str) -> bool {
        // A name that a site shortened may hold any word or tag in the part
        // that is missing, so it is never hidden for lacking one.
        if shortened(name).is_some() {
            return true;
        }
        let lower = name.to_lowercase();
        let wanted = self.tags.0 & !Tag::Cached.bit();
        self.text
            .to_lowercase()
            .split_whitespace()
            .all(|word| lower.contains(word))
            && Tags::of(name).0 & wanted == wanted
    }
}

/// Whether a release name has one of the excluded words, given as one text
/// separated by commas or semicolons. A word counts only whole, so "TS" is not
/// found in "ITS"; an entry of several words must appear in that order.
pub fn has_excluded_word(name: &str, excluded: &str) -> bool {
    let words = |text: &str| {
        let mut joined = String::from(" ");
        for word in text
            .to_lowercase()
            .split(|character: char| !character.is_alphanumeric())
            .filter(|word| !word.is_empty())
        {
            joined.push_str(word);
            joined.push(' ');
        }
        joined
    };
    let name = words(name);
    excluded
        .split([',', ';'])
        .map(words)
        .filter(|entry| !entry.trim().is_empty())
        .any(|entry| name.contains(&entry))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SortColumn {
    Name,
    Size,
    Source,
}

/// Sort the table by one column. Equal entries keep their relative order.
pub fn sort_by(items: &mut [Torrent], column: SortColumn, descending: bool) {
    match column {
        SortColumn::Size => sort_by_size(items, descending),
        SortColumn::Name | SortColumn::Source => {
            let key = |item: &Torrent| match column {
                SortColumn::Source => item.source.to_lowercase(),
                _ => item.name.to_lowercase(),
            };
            if descending {
                items.sort_by_cached_key(|item| std::cmp::Reverse(key(item)));
            } else {
                items.sort_by_cached_key(key);
            }
        }
    }
}

/// Build a magnet that carries the torrent name, so the cloud item is readable
/// before its metadata has been fetched.
pub fn build_magnet(hash: &str, name: &str) -> String {
    let mut magnet = format!("magnet:?xt=urn:btih:{hash}");
    push_name(&mut magnet, name);
    magnet
}

fn push_name(magnet: &mut String, name: &str) {
    if !name.trim().is_empty() {
        magnet.push_str("&dn=");
        for byte in name.trim().bytes() {
            use std::fmt::Write;
            if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
                magnet.push(byte as char);
            } else {
                let _ = write!(magnet, "%{byte:02X}");
            }
        }
    }
}

/// Text of a provider's answer, see `fetch`.
pub(crate) fn fetch_text(
    name: &str,
    request: reqwest::blocking::RequestBuilder,
) -> Result<String, String> {
    fetch(name, request)
}

/// Send a provider request, retrying once after a network or server error.
fn fetch(name: &str, request: reqwest::blocking::RequestBuilder) -> Result<String, String> {
    let mut error = format!("{name} is unavailable");
    for attempt in 0..2 {
        if attempt > 0 {
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
        let copy = request
            .try_clone()
            .ok_or_else(|| format!("{name} is unavailable"))?;
        let Ok(response) = copy.send() else { continue };
        let status = response.status();
        if status.is_success() {
            return response
                .text()
                .map_err(|_| format!("{name} returned an invalid response"));
        }
        error = match status.as_u16() {
            401 => format!("{name} requires an account to search"),
            403 => format!("{name} blocked the request"),
            429 => format!("{name} rate limit reached; try again later"),
            code => format!("{name} returned HTTP {code}"),
        };
        if status.is_client_error() {
            break;
        }
    }
    Err(error)
}

fn fetch_json(name: &str, request: reqwest::blocking::RequestBuilder) -> Result<Value, String> {
    serde_json::from_str(&fetch(name, request)?)
        .map_err(|_| format!("{name} returned an invalid response"))
}

pub fn sort_by_size(items: &mut [Torrent], descending: bool) {
    if descending {
        items.sort_by_key(|item| std::cmp::Reverse(item.size));
    } else {
        items.sort_by_key(|item| item.size);
    }
}

pub fn valid_magnet(input: &str) -> bool {
    magnet_info_hash(input).is_some()
}

/// Return a canonical hexadecimal BTIH from a hex or base32 magnet.
/// Read a torrent file and make sure that it is one.
pub fn read_torrent_file(path: &std::path::Path) -> Result<Vec<u8>, String> {
    const LARGEST: u64 = 25 * 1024 * 1024;
    let name = path
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    let size = std::fs::metadata(path)
        .map_err(|_| format!("Cannot read {name}"))?
        .len();
    let data = if size <= LARGEST {
        std::fs::read(path).map_err(|_| format!("Cannot read {name}"))?
    } else {
        Vec::new()
    };
    if data.first() == Some(&b'd') && data.windows(6).any(|bytes| bytes == b"4:info") {
        Ok(data)
    } else {
        Err(format!("{name} is not a torrent file"))
    }
}

pub fn magnet_info_hash(input: &str) -> Option<String> {
    let url = url::Url::parse(input).ok()?;
    if url.scheme() != "magnet" {
        return None;
    }
    url.query_pairs()
        .filter(|(key, _)| key.eq_ignore_ascii_case("xt"))
        .find_map(|(_, value)| {
            let prefix = value.get(..9)?;
            if !prefix.eq_ignore_ascii_case("urn:btih:") {
                return None;
            }
            let hash = value.get(9..)?;
            if hash.len() == 40 && hash.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                return Some(hash.to_ascii_lowercase());
            }
            if hash.len() != 32 {
                return None;
            }
            let mut output = String::with_capacity(40);
            let mut buffer = 0u32;
            let mut bits = 0u8;
            for byte in hash.bytes() {
                let digit = match byte.to_ascii_uppercase() {
                    b'A'..=b'Z' => byte.to_ascii_uppercase() - b'A',
                    b'2'..=b'7' => byte - b'2' + 26,
                    _ => return None,
                };
                buffer = (buffer << 5) | u32::from(digit);
                bits += 5;
                if bits >= 8 {
                    bits -= 8;
                    let decoded = (buffer >> bits) as u8;
                    use std::fmt::Write;
                    let _ = write!(output, "{decoded:02x}");
                    buffer &= (1u32 << bits) - 1;
                }
            }
            Some(output)
        })
}

pub fn parse_animetosho(value: &Value) -> Result<Vec<Torrent>, String> {
    let values = value.as_array().ok_or("Invalid AnimeTosho response")?;
    Ok(values
        .iter()
        .filter_map(|item| {
            let magnet = item["magnet_uri"].as_str()?;
            if !valid_magnet(magnet) {
                return None;
            }
            Some(Torrent {
                name: item["title"]
                    .as_str()
                    .or_else(|| item["torrent_name"].as_str())?
                    .into(),
                magnet: magnet.into(),
                size: item["total_size"].as_u64().unwrap_or(0),
                source: "AnimeTosho".into(),
                estimate: None,
                links: vec![],
                other_names: vec![],
                alternate_sources: vec![],
                detail_url: item["link"].as_str().map(str::to_owned),
            })
        })
        .collect())
}

pub fn parse_yts(value: &Value) -> Result<Vec<Torrent>, String> {
    let data = value
        .get("data")
        .and_then(Value::as_object)
        .ok_or("Invalid YTS response")?;
    let mut results = Vec::new();
    for movie in data
        .get("movies")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let title = movie["title_long"]
            .as_str()
            .or_else(|| movie["title"].as_str())
            .unwrap_or("Unknown");
        for item in movie["torrents"].as_array().into_iter().flatten() {
            let hash = item["hash"].as_str().unwrap_or("");
            let tags = [item["quality"].as_str(), item["type"].as_str()]
                .into_iter()
                .flatten()
                .filter(|tag| !tag.is_empty())
                .collect::<Vec<_>>()
                .join(" ");
            let name = if tags.is_empty() {
                title.to_owned()
            } else {
                format!("{title} [{tags}]")
            };
            let magnet = build_magnet(hash, &name);
            if !valid_magnet(&magnet) {
                continue;
            }
            results.push(Torrent {
                name,
                magnet,
                size: item["size_bytes"].as_u64().unwrap_or(0),
                source: "YTS".into(),
                estimate: None,
                links: vec![],
                other_names: vec![],
                alternate_sources: vec![],
                detail_url: movie["url"].as_str().map(str::to_owned),
            });
        }
    }
    Ok(results)
}

pub fn parse_eztv(value: &Value) -> Result<Vec<Torrent>, String> {
    let items = value["torrents"]
        .as_array()
        .ok_or("Invalid EZTV response")?;
    Ok(items
        .iter()
        .filter_map(|v| {
            let hash = v["hash"].as_str()?;
            let name = v["title"]
                .as_str()
                .or_else(|| v["filename"].as_str())
                .unwrap_or(hash);
            let magnet = v["magnet_url"]
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| build_magnet(hash, name));
            if !valid_magnet(&magnet) {
                return None;
            }
            Some(Torrent {
                name: name.to_owned(),
                magnet,
                size: v["size_bytes"]
                    .as_u64()
                    .or_else(|| v["size_bytes"].as_str().and_then(|s| s.parse().ok()))
                    .unwrap_or(0),
                source: "EZTV".into(),
                estimate: None,
                links: vec![],
                other_names: vec![],
                alternate_sources: vec![],
                detail_url: v["id"]
                    .as_u64()
                    .map(|id| format!("https://eztvx.to/ep/{id}")),
            })
        })
        .collect())
}

pub fn parse_subsplease(value: &Value) -> Result<Vec<Torrent>, String> {
    // A search without matches answers with an empty list instead of an object.
    if value.as_array().is_some_and(Vec::is_empty) {
        return Ok(vec![]);
    }
    let entries = value.as_object().ok_or("Invalid SubsPlease response")?;
    Ok(entries
        .values()
        .filter_map(|v| {
            let downloads = v["downloads"].as_array()?;
            let selected = ["1080", "720", "480"]
                .iter()
                .find_map(|resolution| {
                    downloads.iter().find(|d| {
                        d["res"].as_str() == Some(*resolution)
                            && d["magnet"].as_str().is_some_and(valid_magnet)
                    })
                })
                .or_else(|| {
                    downloads
                        .iter()
                        .find(|d| d["magnet"].as_str().is_some_and(valid_magnet))
                })?;
            let magnet = selected["magnet"].as_str()?.to_owned();
            let show = v["show"].as_str().unwrap_or("Unknown");
            let mut name = show.to_owned();
            if let Some(ep) = v["episode"].as_str().filter(|s| !s.is_empty()) {
                name.push_str(&format!(" - {ep}"));
            }
            if let Some(res) = selected["res"].as_str().filter(|s| !s.is_empty()) {
                name.push_str(&format!(" [{res}]p"));
            }
            let size = url::Url::parse(&magnet)
                .ok()
                .and_then(|url| {
                    url.query_pairs()
                        .find(|(k, _)| k == "xl")
                        .and_then(|(_, v)| v.parse().ok())
                })
                .unwrap_or(0);
            Some(Torrent {
                name,
                magnet,
                size,
                source: "SubsPlease".into(),
                estimate: None,
                links: vec![],
                other_names: vec![],
                alternate_sources: vec![],
                detail_url: v["page"]
                    .as_str()
                    .filter(|page| {
                        page.bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
                    })
                    .map(|page| format!("https://subsplease.org/shows/{page}/")),
            })
        })
        .collect())
}

pub fn parse_nyaa(xml: &str) -> Result<Vec<Torrent>, String> {
    let document = roxmltree::Document::parse(xml).map_err(|_| "Invalid Nyaa feed")?;
    Ok(document
        .descendants()
        .filter(|n| n.has_tag_name("item"))
        .filter_map(|item| {
            let field = |name: &str| {
                item.children()
                    .find(|node| {
                        node.is_element() && node.tag_name().name().eq_ignore_ascii_case(name)
                    })
                    .and_then(|n| n.text())
                    .unwrap_or("")
            };
            let hash = field("infoHash");
            let magnet = build_magnet(hash, field("title"));
            if !valid_magnet(&magnet) {
                return None;
            }
            let size_text = field("size");
            let mut parts = size_text.split_whitespace();
            let amount = parts
                .next()
                .and_then(|s| s.parse::<f64>().ok())
                .unwrap_or(0.0);
            let factor = match parts.next().unwrap_or("").to_ascii_lowercase().as_str() {
                "kib" | "kb" => 1024.0,
                "mib" | "mb" => 1048576.0,
                "gib" | "gb" => 1073741824.0,
                "tib" | "tb" => 1099511627776.0,
                _ => 1.0,
            };
            Some(Torrent {
                name: field("title").to_owned(),
                magnet,
                size: (amount * factor) as u64,
                source: "Nyaa".into(),
                estimate: None,
                links: vec![],
                other_names: vec![],
                alternate_sources: vec![],
                detail_url: Some(field("guid").to_owned()).filter(|s| !s.is_empty()),
            })
        })
        .collect())
}

pub fn parse_fitgirl(xml: &str) -> Result<Vec<Torrent>, String> {
    let document = roxmltree::Document::parse(xml).map_err(|_| "Invalid FitGirl feed")?;
    Ok(document
        .descendants()
        .filter(|n| n.has_tag_name("item"))
        .filter_map(|item| {
            let title = item
                .children()
                .find(|n| n.has_tag_name("title"))
                .and_then(|n| n.text())
                .unwrap_or("Unknown");
            let content = item
                .descendants()
                .filter_map(|n| n.text())
                .collect::<Vec<_>>()
                .join(" ");
            let start = content.find("magnet:?")?;
            let magnet = content[start..]
                .split(['"', '\'', '<', '>', ' ', '\n', '\r'])
                .next()?
                .replace("&amp;", "&");
            if !valid_magnet(&magnet) {
                return None;
            }
            Some(Torrent {
                name: title.to_owned(),
                magnet,
                size: 0,
                source: "FitGirl".into(),
                estimate: None,
                links: vec![],
                other_names: vec![],
                alternate_sources: vec![],
                detail_url: item
                    .children()
                    .find(|node| node.has_tag_name("link"))
                    .and_then(|node| node.text())
                    .map(str::to_owned),
            })
        })
        .collect())
}

fn search_yts(query: &str, base: &str, custom: bool) -> Result<Vec<Torrent>, String> {
    let client = crate::catalog::http()?;
    let hosts = if custom {
        vec![base]
    } else {
        vec![base, "https://movies-api.accel.li"]
    };
    let mut error = String::from("YTS is unavailable");
    for host in hosts {
        let request = client
            .get(format!("{host}/api/v2/list_movies.json"))
            .query(&[("limit", "50"), ("query_term", query)]);
        match fetch_json("YTS", request).and_then(|value| parse_yts(&value)) {
            Ok(results) => return Ok(results),
            Err(reason) => error = reason,
        }
    }
    Err(error)
}

pub fn parse_apibay(value: &Value) -> Result<Vec<Torrent>, String> {
    let values = value.as_array().ok_or("Invalid TPB response")?;
    Ok(values
        .iter()
        .filter_map(|v| {
            let hash = v["info_hash"].as_str()?;
            let name = v["name"].as_str()?;
            let magnet = build_magnet(hash, name);
            if !valid_magnet(&magnet) || hash.chars().all(|c| c == '0') {
                return None;
            }
            Some(Torrent {
                name: name.into(),
                magnet,
                size: v["size"].as_str().and_then(|s| s.parse().ok()).unwrap_or(0),
                source: "TPB".into(),
                estimate: None,
                links: vec![],
                other_names: vec![],
                alternate_sources: vec![],
                detail_url: v["id"]
                    .as_str()
                    .map(|id| format!("https://thepiratebay.org/torrent/{id}")),
            })
        })
        .collect())
}

/// EZTV only lists a show by IMDb ID; without one it has nothing to search.
fn search_eztv(
    client: &reqwest::blocking::Client,
    base: &str,
    imdb_id: &str,
) -> Result<Vec<Torrent>, String> {
    let digits = imdb_id.trim_start_matches("tt");
    let mut items: Vec<Torrent> = Vec::new();
    for page in 1..=5u64 {
        let request = client.get(format!("{base}/api/get-torrents")).query(&[
            ("limit", "100"),
            ("page", &page.to_string()),
            ("imdb_id", digits),
        ]);
        let value = match fetch_json("EZTV", request) {
            Ok(value) => value,
            // Later pages are optional; keep what was already found.
            Err(_) if page > 1 => break,
            Err(error) => return Err(error),
        };
        let total = value["torrents_count"].as_u64().unwrap_or(0);
        if total > 0 {
            items.extend(parse_eztv(&value)?);
        }
        if page * 100 >= total {
            break;
        }
    }
    for item in &mut items {
        if let Some(url) = &mut item.detail_url {
            *url = url.replacen("https://eztvx.to", base, 1);
        }
    }
    Ok(items)
}

pub fn search(query: &str) -> Result<Vec<Torrent>, String> {
    search_configured(query, &crate::settings::AppSettings::default())
}

pub fn search_configured(
    query: &str,
    settings: &crate::settings::AppSettings,
) -> Result<Vec<Torrent>, String> {
    let batch = search_with_health(query, settings)?;
    if !batch.health.is_empty() && batch.health.values().all(Option::is_some) {
        return Err("Torrent providers are unavailable".into());
    }
    Ok(batch.results)
}

pub fn search_with_health(
    query: &str,
    settings: &crate::settings::AppSettings,
) -> Result<SearchBatch, String> {
    search_with_progress(query, settings, |_| {})
}

/// Report a new merged batch as each enabled provider finishes.
pub fn search_with_progress(
    query: &str,
    settings: &crate::settings::AppSettings,
    on_progress: impl FnMut(SearchBatch),
) -> Result<SearchBatch, String> {
    search_title_with_progress(query, "", || None, || None, Vec::new, settings, on_progress)
}

/// Ask every enabled source once and report how long each one took. EZTV
/// needs an IMDb id, so a known one is used.
pub fn check_providers(
    settings: &crate::settings::AppSettings,
) -> Vec<(String, Result<u64, String>)> {
    let start = std::time::Instant::now();
    let mut found = Vec::<(String, Result<u64, String>)>::new();
    let _ = search_title_with_progress(
        "matrix",
        "",
        || Some("tt0944947".into()),
        || {
            Some(crate::stremio::Target::Movie {
                imdb: "tt0133093".into(),
            })
        },
        Vec::new,
        settings,
        |batch| {
            for (id, error) in batch.health {
                if !found.iter().any(|(known, _)| *known == id) {
                    let time = start.elapsed().as_millis() as u64;
                    found.push((id, error.map_or(Ok(time), Err)));
                }
            }
        },
    );
    found
}

/// Whether a source can have titles of this kind. An empty kind means any.
pub fn source_suits(id: &str, kind: &str) -> bool {
    match kind {
        "Anime" => !matches!(id, "fitgirl" | "eztv"),
        "Series" => !matches!(id, "fitgirl" | "subsplease" | "yts"),
        "Movie" => !matches!(id, "fitgirl" | "subsplease" | "eztv"),
        "Game" => matches!(id, "fitgirl" | "nyaa" | "tpb"),
        // Packs of series and anime, and films.
        _ if matches!(id, "torrentio" | "icv") => matches!(kind, "" | "Anime" | "Series" | "Movie"),
        // The general sites have every kind, anime included.
        _ => true,
    }
}

/// The same settings, with the sources switched off that do not suit the kind.
fn suitable_sources(
    settings: &crate::settings::AppSettings,
    kind: &str,
) -> crate::settings::AppSettings {
    let mut settings = settings.clone();
    for (id, _, _) in crate::settings::PROVIDERS {
        if !source_suits(id, kind) {
            settings
                .providers
                .entry(id.into())
                .or_insert(crate::settings::ProviderSettings {
                    enabled: false,
                    base_url: None,
                })
                .enabled = false;
        }
    }
    settings
}

/// Sources that search the names of single files or the whole network, so a
/// search for a title also finds unrelated releases.
fn loose_source(id: &str) -> bool {
    matches!(
        id,
        "animetosho" | "bitsearch" | "btdigg" | "knaben" | "torrentscsv"
    )
}

/// The query as one segment of an address path.
fn path_segment(query: &str) -> String {
    use std::fmt::Write;
    query
        .trim()
        .bytes()
        .fold(String::new(), |mut output, byte| {
            if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
                output.push(byte as char);
            } else {
                let _ = write!(output, "%{byte:02X}");
            }
            output
        })
}

/// A source whose answer cannot be read fails alone, not the whole search.
fn contained(
    id: &str,
    search: impl FnOnce() -> Result<Vec<Torrent>, String>,
) -> Result<Vec<Torrent>, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(search))
        .unwrap_or_else(|_| Err(format!("{id} failed")))
}

/// Search one of the general sites.
fn search_general(
    client: &reqwest::blocking::Client,
    settings: &crate::settings::AppSettings,
    id: &str,
    query: &str,
    kind: &str,
) -> Result<Vec<Torrent>, String> {
    use crate::sources::*;
    let base = settings.provider_base(id)?;
    let name = crate::settings::PROVIDERS
        .iter()
        .find(|(known, _, _)| *known == id)
        .map_or(id, |(_, name, _)| *name);
    let mut results = match id {
        "knaben" => {
            let request = client.post(format!("{base}/v1")).json(&serde_json::json!({
                "search_type": "100%",
                "search_field": "title",
                "query": query,
                "size": 150,
                "hide_unsafe": true,
                "hide_xxx": true,
            }));
            fetch_json(name, request).and_then(|value| parse_knaben(&value))?
        }
        "torrentscsv" => {
            let request = client
                .get(format!("{base}/service/search"))
                .query(&[("q", query), ("size", "100")]);
            fetch_json(name, request).and_then(|value| parse_torrents_csv(&value))?
        }
        "torrentgalaxy" => {
            let request = client.get(format!(
                "{base}/get-posts/keywords:{}/",
                path_segment(query)
            ));
            parse_torrentgalaxy(&fetch(name, request)?, &base)
        }
        "bitsearch" => {
            let request = client.get(format!("{base}/search")).query(&[("q", query)]);
            parse_bitsearch(&fetch(name, request)?, &base)
        }
        "btdigg" => {
            let request = client
                .get(format!("{base}/search"))
                .header("Accept-Language", "en")
                .query(&[("q", query)]);
            parse_btdigg(&fetch(name, request)?)
        }
        "torrentdownloads" => {
            let request = client
                .get(format!("{base}/rss.xml"))
                .query(&[("type", "search"), ("search", query)]);
            parse_torrentdownloads(&fetch(name, request)?, &base)
        }
        "limetorrents" => {
            let request = client.get(format!("{base}/searchrss/{}/", path_segment(query)));
            parse_limetorrents(&fetch(name, request)?)
        }
        _ => return Err("Unknown provider".into()),
    };
    // Anime are compared with all of their names, by the caller.
    if loose_source(id) && !matches!(kind, "" | "Anime") {
        results.iter_mut().for_each(complete_name);
        results.retain(|item| is_relevant(&item.name, query));
    }
    Ok(results)
}

/// Whether most words of the query occur in a release name.
pub fn is_relevant(name: &str, query: &str) -> bool {
    let words = |text: &str| {
        text.to_lowercase()
            .split(|character: char| !character.is_alphanumeric())
            .filter(|word| !word.is_empty())
            .map(str::to_owned)
            .collect::<std::collections::BTreeSet<_>>()
    };
    if shortened(name).is_some() {
        // The missing words may be in the part that was cut off: one sure
        // word of the query is enough.
        let query = telling(&words(query));
        return sure_words(name).iter().any(|word| query.contains(word));
    }
    let (name, query) = (words(name), words(query));
    let most = |query: &std::collections::BTreeSet<String>| {
        query.intersection(&name).count() * 5 >= query.len() * 3
    };
    most(&query) && most(&telling(&query))
}

/// The words that tell titles apart: without "the", "of" and the like, unless
/// the title has nothing else.
fn telling(words: &std::collections::BTreeSet<String>) -> std::collections::BTreeSet<String> {
    const FILLERS: [&str; 14] = [
        "a", "an", "and", "at", "by", "for", "from", "in", "of", "on", "the", "to", "with", "s",
    ];
    let telling = words
        .iter()
        .filter(|word| !FILLERS.contains(&word.as_str()))
        .cloned()
        .collect::<std::collections::BTreeSet<_>>();
    if telling.is_empty() {
        words.clone()
    } else {
        telling
    }
}

/// Whether a release belongs to an anime with any of these names. Releases
/// also leave out the season or everything after the colon: "Magi - 01".
pub fn is_relevant_anime(name: &str, names: &[String]) -> bool {
    let release = release_title(name);
    let joined = plain_words(name).concat();
    names.iter().any(|title| {
        is_relevant(name, title)
            || season_form(title).is_some_and(|form| is_relevant(name, &form))
            || without_season(title).is_some_and(|short| is_relevant(name, &short))
            || title.split_once(':').is_some_and(|(head, _)| {
                let head = plain_words(head);
                // One word alone also starts the names of other anime.
                match head.len() {
                    0 => false,
                    1 => release == head,
                    _ => release.starts_with(&head),
                }
            })
            // Written without spaces: "KoeNoKatachi720p".
            || Some(plain_words(title).concat())
                .is_some_and(|title| title.chars().count() >= 8 && joined.contains(&title))
    })
}

fn plain_words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Words that follow the title in a release name.
const DETAILS: [&str; 26] = [
    "season",
    "seasons",
    "episode",
    "episodes",
    "ep",
    "latest",
    "complete",
    "collection",
    "batch",
    "series",
    "tv",
    "ova",
    "ovas",
    "bd",
    "bdrip",
    "bdremux",
    "bluray",
    "blu",
    "dvd",
    "dvdrip",
    "web",
    "webrip",
    "dual",
    "multi",
    "uncensored",
    "remux",
];

/// The words of a release name up to its season, episode, year or details.
fn release_title(name: &str) -> Vec<String> {
    let mut rest = name.trim_start();
    // Groups come first, in any kind of brackets.
    while let Some((_, after)) = [('[', ']'), ('(', ')'), ('【', '】')]
        .into_iter()
        .find_map(|(open, close)| rest.strip_prefix(open)?.split_once(close))
    {
        rest = after.trim_start_matches([' ', '_', '-', '.']);
    }
    let rest = rest.split(['[', '(']).next().unwrap_or(rest);
    let words = plain_words(rest);
    // The first word is always part of the title, as in "86 - 12".
    let end = words
        .iter()
        .skip(1)
        .position(|word| {
            let numbered = word
                .trim_start_matches(['s', 'e'])
                .starts_with(|character: char| character.is_ascii_digit());
            numbered || DETAILS.contains(&word.as_str())
        })
        .map_or(words.len(), |at| at + 1);
    words[..end].to_vec()
}

/// The Pirate Bay lists games in the categories 400 to 499.
pub fn keep_category(value: &mut Value, kind: &str) {
    if kind.is_empty() {
        return;
    }
    if let Some(items) = value.as_array_mut() {
        items.retain(|item| {
            let category = item["category"]
                .as_str()
                .and_then(|text| text.parse::<u64>().ok())
                .or_else(|| item["category"].as_u64());
            category.is_none_or(|category| (category / 100 == 4) == (kind == "Game"))
        });
    }
}

/// Sites searched by `search_general`.
const GENERAL_SOURCES: [&str; 7] = [
    "bitsearch",
    "btdigg",
    "knaben",
    "limetorrents",
    "torrentdownloads",
    "torrentgalaxy",
    "torrentscsv",
];

/// Most searches sent to one anime source for a title.
const ANIME_QUERIES: usize = 4;

/// "Title Season 3" as "Title"; `None` when the name has no season.
fn without_season(name: &str) -> Option<String> {
    let form = season_form(name)?;
    let (title, _) = form.rsplit_once(" S")?;
    (!title.trim().is_empty()).then(|| title.trim().to_owned())
}

/// "Title Season 3" and "Title 3rd Season" as release groups write them,
/// "Title S03"; `None` when the name has no season.
pub fn season_form(name: &str) -> Option<String> {
    static SEASON: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?i)\s*\b(?:season\s*(\d{1,2})|(\d{1,2})(?:st|nd|rd|th)\s+season)\b")
            .expect("valid season pattern")
    });
    let found = SEASON.captures(name)?;
    let number = found
        .get(1)
        .or_else(|| found.get(2))?
        .as_str()
        .parse::<u32>()
        .ok()?;
    let form = SEASON
        .replace(name, format!(" S{number:02}"))
        .trim()
        .to_owned();
    (form != name).then_some(form)
}

/// What to search anime sources for: the shown title, its season written
/// as release groups do, and the other names of the anime, without repeats.
pub fn anime_queries(query: &str, names: &[String]) -> Vec<String> {
    let mut queries: Vec<String> = Vec::new();
    let mut add = |name: &str| {
        let name = name.trim();
        if !name.is_empty() && !queries.iter().any(|known| known.eq_ignore_ascii_case(name)) {
            queries.push(name.to_owned());
        }
    };
    add(query);
    if let Some(form) = season_form(query) {
        add(&form);
    }
    for name in names {
        add(name);
        if let Some(form) = season_form(name) {
            add(&form);
        }
    }
    queries.truncate(ANIME_QUERIES);
    queries
}

/// Pages of a source read for one name, after the first answer.
const MORE_PAGES: usize = 5;

/// Run `search` for every query at the same time. The source failed only
/// when all of its queries did; otherwise the answers that arrived are kept.
fn search_each(
    queries: &[String],
    search: impl Fn(&str) -> Result<Vec<Torrent>, String> + Sync,
) -> Result<Vec<Torrent>, String> {
    let search = &search;
    let answers: Vec<_> = std::thread::scope(|scope| {
        let running: Vec<_> = queries
            .iter()
            .map(|query| scope.spawn(move || search(query)))
            .collect();
        running
            .into_iter()
            .map(|answer| {
                answer
                    .join()
                    .unwrap_or_else(|_| Err("The search failed".into()))
            })
            .collect()
    });
    let mut results = Vec::new();
    let mut failed = None;
    let mut answered = false;
    for answer in answers {
        match answer {
            Ok(found) => {
                answered = true;
                results.extend(found);
            }
            Err(error) => failed = failed.or(Some(error)),
        }
    }
    match failed {
        Some(error) if !answered => Err(error),
        _ => Ok(results),
    }
}

/// Search every enabled provider for a title. `imdb_id` is resolved only for
/// the provider that needs it, without delaying the others. `other_names`
/// gives more names of an anime, asked once by the anime sources.
pub fn search_title_with_progress(
    query: &str,
    kind: &str,
    imdb_id: impl Fn() -> Option<String> + Sync,
    target: impl Fn() -> Option<crate::stremio::Target> + Sync,
    other_names: impl Fn() -> Vec<String> + Sync,
    settings: &crate::settings::AppSettings,
    mut on_progress: impl FnMut(SearchBatch),
) -> Result<SearchBatch, String> {
    let settings = &suitable_sources(settings, kind);
    let client = crate::catalog::http()?;
    // The ids are looked up once, by whichever add-on asks first.
    let looked_up = std::sync::OnceLock::new();
    let looked_up = &looked_up;
    let target = &target;
    // Anime are also searched under their other names.
    let named = std::sync::OnceLock::new();
    let names = || named.get_or_init(&other_names).as_slice();
    let anime_queries = || -> Vec<String> {
        if kind == "Anime" {
            anime_queries(query, names())
        } else {
            vec![query.to_owned()]
        }
    };
    let anime_queries = &anime_queries;
    // Loose sources fill their answers with other anime, and the short names
    // of some anime, such as "SnK", are found inside other words.
    let keep_anime = |results: &mut Vec<Torrent>| {
        let mut titles = vec![query.to_owned()];
        titles.extend_from_slice(names());
        results.iter_mut().for_each(complete_name);
        results.retain(|item| is_relevant_anime(&item.name, &titles));
    };
    let keep_anime = &keep_anime;
    let batch = std::thread::scope(|scope| {
        let a = scope.spawn(|| {
            if !settings.provider_enabled("animetosho") {
                return Ok(vec![]);
            }
            let base = settings.provider_base("animetosho")?;
            let mut results = search_each(&anime_queries(), |query| {
                const PAGE: usize = 100;
                let page = |number: usize| {
                    let request = client.get(format!("{base}/json")).query(&[
                        ("only_tor", "1"),
                        ("limit", &PAGE.to_string()),
                        ("q", query),
                        ("page", &number.to_string()),
                    ]);
                    fetch_json("AnimeTosho", request)
                };
                let first = page(1)?;
                let mut full = first.as_array().is_some_and(|items| items.len() >= PAGE);
                let mut found = parse_animetosho(&first)?;
                for number in 2..=MORE_PAGES {
                    if !full || kind != "Anime" {
                        break;
                    }
                    let Ok(next) = page(number) else { break };
                    full = next.as_array().is_some_and(|items| items.len() >= PAGE);
                    found.extend(parse_animetosho(&next).unwrap_or_default());
                }
                Ok(found)
            })?;
            // It also finds words in the names of single files, so other
            // titles would show unrelated anime.
            if kind == "Anime" {
                keep_anime(&mut results);
            } else if !kind.is_empty() {
                results.iter_mut().for_each(complete_name);
                results.retain(|item| is_relevant(&item.name, query));
            }
            Ok(results)
        });
        let b = scope.spawn(|| {
            if !settings.provider_enabled("tpb") {
                return Ok(vec![]);
            }
            let request = client
                .get(format!("{}/q.php", settings.provider_base("tpb")?))
                .query(&[("q", query)]);
            fetch_json("TPB", request).and_then(|mut v| {
                keep_category(&mut v, kind);
                parse_apibay(&v)
            })
        });
        let c = scope.spawn(|| {
            if settings.provider_enabled("yts") {
                search_yts(
                    query,
                    &settings.provider_base("yts")?,
                    settings
                        .providers
                        .get("yts")
                        .and_then(|p| p.base_url.as_deref())
                        .is_some_and(|v| !v.trim().is_empty()),
                )
            } else {
                Ok(vec![])
            }
        });
        let e = scope.spawn(|| {
            if !settings.provider_enabled("subsplease") {
                return Ok(vec![]);
            }
            let request = client
                .get(format!("{}/api/", settings.provider_base("subsplease")?))
                .query(&[("tz", "UTC"), ("f", "search"), ("s", query)]);
            fetch_json("SubsPlease", request).and_then(|v| parse_subsplease(&v))
        });
        let f = scope.spawn(|| {
            if !settings.provider_enabled("nyaa") {
                return Ok(vec![]);
            }
            let base = settings.provider_base("nyaa")?;
            let mut results = search_each(&anime_queries(), |query| {
                const PAGE: usize = 75;
                let request = client.get(format!("{base}/")).query(&[
                    ("page", "rss"),
                    ("q", query),
                    ("c", if kind == "Game" { "6_2" } else { "0_0" }),
                    ("f", "0"),
                ]);
                let mut found = fetch("Nyaa", request).and_then(|v| parse_nyaa(&v))?;
                if kind != "Anime" || found.len() < PAGE {
                    return Ok(found);
                }
                // The feed ends at the newest results; the pages have the
                // others, the most shared first.
                for number in 1..=MORE_PAGES {
                    let request = client.get(format!("{base}/")).query(&[
                        ("q", query),
                        ("c", "0_0"),
                        ("f", "0"),
                        ("s", "seeders"),
                        ("o", "desc"),
                        ("p", &number.to_string()),
                    ]);
                    let Ok(html) = fetch("Nyaa", request) else {
                        break;
                    };
                    let page = crate::sources::parse_nyaa_page(&html, &base);
                    let full = page.len() >= PAGE;
                    found.extend(page);
                    if !full {
                        break;
                    }
                }
                Ok(found)
            })?;
            if kind == "Anime" {
                keep_anime(&mut results);
            }
            Ok(results)
        });
        let g = scope.spawn(|| {
            if !settings.provider_enabled("fitgirl") {
                return Ok(vec![]);
            }
            let base = settings.provider_base("fitgirl")?;
            let mut items = Vec::new();
            for page in 1..=3 {
                let request = client.get(format!("{base}/")).query(&[
                    ("s", query),
                    ("feed", "rss2"),
                    ("paged", &page.to_string()),
                ]);
                match fetch("FitGirl", request) {
                    Ok(xml) => {
                        let count = xml.matches("<item>").count();
                        items.extend(parse_fitgirl(&xml)?);
                        if count < 10 {
                            break;
                        }
                    }
                    Err(error) if page == 1 => return Err(error),
                    Err(_) => break,
                }
            }
            Ok(items)
        });
        let h = scope.spawn(|| {
            if !settings.provider_enabled("eztv") {
                return Ok(vec![]);
            }
            let base = settings.provider_base("eztv")?;
            match imdb_id() {
                Some(id) => search_eztv(&client, &base, &id),
                None => Ok(vec![]),
            }
        });
        let (sender, receiver) = std::sync::mpsc::channel::<SourceOutcome>();
        macro_rules! forward {
            ($id:literal, $handle:expr) => {
                if settings.provider_enabled($id) {
                    let sender = sender.clone();
                    scope.spawn(move || {
                        let result = $handle
                            .join()
                            .unwrap_or_else(|_| Err(format!("{} failed", $id)));
                        let _ = sender.send(SourceOutcome {
                            id: $id.into(),
                            result,
                        });
                    });
                }
            };
        }
        forward!("animetosho", a);
        forward!("tpb", b);
        forward!("yts", c);
        forward!("subsplease", e);
        forward!("nyaa", f);
        forward!("fitgirl", g);
        forward!("eztv", h);
        for (id, name) in [("torrentio", "Torrentio"), ("icv", "Il Corsaro Viola")] {
            if settings.provider_enabled(id) {
                let sender = sender.clone();
                let client = &client;
                scope.spawn(move || {
                    let result = contained(id, || {
                        settings.provider_base(id).and_then(|base| {
                            match looked_up.get_or_init(target) {
                                Some(found) => crate::stremio::search(client, &base, name, found),
                                None => Ok(vec![]),
                            }
                        })
                    });
                    let _ = sender.send(SourceOutcome {
                        id: id.into(),
                        result,
                    });
                });
            }
        }
        for id in GENERAL_SOURCES {
            if settings.provider_enabled(id) {
                let sender = sender.clone();
                let client = &client;
                scope.spawn(move || {
                    let result = contained(id, || {
                        let mut results = search_general(client, settings, id, query, kind)?;
                        if kind == "Anime" {
                            keep_anime(&mut results);
                        }
                        Ok(results)
                    });
                    let _ = sender.send(SourceOutcome {
                        id: id.into(),
                        result,
                    });
                });
            }
        }
        drop(sender);
        let mut outcomes = Vec::new();
        for outcome in receiver {
            outcomes.push(outcome);
            on_progress(merge_outcomes(outcomes.clone()));
        }
        merge_outcomes(outcomes)
    });
    Ok(batch)
}

#[cfg(test)]
mod query_tests {
    use super::search_each;

    #[test]
    fn a_failed_name_keeps_the_results_of_the_others() {
        let queries = ["one".to_owned(), "two".to_owned()];
        let some = search_each(&queries, |query| {
            if query == "one" {
                Err("down".into())
            } else {
                super::parse_nyaa("<rss/>")
            }
        });
        assert!(some.is_ok());
        assert!(search_each(&queries, |_| Err("down".into())).is_err());
    }
}
