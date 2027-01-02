//! Godot's own sorts. Which of two equal elements comes first depends on them, and so
//! does what a comparison that contradicts itself gives.
use super::faults::report;
use anyhow::{Context, Result};

/// Below this, `introsort` leaves the elements to the insertion sort.
const THRESHOLD: usize = 16;

fn bad_comparison() {
    report("bad comparison function; sorting will be broken", "");
}

/// `SortArray`.
struct Sorter<'a, I, F> {
    items: &'a mut [I],
    less: F,
}

/// `Vector::sort_custom`.
pub fn sort<I: Clone>(items: &mut [I], less: impl FnMut(&I, &I) -> Result<bool>) -> Result<()> {
    let len = items.len();
    if len < 2 {
        return Ok(());
    }
    let mut sorter = Sorter { items, less };
    sorter.introsort(0, len, len.ilog2() as usize * 2)?;
    sorter.insertion_sort(0, len.min(THRESHOLD))?;
    for at in THRESHOLD..len {
        sorter.unguarded_insert(at)?;
    }
    Ok(())
}

impl<I: Clone, F: FnMut(&I, &I) -> Result<bool>> Sorter<'_, I, F> {
    fn less(&mut self, a: usize, b: usize) -> Result<bool> {
        let (a, b) = (self.items.get(a), self.items.get(b));
        let outside = "a comparison that contradicts itself took the sort out of the array";
        (self.less)(a.context(outside)?, b.context(outside)?)
    }

    fn median(&mut self, a: usize, b: usize, c: usize) -> Result<usize> {
        Ok(if self.less(a, b)? {
            if self.less(b, c)? {
                b
            } else if self.less(a, c)? {
                c
            } else {
                a
            }
        } else if self.less(a, c)? {
            a
        } else if self.less(b, c)? {
            c
        } else {
            b
        })
    }

    fn partition(&mut self, first: usize, last: usize, pivot: usize) -> Result<usize> {
        let (start, end) = (first, last);
        let (mut first, mut last) = (first, last);
        // The pivot moves with the elements, and not the index that stops the search.
        let mut moved = pivot;
        loop {
            while first != pivot && self.less(first, moved)? {
                if first == end - 1 {
                    bad_comparison();
                    break;
                }
                first += 1;
            }
            last -= 1;
            while last != pivot && self.less(moved, last)? {
                if last == start {
                    bad_comparison();
                    break;
                }
                last -= 1;
            }
            if first >= last {
                return Ok(first);
            }
            if moved == first {
                moved = last;
            } else if moved == last {
                moved = first;
            }
            self.items.swap(first, last);
            first += 1;
        }
    }

    fn introsort(&mut self, first: usize, mut last: usize, mut depth: usize) -> Result<()> {
        while last - first > THRESHOLD {
            if depth == 0 {
                return self.heap_sort(first, last);
            }
            depth -= 1;
            let pivot = self.median(first, first + (last - first) / 2, last - 1)?;
            let cut = self.partition(first, last, pivot)?;
            self.introsort(cut, last, depth)?;
            last = cut;
        }
        Ok(())
    }

    fn heap_sort(&mut self, first: usize, last: usize) -> Result<()> {
        let len = last - first;
        for parent in (0..=(len - 2) / 2).rev() {
            let value = self.items[first + parent].clone();
            self.adjust_heap(first, parent, len, value)?;
        }
        for end in (first + 1..last).rev() {
            let value = self.items[end].clone();
            self.items[end] = self.items[first].clone();
            self.adjust_heap(first, 0, end - first, value)?;
        }
        Ok(())
    }

    fn adjust_heap(&mut self, first: usize, mut hole: usize, len: usize, value: I) -> Result<()> {
        let top = hole;
        let mut child = 2 * hole + 2;
        while child < len {
            if self.less(first + child, first + child - 1)? {
                child -= 1;
            }
            self.items[first + hole] = self.items[first + child].clone();
            hole = child;
            child = 2 * (child + 1);
        }
        if child == len {
            self.items[first + hole] = self.items[first + child - 1].clone();
            hole = child - 1;
        }
        while hole > top {
            let parent = (hole - 1) / 2;
            if !(self.less)(&self.items[first + parent], &value)? {
                break;
            }
            self.items[first + hole] = self.items[first + parent].clone();
            hole = parent;
        }
        self.items[first + hole] = value;
        Ok(())
    }

    fn insertion_sort(&mut self, first: usize, last: usize) -> Result<()> {
        for at in first + 1..last {
            if self.less(at, first)? {
                self.items[first..=at].rotate_right(1);
            } else {
                self.unguarded_insert(at)?;
            }
        }
        Ok(())
    }

    fn unguarded_insert(&mut self, at: usize) -> Result<()> {
        let mut next = at - 1;
        while self.less(at, next)? {
            if next == 0 {
                bad_comparison();
                break;
            }
            next -= 1;
        }
        // Godot gives up before it moves the one it stopped at.
        self.items[next + 1..=at].rotate_right(1);
        Ok(())
    }
}

/// `SortList`, which sorts dictionaries.
pub fn sort_list<I: Clone>(
    items: Vec<I>,
    mut less: impl FnMut(&I, &I) -> Result<bool>,
) -> Result<Vec<I>> {
    let mut sorted = 1;
    while sorted < items.len() && !less(&items[sorted], &items[sorted - 1])? {
        sorted += 1;
    }
    if sorted >= items.len() {
        return Ok(items);
    }
    let rest = merge_sort(&items[sorted..], &mut less)?;
    merge(&items[..sorted], &rest, &mut less)
}

fn merge_sort<I: Clone>(
    items: &[I],
    less: &mut impl FnMut(&I, &I) -> Result<bool>,
) -> Result<Vec<I>> {
    if items.len() < 2 {
        return Ok(items.to_vec());
    }
    let (left, right) = items.split_at(items.len().div_ceil(2));
    let (left, right) = (merge_sort(left, less)?, merge_sort(right, less)?);
    merge(&left, &right, less)
}

fn merge<I: Clone>(
    mut left: &[I],
    mut right: &[I],
    less: &mut impl FnMut(&I, &I) -> Result<bool>,
) -> Result<Vec<I>> {
    let mut merged = Vec::with_capacity(left.len() + right.len());
    while let ([a, others @ ..], [b, rest @ ..]) = (left, right) {
        if less(b, a)? {
            merged.push(b.clone());
            right = rest;
        } else {
            merged.push(a.clone());
            left = others;
        }
    }
    merged.extend_from_slice(left);
    merged.extend_from_slice(right);
    Ok(merged)
}

/// `Span::bisect`.
pub fn bisect<I>(
    items: &[I],
    value: &I,
    before: bool,
    mut less: impl FnMut(&I, &I) -> Result<bool>,
) -> Result<usize> {
    let (mut low, mut high) = (0, items.len());
    while low < high {
        let middle = (low + high) / 2;
        let after = match before {
            true => less(&items[middle], value)?,
            false => !less(value, &items[middle])?,
        };
        match after {
            true => low = middle + 1,
            false => high = middle,
        }
    }
    Ok(low)
}
