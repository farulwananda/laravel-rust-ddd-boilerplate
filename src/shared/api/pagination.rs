use laravel::pagination::Paginator;
use laravel::prelude::*;
use serde::Serialize;

use super::envelope::{Envelope, MESSAGE_OK, PageMeta};

const PER_PAGE: u64 = 15;
const MAX_PER_PAGE: u64 = 100;

/// The page size a list request asks for: `per_page`, from 1 to 100, default 15. The page itself is read from
/// `page` by the paginator.
#[laravel::query]
pub struct Page {
    per_page: Option<i64>,
}

impl Page {
    pub fn size(&self) -> u64 {
        self.per_page
            .map_or(PER_PAGE, |size| size.clamp(1, MAX_PER_PAGE as i64) as u64)
    }
}

/// Answers one page as `{data, meta}`, with `data` the page's rows already shaped as resources.
pub fn paginated<T, R: Serialize>(page: &Paginator<T>, data: Vec<R>) -> Response {
    let meta = PageMeta {
        current_page: page.current_page(),
        last_page: page.last_page(),
        per_page: page.per_page(),
        total: page.total(),
    };

    Envelope::new(StatusCode::OK, MESSAGE_OK, Some(data), Some(meta)).into_response()
}
