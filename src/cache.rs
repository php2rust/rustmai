//! `config/packages/cache.yaml`: the counts that must survive a new start of
//! the program. They are files in the directory of the data, in the form of
//! Symfony, so that more than one process can share them.

use std::path::Path;
use std::sync::{Arc, Once};

use symfony_cache::PruneableInterface as _;
use symfony_cache::adapter::SharedAdapter;
use symfony_cache::filesystem_adapter::FilesystemAdapter;
use symfony_cache::marshaller::register_class;
use symfony_http_kernel::exception::Throwable;
use symfony_rate_limiter::state_classes::StateClasses;
use symfony_rate_limiter::storage::cache_storage::CacheStorage;

use crate::error::throwable;

/// The directory for the files, in the directory of the data.
const DIRECTORY: &str = "cache";
/// `cache.rate_limiter`.
const RATE_LIMITER: &str = "rate_limiter";

/// `cache.security_expired_login_links`.
pub const LOGIN_LINKS: &str = "login_links";

fn adapter(data: &Path, name: &str) -> Result<FilesystemAdapter, Throwable> {
    let directory = data.join(DIRECTORY);
    let directory = directory.as_os_str().as_encoded_bytes();
    FilesystemAdapter::create(name.as_bytes(), 0, Some(directory), None).map_err(throwable)
}

/// The pool with this name.
///
/// # Errors
///
/// The name has a character that is not allowed.
pub fn pool(data: &Path, name: &str) -> Result<SharedAdapter, Throwable> {
    Ok(SharedAdapter(Arc::new(adapter(data, name)?)))
}

/// Deletes the counts that are too old, which nobody reads again, also those
/// of the plugins.
///
/// # Errors
///
/// See [`pool`].
pub fn clear_old(data: &Path) -> Result<(), Throwable> {
    let Ok(pools) = data.join(DIRECTORY).read_dir() else {
        // There is no count yet.
        return Ok(());
    };
    for pool in pools.flatten() {
        if let Some(name) = pool.file_name().to_str() {
            adapter(data, name)?.prune();
        }
    }
    Ok(())
}

/// The storage for the limits of `config/packages/rate_limiter.yaml` and of
/// the sign-in.
///
/// # Errors
///
/// See [`pool`].
pub fn limits(data: &Path) -> Result<Arc<CacheStorage<SharedAdapter>>, Throwable> {
    static CLASSES: Once = Once::new();
    CLASSES.call_once(|| {
        for (class, constructor) in StateClasses::new().constructors() {
            register_class(class, Arc::clone(constructor));
        }
    });
    let pool = pool(data, RATE_LIMITER)?;
    Ok(Arc::new(CacheStorage::new(pool)))
}
