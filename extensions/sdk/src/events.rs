// SPDX-License-Identifier: MPL-2.0

//! Things that happen in tinystream, which an extension hears about by implementing [`Events`].

use tinystream_ext_protocol::manifest::EventKind;

use crate::{Extension, Library, Result, User};

/// Hears about things that happen in tinystream. Mark the impl with
/// [`#[export]`](crate::export), and write the methods for the events the extension cares about:
/// it only subscribes to those, and the admin approves each kind at install.
///
/// Events wait in a queue that outlives restarts, so none are lost while the extension isn't
/// running. They come one by one, in the order they happened, unless a method is marked with
/// `#[batch(by = …, quiet = …, at_most = …)]`: then it takes a `Vec` of them, which come together
/// once none came for `quiet`, or the first has waited `at_most`, for each value of the field
/// `by`.
///
/// ```ignore
/// #[export]
/// impl Events for Bot {
///     #[batch(by = item, quiet = "5m", at_most = "30m")]
///     async fn imported(&self, imports: Vec<Imported>) -> Result<()> {
///         // Every episode of a show brought in at once, in one message.
///         Ok(())
///     }
///
///     async fn request_created(&self, request: Request) -> Result<()> {
///         Ok(())
///     }
/// }
/// ```
///
/// An error hands the same events again later, waiting longer each time, while others go on. Once
/// they've failed for 24 hours, they go on the failed list on the extension's admin page.
#[allow(async_fn_in_trait)]
pub trait Events: Extension + crate::__private::ExportedEvents {
    /// New episodes or a movie were brought into a library. It can be batched by `library`,
    /// `show` or `item`.
    async fn imported(&self, imported: Imported) -> Result<()> {
        let _ = imported;
        Ok(())
    }

    /// It can be batched by `library`.
    async fn scan_started(&self, scan: ScanStarted) -> Result<()> {
        let _ = scan;
        Ok(())
    }

    /// It can be batched by `library`.
    async fn scan_finished(&self, scan: ScanFinished) -> Result<()> {
        let _ = scan;
        Ok(())
    }

    /// Someone asked for a show or movie. It can be batched by `library` or `user`.
    async fn request_created(&self, request: Request) -> Result<()> {
        let _ = request;
        Ok(())
    }

    /// It can be batched by `library` or `user`.
    async fn request_approved(&self, request: Request) -> Result<()> {
        let _ = request;
        Ok(())
    }

    /// It can be batched by `library` or `user`.
    async fn request_declined(&self, request: Request) -> Result<()> {
        let _ = request;
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Imported(Imported),
    ScanStarted(ScanStarted),
    ScanFinished(ScanFinished),
    RequestCreated(Request),
    RequestApproved(Request),
    RequestDeclined(Request),
}

impl Event {
    /// The kind of event, as manifests write it, like `request-created`.
    pub fn kind(&self) -> &'static str {
        match self {
            Event::Imported(_) => EventKind::Imported,
            Event::ScanStarted(_) => EventKind::ScanStarted,
            Event::ScanFinished(_) => EventKind::ScanFinished,
            Event::RequestCreated(_) => EventKind::RequestCreated,
            Event::RequestApproved(_) => EventKind::RequestApproved,
            Event::RequestDeclined(_) => EventKind::RequestDeclined,
        }
        .as_str()
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn batch_key(&self, by: tinystream_ext_protocol::manifest::BatchBy) -> Result<String> {
        use serde_json::json;
        use tinystream_ext_protocol::manifest::BatchBy;

        let value = match (self, by) {
            (Event::Imported(i), BatchBy::Library) => json!(i.library.name()),
            (Event::Imported(i), BatchBy::Show) => json!(i.show),
            (Event::Imported(i), BatchBy::Item) => json!(i.item),
            (Event::ScanStarted(s), BatchBy::Library) => json!(s.library.name()),
            (Event::ScanFinished(s), BatchBy::Library) => json!(s.library.name()),
            (Event::RequestCreated(r) | Event::RequestApproved(r) | Event::RequestDeclined(r), BatchBy::Library) => {
                json!(r.library.as_ref().map(Library::name))
            },
            (Event::RequestCreated(r) | Event::RequestApproved(r) | Event::RequestDeclined(r), BatchBy::User) => {
                json!(r.user.id())
            },
            _ => crate::bail!("{} events cannot be batched by {}", self.kind(), by.as_str()),
        };
        Ok(by.key(self.kind(), &value))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Episode {
    pub season: u32,
    pub number: u32,
}

impl Episode {
    /// Says which episodes these are as tinystream's notifications do: `S01E03`, `S01E03–E05` for
    /// a run in one season, or `4 episodes`.
    pub fn label(episodes: &[Episode]) -> String {
        let mut episodes: Vec<(u32, u32)> = episodes.iter().map(|e| (e.season, e.number)).collect();
        episodes.sort();
        episodes.dedup();

        match episodes.as_slice() {
            [] => String::new(),
            [(season, number)] => format!("S{season:02}E{number:02}"),
            [(season, first), .., (last_season, last)]
                if season == last_season && (last - first) as usize == episodes.len() - 1 =>
            {
                format!("S{season:02}E{first:02}–E{last:02}")
            },
            _ => format!("{} episodes", episodes.len()),
        }
    }
}

/// New episodes or a movie were brought into a library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Imported {
    pub library: Library,
    pub show: String,
    /// The show or movie, when the library has it yet.
    pub item: Option<i64>,
    pub episodes: Vec<Episode>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanStarted {
    pub library: Library,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanFinished {
    pub library: Library,
    pub titles: u64,
    pub videos: u64,
    pub skipped: u64,
}

/// A show or movie someone asked for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub id: i64,
    pub user: User,
    pub library: Option<Library>,
    /// The title's ID at the library's provider.
    pub title_id: String,
    pub name: String,
    pub year: Option<i32>,
    pub poster: Option<String>,
    pub note: Option<String>,
}
