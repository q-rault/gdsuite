//! Work on each item of a list on every core, with the results in the
//! list's order, so that reports don't depend on the number of cores.

/// `work` on each of `items`, in their order.
pub fn map<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let cores = std::thread::available_parallelism().map_or(1, |cores| cores.get());
    if cores == 1 || items.len() < 2 * cores {
        return items.iter().map(work).collect();
    }
    let chunk = items.len().div_ceil(cores);
    let work = &work;
    std::thread::scope(|scope| {
        let parts = items
            .chunks(chunk)
            .map(|part| scope.spawn(move || part.iter().map(work).collect::<Vec<_>>()))
            .collect::<Vec<_>>();
        parts
            .into_iter()
            .flat_map(|part| {
                part.join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            })
            .collect()
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn results_keep_the_order_of_the_items() {
        let items = (0..1000).collect::<Vec<_>>();
        assert_eq!(
            super::map(&items, |n| n * 2),
            (0..2000).step_by(2).collect::<Vec<_>>()
        );
        assert!(super::map(&[] as &[i32], |n| *n).is_empty());
    }
}
