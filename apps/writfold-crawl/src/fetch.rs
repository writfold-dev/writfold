//! What a fetch returns, whatever answers it: the network (`net`) or a world
//! file (`world`). Decisions about a reply (what its status means, whether a
//! stored copy is reused) are `run`'s, through `writfold_core::crawl`.
use writfold_core::crawl::Robots;

/// A response that was read: its status and the few headers a record keeps.
/// Bodies and other headers are never logged.
pub struct Reply {
    pub status: u16,
    pub body: Vec<u8>,
    pub media_type: Option<String>,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
}

/// How one request ended.
pub enum Got {
    Reply(Reply),
    /// `robots.txt` stopped the seed, or an origin a redirect led to.
    Robots(Robots),
    /// The body is over the cap.
    Over,
    /// A redirect named an origin the config does not list.
    Left,
    /// More redirects than the budget allows.
    Hops,
    /// No answer: the reason names a kind of failure, never a value.
    Failed(String),
}

pub trait Fetch {
    /// GET `key`, sending `validator` (a stored copy's etag) when there is one.
    fn get(&self, key: &str, validator: Option<&str>) -> Got;
}
