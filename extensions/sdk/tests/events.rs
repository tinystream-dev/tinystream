// SPDX-License-Identifier: MPL-2.0

use std::cell::{Cell, RefCell};
use std::time::Duration;

use tinystream::__private::{ExportedEvents, Subscription, Window};
use tinystream::events::{Episode, Event, Imported, Request, ScanStarted};
use tinystream::testing::TestHost;
use tinystream::{Events, Extension, Library, Result, User, export};

#[derive(Default)]
struct Watcher {
    seen: RefCell<Vec<String>>,
    failures: Cell<u32>,
}

#[export]
impl Extension for Watcher {
    type Settings = ();

    async fn start(_: ()) -> Result<Self> {
        Ok(Self::default())
    }
}

#[export]
impl Events for Watcher {
    #[batch(by = item, quiet = "5m", at_most = "30m")]
    async fn imported(&self, imports: Vec<Imported>) -> Result<()> {
        let episodes: Vec<String> = imports.iter().flat_map(|i| &i.episodes).map(|e| e.number.to_string()).collect();
        self.seen.borrow_mut().push(format!("{}: {}", imports[0].show, episodes.join(",")));
        Ok(())
    }

    async fn request_created(&self, request: Request) -> Result<()> {
        if self.failures.get() > 0 {
            self.failures.set(self.failures.get() - 1);
            tinystream::bail!("not now");
        }
        self.seen.borrow_mut().push(format!("{} asked for {}", request.user.id(), request.name));
        Ok(())
    }
}

fn imported(item: i64, show: &str, number: u32) -> Event {
    Event::Imported(Imported {
        library: Library::new("Anime"),
        show: show.into(),
        item: Some(item),
        episodes: vec![Episode { season: 1, number }],
    })
}

fn requested(name: &str) -> Event {
    Event::RequestCreated(Request {
        id: 1,
        user: User::from_id(7),
        library: Some(Library::new("Anime")),
        title_id: "1".into(),
        name: name.into(),
        year: None,
        poster: None,
        note: None,
    })
}

async fn started() -> TestHost<Watcher> {
    let host = TestHost::new();
    host.start(()).await.unwrap();
    host
}

fn seen(host: &TestHost<Watcher>) -> Vec<String> {
    host.extension().seen.borrow().clone()
}

const MINUTE: Duration = Duration::from_secs(60);

#[test]
fn subscribes_to_the_methods_it_wrote() {
    let window = Window { by: "item", quiet: 5 * MINUTE, at_most: 30 * MINUTE };
    assert_eq!(
        Watcher::EVENTS,
        [
            Subscription { kind: "imported", batch: Some(window) },
            Subscription { kind: "request-created", batch: None },
        ]
    );
}

#[tinystream::test]
async fn hands_over_events_one_by_one() -> Result<()> {
    let host = started().await;
    host.emit(requested("Frieren")).await?;
    host.emit(Event::ScanStarted(ScanStarted { library: Library::new("Anime") })).await?;
    assert_eq!(seen(&host), ["7 asked for Frieren"]);
    Ok(())
}

#[tinystream::test]
async fn batches_events_until_they_quiet_down() -> Result<()> {
    let host = started().await;
    host.emit(imported(1, "Frieren", 1)).await?;
    host.advance(2 * MINUTE).await;
    host.emit(imported(1, "Frieren", 2)).await?;
    host.emit(imported(2, "Dandadan", 1)).await?;
    host.advance(4 * MINUTE).await;
    assert!(seen(&host).is_empty());

    host.advance(MINUTE).await;
    assert_eq!(seen(&host), ["Frieren: 1,2", "Dandadan: 1"]);
    Ok(())
}

#[tinystream::test]
async fn batches_wait_at_most_so_long() -> Result<()> {
    let host = started().await;
    for number in 1..=10 {
        host.emit(imported(1, "One Piece", number)).await?;
        host.advance(4 * MINUTE).await;
    }
    // The first eight waited for 30 minutes; the last two, for 5 quiet ones.
    host.advance(MINUTE).await;
    assert_eq!(seen(&host), ["One Piece: 1,2,3,4,5,6,7,8", "One Piece: 9,10"]);
    Ok(())
}

#[tinystream::test]
async fn hands_failed_events_over_again() -> Result<()> {
    let host = started().await;
    host.extension().failures.set(2);

    assert_eq!(host.emit(requested("Frieren")).await.unwrap_err().to_string(), "not now");
    host.advance(Duration::from_secs(10)).await;
    assert!(seen(&host).is_empty());
    host.advance(Duration::from_secs(20)).await;
    assert_eq!(seen(&host), ["7 asked for Frieren"]);
    Ok(())
}

#[tinystream::test]
async fn gives_up_after_a_day() -> Result<()> {
    let host = started().await;
    host.extension().failures.set(u32::MAX);

    let _ = host.emit(requested("Frieren")).await;
    host.advance(Duration::from_secs(23 * 3600)).await;
    assert!(host.failed_events().is_empty());
    host.advance(Duration::from_secs(2 * 3600)).await;
    let failed = host.failed_events();
    assert_eq!((failed.len(), failed[0].1.as_str()), (1, "not now"));
    Ok(())
}
