# The Async Paradox 🦀
## Enzo Lombardi
## Enzo Lombardi
## 6 min read
·
Oct 16, 2025

Press enter or click to view image in full size
Crabby coding

Async Rust delivers exceptional performance for I/O-bound workloads, enabling thousands of concurrent operations with minimal overhead. However, beneath its elegant surface lies a collection of subtle issues that can trap even experienced developers. These problems rarely announce themselves with obvious symptoms, instead manifesting as confusing compiler errors, unexpected runtime behavior, or bugs that only surface under specific conditions.

## Function Color Propagation

The async keyword creates a fundamental division in Rust code. Once a function becomes async, every caller must also become async or create a runtime boundary. This propagation effect compounds across layers of abstraction:

```rust
async fn fetch_user_data(id: UserId) -> Result<UserData, Error> {
    let client = HttpClient::new();
    client.get(&format!("/users/{}", id)).await
}
fn process_users(ids: Vec<UserId>) -> Result<Vec<UserData>, Error> {
    ids.into_iter()
        .map(|id| fetch_user_data(id))
        .collect()
}
```

This code fails to compile because process_users attempts to call an async function without awaiting it. The solution requires making process_users async, which then forces all of its callers to become async as well. The color spreads upward through the call stack.

When retrofitting async into existing synchronous code, developers face a difficult choice. They can either convert the entire call chain to async, or create runtime boundaries:

```rust
fn synchronous_handler(ids: Vec<UserId>) -> Result<Vec<UserData>, Error> {
    tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(async {
            fetch_all_users(ids).await
        })
}
```

Each runtime boundary introduces overhead and potential performance degradation. Creating a runtime is expensive, and blocking on a future in a synchronous context negates many benefits of async. These boundaries represent architectural debt that compounds over time.

## Lifetime Interactions at Suspension Points

Async functions interact with Rust's lifetime system in ways that differ from synchronous code. The compiler must ensure that all references remain valid across await points, where execution may suspend and resume. This creates scenarios where intuitively correct code fails to compile:

```rust
async fn get_cached_or_fetch<'a>(
    cache: &'a Cache,
    key: &str,
) -> Result<&'a str, Error> {
    if let Some(value) = cache.get(key) {
        return Ok(value);
    }
    
    let fetched = fetch_from_db(key).await?;
    cache.insert(key.to_string(), fetched.clone());
    Ok(cache.get(key).unwrap())
}
```

This function attempts to return a reference to cached data, fetching and caching it if necessary. The compiler rejects it because cache.get() borrows cache immutably, then cache.insert() requires a mutable borrow. The presence of an await point between operations doesn't release the earlier borrow because the compiler must prove that all references remain valid if the future is polled again after suspension.

The typical resolution involves abandoning the reference return type entirely:

```rust
async fn get_cached_or_fetch(
    cache: &Cache,
    key: &str,
) -> Result<String, Error> {
    if let Some(value) = cache.get(key) {
        return Ok(value.to_string());
    }
    
    let fetched = fetch_from_db(key).await?;
    let result = fetched.clone();
    cache.insert(key.to_string(), fetched);
    Ok(result)
}
```

This requires cloning data that shouldn't need cloning, trading correctness for unnecessary allocations. The async system forces this tradeoff because of how futures capture their environment.

## Hidden Send Requirements

Async runtimes that use work-stealing schedulers require futures to be Send, meaning they can safely move between threads. This requirement propagates through the entire future, including all values that exist across await points:

```rust
async fn process_batch(items: Vec<Item>) -> Result<(), Error> {
    let processor = ItemProcessor::new();
    
    for item in items {
        processor.process(&item).await?;
    }
    
    Ok(())
}
```

This function may compile and work correctly in single-threaded tests but fail when deployed with a multi-threaded runtime. If ItemProcessor contains any non-Send types (such as Rc<T>, RefCell<T>, or raw pointers), the entire future becomes non-Send. The error message points to the async function but doesn't identify which internal type causes the problem or where it's located in the dependency tree.

The workaround involves restructuring the code to ensure non-Send types don't span await points:

```rust
async fn process_batch(items: Vec<Item>) -> Result<(), Error> {
    for item in items {
        let processor = ItemProcessor::new();
        processor.process(&item).await?;
        drop(processor);
    }
    
    Ok(())
}
```

This creates and destroys the processor for each item, which may be inefficient. The alternative is replacing the non-Send type with a Send equivalent, but this isn't always possible with third-party dependencies.

