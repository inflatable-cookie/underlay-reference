use super::app_owns_bucket;
use crate::config::Environment;

#[test]
fn effigy_profile_leaves_the_bundle_bucket_alone() {
    // Creating the bucket here would skip the bundle's browser-upload CORS
    // rule, so the profile must only probe it.
    assert!(!app_owns_bucket(Environment::Effigy));
}

#[test]
fn other_environments_keep_the_app_reconcile() {
    for env in [
        Environment::Local,
        Environment::Test,
        Environment::Dev,
        Environment::Staging,
        Environment::Prod,
    ] {
        assert!(app_owns_bucket(env), "{env:?} keeps the app reconcile");
    }
}
