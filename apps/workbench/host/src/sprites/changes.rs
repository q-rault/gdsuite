//! What the SpriteFrames panel does to the animations, apart from the window:
//! each change says what to show and choose once it is written.

use crate::document::{SpriteClip as Clip, SpriteFrame as Frame};

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Change {
    AddClip,
    /// Adds this animation, under a free name next to its own.
    PasteClip(Clip),
    DuplicateClip(String),
    RemoveClip(String),
    RenameClip(String, String),
    Speed(String, f64),
    Looped(String, i64),
    Insert { clip: String, at: usize, frames: Vec<Frame> },
    Remove { clip: String, frames: Vec<usize> },
    /// Puts the frames before the one at `to`.
    Move { clip: String, frames: Vec<usize>, to: usize },
    Duration { clip: String, frames: Vec<usize>, value: f64 },
}

/// The animation to show then, the frames to choose, and the former and the new name of one.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Outcome {
    pub(crate) clip: Option<String>,
    pub(crate) chosen: Vec<usize>,
    pub(crate) renamed: Option<(String, String)>,
}

/// `run_3` after `run_2`, as Godot names a copy.
fn next_name(clips: &[Clip], wanted: &str) -> String {
    let taken = |name: &str| clips.iter().any(|clip| clip.name == name);
    if !taken(wanted) {
        return wanted.to_owned();
    }
    let numbered = wanted.rsplit_once('_').and_then(|(base, number)| Some((base, number.parse::<u32>().ok()?)));
    let (base, first) = numbered.unwrap_or((wanted, 2));
    (first..).map(|number| format!("{base}_{number}")).find(|name| !taken(name)).expect("some number is free")
}

impl Change {
    pub(crate) fn apply(self, clips: &mut Vec<Clip>) -> Result<Outcome, String> {
        let place = |clips: &[Clip], name: &str| clips.iter().position(|clip| clip.name == name).ok_or("Cette animation n’est plus dans le SpriteFrames.".to_owned());
        let shows = |clip: String, chosen: Vec<usize>| Outcome { clip: Some(clip), chosen, renamed: None };
        match self {
            Self::AddClip => {
                let mut name = "new_animation".to_owned();
                if clips.iter().any(|clip| clip.name == name) {
                    name = (1..).map(|number| format!("new_animation_{number}")).find(|name| clips.iter().all(|clip| &clip.name != name)).expect("some number is free");
                }
                clips.push(Clip::new(name.clone()));
                Ok(shows(name, Vec::new()))
            }
            Self::PasteClip(mut clip) => {
                clip.name = next_name(clips, &clip.name);
                clips.push(clip.clone());
                Ok(shows(clip.name, Vec::new()))
            }
            Self::DuplicateClip(name) => {
                let copy = clips[place(clips, &name)?].clone();
                Self::PasteClip(copy).apply(clips)
            }
            Self::RemoveClip(name) => {
                clips.remove(place(clips, &name)?);
                Ok(Outcome::default())
            }
            Self::RenameClip(old, new) => {
                // Names go in paths and in lists: Godot changes these two characters.
                let new = new.trim().replace('/', "_").replace(',', " ");
                let new = if new.is_empty() { "new_animation".to_owned() } else { new };
                if new == old {
                    return Ok(shows(old, Vec::new()));
                }
                let index = place(clips, &old)?;
                let name = if clips.iter().any(|clip| clip.name == new) {
                    (1..).map(|number| format!("{new}_{number}")).find(|name| clips.iter().all(|clip| &clip.name != name)).expect("some number is free")
                } else {
                    new
                };
                clips[index].name.clone_from(&name);
                Ok(Outcome { clip: Some(name.clone()), chosen: Vec::new(), renamed: Some((old, name)) })
            }
            Self::Speed(name, value) => {
                if !(0. ..=1e6).contains(&value) {
                    return Err("La vitesse est un nombre d’images par seconde.".into());
                }
                let index = place(clips, &name)?;
                clips[index].speed = value;
                Ok(shows(name, Vec::new()))
            }
            Self::Looped(name, value) => {
                let index = place(clips, &name)?;
                clips[index].looped = value.rem_euclid(3);
                Ok(shows(name, Vec::new()))
            }
            Self::Insert { clip, at, frames } => {
                let index = place(clips, &clip)?;
                let at = at.min(clips[index].frames.len());
                let count = frames.len();
                clips[index].frames.splice(at..at, frames);
                Ok(shows(clip, (at..at + count).collect()))
            }
            Self::Remove { clip, frames } => {
                let index = place(clips, &clip)?;
                let mut number = 0;
                clips[index].frames.retain(|_| {
                    number += 1;
                    !frames.contains(&(number - 1))
                });
                let next = frames.iter().min().copied().unwrap_or(0).min(clips[index].frames.len().saturating_sub(1));
                let chosen = if clips[index].frames.is_empty() { Vec::new() } else { vec![next] };
                Ok(shows(clip, chosen))
            }
            Self::Move { clip, mut frames, to } => {
                let index = place(clips, &clip)?;
                let all = &mut clips[index].frames;
                frames.sort_unstable();
                frames.dedup();
                frames.retain(|frame| *frame < all.len());
                let moved: Vec<Frame> = frames.iter().map(|frame| all[*frame].clone()).collect();
                let to = to.min(all.len()) - frames.iter().filter(|frame| **frame < to).count();
                let mut number = 0;
                all.retain(|_| {
                    number += 1;
                    !frames.contains(&(number - 1))
                });
                let count = moved.len();
                all.splice(to..to, moved);
                Ok(shows(clip, (to..to + count).collect()))
            }
            Self::Duration { clip, frames, value } => {
                // Godot's shortest frame.
                if !(0.01..=1e6).contains(&value) {
                    return Err("Une image dure au moins 0,01 fois la durée normale.".into());
                }
                let index = place(clips, &clip)?;
                for frame in &frames {
                    if let Some(frame) = clips[index].frames.get_mut(*frame) {
                        frame.duration = value;
                    }
                }
                Ok(shows(clip, frames))
            }
        }
    }
}

