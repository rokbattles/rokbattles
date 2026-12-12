//! Report list endpoints grouped by type.

pub mod battle;
pub(crate) mod common;
pub mod duelbattle2;

const PAGE_SIZE: usize = 25;
const FETCH_LIMIT: i64 = PAGE_SIZE as i64 + 1;
