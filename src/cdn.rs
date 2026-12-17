//! Finds the fastest Torbox server. A download link names one server, but some
//! of the other Torbox networks deliver the same link, often much faster. They
//! are measured by the connections of running downloads, without extra traffic.

use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

/// How long a measured speed counts.
const FRESH: Duration = Duration::from_secs(15 * 60);
/// Name under which the server chosen by Torbox is remembered.
const ASSIGNED: &str = "assigned";

static SPEEDS: Mutex<Option<HashMap<String, (f64, Instant)>>> = Mutex::new(None);

#[derive(Default)]
struct Found {
    hosts: Vec<String>,
    /// When the search may be repeated.
    next: Option<Instant>,
}

static FOUND: Mutex<Found> = Mutex::new(Found {
    hosts: Vec::new(),
    next: None,
});

fn record(name: &str, speed: f64) {
    if let Ok(mut speeds) = SPEEDS.lock() {
        let entry = speeds
            .get_or_insert_default()
            .entry(name.to_owned())
            .or_insert((speed, Instant::now()));
        *entry = (f64::midpoint(entry.0, speed), Instant::now());
    }
}

fn speed(name: &str) -> Option<f64> {
    SPEEDS
        .lock()
        .ok()?
        .as_ref()?
        .get(name)
        .filter(|(_, time)| time.elapsed() < FRESH)
        .map(|(speed, _)| *speed)
}

fn is_torbox(host: &str) -> bool {
    host.split('.')
        .rev()
        .nth(1)
        .is_some_and(|name| name == "tb-cdn")
}

/// Servers of the list that Torbox publishes for speed tests.
pub fn parse_servers(value: &serde_json::Value) -> Vec<String> {
    value["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|server| url::Url::parse(server["domain"].as_str()?).ok())
        .filter(|address| address.scheme() == "https")
        .filter_map(|address| address.host_str().map(str::to_owned))
        .filter(|host| is_torbox(host))
        .collect()
}

fn with_host(link: &str, host: &str) -> Option<String> {
    let mut address = url::Url::parse(link).ok()?;
    if !is_torbox(address.host_str()?) || address.host_str() == Some(host) {
        return None;
    }
    address.set_host(Some(host)).ok()?;
    Some(address.into())
}

/// Look in the background for servers that deliver this link as well.
pub fn search(link: &str, size: u64) {
    if !url::Url::parse(link).is_ok_and(|address| address.host_str().is_some_and(is_torbox)) {
        return;
    }
    {
        let Ok(mut found) = FOUND.lock() else { return };
        if found.next.is_some_and(|next| next > Instant::now()) {
            return;
        }
        found.next = Some(Instant::now() + Duration::from_secs(10 * 60));
    }
    let link = link.to_owned();
    std::thread::spawn(move || {
        let Some(servers) = servers() else { return };
        let hosts = std::thread::scope(|scope| {
            servers
                .iter()
                .map(|host| {
                    let link = &link;
                    scope.spawn(move || delivers(&with_host(link, host)?, size).then_some(host))
                })
                .collect::<Vec<_>>()
                .into_iter()
                .filter_map(|task| task.join().ok().flatten().cloned())
                .collect::<Vec<_>>()
        });
        if let Ok(mut found) = FOUND.lock()
            && !hosts.is_empty()
        {
            found.hosts = hosts;
            found.next = Some(Instant::now() + Duration::from_secs(6 * 3600));
        }
    });
}

fn servers() -> Option<Vec<String>> {
    let value = crate::catalog::http()
        .ok()?
        .get("https://api.torbox.app/v1/api/speedtest")
        .send()
        .ok()?
        .json()
        .ok()?;
    Some(parse_servers(&value))
}

fn delivers(link: &str, size: u64) -> bool {
    let response = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(6))
        .build()
        .and_then(|client| {
            client
                .get(link)
                .header(reqwest::header::RANGE, "bytes=0-0")
                .send()
        });
    response.is_ok_and(|response| {
        response.status() == reqwest::StatusCode::PARTIAL_CONTENT
            && response
                .headers()
                .get(reqwest::header::CONTENT_RANGE)
                .and_then(|range| range.to_str().ok())
                .and_then(crate::transfer::parse_content_range)
                .is_some_and(|(_, _, total)| total == Some(size))
    })
}

struct Source {
    /// Name under which the speed is remembered.
    name: String,
    link: String,
    connections: usize,
    usable: bool,
}

/// Servers for one file and the connections to each of them.
pub struct Sources(Mutex<Vec<Source>>);

impl Sources {
    pub fn new(link: &str) -> Self {
        let sources = Self(Mutex::new(vec![Source {
            name: ASSIGNED.into(),
            link: link.to_owned(),
            connections: 0,
            usable: true,
        }]));
        sources.refresh();
        sources
    }

    /// Include servers found since the download started.
    pub fn refresh(&self) {
        let (Ok(found), Ok(mut list)) = (FOUND.lock(), self.0.lock()) else {
            return;
        };
        for host in &found.hosts {
            if !list.iter().any(|source| source.name == *host)
                && let Some(link) = with_host(&list[0].link, host)
            {
                list.push(Source {
                    name: host.clone(),
                    link,
                    connections: 0,
                    usable: true,
                });
            }
        }
    }

    /// Fastest known server for the first request.
    pub fn first(&self) -> usize {
        let Ok(mut list) = self.0.lock() else {
            return 0;
        };
        let best = best(&list).map_or(0, |(index, _)| index);
        list[best].connections += 1;
        best
    }

    /// Server for a new connection: one that was not measured yet, otherwise
    /// the fastest.
    pub fn connect(&self) -> usize {
        let Ok(mut list) = self.0.lock() else {
            return 0;
        };
        let index = unknown(&list)
            .or_else(|| best(&list).map(|(index, _)| index))
            .unwrap_or(0);
        list[index].connections += 1;
        index
    }

    pub fn link(&self, index: usize) -> String {
        self.0
            .lock()
            .map(|list| list[index].link.clone())
            .unwrap_or_default()
    }

    pub fn disconnect(&self, index: usize) {
        if let Ok(mut list) = self.0.lock() {
            list[index].connections = list[index].connections.saturating_sub(1);
        }
    }

    /// Do not use a server for this file again. The assigned one always stays.
    pub fn reject(&self, index: usize) {
        if index > 0
            && let Ok(mut list) = self.0.lock()
        {
            list[index].usable = false;
        }
    }

    /// Remember the speed of a connection and tell whether it should move to
    /// another server.
    pub fn measured(&self, index: usize, bytes_per_second: f64) -> bool {
        let Ok(list) = self.0.lock() else {
            return false;
        };
        record(&list[index].name, bytes_per_second);
        (list[index].connections > 2 && unknown(&list).is_some())
            || best(&list)
                .is_some_and(|(other, speed)| other != index && speed > bytes_per_second * 1.7)
    }
}

fn unknown(list: &[Source]) -> Option<usize> {
    list.iter()
        .position(|source| source.usable && source.connections < 2 && speed(&source.name).is_none())
}

fn best(list: &[Source]) -> Option<(usize, f64)> {
    list.iter()
        .enumerate()
        .filter(|(_, source)| source.usable)
        .filter_map(|(index, source)| Some((index, speed(&source.name)?)))
        .max_by(|left, right| left.1.total_cmp(&right.1))
}
