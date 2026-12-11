use std::convert::Infallible;

use rikka_cache::Cache;

#[test]
fn hit_returns_inserted_value() {
    let cache = Cache::new(100);
    cache.insert(1u32, "one", 10);
    assert_eq!(cache.get(&1), Some("one"));
    assert_eq!(cache.get(&2), None);
    assert_eq!(cache.get_with(&1, |value| value.len()), Some(3));
}

#[test]
fn eviction_keeps_cost_within_budget() {
    let cache = Cache::new(100);
    for key in 0..1000u32 {
        cache.insert(key, key, 7);
        assert!(cache.cost() <= 100);
    }
    assert_eq!(cache.len(), 14);
    assert_eq!(cache.get(&999), Some(999));
}

#[test]
fn recently_hit_entry_survives_eviction() {
    let cache = Cache::new(40);
    for key in 0..4u32 {
        cache.insert(key, key, 10);
    }
    for key in 4..40u32 {
        assert_eq!(cache.get(&0), Some(0));
        cache.insert(key, key, 10);
    }
    assert_eq!(cache.get(&0), Some(0));
    assert_eq!(cache.get(&1), None);
}

#[test]
fn oversized_entry_is_kept_alone() {
    let cache = Cache::new(10);
    cache.insert("small", 1, 4);
    cache.insert("large", 2, 50);
    assert_eq!(cache.get("large"), Some(2));
    assert_eq!(cache.get("small"), None);
    assert_eq!(cache.len(), 1);
}

#[test]
fn replacing_key_updates_cost() {
    let cache = Cache::new(100);
    cache.insert(1u8, 'a', 30);
    cache.insert(1u8, 'b', 5);
    assert_eq!(cache.get(&1), Some('b'));
    assert_eq!((cache.len(), cache.cost()), (1, 5));
}

#[test]
fn replace_with_sees_previous_value() {
    let cache = Cache::new(100);
    cache.replace_with(1u8, |previous| (previous.map_or(0, |count| count + 1), 1));
    cache.replace_with(1u8, |previous| (previous.map_or(0, |count| count + 1), 1));
    assert_eq!(cache.get(&1), Some(1));
    assert_eq!(cache.cost(), 1);
}

#[test]
fn mutable_access_reweighs_entry() {
    let mut cache: Cache<u8, Vec<u8>> = Cache::new(100);
    let value = cache
        .get_or_try_insert_mut(1, || Ok::<_, Infallible>(vec![0; 10]), Vec::len)
        .unwrap();
    value.extend([0; 30]);
    assert_eq!(cache.cost(), 10);
    let value = cache
        .get_or_try_insert_mut(1, || -> Result<_, Infallible> { unreachable!() }, Vec::len)
        .unwrap();
    assert_eq!(value.len(), 40);
    assert_eq!(cache.cost(), 40);
}

#[test]
fn failed_creation_inserts_nothing() {
    let mut cache: Cache<u8, u8> = Cache::new(100);
    let failed = cache.get_or_try_insert_mut(1, || Err("unreadable"), |_| 1);
    assert_eq!(failed, Err("unreadable"));
    assert!(cache.is_empty());
}

#[test]
fn shards_split_budget() {
    let cache = Cache::with_shards(800, 8);
    for key in 0..10_000u64 {
        cache.insert(key, (), 10);
    }
    assert!(cache.cost() <= 800);
    assert!(cache.len() >= 60);
    assert_eq!(cache.budget(), 800);
}
