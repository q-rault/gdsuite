//! Where resources come from: the path of each, which loading it gives again
//! while something uses it, and the names resources have inside a file.
use super::{
    faults::{failed, report},
    object::{Obj, WeakObj},
    random::Random,
};
use anyhow::Result;
use std::{
    cell::RefCell,
    collections::HashMap,
    rc::Rc,
    time::{SystemTime, UNIX_EPOCH},
};

/// A file, and another one that it refers to.
type Reference = (Rc<str>, Rc<str>);

#[derive(Default)]
struct Cache {
    resources: RefCell<HashMap<Rc<str>, WeakObj>>,
    /// The name each file gives to the files it refers to.
    ids: RefCell<HashMap<Reference, Rc<str>>>,
    /// Makes names, once it has a seed.
    names: RefCell<Option<Random>>,
}

thread_local! {
    static CACHE: Cache = Cache::default();
}

/// What a resource keeps of the file it is in.
#[derive(Default)]
pub struct Place {
    path: Rc<str>,
    /// Its name among the resources of that file.
    id: Rc<str>,
}

/// How `load` uses the resources already there.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Leaves them alone.
    Ignore,
    Reuse,
    /// Gives them what the file has.
    Replace,
}

/// A resource still in use, which loading its path gives again.
pub fn get(path: &str) -> Option<Obj> {
    CACHE.with(|c| c.resources.borrow().get(path)?.upgrade())
}

/// Whether a resource has no file of its own.
pub fn is_built_in(path: &str) -> bool {
    path.is_empty() || path.contains("::") || path.starts_with("local://")
}

/// `Resource::seed_scene_unique_id`: the names that follow are always the same.
pub fn seed_ids(seed: u32) {
    let random = (seed != 0).then(|| Random::new(seed.into()));
    CACHE.with(|c| c.names.replace(random));
}

/// `Resource::generate_scene_unique_id`.
pub fn new_id() -> String {
    const LETTERS: u32 = 25;
    const BASE: u32 = LETTERS + 9;
    let mut n = CACHE.with(|c| {
        let mut names = c.names.borrow_mut();
        let random = names.get_or_insert_with(|| {
            let now = SystemTime::now().duration_since(UNIX_EPOCH);
            Random::new(now.map_or(1, |now| now.as_nanos() as u64))
        });
        random.bits()
    });
    (0..5)
        .map(|_| {
            let c = (n % BASE) as u8;
            n /= BASE;
            char::from(match c.checked_sub(LETTERS as u8) {
                Some(digit) => b'0' + digit,
                None => b'a' + c,
            })
        })
        .collect()
}

pub fn id_in(file: &str, path: &str) -> Rc<str> {
    let key = (file.into(), path.into());
    CACHE.with(|c| c.ids.borrow().get(&key).cloned().unwrap_or_default())
}
pub fn set_id_in(file: &str, path: &str, id: &str) {
    CACHE.with(|c| {
        let mut ids = c.ids.borrow_mut();
        match id {
            "" => ids.remove(&(file.into(), path.into())),
            id => ids.insert((file.into(), path.into()), id.into()),
        }
    });
}

impl Obj {
    pub fn resource_path(&self) -> Rc<str> {
        self.place.borrow().path.clone()
    }

    /// `Resource::set_path`. Two resources can't have the same one.
    pub fn set_path(&self, path: &str, take_over: bool) {
        let old = self.resource_path();
        if *old == *path {
            return;
        }
        CACHE.with(|c| c.resources.borrow_mut().remove(&old));
        self.set_path_cache("");
        if path.is_empty() {
            return;
        }
        if let Some(other) = get(path) {
            if !take_over {
                let why = format!(
                    "Another resource is loaded from path '{path}' (possible cyclic resource \
                     inclusion)."
                );
                report("Method/function failed.", &why);
                return;
            }
            other.set_path_cache("");
        }
        self.set_path_cache(path);
        let known = self.downgrade();
        CACHE.with(|c| c.resources.borrow_mut().insert(path.into(), known));
    }
    /// The path of a resource that loading this path doesn't give.
    pub fn set_path_cache(&self, path: &str) {
        self.place.borrow_mut().path = path.into();
    }

    pub fn is_built_in(&self) -> bool {
        is_built_in(&self.resource_path())
    }

    pub fn unique_id(&self) -> Rc<str> {
        self.place.borrow().id.clone()
    }
    pub fn set_unique_id(&self, id: &str) -> Result<()> {
        let valid = id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        let id = if valid { id.into() } else { new_id().into() };
        self.place.borrow_mut().id = id;
        match valid {
            true => Ok(()),
            false => failed(
                "!is_valid",
                "The scene unique ID must contain only letters, numbers, and underscores.",
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_follow_the_path_they_are_made_for() {
        let names = |path: &str| {
            seed_ids(crate::gdscript::hash::string(path));
            [new_id(), new_id()]
        };
        assert_eq!(names("user://a.tres"), names("user://a.tres"));
        assert_ne!(names("user://a.tres"), names("user://b.tres"));
        let known = |id: &str| id.len() == 5 && id.bytes().all(|c| c.is_ascii_alphanumeric());
        assert!(names("user://a.tres").iter().all(|id| known(id)));
    }
}
