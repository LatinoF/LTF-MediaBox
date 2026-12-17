use ltf_mediabox::transfer::{self, Control, State};
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

#[test]
fn queued_transfers_start_in_order_and_skip_paused_ones() {
    transfer::set_max_concurrent(1).unwrap();
    let controls = (0..6).map(|_| Control::default()).collect::<Vec<_>>();
    for control in &controls {
        transfer::enqueue(control);
    }
    controls[2].set(State::Paused);
    let order = Arc::new(Mutex::new(Vec::new()));
    // Start the workers in reverse to prove that thread order is irrelevant.
    let workers = controls
        .iter()
        .cloned()
        .enumerate()
        .rev()
        .map(|(index, control)| {
            let order = order.clone();
            let worker = std::thread::spawn(move || {
                let cancel = control.clone();
                transfer::download_with_resolver(
                    || {
                        order.lock().unwrap().push(index);
                        cancel.set(State::Cancelled);
                        Err("stop".into())
                    },
                    std::env::temp_dir().join(format!("mediabox-order-{index}")),
                    control,
                );
            });
            std::thread::sleep(Duration::from_millis(20));
            worker
        })
        .collect::<Vec<_>>();
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while order.lock().unwrap().len() < 5 && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(*order.lock().unwrap(), vec![0, 1, 3, 4, 5]);
    controls[2].resume();
    assert_eq!(controls[2].state(), State::Queued);
    for worker in workers {
        worker.join().unwrap();
    }
    assert_eq!(order.lock().unwrap().last(), Some(&2));
}
