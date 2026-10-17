use std::time::{Duration, Instant};

use ss_engine::{EventInput, Input, InputOptions};

fn main() {
    let secs: u64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(20);
    let mut gilrs = ss_pad::open().expect("gilrs");
    for (id, g) in gilrs.gamepads() {
        println!("pad {} name={:?} uuid={:?} mapping={:?} power={:?}", usize::from(id), g.name(), g.uuid(), g.mapping_source(), g.power_info());
    }
    let mut input = EventInput::new(InputOptions::default());
    let (start, mut last) = (Instant::now(), Instant::now());
    while start.elapsed() < Duration::from_secs(secs) {
        while let Some(e) = gilrs.next_event() {
            println!("{:>6} ms  pad {}  {:?}", start.elapsed().as_millis(), usize::from(e.id), e.event);
            for ev in ss_pad::translate(usize::from(e.id) as u32, e.event.into()) {
                input.push(ev);
            }
        }
        if last.elapsed() > Duration::from_millis(1000) {
            last = Instant::now();
            println!("state {:?}", input.poll().pads);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}
