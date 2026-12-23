//! Background loading for visible files. This stub knows no files.
use std::sync::Arc;

#[allow(dead_code)]
pub(super) enum State<T> {
    Loading,
    Ready(Arc<T>),
    None,
}
