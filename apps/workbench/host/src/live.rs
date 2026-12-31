//! Spike, to throw away: the commands of `session` in an editor with a window. GPUI runs
//! this window, so the loop of `Host` becomes a task of the editor, that waits instead of
//! pumping.

use crate::commands::{Command, RunCommand};
use crate::verify::Round;
use crate::*;
use gpui::{AsyncWindowContext, Entity, WeakEntity};
use serde_json::{Value, json};
use std::io::Write as _;
use std::time::{Duration, Instant};

const PAUSE: Duration = Duration::from_millis(4);
/// The user may be in the middle of a gesture: the client asks again.
const ANSWER: Duration = Duration::from_secs(5);

pub(crate) fn serve(path: &str, root: &Entity<Workbench>, window: &mut Window, cx: &mut App) {
    let requests = crate::session::listen(path);
    let root = root.downgrade();
    // The names of the controls, and the errors of Godot, are kept for a session only.
    let _ = root.update(cx, |this, _| this.modes.session = true);
    let path = path.to_owned();
    window
        .spawn(cx, async move |cx| {
            while !root.update(cx, |this, _| this.loaded() && this.settled()).unwrap_or(true) {
                cx.background_executor().timer(PAUSE).await;
            }
            println!("SESSION READY {path}");
            loop {
                cx.background_executor().timer(PAUSE).await;
                while let Ok((mut stream, words)) = requests.try_recv() {
                    let began = Instant::now();
                    let mut answer = answer(&root, cx, &words).await.unwrap_or_else(|error| json!({ "error": error }));
                    answer["ms"] = json!(began.elapsed().as_millis() as u64);
                    let _ = writeln!(stream, "{answer}");
                }
                if root.upgrade().is_none() {
                    break;
                }
            }
        })
        .detach();
}

/// `Host::settle`, without pumping.
async fn settle(root: &WeakEntity<Workbench>, cx: &mut AsyncWindowContext) -> bool {
    let start = Instant::now();
    loop {
        let Ok(messages) = root.update(cx, |this, _| this.test.messages) else { return false };
        let mut round = Round::default();
        loop {
            if round.asks(Instant::now()) {
                let turn = root.update(cx, |this, _| this.ask_turn()).ok().flatten();
                round.turn = round.turn.or(turn);
            }
            cx.background_executor().timer(PAUSE).await;
            if start.elapsed() > ANSWER {
                return false;
            }
            if root.update(cx, |this, _| round.ends(this.test.turned) && this.settled()).unwrap_or(false) {
                break;
            }
        }
        let _ = root.update(cx, |_, cx| cx.notify());
        if root.update(cx, |this, _| this.test.messages == messages).unwrap_or(false) {
            return true;
        }
    }
}

async fn answer(root: &WeakEntity<Workbench>, cx: &mut AsyncWindowContext, words: &[String]) -> Result<Value, String> {
    let gone = |_| "the window is closed".to_owned();
    let word = |index: usize| words.get(index).map(String::as_str).ok_or("an argument is missing".to_owned());
    match word(0)? {
        "node" | "scene" => {
            if words.get(1).is_some_and(|name| name == "create") && root.update(cx, |this, _| this.ask_node_classes()).map_err(gone)? {
                settle(root, cx).await;
            }
            if root.update(cx, |this, _| this.select_for_pose(words)).map_err(gone)? {
                settle(root, cx).await;
            }
            let before = root.update(cx, |this, cx| { cx.notify(); this.before_action(words) }).map_err(gone)??;
            let settled = settle(root, cx).await;
            return root.update(cx, |this, cx| { cx.notify(); this.after_action(before, settled) }).map_err(gone)?;
        }
        "run" => {
            let name = word(1)?;
            let command = Command::all().find(|command| format!("{command:?}") == name).ok_or(format!("no command {name}"))?;
            if !root.update(cx, |this, _| this.can_run(command)).map_err(gone)? {
                return Err(format!("{name} is not available now"));
            }
            let focus = root.update(cx, |this, _| this.focus.clone()).map_err(gone)?;
            cx.update(|window, cx| focus.dispatch_action(&RunCommand(command), window, cx)).map_err(gone)?;
        }
        "select" => {
            let path = word(1)?.to_owned();
            root.update(cx, |this, _| this.select(&path, false)).map_err(gone)?;
        }
        "key" => {
            let key = word(1)?.to_owned();
            cx.update(|window, cx| test_key(&key, window, cx)).map_err(gone)?;
        }
        "elements" => {
            let part = words.get(1).cloned().unwrap_or_default();
            // The next frame of the window, as the user sees it.
            root.update(cx, |this, cx| { this.test.forget(); cx.notify() }).map_err(gone)?;
            cx.background_executor().timer(Duration::from_millis(100)).await;
            return root
                .update(cx, |this, _| {
                    let shown = this.test.probes.iter().filter(|(name, _)| name.contains(&part));
                    json!({ "elements": shown.map(|(name, at)| (name.clone(), json!(crate::session::numbers(at.bounds)))).collect::<serde_json::Map<_, _>>() })
                })
                .map_err(gone);
        }
        "text" => return root.update(cx, |this, _| json!({ "text": this.document.text() })).map_err(gone),
        // What is there now, without waiting: the user may be in a gesture.
        "peek" => return peek(root, cx).map_err(gone),
        "shot" => {
            let file = word(1)?.to_owned();
            settle(root, cx).await;
            return cx
                .update(|window, _| window.render_to_image().map_err(|error| error.to_string())?.save(&file).map_err(|error| error.to_string()))
                .map_err(gone)?
                .map(|()| json!({ "shot": file }));
        }
        "quit" => {
            cx.update(|window, _| window.remove_window()).map_err(gone)?;
            return Ok(json!({ "ended": true }));
        }
        "state" => {}
        other => return Err(format!("no {other} with a window")),
    }
    let settled = settle(root, cx).await;
    let mut state = peek(root, cx).map_err(gone)?;
    if !settled {
        state["error"] = json!("Godot did not finish in time");
    }
    Ok(state)
}

fn peek(root: &WeakEntity<Workbench>, cx: &mut AsyncWindowContext) -> gpui::Result<Value> {
    cx.update(|window, cx| (f32::from(window.viewport_size().width), window.scale_factor(), window.is_window_active(), cx.windows().len()))
        .and_then(|(width, scale, active, _)| {
            root.update(cx, |this, _| {
                let (steps, done) = this.document.steps();
                json!({
                    "status": this.status, "selection": *this.selected_paths, "dirty": this.document.dirty(),
                    "undo": steps[..done].to_vec(), "redo": steps[done..].to_vec(), "nodes": this.nodes.len(), "busy": this.busy(),
                    "drag": this.viewport_drag.is_some() || this.tree_dragging, "dialog": this.node_classes.dialog.is_some(),
                    "width": width, "scale": scale, "active": active,
                })
            })
        })
}