/// The frame after this one, and whether the animation then goes backwards.
/// None once an animation that plays once has ended.
pub(super) fn next(at: usize, count: usize, looped: i64, backwards: bool) -> Option<(usize, bool)> {
    let last = count.checked_sub(1)?;
    let end = if backwards { at == 0 } else { at >= last };
    match (end, looped) {
        (false, _) => Some((if backwards { at - 1 } else { at + 1 }, backwards)),
        (true, 0) => None,
        (true, 2) => Some((if backwards { 1.min(last) } else { last.saturating_sub(1) }, !backwards)),
        (true, _) => Some((if backwards { last } else { 0 }, backwards)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::SpriteTexture as Texture;

    fn clip(name: &str, frames: &str) -> Clip {
        let frame = |letter: char| Frame { texture: Texture::Kept(letter.to_string()), duration: 1. };
        Clip { frames: frames.chars().map(frame).collect(), ..Clip::new(name.into()) }
    }

    fn letters(clip: &Clip) -> String {
        clip.frames.iter().map(|frame| if let Texture::Kept(text) = &frame.texture { text.as_str() } else { "?" }).collect()
    }

    #[test]
    fn names_animations_as_godot_does() {
        let mut clips = vec![clip("run", "ab"), clip("run_2", "")];
        assert_eq!(Change::DuplicateClip("run".into()).apply(&mut clips).unwrap().clip.unwrap(), "run_3");
        assert_eq!(Change::AddClip.apply(&mut clips).unwrap().clip.unwrap(), "new_animation");
        assert_eq!(Change::AddClip.apply(&mut clips).unwrap().clip.unwrap(), "new_animation_1");
        let renamed = Change::RenameClip("run".into(), "haut/bas".into()).apply(&mut clips).unwrap();
        assert_eq!(renamed.renamed, Some(("run".into(), "haut_bas".into())));
        assert_eq!(Change::RenameClip("run_2".into(), "haut_bas".into()).apply(&mut clips).unwrap().clip.unwrap(), "haut_bas_1");
        assert!(Change::RemoveClip("run".into()).apply(&mut clips).is_err());
    }

    #[test]
    fn moves_inserts_and_removes_frames() {
        let mut clips = vec![clip("run", "abcde")];
        let mut then = |change: Change| {
            let outcome = change.apply(&mut clips).unwrap();
            (letters(&clips[0]), outcome.chosen)
        };
        let run = || "run".to_owned();
        assert_eq!(then(Change::Move { clip: run(), frames: vec![0, 1], to: 4 }), ("cdabe".into(), vec![2, 3]));
        assert_eq!(then(Change::Move { clip: run(), frames: vec![2, 3], to: 0 }), ("abcde".into(), vec![0, 1]));
        assert_eq!(then(Change::Move { clip: run(), frames: vec![4], to: 5 }), ("abcde".into(), vec![4]));
        assert_eq!(then(Change::Remove { clip: run(), frames: vec![1, 4] }), ("acd".into(), vec![1]));
        assert_eq!(then(Change::Insert { clip: run(), at: 9, frames: clip("", "xy").frames }), ("acdxy".into(), vec![3, 4]));
        assert!(Change::Duration { clip: run(), frames: vec![0], value: 0. }.apply(&mut clips).is_err());
    }

    #[test]
    fn plays_once_again_or_back_and_forth() {
        let played = |looped, mut backwards| {
            let mut at = if backwards { 2 } else { 0 };
            let mut seen = vec![at];
            while let Some((next, way)) = next(at, 3, looped, backwards).filter(|_| seen.len() < 7) {
                (at, backwards) = (next, way);
                seen.push(at);
            }
            seen
        };
        assert_eq!(played(0, false), [0, 1, 2]);
        assert_eq!(played(0, true), [2, 1, 0]);
        assert_eq!(played(1, false), [0, 1, 2, 0, 1, 2, 0]);
        assert_eq!(played(2, false), [0, 1, 2, 1, 0, 1, 2]);
        assert_eq!((next(0, 1, 2, false), next(0, 0, 1, false)), (Some((0, true)), None));
    }
}
