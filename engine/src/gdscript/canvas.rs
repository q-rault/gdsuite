//! The framebuffer of `--play` and `--replay`, and their sounds.
use super::{object::Obj, value::Value};
use anyhow::{Context, Result, ensure};

pub const WIDTH: i64 = 320;
pub const HEIGHT: i64 = 180;

/// The WAV file an AudioStreamWAV resource holds.
pub fn wave(properties: &[(String, Value)]) -> Result<Vec<u8>> {
    let property = |name: &str| properties.iter().find(|(key, _)| key == name);
    ensure!(
        property("mix_rate").is_some_and(|(_, v)| matches!(v, Value::Int(8000)))
            && properties
                .iter()
                .all(|(key, _)| matches!(key.as_str(), "mix_rate" | "data")),
        "expected 8 kHz mono PCM"
    );
    let samples = super::bytes(&property("data").context("missing data")?.1)?;
    ensure!(
        !samples.is_empty() && samples.len() <= 8000,
        "expected up to one second"
    );
    let mut wav = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x40\x1f\0\0\x01\0\x08\0data\0\0\0\0"
        .to_vec();
    let len = samples.len() as u32;
    wav[4..8].copy_from_slice(&(len + 36).to_le_bytes());
    wav[40..44].copy_from_slice(&len.to_le_bytes());
    wav.extend(samples.iter().map(|sample| sample ^ 128));
    Ok(wav)
}

/// Draws the rectangles of the visible nodes, in tree order.
pub fn render(nodes: &[Obj]) -> Result<Vec<u32>> {
    let mut pixels = vec![0; (WIDTH * HEIGHT) as usize];
    for node in nodes.iter().filter(|n| n.is_canvas()) {
        let drawn = node.data().drawn.borrow();
        if drawn.is_empty() || !node.is_visible_in_tree() {
            continue;
        }
        let origin = node
            .global2()
            .translation()
            .filter(|origin| origin.iter().all(|c| c.fract() == 0.))
            .with_context(|| format!("can't draw {} turned or scaled", node.node_name()))?;
        for rect in drawn.iter() {
            let span = |axis: usize, limit: i64| {
                let start = rect.at[axis].saturating_add(origin[axis] as i64);
                start.clamp(0, limit)..start.saturating_add(rect.size[axis]).clamp(0, limit)
            };
            for row in span(1, HEIGHT) {
                let line = (row * WIDTH) as usize;
                let columns = span(0, WIDTH);
                pixels[line + columns.start as usize..line + columns.end as usize].fill(rect.color);
            }
        }
    }
    Ok(pixels)
}
