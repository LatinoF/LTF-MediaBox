//! Downloads with several connections, priorities, and continued files. The
//! slots are shared by the whole process, so everything is in one test.

use ltf_mediabox::{
    segments::{self, Parts},
    transfer::{self, Control, State},
};
use std::{
    io::{BufRead, BufReader, Write},
    net::{TcpListener, TcpStream},
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

const MB: usize = 1024 * 1024;

fn content(size: usize) -> Vec<u8> {
    let mut state = 7u32;
    (0..size)
        .map(|_| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 24) as u8
        })
        .collect()
}

#[derive(Default)]
struct Log {
    /// First requested byte and path of every request.
    requests: Mutex<Vec<(usize, String)>>,
    open: AtomicUsize,
    most: AtomicUsize,
}

/// Server with ranges. Each connection gets 128 KB per pause; every
/// fifth one breaks in the middle.
fn serve(data: Arc<Vec<u8>>, breaks: bool, pause: u64) -> (String, Arc<Log>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let log = Arc::new(Log::default());
    let shared = log.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let (data, log) = (data.clone(), shared.clone());
            std::thread::spawn(move || {
                let open = log.open.fetch_add(1, Ordering::SeqCst) + 1;
                log.most.fetch_max(open, Ordering::SeqCst);
                let _ = answer(stream, &data, &log, breaks, pause);
                log.open.fetch_sub(1, Ordering::SeqCst);
            });
        }
    });
    (address, log)
}

fn answer(
    mut stream: TcpStream,
    data: &[u8],
    log: &Log,
    breaks: bool,
    pause: u64,
) -> std::io::Result<()> {
    let mut lines = BufReader::new(stream.try_clone()?).lines();
    let path = lines.next().unwrap()?;
    let mut range = None;
    for line in lines {
        let line = line?.to_ascii_lowercase();
        if line.is_empty() {
            break;
        }
        if let Some(value) = line.strip_prefix("range: bytes=") {
            let (from, to) = value.split_once('-').unwrap();
            range = Some((
                from.parse::<usize>().unwrap(),
                to.parse::<usize>().map_or(data.len(), |to| to + 1),
            ));
        }
    }
    let (from, to) = range.unwrap_or((0, data.len()));
    let count = {
        let mut requests = log.requests.lock().unwrap();
        requests.push((from, path));
        requests.len()
    };
    let head = if range.is_some() {
        format!(
            "206 Partial Content\r\nContent-Range: bytes {from}-{}/{}",
            to - 1,
            data.len()
        )
    } else {
        "200 OK\r\nAccept-Ranges: bytes".into()
    };
    write!(
        stream,
        "HTTP/1.1 {head}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        to - from
    )?;
    let end = if breaks && count.is_multiple_of(5) {
        from + (to - from) / 2
    } else {
        to
    };
    for block in data[from..end].chunks(128 * 1024) {
        stream.write_all(block)?;
        std::thread::sleep(Duration::from_millis(pause));
    }
    Ok(())
}

fn start(
    url: String,
    output: std::path::PathBuf,
    control: &Control,
    size: usize,
) -> std::thread::JoinHandle<()> {
    transfer::enqueue(control);
    let control = control.clone();
    std::thread::spawn(move || {
        transfer::download_with_resolver_and_size(
            || Ok(url.clone()),
            output,
            control,
            Some(size as u64),
        );
    })
}

