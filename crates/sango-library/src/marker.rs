//! The boxed future every async method on a seam trait
//! ([`crate::storage::Storage`], [`crate::http::Http`]) returns. `Send`,
//! so a scan can be driven from a worker thread.

pub type BoxFuture<'a, T> = std::pin::Pin<Box<dyn std::future::Future<Output = T> + Send + 'a>>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boxed_future_is_send() {
        fn assert_send<T: Send>() {}
        assert_send::<BoxFuture<'static, u32>>();
    }
}