## Cancellation Safety Hazards

Async futures in Rust are cancellable by design. Dropping a future immediately stops its execution, potentially at any await point. This creates correctness issues that don't exist in synchronous code:

```rust
async fn update_user_profile(
    db: &Database,
    user_id: UserId,
    updates: ProfileUpdates,
) -> Result<(), Error> {
    let transaction = db.begin_transaction().await?;
    
    transaction.update_email(&updates.email).await?;
    transaction.update_name(&updates.name).await?;
    transaction.update_avatar(&updates.avatar).await?;
    
    transaction.commit().await?;
    Ok(())
}
```

If this future gets dropped between any of these operations (due to timeout, client disconnection, or parent task cancellation), the transaction may be left in an inconsistent state. Whether the transaction rolls back correctly depends on the Drop implementation, which cannot be async and therefore cannot properly handle async cleanup.

This problem manifests rarely in practice, appearing only when cancellation occurs at precisely the wrong moment. The rarity makes it nearly impossible to test reliably. Functions that appear correct will pass all tests and succeed in production until the specific timing conditions align.

Protecting against cancellation requires explicit guards:

```rust
async fn update_user_profile(
    db: &Database,
    user_id: UserId,
    updates: ProfileUpdates,
) -> Result<(), Error> {
    let transaction = db.begin_transaction().await?;
    
    tokio::select! {
        result = async {
            transaction.update_email(&updates.email).await?;
            transaction.update_name(&updates.name).await?;
            transaction.update_avatar(&updates.avatar).await?;
            transaction.commit().await
        } => result,
        _ = tokio::signal::ctrl_c() => {
            transaction.rollback().await?;
            Err(Error::Cancelled)
        }
    }
}
```

However, this only protects against specific cancellation sources. It doesn't prevent the parent task from dropping this future unexpectedly.

## Await Point Semantics

The location of await points affects more than just execution order. It determines resource acquisition timing, borrow scope, and memory layout:

```rust
async fn version_a(ids: Vec<UserId>) -> Result<Vec<User>, Error> {
    let mut results = Vec::new();
    let futures: Vec<_> = ids.into_iter()
        .map(|id| fetch_user(id))
        .collect();
    
    for future in futures {
        results.push(future.await?);
    }
    Ok(results)
}

async fn version_b(ids: Vec<UserId>) -> Result<Vec<User>, Error> {
    let mut results = Vec::new();
    for id in ids {
        results.push(fetch_user(id).await?);
    }
    Ok(results)
}
```

These functions produce identical results but behave differently. In version A, all futures are created before any await, meaning any resources acquired during future creation are acquired simultaneously. In version B, futures are created and awaited sequentially, so resource acquisition is serialized.

If fetch_user captures references from its environment, version A may fail to compile because all futures must coexist, requiring those references to remain valid simultaneously. Version B may compile successfully because only one future exists at any given time.

This distinction also affects memory usage. Version A allocates space for all futures upfront, while version B only allocates space for one future at a time. For large collections, this difference can be significant.

## Combinator Chain Complexity

Async code often uses combinators to compose operations, but these compositions create opaque future types that obscure errors:

```rust
async fn fetch_and_process(ids: Vec<UserId>) -> Result<Vec<String>, Error> {
    futures::stream::iter(ids)
        .map(|id| async move {
            let user = fetch_user(id).await?;
            process_user(user).await
        })
        .buffer_unordered(10)
        .try_collect()
        .await
}
```

When this code produces an error, the compiler generates type signatures spanning dozens of lines, referencing internal combinator types that mean nothing to the developer. The error message indicates a problem exists but provides minimal guidance on its location or nature.

Additionally, combinator chains introduce subtle behavior around error handling. In this example, buffer_unordered continues processing other futures even after one produces an error. Depending on the error handling strategy, this may waste resources processing results that will be discarded.

## Conclusion

Async Rust provides powerful abstractions for concurrent I/O, but these abstractions introduce complexity that doesn't exist in synchronous code. The issues described here share a common characteristic: they don't announce themselves with obvious symptoms. They appear as confusing compiler errors, unexpected behavior under load, or bugs that only manifest when specific timing conditions align.

Understanding these subtleties requires thinking about execution differently. Async Rust isn't synchronous Rust with await added. It's a distinct programming model with its own rules about lifetimes, borrowing, cancellation, and resource management. The challenges are real, but so are the benefits for systems that genuinely need efficient concurrent I/O.