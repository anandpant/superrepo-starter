use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
    time::Duration,
};

use anyhow::{Result, anyhow};
use mallard_source::{Refused, browse::SchemaCache};
use tokio::{sync::OnceCell, time::Instant};

const LIFETIME: Duration = Duration::from_secs(5 * 60);

type Load<V> = Arc<OnceCell<(Instant, Result<V>)>>;

struct Entry<K, V> {
    key: K,
    result: Load<V>,
    hits: usize,
}

impl<K, V> Entry<K, V> {
    fn value(&self) -> Option<&V> {
        let (at, result) = self.result.get()?;
        result.as_ref().ok().filter(|_| at.elapsed() < LIFETIME)
    }
}

pub(super) struct Cache<K, V, const LIMIT: usize> {
    entries: Mutex<VecDeque<Entry<K, V>>>,
}

impl<K, V, const LIMIT: usize> Default for Cache<K, V, LIMIT> {
    fn default() -> Self {
        Self {
            entries: Mutex::default(),
        }
    }
}

impl<K: Eq, V: Clone, const LIMIT: usize> Cache<K, V, LIMIT> {
    pub fn clear(&self) {
        self.entries.lock().unwrap().clear();
    }

    pub fn remove(&self, key: &K) {
        self.entries.lock().unwrap().retain(|load| load.key != *key);
    }

    pub fn find<T>(&self, mut pick: impl FnMut(&V) -> Option<T>) -> Option<T> {
        self.entries
            .lock()
            .unwrap()
            .iter()
            .rev()
            .find_map(|entry| pick(entry.value()?))
    }

    pub fn usage(&self) -> SchemaCache {
        let mut stats = SchemaCache::default();
        for entry in self.entries.lock().unwrap().iter() {
            if entry.value().is_some() {
                stats.entries += 1;
                stats.hits += entry.hits;
            }
        }
        stats
    }

    fn load(&self, key: K) -> Load<V> {
        let mut entries = self.entries.lock().unwrap();
        if let Some(entry) = entries.iter_mut().find(|entry| entry.key == key) {
            if !entry.result.initialized() {
                return entry.result.clone();
            }
            if entry.value().is_some() {
                entry.hits += 1;
                return entry.result.clone();
            }
        }
        entries.retain(|entry| !entry.result.initialized() || entry.value().is_some());
        if entries.len() == LIMIT {
            entries.pop_front();
        }
        let result = Arc::new(OnceCell::new());
        entries.push_back(Entry {
            key,
            result: result.clone(),
            hits: 0,
        });
        result
    }

    pub async fn get(&self, key: K, fetch: impl Future<Output = Result<V>>) -> Result<V> {
        let load = self.load(key);
        let (_, result) = load
            .get_or_init(|| async {
                let result = fetch.await;
                (Instant::now(), result)
            })
            .await;
        result
            .as_ref()
            .cloned()
            .map_err(|e| match e.downcast_ref::<Refused>() {
                Some(refused) => refused.clone().into(),
                None => anyhow!("{e:#}"),
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn hits_do_not_extend_a_page_or_its_paths_beyond_five_minutes() {
        let cache = Cache::<_, _, 2>::default();
        assert_eq!(cache.get("page", async { Ok(1) }).await.unwrap(), 1);
        tokio::time::advance(Duration::from_secs(299)).await;
        assert_eq!(cache.get("page", async { Ok(2) }).await.unwrap(), 1);
        assert_eq!(cache.find(|v| Some(*v)), Some(1));
        assert_eq!(
            cache.usage(),
            SchemaCache {
                entries: 1,
                hits: 1
            }
        );
        tokio::time::advance(Duration::from_secs(1)).await;
        assert_eq!(cache.find(|v| Some(*v)), None);
        assert_eq!(cache.usage(), SchemaCache::default());
        assert_eq!(cache.get("page", async { Ok(2) }).await.unwrap(), 2);
    }

    #[tokio::test]
    async fn only_reuse_of_live_entries_counts_as_a_hit() {
        let cache = Cache::<_, _, 1>::default();
        let (send, recv) = tokio::sync::oneshot::channel();
        let mut first = std::pin::pin!(cache.get("a", async { Ok(recv.await?) }));
        let mut joined = std::pin::pin!(cache.get("a", async { Ok(2) }));
        assert!(futures::poll!(&mut first).is_pending());
        assert!(futures::poll!(&mut joined).is_pending());
        send.send(1).unwrap();
        assert_eq!(first.await.unwrap(), 1);
        assert_eq!(joined.await.unwrap(), 1);
        assert_eq!(
            cache.usage(),
            SchemaCache {
                entries: 1,
                hits: 0
            }
        );
        assert_eq!(cache.get("a", async { Ok(3) }).await.unwrap(), 1);
        assert_eq!(cache.usage().hits, 1);
        assert!(
            cache
                .get("b", async { Err(anyhow!("failed")) })
                .await
                .is_err()
        );
        assert_eq!(cache.usage(), SchemaCache::default());
        assert_eq!(cache.get("b", async { Ok(4) }).await.unwrap(), 4);
        assert_eq!(
            cache.usage(),
            SchemaCache {
                entries: 1,
                hits: 0
            }
        );
    }

    #[tokio::test]
    async fn an_old_response_cannot_repopulate_the_cache_after_reload() {
        let cache = Cache::<_, _, 2>::default();
        let (send, recv) = tokio::sync::oneshot::channel();
        let mut before = std::pin::pin!(cache.get("page", async { Ok(recv.await?) }));
        assert!(futures::poll!(&mut before).is_pending());
        assert_eq!(cache.usage(), SchemaCache::default());
        cache.clear();
        assert_eq!(cache.get("page", async { Ok(2) }).await.unwrap(), 2);
        send.send(1).unwrap();
        assert_eq!(before.await.unwrap(), 1);
        assert_eq!(
            cache.usage(),
            SchemaCache {
                entries: 1,
                hits: 0
            }
        );
        assert_eq!(cache.get("page", async { Ok(3) }).await.unwrap(), 2);
    }
}