fn wait(what: &str, done: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(40);
    while !done() {
        assert!(Instant::now() < end, "timed out: {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn large_files_use_many_connections_and_follow_priorities() {
    let size = 40 * MB + 123;
    let data = Arc::new(content(size));
    let folder = tempfile::tempdir().unwrap();

    // Several connections, some of which break.
    let (address, log) = serve(data.clone(), true, 10);
    let output = folder.path().join("big.bin");
    let control = Control::default();
    start(format!("{address}/big"), output.clone(), &control, size)
        .join()
        .unwrap();
    assert_eq!(
        control.state(),
        State::Completed,
        "{:?}",
        control.progress()
    );
    assert!(std::fs::read(&output).unwrap() == *data, "wrong content");
    assert!(log.most.load(Ordering::SeqCst) >= 4);
    assert!(!transfer::partial_path(&output).exists());

    // Pausing keeps the received parts; resuming does not get them again.
    let (address, log) = serve(data.clone(), false, 60);
    let output = folder.path().join("paused.bin");
    let control = Control::default();
    let worker = start(format!("{address}/paused"), output.clone(), &control, size);
    wait("progress", || control.progress().bytes > 15 * MB as u64);
    assert!(control.progress().bytes_per_second > 0.0);
    control.set(State::Paused);
    wait("connections closed", || {
        log.open.load(Ordering::SeqCst) == 0 && control.progress().bytes_per_second == 0.0
    });
    let kept = control.progress().bytes;
    assert_eq!(control.state(), State::Paused);
    // As after a restart of the app.
    control.set(State::Cancelled);
    let partial = transfer::partial_path(&output);
    let copy = folder.path().join("copy");
    std::fs::copy(&partial, &copy).unwrap();
    worker.join().unwrap();
    assert!(!partial.exists());
    std::fs::rename(&copy, &partial).unwrap();
    let before = log.requests.lock().unwrap().len();
    let control = Control::default();
    let worker = start(format!("{address}/paused"), output.clone(), &control, size);
    wait("continued", || {
        control.state() == State::Running && control.progress().bytes > 0
    });
    assert!(control.progress().bytes >= kept, "received parts were lost");
    worker.join().unwrap();
    assert_eq!(
        control.state(),
        State::Completed,
        "{:?}",
        control.progress()
    );
    assert!(std::fs::read(&output).unwrap() == *data, "wrong content");
    assert!(
        log.requests.lock().unwrap()[before..]
            .iter()
            .all(|(from, _)| *from > 0)
    );

    // A download that is moved to the top takes the place of a running one.
    transfer::set_max_concurrent(1).unwrap();
    let controls = [Control::default(), Control::default()];
    let outputs = [
        folder.path().join("low.bin"),
        folder.path().join("high.bin"),
    ];
    let workers = [0, 1].map(|index| {
        start(
            format!("{address}/{index}"),
            outputs[index].clone(),
            &controls[index],
            size,
        )
    });
    wait("first runs", || {
        controls[0].progress().bytes > 5 * MB as u64
    });
    assert_eq!(controls[1].state(), State::Queued);
    transfer::prioritize(&[controls[1].clone(), controls[0].clone()]);
    wait("exchange", || controls[1].state() == State::Running);
    assert_eq!(controls[0].state(), State::Queued);
    for worker in workers {
        worker.join().unwrap();
    }
    for (control, output) in controls.iter().zip(&outputs) {
        assert_eq!(
            control.state(),
            State::Completed,
            "{:?}",
            control.progress()
        );
        assert!(std::fs::read(output).unwrap() == *data, "wrong content");
    }
}

#[test]
fn parts_are_divided_and_remembered() {
    let least = segments::LEAST;
    let mut parts = Parts::new(&[(0, least * 8)]);
    let first = parts.claim().unwrap();
    let second = parts.claim().unwrap();
    assert_eq!(parts.range(first), (0, least * 4));
    assert_eq!(parts.range(second), (least * 4, least * 8));
    parts.advance(first, least * 4);
    parts.advance(second, 10);
    parts.release(second);
    assert_eq!(parts.missing(), [(least * 4 + 10, least * 8)]);
    assert_eq!(parts.claim(), Some(second));

    // The newest whole note counts, also when the last one was cut off.
    let file = tempfile::tempfile().unwrap();
    let total = 1000;
    segments::write_note(&file, total, 1, &[(5, 900)]).unwrap();
    segments::write_note(&file, total, 2, &[(7, 20), (30, 900)]).unwrap();
    assert_eq!(
        segments::read_note(&file, total),
        Some((vec![(7, 20), (30, 900)], 2))
    );
    segments::write_at(&file, b"damaged", total + 40).unwrap();
    assert_eq!(segments::read_note(&file, total), Some((vec![(5, 900)], 1)));
    assert_eq!(segments::read_note(&file, 999), None);
}

#[test]
fn only_torbox_servers_are_used() {
    let servers = ltf_mediabox::cdn::parse_servers(&serde_json::json!({"data": [
        {"domain": "https://nexus.hare.tb-cdn.earth"},
        {"domain": "http://nexus.ceur.tb-cdn.st"},
        {"domain": "https://tb-cdn.example.com"},
        {"domain": 5},
    ]}));
    assert_eq!(servers, ["nexus.hare.tb-cdn.earth"]);
}
