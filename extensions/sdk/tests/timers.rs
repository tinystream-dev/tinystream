// SPDX-License-Identifier: MPL-2.0

use std::cell::Cell;
use std::time::Duration;

use tinystream::testing::TestHost;
use tinystream::{Extension, Result, Timers, export, timers};

struct Clock {
    ticks: Cell<u32>,
}

#[export]
impl Extension for Clock {
    type Settings = ();

    async fn start(_: ()) -> Result<Self> {
        timers::every("tick", Duration::from_secs(60));
        timers::after("once", Duration::from_secs(90));
        timers::after("broken", Duration::from_secs(10));
        Ok(Self { ticks: Cell::new(0) })
    }
}

#[export]
impl Timers for Clock {
    async fn fired(&self, name: &str) -> Result<()> {
        match name {
            "tick" => self.ticks.set(self.ticks.get() + 1),
            "once" => {
                timers::sleep(Duration::from_secs(5)).await;
                tinystream::info!("once, at {:?}", timers::now());
                timers::cancel("tick");
            },
            _ => tinystream::bail!("no timer called {name}"),
        }
        Ok(())
    }
}

#[tinystream::test]
async fn fires_timers_as_time_passes() -> Result<()> {
    let host = TestHost::<Clock>::new();
    host.start(()).await?;
    assert_eq!(host.timers().len(), 3);

    host.advance(Duration::from_secs(59)).await;
    assert_eq!(host.extension().ticks.get(), 0);
    assert!(host.logged("a timer failed: no timer called broken"));

    host.advance(Duration::from_secs(1)).await;
    assert_eq!(host.extension().ticks.get(), 1);

    // "once" sleeps for 5s after 90s, and cancels "tick", which went off at 60s and 120s.
    host.advance(Duration::from_secs(3600)).await;
    assert_eq!(host.extension().ticks.get(), 1);
    assert!(host.timers().is_empty() && host.logged("once, at"));
    Ok(())
}

#[tinystream::test]
async fn starting_again_stops_timers() -> Result<()> {
    let host = TestHost::<Clock>::new();
    host.start(()).await?;
    timers::after("extra", Duration::from_secs(1));
    host.start(()).await?;
    let names: Vec<String> = host.timers().into_iter().map(|(name, _)| name).collect();
    assert_eq!(names, ["broken", "once", "tick"]);
    Ok(())
}

#[tinystream::test]
async fn sleeps_in_virtual_time() {
    let host = TestHost::<Clock>::new();
    let before = host.now();
    timers::sleep(Duration::from_secs(3600)).await;
    assert_eq!(host.now().duration_since(before).unwrap(), Duration::from_secs(3600));
}
