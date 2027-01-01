use godot::prelude::*;

struct Extension;

#[gdextension]
unsafe impl ExtensionLibrary for Extension {}

#[derive(GodotClass)]
#[class(init, base=RefCounted)]
struct MotionDriver {
    groups: Vec<Gd<Node2D>>,
    actors: Vec<Gd<Node2D>>,
    markers: Vec<Gd<Node2D>>,
    velocities: Vec<Vector2>,
}

#[godot_api]
impl MotionDriver {
    #[func]
    fn prepare(
        &mut self,
        groups: Array<Gd<Node2D>>,
        actors: Array<Gd<Node2D>>,
        markers: Array<Gd<Node2D>>,
        velocities: Array<Vector2>,
    ) {
        self.groups = groups.iter_shared().collect();
        self.actors = actors.iter_shared().collect();
        self.markers = markers.iter_shared().collect();
        self.velocities = velocities.iter_shared().collect();
    }

    #[func]
    fn simulate(&mut self, ticks: i64, trace: bool) -> i64 {
        let mut checksum = 0;
        for tick in 0..ticks {
            for group in &mut self.groups {
                let p = group.get_position();
                group.set_position(p + Vector2::new(0.5, -0.25));
            }
            for (i, actor) in self.actors.iter_mut().enumerate() {
                let p = actor.get_position();
                let v = &mut self.velocities[i];
                if (p.x + v.x).abs() > 32.0 {
                    v.x = -v.x;
                }
                if (p.y + v.y).abs() > 32.0 {
                    v.y = -v.y;
                }
                actor.set_position(p + *v);
                let world = self.markers[i].get_global_position();
                let units = |x: f32| (x * 8.0) as i64;
                checksum = (checksum * 31 + units(world.x) * 17 + units(world.y)) & 2147483647;
                if trace {
                    let local = actor.get_position();
                    godot_print!(
                        "T {tick} {i} {} {} {} {} {} {}",
                        units(local.x),
                        units(local.y),
                        units(v.x),
                        units(v.y),
                        units(world.x),
                        units(world.y)
                    );
                }
            }
        }
        checksum
    }
}
