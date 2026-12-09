use super::*;

#[test]
fn test_build_key() {
    let key = RedisRateLimitBackend::build_key("login:user@example.com", 1234567890);
    assert_eq!(key, "ratelimit:login:user@example.com:1234567890");
}
