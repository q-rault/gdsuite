use std::{env, hint::black_box, time::Instant};

#[derive(Clone, Copy)]
struct Vec2(f32, f32);

impl std::ops::Add for Vec2 {
    type Output = Self;

    fn add(self, rhs: Self) -> Self {
        Self(self.0 + rhs.0, self.1 + rhs.1)
    }
}

#[derive(Clone, Copy)]
struct Transform {
    position: Vec2,
    scale: Vec2,
}

impl Transform {
    fn compose(self, child: Self) -> Self {
        let scale = |v: Vec2| Vec2(self.scale.0 * v.0, self.scale.1 * v.1);
        Self {
            position: self.position + scale(child.position),
            scale: scale(child.scale),
        }
    }
}

struct Node {
    parent: Option<usize>,
    local: Transform,
}

struct Scene {
    nodes: Vec<Node>,
    groups: Vec<usize>,
    // Each actor is followed immediately by its marker.
    actors: Vec<(usize, Vec2)>,
}

impl Scene {
    fn add(&mut self, parent: Option<usize>, position: Vec2, scale: Vec2) -> usize {
        let id = self.nodes.len();
        self.nodes.push(Node {
            parent,
            local: Transform { position, scale },
        });
        id
    }

    fn new(count: usize, seed: usize) -> Self {
        let mut scene = Self {
            nodes: vec![],
            groups: vec![],
            actors: vec![],
        };
        for i in 0..count {
            if i % 16 == 0 {
                let g = scene.groups.len();
                let x = g as f32;
                let scale = Vec2(if g.is_multiple_of(2) { 2.0 } else { -1.0 }, 0.5);
                let group = scene.add(None, Vec2(x, -x), scale);
                scene.groups.push(group);
            }
            let p = |stride| ((i * stride + seed) % 65usize) as f32 - 32.0;
            let actor = scene.add(
                scene.groups.last().copied(),
                Vec2(p(17), p(31)),
                Vec2(1.0, 2.0),
            );
            let vx = ((i + seed) % 7) as f32 - 3.0;
            let vy = ((i * 3 + seed) % 9) as f32 - 4.0;
            scene.actors.push((actor, Vec2(vx * 0.25, vy * 0.25)));
            scene.add(
                (i % 11 != 0).then_some(actor),
                Vec2(1.0, -2.0),
                Vec2(1.0, 1.0),
            );
        }
        scene
    }

    fn global(nodes: &[Node], id: usize) -> Transform {
        let node = &nodes[id];
        match node.parent {
            Some(parent) => Self::global(nodes, parent).compose(node.local),
            None => node.local,
        }
    }

    fn simulate(&mut self, ticks: usize, trace: bool) -> i64 {
        let mut checksum = 0;
        for tick in 0..ticks {
            for &id in &self.groups {
                let p = &mut self.nodes[id].local.position;
                *p = *p + Vec2(0.5, -0.25);
            }
            for (i, (id, v)) in self.actors.iter_mut().enumerate() {
                let p = self.nodes[*id].local.position;
                if (p.0 + v.0).abs() > 32.0 {
                    v.0 = -v.0;
                }
                if (p.1 + v.1).abs() > 32.0 {
                    v.1 = -v.1;
                }
                let local = p + *v;
                self.nodes[*id].local.position = local;
                let world = Self::global(&self.nodes, *id + 1).position;
                let units = |x: f32| (x * 8.0) as i64;
                checksum = (checksum * 31 + units(world.0) * 17 + units(world.1)) & 2147483647;
                if trace {
                    println!(
                        "T {tick} {i} {} {} {} {} {} {}",
                        units(local.0),
                        units(local.1),
                        units(v.0),
                        units(v.1),
                        units(world.0),
                        units(world.1)
                    );
                }
            }
        }
        checksum
    }
}

fn main() {
    let args: Vec<usize> = env::args().skip(1).map(|s| s.parse().unwrap()).collect();
    let [count, seed, ticks, warmups, repeats, trace] = args[..] else {
        panic!("expected count seed ticks warmups repeats trace");
    };
    for k in 0..warmups + repeats {
        let mut scene = black_box(Scene::new(count, seed));
        let start = Instant::now();
        let checksum = black_box(scene.simulate(ticks, trace == 1));
        let elapsed = start.elapsed().as_micros();
        println!("R {k} {elapsed} {checksum}");
    }
}
